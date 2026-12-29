import './style.css';
import logo from './logo.svg?raw';
import pkg from '../package.json';
import { appBackend, exportBackend, type Backend, type Job } from './backend';
import * as charts from './charts';
import { editor, fresh } from './editor';
import { askExport, showLink, type Choice, type Format } from './exporting';
import { History, type Step } from './history';
import * as format from './format';
import { lang, phrase, setLanguage, systemLanguage, t, type Word } from './i18n';
import { progress, sunset } from './scene';
import { showSettings, type Mode, type Page } from './settings';
import { applyColours, reloadThemes, setupThemes, showThemes } from './themes';
import type { Agg, Assumption, Chart, ChartView, Dashboard, DateOrder, Filters, Fix, Kind, KpiView, Options, Settings, Unit, View } from './types';

// ---------- small DOM helpers. Cell text only ever goes in through textContent. ----------

type Props = Record<string, unknown>;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, props: Props = {}, ...children: (Node | string)[]): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  for (const [key, val] of Object.entries(props)) {
    if (key in node) (node as unknown as Props)[key] = val;
    else node.setAttribute(key, String(val));
  }
  node.append(...children);
  return node;
}

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

/** Small pictures for the buttons, drawn in square "pixels". */
const icon = (path: string) => `<svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true" shape-rendering="crispEdges"><path fill="currentColor" d="${path}"/></svg>`;
const EXPORT_ICON = icon('M7 1h2v7h2v2H9v2H7v-2H5V8h2zM2 9h2v4h8V9h2v6H2z');
const UNDO_PATH = 'M6 2v3h6v2h2v6h-2v2H6v-2h6V7H6v3L2 6z';
const GEAR_ICON = icon('M6 1h4v2h2v1h2v3h-1v2h1v3h-2v1h-2v2H6v-2H4v-1H2V9h1V7H2V4h2V3h2zm0 5v4h4V6z');

const embedded = document.getElementById('data');
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
const darkSystem = matchMedia('(prefers-color-scheme: dark)');

$('root').innerHTML = `
<header>
  <span class="logo">${logo}</span>
  <div class="title"><h1 id="title">sheet-dash</h1><p id="meta"></p></div>
  <nav>
    <button id="open" hidden></button>
    <button id="assumed" hidden aria-controls="drawer"><span></span> <b id="count"></b></button>
    <button id="undo" class="icon" hidden disabled>${icon(UNDO_PATH)}</button>
    <button id="redo" class="icon turned" hidden disabled>${icon(UNDO_PATH)}</button>
    <button id="export" class="primary icon" hidden>${EXPORT_ICON}</button>
    <button id="gear" class="icon" hidden aria-controls="settings">${GEAR_ICON}</button>
    <button id="theme" hidden></button>
  </nav>
</header>
<p id="notice" role="alert" hidden></p>
<main id="main">
  <section id="drop" hidden>
    ${sunset()}
    <div class="drop-card">
      <span class="logo big">${logo}</span>
      <h2 id="drop-title"></h2>
      <p id="drop-text"></p>
      <button id="choose" class="primary"></button>
      <p id="error" role="alert" hidden></p>
      <div id="reading" hidden></div>
    </div>
  </section>
  <section id="board" hidden>
    <div id="filters"></div>
    <div id="kpis"></div>
    <div id="charts"></div>
    <div id="chart-tools" hidden></div>
    <div id="insights" class="card"><h3 id="facts-title"></h3><ul id="facts"></ul></div>
  </section>
  <section id="settings" hidden></section>
</main>
<footer><span id="status" role="status"></span><span class="by">by Whobuiltdis</span><span class="version">v${pkg.version}</span></footer>
<aside id="drawer" class="drawer" hidden></aside>
<aside id="editor" class="drawer" hidden></aside>
<dialog id="ask"></dialog>
<div id="busy" hidden></div>
<div id="toast" role="status" hidden></div>
<dialog id="export-window" aria-labelledby="export-title"></dialog>`;

let backend: Backend;
let dash: Dashboard | null = null;
let view: View;
let filters: Filters = { dates: null, cats: [] };
let options: Options = freshOptions();
let request = 0;

function freshOptions(): Options {
  return { sheet: null, headerRow: null, kinds: {}, aggs: {}, dateOrders: {}, keepTotals: false, main: null, by: null, multiply: null };
}

// ---------- light or dark, and motion ----------

function stored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function keep(key: string, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // A file opened from disk may not allow storage; the choice just isn't remembered.
  }
}

const mode = (): Mode => (stored('theme') as 'light' | 'dark' | null) ?? 'system';
const still = () => capturing || reducedMotion.matches || stored('motion') === 'off';

/** Puts the chosen light or dark mode on screen. */
function applyMode() {
  const chosen = mode();
  const theme = chosen === 'system' ? (darkSystem.matches ? 'dark' : 'light') : chosen;
  document.documentElement.dataset.theme = theme;
  $('theme').textContent = t(theme === 'dark' ? 'light' : 'dark');
  $('theme').title = t(theme === 'dark' ? 'toLight' : 'toDark');
  applyColours();
  drawCharts(true);
}

function showMode(next: Mode) {
  keep('theme', next === 'system' ? null : next);
  applyMode();
}

function showStill(off: boolean) {
  keep('motion', off ? 'off' : null);
  document.documentElement.toggleAttribute('data-still', off);
  drawCharts(true);
}

function setMode(next: Mode) {
  const before = mode();
  if (before === next) return;
  showMode(next);
  record({ file: false, back: async () => redraft(() => showMode(before)), forth: async () => redraft(() => showMode(next)) });
}

function setStill(off: boolean) {
  const before = stored('motion') === 'off';
  if (before === off) return;
  showStill(off);
  record({ file: false, back: async () => redraft(() => showStill(before)), forth: async () => redraft(() => showStill(off)) });
}

// ---------- undo ----------

const steps = new History(showSteps, (e) => notice(String(e)));
const record = (step: Step) => steps.add(step);

function showSteps() {
  $<HTMLButtonElement>('undo').disabled = !steps.canUndo;
  $<HTMLButtonElement>('redo').disabled = !steps.canRedo;
}

/** A change to how things look, with the Settings page redrawn if it is open. */
function redraft(change: () => void) {
  change();
  if (!$('settings').hidden) void showSettings(page());
}

let toastTimer = 0;

/** A short note at the bottom with a way to take the last thing back. */
function toast(word: Word | null) {
  clearTimeout(toastTimer);
  $('toast').hidden = !word;
  if (!word) return;
  const back = el('button', { type: 'button', className: 'primary' }, t('bringBack'));
  back.onclick = () => {
    toast(null);
    void steps.undo();
  };
  $('toast').replaceChildren(el('span', {}, t(word)), back);
  toastTimer = setTimeout(() => toast(null), 10000);
}

// ---------- language ----------

/** The language before a file is open, from Settings and Windows. */
let resting: 'en' | 'ar' = 'en';

/** The note at the foot of the window, kept as words so it follows the language. */
let note: { word: Word; values: string[] } | null = null;

function status(word: Word | null, ...values: string[]) {
  note = word && { word, values };
  $('status').textContent = note ? t(note.word, ...note.values) : '';
}

/** Writes the fixed words of the window in a language. */
function speak(next: 'en' | 'ar') {
  setLanguage(next);
  $('status').textContent = note ? t(note.word, ...note.values) : '';
  $('open').textContent = t('open');
  $('assumed').querySelector('span')!.textContent = t('assumed');
  for (const [id, word] of [['export', 'export'], ['gear', 'settings'], ['undo', 'undo'], ['redo', 'redo']] as [string, Word][]) {
    $(id).dataset.tip = t(word);
    $(id).setAttribute('aria-label', t(word));
  }
  $('drop-title').textContent = t('dropTitle');
  $('drop-text').textContent = t('dropText');
  $('choose').textContent = t('openFile');
  $('facts-title').textContent = t('standsOut');
  $('drawer').setAttribute('aria-label', t('assumed'));
  $('ask').setAttribute('aria-label', t('askLabel'));
  const theme = document.documentElement.dataset.theme;
  $('theme').textContent = t(theme === 'dark' ? 'light' : 'dark');
  $('theme').title = t(theme === 'dark' ? 'toLight' : 'toDark');
}

// ---------- numbers that count up ----------

const counting = new WeakMap<HTMLElement, number>();

function countUp(node: HTMLElement, from: number, to: number | null, unit: Unit) {
  const final = format.value(to, unit);
  const run = (counting.get(node) ?? 0) + 1;
  counting.set(node, run);
  if (still() || to === null || from === to) {
    node.textContent = final;
    return;
  }
  const start = performance.now();
  const whole = Number.isInteger(from) && Number.isInteger(to);
  const step = (now: number) => {
    if (counting.get(node) !== run) return;
    const k = Math.min(1, Math.max(0, (now - start) / 700));
    const at = from + (to - from) * (1 - (1 - k) ** 3);
    node.textContent = k < 1 ? format.value(whole ? Math.round(at) : at, unit) : final;
    if (k < 1) requestAnimationFrame(step);
  };
  node.textContent = format.value(from, unit);
  requestAnimationFrame(step);
  // A hidden window pauses animation frames; the real number must still appear.
  setTimeout(() => {
    if (counting.get(node) === run) node.textContent = final;
  }, 900);
}

// ---------- key numbers ----------

interface Tile { value: HTMLElement; spark: SVGSVGElement; shown: number }
let tiles: Tile[] = [];

function sparkline(svg: SVGSVGElement, points: (number | null)[]) {
  const values = points.filter((v): v is number => v !== null);
  if (values.length < 3) {
    svg.replaceChildren();
    return;
  }
  // Only the drawing is scaled here; the values come from Rust.
  const low = Math.min(0, ...values);
  const high = Math.max(...values);
  const x = (i: number) => (i / (points.length - 1)) * 116 + 2;
  const y = (v: number) => 26 - ((v - low) / (high - low || 1)) * 22;
  let d = '';
  points.forEach((v, i) => {
    if (v !== null) d += `${d && points[i - 1] !== null ? 'L' : 'M'}${x(i).toFixed(1)} ${y(v).toFixed(1)}`;
  });
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', d);
  svg.replaceChildren(path);
}

function buildKpis(kpis: KpiView[]) {
  tiles = [];
  $('kpis').replaceChildren(
    ...kpis.map((k, i) => {
      const value = el('strong', {}, '–');
      const spark = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      spark.setAttribute('viewBox', '0 0 120 28');
      spark.setAttribute('preserveAspectRatio', 'none');
      spark.setAttribute('aria-hidden', 'true');
      tiles.push({ value, spark, shown: 0 });
      return el('div', { className: 'card kpi', style: `--i:${i}` }, el('span', {}, phrase(k.label)), value, spark);
    }),
  );
}

function updateKpis(kpis: KpiView[]) {
  kpis.forEach((k, i) => {
    const tile = tiles[i];
    if (!tile) return;
    countUp(tile.value, tile.shown, k.value, k.unit);
    tile.shown = k.value ?? 0;
    sparkline(tile.spark, k.spark);
  });
}

// ---------- charts ----------

interface Card { node: HTMLElement; wide: boolean; body: HTMLElement; table: HTMLElement; note: HTMLElement; chart: charts.echarts.ECharts | null; asTable: boolean }
let cards: Card[] = [];

const resizer = new ResizeObserver((entries) => {
  for (const entry of entries) {
    const card = cards.find((c) => c.body === entry.target);
    if (card?.chart && entry.contentRect.width > 0) card.chart.resize();
  }
});

/** Which charts take a whole row: the chosen ones, the trend, and any that would be left alone. */
function layout(list: ChartView[]): boolean[] {
  const wide = list.map((c) => c.wide ?? c.kind === 'trend');
  let alone = -1;
  const fill = () => {
    if (alone >= 0 && list[alone].wide === null) wide[alone] = true;
    alone = -1;
  };
  list.forEach((_, i) => {
    if (wide[i]) fill();
    else alone = alone < 0 ? i : -1;
  });
  fill();
  return wide;
}

function buildCharts(list: ChartView[]) {
  cards.forEach((c) => c.chart?.dispose());
  resizer.disconnect();
  cards = [];
  const wide = layout(list);

  const nodes: HTMLElement[] = [];
  list.forEach((chart, i) => {
    // Canvas text takes its direction from the element; labels and numbers read left to right.
    const body = el('div', { className: 'chart', dir: 'ltr' });
    const table = el('div', { className: 'table', hidden: true });
    const note = el('p', { className: 'note', hidden: true });
    const toggle = el('button', { className: 'quiet', type: 'button', ariaPressed: 'false' }, t('table'));
    const change = el('button', { className: 'quiet edit-chart', type: 'button', hidden: !backend.host }, t('edit'));
    change.onclick = () => edit(i);
    const card = el(
      'article',
      { className: `card${wide[i] ? ' wide' : ''}`, style: `--i:${i + 2}` },
      el('div', { className: 'card-head' }, el('h3', {}, phrase(chart.title)), el('div', { className: 'card-actions' }, change, toggle)),
      body,
      table,
      note,
    );
    const state: Card = { node: card, wide: wide[i], body, table, note, chart: null, asTable: false };
    cards.push(state);
    toggle.onclick = () => {
      state.asTable = !state.asTable;
      toggle.textContent = t(state.asTable ? 'chart' : 'table');
      toggle.ariaPressed = String(state.asTable);
      drawChart(i, true);
    };
    nodes.push(card);
  });
  $('charts').replaceChildren(...nodes);
}

// ---------- changing charts ----------

/** The chart the side panel is changing. */
let editing: number | null = null;

function edit(i: number | null) {
  editing = i;
  cards.forEach((c, n) => c.node.classList.toggle('editing', n === i));
  $('editor').hidden = i === null;
  document.body.classList.toggle('editing', i !== null);
  if (i === null) return;
  toggleDrawer(false);
  buildEditor();
  $('editor').scrollTop = 0;
  // The panel takes room from the board first, so the chart is brought into view after that.
  requestAnimationFrame(() => cards[i]?.node.scrollIntoView({ block: 'nearest' }));
}

function buildEditor() {
  const i = editing;
  if (i === null || !dash?.menu) return;
  const list = dash.spec.charts;
  const chart = list[i];
  const shownAs = view.charts[i];
  if (!chart || !shownAs) return edit(null);
  const swap = (by: -1 | 1) => {
    const next = [...list];
    [next[i], next[i + by]] = [next[i + by], next[i]];
    editing = i + by;
    void arrange(next);
  };
  $('editor').replaceChildren(
    ...editor({
      chart,
      view: shownAs,
      menu: dash.menu,
      main: dash.spec.measure,
      wide: cards[i]?.wide ?? false,
      first: i === 0,
      last: i === list.length - 1,
      change: (next) => void arrange(list.map((c, n) => (n === i ? next : c))),
      move: swap,
      remove: () => {
        edit(null);
        void arrange(list.filter((_, n) => n !== i)).then(() => toast('removed'));
      },
      close: () => edit(null),
    }),
  );
}

function buildChartTools() {
  const tools = $('chart-tools');
  tools.hidden = !backend.host || !dash?.menu;
  if (tools.hidden || !dash?.menu) return;
  const menu = dash.menu;
  const add = el('button', { type: 'button', className: 'edit-chart', disabled: dash.spec.charts.length >= 24 }, t('addChart'));
  add.onclick = async () => {
    const kind = menu.groups.length ? 'bars' : menu.date !== null ? 'trend' : menu.measures.length ? 'histogram' : null;
    if (!kind || !dash) return;
    const count = dash.spec.charts.length;
    await arrange([...dash.spec.charts, fresh(kind, menu, dash.spec.measure)]);
    if (dash && dash.spec.charts.length > count) edit(count);
  };
  const reset = el('button', { type: 'button', className: 'quiet', hidden: !dash.shaped }, t('resetCharts'));
  reset.onclick = () => {
    edit(null);
    void arrange(null);
  };
  tools.replaceChildren(add, reset);
}

/** Changes the arrangement of charts and keeps the change so it can be undone. */
async function arrange(list: Chart[] | null) {
  if (!dash) return;
  const before = dash.shaped ? structuredClone(dash.spec.charts) : null;
  const after = list && structuredClone(list);
  if (!(await rearrange(list))) return;
  const again = async (to: Chart[] | null) => {
    if (to?.length !== dash?.spec.charts.length) edit(null);
    toast(null);
    if (!(await rearrange(to))) throw new Error($('notice').textContent ?? '');
  };
  record({ file: true, back: () => again(before), forth: () => again(after) });
}

/** Puts a new arrangement of charts on screen, keeping the filters and the place in the page. */
async function rearrange(list: Chart[] | null): Promise<boolean> {
  const mine = ++request;
  const at = $('main').scrollTop;
  try {
    const next = await backend.host!.setCharts(list, options);
    const shown = filters.dates || filters.cats.length ? await backend.query(filters) : next.view;
    if (mine !== request) return false;
    dash = next;
    view = shown;
    // The cards are new, but this is not a new dashboard: they don't rise in again.
    $('charts').classList.add('settled');
    buildCharts(shown.charts);
    buildChartTools();
    apply(shown);
    $('insights').style.setProperty('--i', String(shown.charts.length + 2));
    $('main').scrollTop = at;
    cards.forEach((c, n) => c.node.classList.toggle('editing', n === editing));
    buildEditor();
    notice('');
    return true;
  } catch (e) {
    notice(String(e));
    buildEditor();
    return false;
  }
}

function tableOf(chart: ChartView): HTMLTableElement {
  const show = (v: number | null | undefined) => format.value(v, chart.unit);
  let head: string[];
  let body: string[][];
  if (chart.kind === 'scatter') {
    head = [chart.x_name, chart.y_name];
    body = chart.points.slice(0, 200).map(([x, y]) => [format.value(x, chart.x_unit), show(y)]);
  } else if (chart.kind === 'stacked') {
    head = [t('period'), ...chart.series.map((s) => s.name)];
    body = chart.items.map((item, i) => [item.label, ...chart.series.map((s) => show(s.values[i]))]);
  } else {
    const shares = chart.items.some((item) => item.share !== null);
    head = [chart.x_name || t('column'), chart.y_name, ...(shares ? [t('share')] : [])];
    body = chart.items.map((item, i) => [item.label, show(chart.series[0]?.values[i]), ...(shares ? [item.share === null ? '–' : format.share(item.share)] : [])]);
  }
  return el(
    'table',
    {},
    el('thead', {}, el('tr', {}, ...head.map((h) => el('th', { scope: 'col', dir: 'auto' }, h)))),
    el('tbody', {}, ...body.map((r) => el('tr', {}, ...r.map((c) => el('td', { dir: 'auto' }, c))))),
  );
}

function drawChart(i: number, replace: boolean) {
  const card = cards[i];
  const chart = view.charts[i];
  if (!card || !chart) return;
  const empty = chart.series.every((s) => s.values.every((v) => v === null || v === 0)) && chart.points.length === 0;
  const note = [chart.kind === 'scatter' && card.asTable && chart.points.length > 200 ? t('first200') : chart.note, empty ? t('noMatch') : ''].filter(Boolean).join(' · ');
  card.note.textContent = note;
  card.note.hidden = !note;
  card.body.hidden = card.asTable;
  card.table.hidden = !card.asTable;
  if (card.asTable) {
    card.table.replaceChildren(tableOf(chart));
    return;
  }
  if (!card.chart) {
    card.chart = charts.echarts.init(card.body);
    wireClicks(card.chart, i);
    resizer.observe(card.body);
  }
  const rtl = dash?.spec.rtl ?? false;
  const option = charts.option(chart, { theme: charts.readTheme(), rtl, animate: !still(), width: card.body.clientWidth });
  card.chart.setOption(option, { notMerge: replace });
}

function drawCharts(replace: boolean) {
  cards.forEach((_, i) => drawChart(i, replace));
}

// ---------- filtering ----------

const sameCodes = (a: number[], b: number[]) => a.length === b.length && a.every((v) => b.includes(v));

/** Puts filters on screen, ticks and all. */
function showFilters(next: Filters) {
  filters = next;
  return refresh();
}

function changeFilters(next: Filters) {
  const before = filters;
  if (JSON.stringify(before) === JSON.stringify(next)) return;
  void showFilters(next);
  record({ file: true, back: () => showFilters(before), forth: () => showFilters(next) });
}

function setCodes(col: number, codes: number[]) {
  changeFilters({ ...filters, cats: [...filters.cats.filter((c) => c.col !== col), ...(codes.length ? [{ col, codes }] : [])] });
}

/** Clicking a bar or slice chooses it; clicking it again lets go. */
function toggleCodes(col: number, codes: number[]) {
  const current = filters.cats.find((c) => c.col === col);
  setCodes(col, current && sameCodes(current.codes, codes) ? [] : codes);
}

function setDates(range: [number, number] | null) {
  changeFilters({ ...filters, dates: range });
}

function wireClicks(chart: charts.echarts.ECharts, i: number) {
  chart.on('click', (event) => {
    const data = view.charts[i];
    const p = event as { componentType: string; dataIndex: number; seriesIndex: number; value: unknown };
    if (data.kind === 'bars' || data.kind === 'donut') {
      const index = p.componentType === 'yAxis' || p.componentType === 'xAxis' ? data.items.findIndex((item) => item.label === p.value) : p.dataIndex;
      const item = data.items[index];
      if (item && data.col !== null) toggleCodes(data.col, item.codes);
    } else if (data.kind === 'stacked' && p.componentType === 'series') {
      const code = data.series[p.seriesIndex]?.code;
      if (data.split_col !== null && code !== null && code !== undefined) toggleCodes(data.split_col, [code]);
    }
  });
  // The whole column of a trend is the target, not just its dot.
  chart.getZr().on('click', (event) => {
    const data = view.charts[i];
    if (data.kind !== 'trend') return;
    const point = [event.offsetX, event.offsetY];
    if (!chart.containPixel({ gridIndex: 0 }, point)) return;
    const [index] = chart.convertFromPixel({ gridIndex: 0 }, point);
    const range = data.items[Math.round(index)]?.range;
    if (!range) return;
    const [from, to] = filters.dates ?? [];
    setDates(from === range[0] && to === range[1] ? null : range);
  });
}

let filterControls: { sync(view: View): void }[] = [];

function buildFilters(first: View) {
  filterControls = [];
  const nodes: HTMLElement[] = [];
  const measures = dash?.measures ?? [];
  if (backend.host && measures.length > 1) {
    const names = [...measures].sort((a, b) => a.localeCompare(b)).map((name): [string, string] => [name, name]);
    nodes.push(el('label', { className: 'inline about' }, t('about'), select(t('aboutLabel'), names, measures[0], (name) => void correct((o) => (o.main = name)))));
  }
  if (first.date) {
    const { name, min, max } = first.date;
    const from = el('input', { type: 'date', min: format.isoDay(min), max: format.isoDay(max) });
    const to = el('input', { type: 'date', min: format.isoDay(min), max: format.isoDay(max) });
    from.setAttribute('aria-label', t('dateFrom', name));
    to.setAttribute('aria-label', t('dateTo', name));
    const change = () => {
      const a = format.dayNumber(from.value) ?? min;
      const b = format.dayNumber(to.value) ?? max;
      setDates(a <= min && b >= max ? null : [Math.min(a, b), Math.max(a, b)]);
    };
    from.onchange = change;
    to.onchange = change;
    nodes.push(el('div', { className: 'date-filter' }, el('span', { dir: 'auto' }, name), from, el('span', {}, t('to')), to));
    filterControls.push({
      sync() {
        const [a, b] = filters.dates ?? [min, max];
        from.value = format.isoDay(a);
        to.value = format.isoDay(b);
      },
    });
  }
  for (const filter of first.filters) {
    const summary = el('summary', { dir: 'auto' });
    const boxes = new Map<number, { input: HTMLInputElement; count: HTMLElement }>();
    const list = el('div', { className: 'options' });
    for (const option of filter.options) {
      const input = el('input', { type: 'checkbox' });
      const count = el('small');
      input.onchange = () => setCodes(filter.col, [...boxes].filter(([, b]) => b.input.checked).map(([code]) => code));
      boxes.set(option.code, { input, count });
      list.append(el('label', {}, input, el('span', { dir: 'auto' }, option.label), count));
    }
    nodes.push(el('details', { className: 'pick' }, summary, list));
    filterControls.push({
      sync(next) {
        const fresh = next.filters.find((f) => f.col === filter.col);
        if (!fresh) return;
        const chosen = fresh.options.filter((o) => o.selected);
        summary.textContent = `${filter.name}: ${chosen.length === 0 ? t('all') : chosen.length === 1 ? chosen[0].label : t('chosen', chosen.length)}`;
        summary.classList.toggle('on', chosen.length > 0);
        for (const o of fresh.options) {
          const box = boxes.get(o.code);
          if (!box) continue;
          box.input.checked = o.selected;
          box.count.textContent = o.count.toLocaleString('en-US');
        }
      },
    });
  }
  const clear = el('button', { className: 'quiet', type: 'button', hidden: true }, t('clearFilters'));
  clear.onclick = () => changeFilters({ dates: null, cats: [] });
  const shown = el('span', { className: 'shown' });
  filterControls.push({
    sync(next) {
      clear.hidden = !filters.dates && filters.cats.length === 0;
      const rows = next.rows.toLocaleString('en-US');
      shown.textContent = next.rows === next.total ? t('rows', rows) : t('rowsOf', rows, next.total.toLocaleString('en-US'));
    },
  });
  nodes.push(clear, shown);
  $('filters').replaceChildren(...nodes);
}

/** Puts a new view on screen. Charts morph from what they showed before. */
function apply(next: View) {
  view = next;
  updateKpis(next.kpis);
  drawCharts(false);
  filterControls.forEach((c) => c.sync(next));
  $('facts').replaceChildren(...next.insights.map((text) => el('li', {}, phrase(text))));
}

async function refresh() {
  const mine = ++request;
  try {
    const next = await backend.query(filters);
    if (mine === request) apply(next);
  } catch (e) {
    notice(String(e));
  }
}

// ---------- the dashboard ----------

function heading(next: Dashboard) {
  $('title').textContent = next.spec.title;
  document.title = `${next.spec.title} – sheet-dash`;
  const table = next.table;
  $('meta').textContent = table
    ? [t('rows', table.rows.toLocaleString('en-US')), t('columns', table.columns), table.sheets.length > 1 ? t('sheetNamed', table.sheet) : ''].filter(Boolean).join(' · ')
    : `${t('rows', next.view.total.toLocaleString('en-US'))} · ${t('exported')}`;
}

function show(next: Dashboard) {
  closeSettings();
  speak(next.spec.lang);
  dash = next;
  filters = { dates: null, cats: [] };
  request++;
  edit(null);
  $('charts').classList.remove('settled');
  $('drop').hidden = true;
  $<HTMLDialogElement>('ask').close();
  $('drop').classList.remove('asking');
  $('board').hidden = false;
  heading(next);
    $('count').textContent = String(next.assumptions.length);
  $('assumed').hidden = false;
  $('open').hidden = !backend.host;
  $('export').hidden = !backend.host;
  $('undo').hidden = false;
  $('redo').hidden = false;

  // Replaying the entrance needs the cards to be new nodes.
  view = next.view;
  buildKpis(next.view.kpis);
  buildCharts(next.view.charts);
  buildChartTools();
  buildFilters(next.view);
  apply(next.view);
  $('insights').style.setProperty('--i', String(next.view.charts.length + 2));
  $('main').scrollTop = 0;
  if (!$('drawer').hidden) buildDrawer();
}

// ---------- questions ----------

/** Asks everything in one popup before the dashboard is made. `seen` holds what was already asked. */
function askFirst(next: Dashboard, seen = new Set<string>(), from = dash ? { options: structuredClone(options), filters } : null) {
  request++;
  toggleDrawer(false);
  edit(null);
  closeSettings();
  speak(next.spec.lang);
  // Asked again about the dashboard on screen, it stays behind the popup. A new file has none yet.
  if (dash !== next) {
    dash = null;
    heading(next);
    for (const id of ['board', 'assumed', 'export', 'open', 'undo', 'redo']) $(id).hidden = true;
    $('drop').hidden = false;
    $('drop').classList.add('asking');
  }
  const questions = (next.questions ?? []).filter((q) => !seen.has(q.id));
  questions.forEach((q) => seen.add(q.id));
  const picked = questions.map((q) => Math.max(0, q.choices.findIndex((c) => c.guess)));
  const fields = questions.map((q, at) =>
    el(
      'fieldset',
      { style: `--i:${at}` },
      el('legend', {}, phrase(q.text)),
      el('p', {}, phrase(q.why)),
      el(
        'div',
        { className: 'choices' },
        ...q.choices.map((c, n) => {
          const input = el('input', { type: 'radio', name: `question-${at}`, checked: c.guess });
          input.onchange = () => (picked[at] = n);
          return el('label', {}, input, phrase(c.label), ...(c.guess ? [el('small', {}, t(q.answered ? 'lastTime' : 'myGuess'))] : []));
        }),
      ),
    ),
  );
  const go = el('button', { type: 'submit', className: 'primary' }, t('make'));
  const cancel = el('button', { type: 'button', className: 'quiet' }, t('cancel'));
  cancel.onclick = stopAsking;
  const problem = el('p', { className: 'problem', role: 'alert', hidden: true });
  const intro = t(questions.length ? 'askIntro' : 'askNothing');
  const form = el('form', {}, el('h2', {}, t(seen.size > questions.length ? 'askMore' : 'askTitle')), el('p', {}, intro), ...fields, problem, el('div', { className: 'end' }, cancel, go));
  form.onsubmit = async (e) => {
    e.preventDefault();
    go.disabled = true;
    const before = structuredClone(options);
    questions.forEach((q, at) => merge(q.choices[picked[at]].set));
    const mine = ++request;
    try {
      const made = await backend.host!.refix(options);
      if (mine !== request) return;
      // An answer can raise a new doubt, such as when another sheet was chosen.
      if (made.questions?.some((q) => !seen.has(q.id))) askFirst(made, seen, from);
      else {
        show(made);
        if (from) recordCorrection(from.options, from.filters);
      }
    } catch (error) {
      options = before;
      go.disabled = false;
      problem.textContent = String(error);
      problem.hidden = false;
    }
  };
  const popup = $<HTMLDialogElement>('ask');
  popup.replaceChildren(form);
  if (!popup.open) popup.showModal();
  popup.scrollTop = 0;
  (form.querySelector<HTMLElement>('input:checked') ?? go).focus();
}

/** Closes the popup: back to the dashboard if there is one, else to the start screen. */
function stopAsking() {
  request++;
  $<HTMLDialogElement>('ask').close();
  $('drop').classList.remove('asking');
  if (dash) return;
  speak(resting);
  $('title').textContent = 'sheet-dash';
  document.title = 'sheet-dash';
  $('meta').textContent = '';
  status(null);
}

/** Adds one answer's corrections to the others. */
function merge(set: Options) {
  // Another sheet has other columns, so the other corrections start over.
  if (set.sheet !== null) options = { ...freshOptions(), sheet: set.sheet };
  Object.assign(options.kinds, set.kinds);
  Object.assign(options.aggs, set.aggs);
  Object.assign(options.dateOrders, set.dateOrders);
  options.keepTotals ||= set.keepTotals;
  options.main = set.main ?? options.main;
  options.by = set.by ?? options.by;
  options.multiply = set.multiply ?? options.multiply;
}

// ---------- what I assumed ----------

const kinds = (): [Kind, string][] => (
  [['date', 'date'], ['money', 'money'], ['number', 'number'], ['percent', 'percentage'], ['category', 'category'], ['place', 'place'], ['id', 'id'], ['text', 'freeText']] as [Kind, Word][]
).map(([kind, word]) => [kind, t(word)]);
const aggs = (): [Agg, string][] => [['sum', t('sumIt')], ['average', t('averageIt')]];
const orders = (): [DateOrder, string][] => [['dayfirst', t('dayFirst')], ['monthfirst', t('monthFirst')]];

function select<T extends string | number>(label: string, choices: [T, string][], current: T, onPick: (value: T) => void) {
  const node = el('select', {}, ...choices.map(([v, text]) => el('option', { value: String(v), selected: v === current }, text)));
  node.setAttribute('aria-label', label);
  node.onchange = () => onPick(choices[node.selectedIndex][0]);
  return node;
}

/** Puts earlier or later corrections back, with the filters that went with them. */
async function recorrect(to: Options, shownWith: Filters) {
  const next = await backend.host!.refix(to);
  options = structuredClone(to);
  show(next);
  await showFilters(shownWith);
}

function recordCorrection(before: Options, filtered: Filters) {
  const after = structuredClone(options);
  if (JSON.stringify(before) === JSON.stringify(after)) return;
  record({ file: true, back: () => recorrect(before, filtered), forth: () => recorrect(after, { dates: null, cats: [] }) });
}

/** Rebuilds the dashboard with a correction, from the rows already in memory. */
async function correct(change: (o: Options) => void) {
  const before = structuredClone(options);
  const filtered = filters;
  change(options);
  const mine = ++request;
  try {
    const next = await backend.host!.refix(options);
    if (mine !== request) return;
    show(next);
    recordCorrection(before, filtered);
  } catch (e) {
    options = before;
    notice(String(e));
    buildDrawer();
  }
}

function control(fix: Fix): HTMLElement {
  switch (fix.type) {
    case 'sheet':
      // Another sheet has other columns, so the other corrections start over.
      return select(t('sheet'), fix.options.map((name, i): [number, string] => [i, name]), fix.current, (sheet) => void correct((o) => Object.assign(o, freshOptions(), { sheet })));
    case 'header': {
      const input = el('input', { type: 'number', min: '0', value: String(fix.current) });
      input.setAttribute('aria-label', t('headerRow'));
      input.onchange = () => void correct((o) => (o.headerRow = Math.max(0, Math.floor(Number(input.value) || 0))));
      return el('label', { className: 'inline' }, t('headerRow'), input);
    }
    case 'totals': {
      const button = el('button', { type: 'button' }, t(fix.keep ? 'totalsAgain' : 'notTotals'));
      button.onclick = () => void correct((o) => (o.keepTotals = !fix.keep));
      return button;
    }
    case 'multiply': {
      const button = el('button', { type: 'button' }, t(fix.on ? 'dontMultiply' : 'doMultiply'));
      // The dashboard may be about the column this adds or takes away.
      button.onclick = () => void correct((o) => Object.assign(o, { multiply: !fix.on, main: null }));
      return button;
    }
    case 'kind':
      return select(t('typeOf', fix.column), kinds(), fix.current, (k) => void correct((o) => (o.kinds[fix.column] = k)));
    case 'agg':
      return select(t('sumOrAverage', fix.column), aggs(), fix.current, (a) => void correct((o) => (o.aggs[fix.column] = a)));
    case 'dateOrder':
      return select(t('dateOrderIn', fix.column), orders(), fix.current, (d) => void correct((o) => (o.dateOrders[fix.column] = d)));
  }
}

function buildDrawer() {
  if (!dash) return;
  const close = el('button', { className: 'quiet', type: 'button' }, t('close'));
  close.onclick = () => toggleDrawer(false);
  const item = (a: Assumption) => el('li', {}, el('p', { dir: 'auto' }, a.text), ...(a.fix && backend.host ? [control(a.fix)] : []));
  const nodes: HTMLElement[] = [
    el('div', { className: 'card-head' }, el('h2', {}, t('assumed')), close),
    dash.assumptions.length ? el('ul', {}, ...dash.assumptions.map(item)) : el('p', {}, t('nothingGuessed')),
  ];
  if (backend.host) {
    const again = el('button', { type: 'button' }, t('askAgain'));
    again.onclick = () => askFirst(dash!);
    nodes.push(el('div', { className: 'mine' }, again));
  }
  if (backend.host && JSON.stringify(options) !== JSON.stringify(freshOptions())) {
    const forget = el('button', { type: 'button' }, t('undoAll'));
    forget.onclick = () => void correct((o) => Object.assign(o, freshOptions()));
    const text = t(dash.remembered ? 'saved' : 'notSaved');
    nodes.push(el('div', { className: 'mine', id: 'saved' }, el('p', {}, text), forget));
  }
  if (dash.columns && backend.host) {
    nodes.push(el('h3', {}, t('columnsTitle')));
    nodes.push(
      el(
        'ul',
        {},
        ...dash.columns.map((c) => {
          const measure = c.kind === 'money' || c.kind === 'number';
          const sure = t(c.confidence >= 0.9 ? 'sure' : c.confidence >= 0.6 ? 'fairlySure' : 'guess');
          return el(
            'li',
            {},
            el('p', { dir: 'auto' }, el('b', {}, c.name), c.currency ? ` (${c.currency})` : ''),
            el(
              'div',
              { className: 'choices' },
              control({ type: 'kind', column: c.name, current: c.kind }),
              ...(measure ? [control({ type: 'agg', column: c.name, current: c.agg })] : []),
            ),
            el('small', { dir: 'auto' }, `${sure}: ${c.reasons.join('; ')}.`),
            ...(measure ? [el('small', { dir: 'auto' }, `${t(c.aggSure ? 'sure' : 'guess')}: ${t(c.agg === 'sum' ? 'addedUp' : 'averaged', c.aggReason)}.`)] : []),
          );
        }),
      ),
    );
  }
  $('drawer').replaceChildren(...nodes);
}

function toggleDrawer(open: boolean) {
  if (open) buildDrawer();
  $('drawer').hidden = !open;
  $('assumed').ariaExpanded = String(open);
}

// ---------- opening and saving ----------

function notice(text: string) {
  $('notice').textContent = text;
  $('notice').hidden = !text;
}

async function load(path: string) {
  // Another file dropped on the popup takes its place.
  if ($<HTMLDialogElement>('ask').open) stopAsking();
  const mine = ++request;
  notice('');
  $('error').hidden = true;
  toggleDrawer(false);
  edit(null);
  $<HTMLDialogElement>('export-window').close();
  const name = path.split(/[\\/]/).pop() ?? path;
  const where = dash ? $('busy') : $('reading');
  closeSettings();
  where.innerHTML = progress('');
  where.querySelector('span')!.textContent = t('reading', name);
  where.hidden = false;
  $('choose').hidden = true;
  try {
    const next = await backend.host!.load(path);
    if (mine !== request) return;
    steps.forgetFile();
    toast(null);
    options = next.options ?? freshOptions();
    speak(next.spec.lang);
    status(next.remembered ? 'lastAnswers' : null);
    askFirst(next);
  } catch (e) {
    if (mine !== request) return;
    if (dash) notice(`${name}: ${e}`);
    else {
      $('error').textContent = String(e);
      $('error').hidden = false;
    }
  }
  $('busy').hidden = true;
  $('reading').hidden = true;
  $('choose').hidden = false;
}

async function pick() {
  const path = await backend.host!.pick();
  if (path) await load(path);
}

// ---------- export ----------

/** The width pictures are taken at, whatever the size of the window. */
const PICTURE_WIDTH = 1280;
let capturing = false;

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

/** The theme's page colour, as numbers for the PDF. */
function paperColour(): [number, number, number] {
  const [r = 255, g = 255, b = 255] = (getComputedStyle(document.body).backgroundColor.match(/\d+/g) ?? []).map(Number);
  return [r, g, b];
}

/** The charts are canvases, so they are made again to be as sharp as the page now is. */
function redrawAll() {
  cards.forEach((c) => {
    c.chart?.dispose();
    c.chart = null;
  });
  drawCharts(true);
}

/** Where each part of the dashboard is, for the pictures. */
function parts(format: Format): [number, number, number, number][] {
  const width = document.documentElement.clientWidth;
  const box = (node: Element) => node.getBoundingClientRect();
  const whole: [number, number, number, number] = [0, 0, width, Math.ceil(box($('board')).bottom)];
  if (format === 'png' || format === 'jpg') return [whole];
  const head: [number, number, number, number] = [0, 0, width, Math.ceil(box($('kpis')).bottom + 7)];
  const blocks = [...cards.map((c) => c.node), $('insights')];
  if (format === 'pptx') {
    return [head, ...blocks.map((node): [number, number, number, number] => {
      const r = box(node);
      return [r.x, r.y, r.width, r.height];
    })];
  }
  // A PDF keeps cards that sit side by side together.
  const rows = new Map<number, number>();
  for (const node of blocks) {
    const r = box(node);
    const top = Math.round(r.top);
    rows.set(top, Math.max(rows.get(top) ?? 0, Math.ceil(r.height)));
  }
  return [head, ...[...rows].map(([top, height]): [number, number, number, number] => [0, top - 6, width, height + 12])];
}

/** Lays the dashboard out for pictures, has Rust take them, and puts the window back. */
async function pictured<T>(job: Job, choice: Choice, send: (job: Job) => Promise<T>): Promise<T> {
  const host = backend.host!;
  const at = $('main').scrollTop;
  edit(null);
  toggleDrawer(false);
  document.querySelectorAll<HTMLDetailsElement>('details.pick[open]').forEach((d) => (d.open = false));
  capturing = true;
  document.body.classList.add('capture');
  document.body.classList.toggle('unfiltered', !filters.dates && !filters.cats.length);
  try {
    await host.emulate([PICTURE_WIDTH, 900, choice.scale]);
    await pause(250);
    redrawAll();
    const height = Math.ceil(document.body.scrollHeight);
    await host.emulate([PICTURE_WIDTH, height, choice.scale]);
    await pause(150);
    cards.forEach((c) => c.chart?.resize());
    await pause(350);
    return await send({ ...job, parts: parts(choice.format) });
  } finally {
    capturing = false;
    document.body.classList.remove('capture', 'unfiltered');
    await host.emulate(null);
    await pause(150);
    redrawAll();
    $('main').scrollTop = at;
  }
}

function exportJob(choice: Choice): Job {
  return { parts: [], paper: choice.paper, background: paperColour(), filters, colours: charts.readTheme().series };
}

async function runExport(choice: Choice) {
  const host = backend.host!;
  try {
    if (!(await host.chooseExport(choice.format))) return;
    status('saving');
    const job = exportJob(choice);
    const data = choice.format === 'html' || choice.format === 'xlsx';
    const send = (job: Job) => host.writeExport(job);
    const path = data ? await send(job) : await pictured(job, choice, send);
    notice('');
    status('savedTo', path);
  } catch (e) {
    status(null);
    notice(String(e));
  }
}

/** Makes the export for a phone and shows the QR code that fetches it. */
async function runShare(choice: Choice) {
  const host = backend.host!;
  const mine = request;
  try {
    status('preparing');
    const job = exportJob(choice);
    const send = (job: Job) => host.share(choice.format, job);
    const link = choice.format === 'html' ? await send(job) : await pictured(job, choice, send);
    // Another file was dropped in meanwhile: this one's link isn't wanted.
    if (mine !== request) return void host.stopShare();
    notice('');
    status(null);
    showLink($<HTMLDialogElement>('export-window'), link, choice.format === 'html', () => void host.stopShare());
  } catch (e) {
    status(null);
    notice(String(e));
  }
}

// ---------- settings ----------

function closeSettings() {
  if ($('settings').hidden) return;
  showThemes(false);
  $('settings').hidden = true;
  $('gear').ariaExpanded = 'false';
  // Back to whichever was there.
  $('board').hidden = !dash;
  $('drop').hidden = Boolean(dash);
  if (dash) drawCharts(true);
}

/** A new language: the fixed words, then the dashboard's own, which Rust writes again. */
async function relabel(settings: Settings) {
  resting = settings.lang;
  notice('');
  $('error').hidden = true;
  if (!dash) {
    speak(resting);
    await reloadThemes();
    return;
  }
  const kept = filters;
  const next = await backend.host!.refix(options);
  speak(next.spec.lang);
  await reloadThemes();
  dash = next;
  view = next.view;
  filters = kept;
  heading(next);
  $('count').textContent = String(next.assumptions.length);
  buildKpis(next.view.kpis);
  buildCharts(next.view.charts);
  buildChartTools();
  buildFilters(next.view);
  apply(next.view);
  if (kept.dates || kept.cats.length) await refresh();
}

const page = (): Page => ({
  host: backend.host!,
  version: pkg.version,
  mode,
  setMode,
  still,
  setStill,
  relabel,
  close: closeSettings,
  notice,
  record,
});

function openSettings() {
  toggleDrawer(false);
  edit(null);
  $('board').hidden = true;
  $('drop').hidden = true;
  $('settings').hidden = false;
  $('gear').ariaExpanded = 'true';
  $('main').scrollTop = 0;
  void showSettings(page());
}

// ---------- start ----------

$('theme').onclick = () => setMode(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark');
darkSystem.addEventListener('change', applyMode);
reducedMotion.addEventListener('change', () => drawCharts(true));
document.documentElement.toggleAttribute('data-still', stored('motion') === 'off');
speak(systemLanguage());
applyMode();

$('ask').addEventListener('cancel', (e) => {
  e.preventDefault();
  stopAsking();
});
$('assumed').onclick = () => {
  edit(null);
  toggleDrawer(Boolean($('drawer').hidden));
};
$('open').onclick = () => void pick();
$('choose').onclick = () => void pick();
$('export').onclick = () => askExport($<HTMLDialogElement>('export-window'), dash?.exportColumns ?? [], (choice, toPhone) => void (toPhone ? runShare(choice) : runExport(choice)));
$('notice').onclick = () => notice('');
$('undo').onclick = () => void steps.undo();
$('redo').onclick = () => void steps.redo();
$('gear').onclick = () => ($('settings').hidden ? openSettings() : closeSettings());

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    toggleDrawer(false);
    edit(null);
    closeSettings();
    document.querySelectorAll<HTMLDetailsElement>('details.pick[open]').forEach((d) => (d.open = false));
  }
  // By the key's place, so it works on an Arabic keyboard too. A text box keeps its own undo.
  const typing = (e.target as Element).matches?.('input[type=text], input[type=number], textarea');
  if (e.ctrlKey && (e.code === 'KeyZ' || e.code === 'KeyY') && !typing && !document.querySelector('dialog[open]')) {
    e.preventDefault();
    toast(null);
    void (e.code === 'KeyY' || e.shiftKey ? steps.redo() : steps.undo());
  }
  if (e.ctrlKey && e.code === 'KeyO' && backend.host) {
    e.preventDefault();
    void pick();
  }
});
document.addEventListener('pointerdown', (e) => {
  const target = e.target as Node;
  document.querySelectorAll<HTMLDetailsElement>('details.pick[open]').forEach((d) => {
    if (!d.contains(target)) d.open = false;
  });
  // A click anywhere else closes a side panel. Its own button is left to toggle it.
  const outside = (panel: string, button: string) => !$(panel).hidden && !$(panel).contains(target) && !$(button).contains(target);
  if (outside('drawer', 'assumed')) toggleDrawer(false);
  // The buttons that open the chart panel look after it themselves, and undo leaves it open.
  if (!$('editor').hidden && !$('editor').contains(target) && !(target as Element).closest?.('.edit-chart, #undo, #redo')) edit(null);
});

async function start() {
  if (embedded) {
    const made = await exportBackend(embedded.textContent ?? '', document.getElementById('wasm')?.textContent?.trim() ?? '');
    backend = made.backend;
    // The saved file keeps the colours and the language it was exported with.
    setupThemes({ fixed: made.theme, redraw: () => drawCharts(true), notice });
    $('theme').hidden = false;
    show(made.dashboard);
    return;
  }
  backend = appBackend();
  resting = (await backend.host!.settings()).lang;
  speak(resting);
  setupThemes({ host: backend.host, redraw: () => drawCharts(true), notice, record });
  $('gear').hidden = false;
  $('drop').hidden = false;
  backend.host!.onDrag((over, path) => {
    document.body.classList.toggle('dragging', over);
    if (path) void load(path);
  });
  const first = await backend.host!.initialFile();
  if (first) await load(first);
}

start().catch((e) => notice(String(e)));
