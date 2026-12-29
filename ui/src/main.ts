import './style.css';
import logo from './logo.svg?raw';
import pkg from '../package.json';
import { appBackend, exportBackend, type Backend } from './backend';
import * as charts from './charts';
import * as format from './format';
import { progress, sunset } from './scene';
import { aiDialog, applyColours, setupThemes, themePanel } from './themes';
import type { Agg, Assumption, ChartView, Dashboard, DateOrder, Filters, Fix, Kind, KpiView, Options, Unit, View } from './types';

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

/** An English phrase that may hold Arabic names: it reads left to right even in a right-to-left layout. */
const english = (text: string) => el('bdi', { dir: 'ltr' }, text);

const embedded = document.getElementById('data');
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
const darkSystem = matchMedia('(prefers-color-scheme: dark)');

$('root').innerHTML = `
<header>
  <span class="logo">${logo}</span>
  <div class="title"><h1 id="title">sheet-dash</h1><p id="meta"></p></div>
  <nav>
    <button id="open" hidden>Open another file</button>
    <button id="assumed" hidden aria-controls="drawer">What I assumed <b id="count"></b></button>
    <button id="themes" hidden aria-controls="themes-panel">Themes</button>
    <button id="ai" hidden>Use with AI</button>
    <button id="export" class="primary" hidden>Export</button>
    <button id="theme"></button>
  </nav>
</header>
<p id="notice" role="alert" hidden></p>
<main id="main">
  <section id="drop" hidden>
    ${sunset()}
    <div class="drop-card">
      <span class="logo big">${logo}</span>
      <h2>Drop a spreadsheet here</h2>
      <p>Excel or CSV. The dashboard builds itself, and nothing leaves this PC.</p>
      <button id="choose" class="primary">Open a file</button>
      <p id="error" role="alert" hidden></p>
      <div id="reading" hidden></div>
    </div>
  </section>
  <section id="board" hidden>
    <div id="filters"></div>
    <div id="kpis"></div>
    <div id="charts"></div>
    <div id="insights" class="card"><h3>What stands out</h3><ul id="facts"></ul></div>
  </section>
</main>
<footer><span id="status" role="status"></span><span class="by">by Whobuiltdis</span><span class="version">v${pkg.version}</span></footer>
<aside id="drawer" class="drawer" hidden aria-label="What I assumed"></aside>
<aside id="themes-panel" class="drawer" hidden aria-label="Themes"></aside>
<dialog id="ask" aria-label="Questions about this file"></dialog>
<dialog id="ai-dialog" aria-label="Use with AI"></dialog>
<div id="busy" hidden></div>
<dialog id="warn" aria-labelledby="warn-title">
  <form method="dialog">
    <h2 id="warn-title">Save this dashboard as a web page?</h2>
    <p id="warn-text"></p>
    <div class="end"><button value="no" class="quiet">Cancel</button><button value="yes" class="primary">Choose where to save</button></div>
  </form>
</dialog>`;

let backend: Backend;
let dash: Dashboard | null = null;
let view: View;
let filters: Filters = { dates: null, cats: [] };
let options: Options = freshOptions();
let request = 0;

function freshOptions(): Options {
  return { sheet: null, headerRow: null, kinds: {}, aggs: {}, dateOrders: {}, keepTotals: false, main: null, by: null };
}

// ---------- theme ----------

function storedTheme(): string | null {
  try {
    return localStorage.getItem('theme');
  } catch {
    return null;
  }
}

function setTheme(theme: 'light' | 'dark') {
  document.documentElement.dataset.theme = theme;
  $('theme').textContent = theme === 'dark' ? 'Light' : 'Dark';
  $('theme').title = `Switch to ${theme === 'dark' ? 'light' : 'dark'} mode`;
  applyColours();
  drawCharts(true);
}

const systemTheme = () => (darkSystem.matches ? 'dark' : 'light');

// ---------- numbers that count up ----------

const counting = new WeakMap<HTMLElement, number>();

function countUp(node: HTMLElement, from: number, to: number | null, unit: Unit) {
  const final = format.value(to, unit);
  const run = (counting.get(node) ?? 0) + 1;
  counting.set(node, run);
  if (reducedMotion.matches || to === null || from === to) {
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
      return el('div', { className: 'card kpi', style: `--i:${i}` }, el('span', {}, english(k.label)), value, spark);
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

interface Card { body: HTMLElement; table: HTMLElement; note: HTMLElement; chart: charts.echarts.ECharts | null; asTable: boolean }
let cards: Card[] = [];

const resizer = new ResizeObserver((entries) => {
  for (const entry of entries) {
    const card = cards.find((c) => c.body === entry.target);
    if (card?.chart && entry.contentRect.width > 0) card.chart.resize();
  }
});

function buildCharts(list: ChartView[]) {
  cards.forEach((c) => c.chart?.dispose());
  resizer.disconnect();
  cards = [];
  // The trend takes a whole row, and one more chart does if the rest are odd in number.
  const wide = new Set<number>();
  const first = list.findIndex((c) => c.kind === 'trend');
  if (first >= 0) wide.add(first);
  if ((list.length - wide.size) % 2 === 1) {
    const extra = list.findIndex((c, i) => !wide.has(i) && c.kind === 'stacked');
    wide.add(extra >= 0 ? extra : list.length - 1);
  }
  // Narrow cards pair up in order, so whole-row ones go where they don't leave a gap.
  const narrow = list.map((_, i) => i).filter((i) => !wide.has(i));
  const rows: number[] = [...wide].filter((i) => i === first);
  rows.push(...narrow, ...[...wide].filter((i) => i !== first));

  const nodes: HTMLElement[] = [];
  list.forEach((chart, i) => {
    // Canvas text takes its direction from the element; labels and numbers read left to right.
    const body = el('div', { className: 'chart', dir: 'ltr' });
    const table = el('div', { className: 'table', hidden: true });
    const note = el('p', { className: 'note', hidden: true });
    const toggle = el('button', { className: 'quiet', type: 'button', ariaPressed: 'false' }, 'Table');
    const card = el(
      'article',
      { className: `card${wide.has(i) ? ' wide' : ''}`, style: `--i:${i + 2}; order:${rows.indexOf(i)}` },
      el('div', { className: 'card-head' }, el('h3', {}, english(chart.title)), toggle),
      body,
      table,
      note,
    );
    const state: Card = { body, table, note, chart: null, asTable: false };
    cards.push(state);
    toggle.onclick = () => {
      state.asTable = !state.asTable;
      toggle.textContent = state.asTable ? 'Chart' : 'Table';
      toggle.ariaPressed = String(state.asTable);
      drawChart(i, true);
    };
    nodes.push(card);
  });
  $('charts').replaceChildren(...nodes);
}

function tableOf(chart: ChartView): HTMLTableElement {
  const show = (v: number | null | undefined) => format.value(v, chart.unit);
  let head: string[];
  let body: string[][];
  if (chart.kind === 'scatter') {
    head = [chart.x_name, chart.y_name];
    body = chart.points.slice(0, 200).map(([x, y]) => [format.value(x, chart.x_unit), show(y)]);
  } else if (chart.kind === 'stacked') {
    head = ['Period', ...chart.series.map((s) => s.name)];
    body = chart.items.map((item, i) => [item.label, ...chart.series.map((s) => show(s.values[i]))]);
  } else {
    const shares = chart.kind === 'donut';
    head = [chart.x_name || 'Column', chart.y_name, ...(shares ? ['Share'] : [])];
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
  const note = [chart.kind === 'scatter' && card.asTable && chart.points.length > 200 ? 'The first 200 rows' : chart.note, empty ? 'No rows match these filters.' : ''].filter(Boolean).join(' · ');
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
  const option = charts.option(chart, { theme: charts.readTheme(), rtl, animate: !reducedMotion.matches, width: card.body.clientWidth });
  card.chart.setOption(option, { notMerge: replace });
}

function drawCharts(replace: boolean) {
  cards.forEach((_, i) => drawChart(i, replace));
}

// ---------- filtering ----------

const sameCodes = (a: number[], b: number[]) => a.length === b.length && a.every((v) => b.includes(v));

function setCodes(col: number, codes: number[]) {
  filters = { ...filters, cats: [...filters.cats.filter((c) => c.col !== col), ...(codes.length ? [{ col, codes }] : [])] };
  void refresh();
}

/** Clicking a bar or slice chooses it; clicking it again lets go. */
function toggleCodes(col: number, codes: number[]) {
  const current = filters.cats.find((c) => c.col === col);
  setCodes(col, current && sameCodes(current.codes, codes) ? [] : codes);
}

function setDates(range: [number, number] | null) {
  filters = { ...filters, dates: range };
  void refresh();
}

function wireClicks(chart: charts.echarts.ECharts, i: number) {
  chart.on('click', (event) => {
    const data = view.charts[i];
    const p = event as { componentType: string; dataIndex: number; seriesIndex: number; value: unknown };
    if (data.kind === 'bars' || data.kind === 'donut') {
      const index = p.componentType === 'yAxis' ? data.items.findIndex((item) => item.label === p.value) : p.dataIndex;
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
    nodes.push(el('label', { className: 'inline about' }, 'About', select('What the dashboard is about', names, measures[0], (name) => void correct((o) => (o.main = name)))));
  }
  if (first.date) {
    const { name, min, max } = first.date;
    const from = el('input', { type: 'date', min: format.isoDay(min), max: format.isoDay(max) });
    const to = el('input', { type: 'date', min: format.isoDay(min), max: format.isoDay(max) });
    from.setAttribute('aria-label', `${name} from`);
    to.setAttribute('aria-label', `${name} to`);
    const change = () => {
      const a = format.dayNumber(from.value) ?? min;
      const b = format.dayNumber(to.value) ?? max;
      setDates(a <= min && b >= max ? null : [Math.min(a, b), Math.max(a, b)]);
    };
    from.onchange = change;
    to.onchange = change;
    nodes.push(el('div', { className: 'date-filter' }, el('span', { dir: 'auto' }, name), from, el('span', {}, 'to'), to));
    filterControls.push({
      sync() {
        const [a, b] = filters.dates ?? [min, max];
        from.value = format.isoDay(a);
        to.value = format.isoDay(b);
      },
    });
  }
  for (const filter of first.filters) {
    const summary = el('summary', { dir: 'ltr' });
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
        summary.textContent = `${filter.name}: ${chosen.length === 0 ? 'All' : chosen.length === 1 ? chosen[0].label : `${chosen.length} chosen`}`;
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
  const clear = el('button', { className: 'quiet', type: 'button', hidden: true }, 'Clear filters');
  clear.onclick = () => {
    filters = { dates: null, cats: [] };
    void refresh();
  };
  const shown = el('span', { className: 'shown', dir: 'ltr' });
  filterControls.push({
    sync(next) {
      clear.hidden = !filters.dates && filters.cats.length === 0;
      const rows = next.rows.toLocaleString('en-US');
      shown.textContent = next.rows === next.total ? `${rows} rows` : `${rows} of ${next.total.toLocaleString('en-US')} rows`;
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
  $('facts').replaceChildren(...next.insights.map((text) => el('li', {}, english(text))));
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
  const t = next.table;
  $('meta').dir = 'ltr';
  $('meta').textContent = t
    ? [`${t.rows.toLocaleString('en-US')} rows`, `${t.columns} columns`, t.sheets.length > 1 ? `sheet “${t.sheet}”` : ''].filter(Boolean).join(' · ')
    : `${next.view.total.toLocaleString('en-US')} rows · exported dashboard`;
}

function show(next: Dashboard) {
  dash = next;
  filters = { dates: null, cats: [] };
  request++;
  $('drop').hidden = true;
  $<HTMLDialogElement>('ask').close();
  $('drop').classList.remove('asking');
  $('board').hidden = false;
  heading(next);
  $('board').dir = next.spec.rtl ? 'rtl' : 'ltr';
  $('count').textContent = String(next.assumptions.length);
  $('assumed').hidden = false;
  $('open').hidden = !backend.host;
  $('export').hidden = !backend.host;

  // Replaying the entrance needs the cards to be new nodes.
  view = next.view;
  buildKpis(next.view.kpis);
  buildCharts(next.view.charts);
  buildFilters(next.view);
  apply(next.view);
  $('insights').style.setProperty('--i', String(next.view.charts.length + 2));
  $('main').scrollTop = 0;
  if (!$('drawer').hidden) buildDrawer();
}

// ---------- questions ----------

/** Asks everything in one popup before the dashboard is made. `seen` holds what was already asked. */
function askFirst(next: Dashboard, seen = new Set<string>()) {
  request++;
  toggleDrawer(false);
  // Asked again about the dashboard on screen, it stays behind the popup. A new file has none yet.
  if (dash !== next) {
    dash = null;
    heading(next);
    for (const id of ['board', 'assumed', 'export', 'open']) $(id).hidden = true;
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
      el('legend', {}, english(q.text)),
      el('p', {}, english(q.why)),
      el(
        'div',
        { className: 'choices' },
        ...q.choices.map((c, n) => {
          const input = el('input', { type: 'radio', name: `question-${at}`, checked: c.guess });
          input.onchange = () => (picked[at] = n);
          return el('label', {}, input, english(c.label), ...(c.guess ? [el('small', {}, q.answered ? 'last time' : 'my guess')] : []));
        }),
      ),
    ),
  );
  const go = el('button', { type: 'submit', className: 'primary' }, 'Make my dashboard');
  const cancel = el('button', { type: 'button', className: 'quiet' }, 'Cancel');
  cancel.onclick = stopAsking;
  const problem = el('p', { className: 'problem', role: 'alert', hidden: true });
  const intro = questions.length ? 'My guesses are already chosen. Change what’s wrong, then continue.' : 'There is nothing to choose in this file.';
  const form = el('form', {}, el('h2', {}, seen.size > questions.length ? 'One more thing' : 'Before I make your dashboard'), el('p', {}, intro), ...fields, problem, el('div', { className: 'end' }, cancel, go));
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
      if (made.questions?.some((q) => !seen.has(q.id))) askFirst(made, seen);
      else show(made);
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
  $('title').textContent = 'sheet-dash';
  document.title = 'sheet-dash';
  $('meta').textContent = '';
  $('status').textContent = '';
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
}

// ---------- what I assumed ----------

const KINDS: [Kind, string][] = [
  ['date', 'Date'], ['money', 'Money'], ['number', 'Number'], ['percent', 'Percentage'],
  ['category', 'Category'], ['place', 'Place'], ['id', 'ID'], ['text', 'Free text'],
];
const AGGS: [Agg, string][] = [['sum', 'Sum it'], ['average', 'Average it']];
const ORDERS: [DateOrder, string][] = [['dayfirst', 'Day first (3/4 is 3 April)'], ['monthfirst', 'Month first (3/4 is 4 March)']];

function select<T extends string | number>(label: string, choices: [T, string][], current: T, onPick: (value: T) => void) {
  const node = el('select', {}, ...choices.map(([v, text]) => el('option', { value: String(v), selected: v === current }, text)));
  node.setAttribute('aria-label', label);
  node.onchange = () => onPick(choices[node.selectedIndex][0]);
  return node;
}

/** Rebuilds the dashboard with a correction, from the rows already in memory. */
async function correct(change: (o: Options) => void) {
  const before = structuredClone(options);
  change(options);
  const mine = ++request;
  try {
    const next = await backend.host!.refix(options);
    if (mine === request) show(next);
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
      return select('Sheet', fix.options.map((name, i): [number, string] => [i, name]), fix.current, (sheet) => void correct((o) => Object.assign(o, freshOptions(), { sheet })));
    case 'header': {
      const input = el('input', { type: 'number', min: '0', value: String(fix.current) });
      input.setAttribute('aria-label', 'Header row, 0 for none');
      input.onchange = () => void correct((o) => (o.headerRow = Math.max(0, Math.floor(Number(input.value) || 0))));
      return el('label', { className: 'inline' }, 'Header row (0 for none)', input);
    }
    case 'totals': {
      const button = el('button', { type: 'button' }, fix.keep ? 'Set total rows aside again' : 'These weren’t totals, count them');
      button.onclick = () => void correct((o) => (o.keepTotals = !fix.keep));
      return button;
    }
    case 'kind':
      return select(`Type of ${fix.column}`, KINDS, fix.current, (k) => void correct((o) => (o.kinds[fix.column] = k)));
    case 'agg':
      return select(`Sum or average ${fix.column}`, AGGS, fix.current, (a) => void correct((o) => (o.aggs[fix.column] = a)));
    case 'dateOrder':
      return select(`Date order in ${fix.column}`, ORDERS, fix.current, (d) => void correct((o) => (o.dateOrders[fix.column] = d)));
  }
}

function buildDrawer() {
  if (!dash) return;
  const close = el('button', { className: 'quiet', type: 'button' }, 'Close');
  close.onclick = () => toggleDrawer(false);
  const item = (a: Assumption) => el('li', {}, el('p', { dir: 'auto' }, a.text), ...(a.fix && backend.host ? [control(a.fix)] : []));
  const nodes: HTMLElement[] = [
    el('div', { className: 'card-head' }, el('h2', {}, 'What I assumed'), close),
    dash.assumptions.length ? el('ul', {}, ...dash.assumptions.map(item)) : el('p', {}, 'Nothing needed guessing.'),
  ];
  if (backend.host) {
    const again = el('button', { type: 'button' }, 'Ask me the questions again');
    again.onclick = () => askFirst(dash!);
    nodes.push(el('div', { className: 'mine' }, again));
  }
  if (backend.host && JSON.stringify(options) !== JSON.stringify(freshOptions())) {
    const forget = el('button', { type: 'button' }, 'Undo all my corrections');
    forget.onclick = () => void correct((o) => Object.assign(o, freshOptions()));
    const text = dash.remembered
      ? 'Your corrections are saved on this PC and used again for files with the same columns.'
      : 'Your corrections couldn’t be saved, so they only last until you close this file.';
    nodes.push(el('div', { className: 'mine', id: 'saved' }, el('p', {}, text), forget));
  }
  if (dash.columns && backend.host) {
    nodes.push(el('h3', {}, 'Columns'));
    nodes.push(
      el(
        'ul',
        {},
        ...dash.columns.map((c) => {
          const measure = c.kind === 'money' || c.kind === 'number';
          const sure = c.confidence >= 0.9 ? 'Sure' : c.confidence >= 0.6 ? 'Fairly sure' : 'A guess';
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
            ...(measure ? [el('small', { dir: 'auto' }, `${c.aggSure ? 'Sure' : 'A guess'}: ${c.agg === 'sum' ? 'added up' : 'averaged'}, because ${c.aggReason}.`)] : []),
          );
        }),
      ),
    );
  }
  $('drawer').replaceChildren(...nodes);
}

function toggleDrawer(open: boolean) {
  if (open) {
    themePanel(false);
    buildDrawer();
  }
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
  const name = path.split(/[\\/]/).pop() ?? path;
  const where = dash ? $('busy') : $('reading');
  where.innerHTML = progress('Reading…');
  where.querySelector('span')!.textContent = `Reading ${name}…`;
  where.hidden = false;
  $('choose').hidden = true;
  try {
    const next = await backend.host!.load(path);
    if (mine !== request) return;
    options = next.options ?? freshOptions();
    $('status').textContent = next.remembered ? 'Your answers from last time are already chosen.' : '';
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

function exportDashboard() {
  const dialog = $<HTMLDialogElement>('warn');
  const columns = dash?.exportColumns ?? [];
  $('warn-text').textContent =
    `The file holds every row of these columns: ${columns.join(', ')}. Anyone you give it to can read them. ` +
    'It works offline and opens with no filters applied.';
  dialog.returnValue = 'no';
  dialog.onclose = async () => {
    if (dialog.returnValue !== 'yes') return;
    try {
      const path = await backend.host!.save();
      if (path) $('status').textContent = `Saved ${path}`;
    } catch (e) {
      notice(String(e));
    }
  };
  dialog.showModal();
}

// ---------- start ----------

$('theme').onclick = () => {
  const next = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
  try {
    localStorage.setItem('theme', next);
  } catch {
    // A file opened from disk may not allow storage; the choice just isn't remembered.
  }
  setTheme(next);
};
darkSystem.addEventListener('change', () => {
  if (!storedTheme()) setTheme(systemTheme());
});
reducedMotion.addEventListener('change', () => drawCharts(true));
setTheme((storedTheme() as 'light' | 'dark' | null) ?? systemTheme());

$('ask').addEventListener('cancel', (e) => {
  e.preventDefault();
  stopAsking();
});
$('assumed').onclick = () => toggleDrawer(Boolean($('drawer').hidden));
$('open').onclick = () => void pick();
$('choose').onclick = () => void pick();
$('export').onclick = exportDashboard;
$('notice').onclick = () => notice('');
$('themes').onclick = () => {
  toggleDrawer(false);
  themePanel(Boolean($('themes-panel').hidden));
};

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    toggleDrawer(false);
    themePanel(false);
    document.querySelectorAll<HTMLDetailsElement>('details.pick[open]').forEach((d) => (d.open = false));
  }
  if (e.ctrlKey && e.key.toLowerCase() === 'o' && backend.host) {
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
  if (outside('themes-panel', 'themes')) themePanel(false);
});

async function start() {
  if (embedded) {
    const made = await exportBackend(embedded.textContent ?? '', document.getElementById('wasm')?.textContent?.trim() ?? '');
    backend = made.backend;
    // The saved file keeps the colours it was exported with.
    setupThemes({ fixed: made.theme, redraw: () => drawCharts(true), notice });
    show(made.dashboard);
    return;
  }
  backend = appBackend();
  setupThemes({ host: backend.host, redraw: () => drawCharts(true), notice });
  $('themes').hidden = false;
  $('ai').hidden = false;
  $('ai').onclick = () => void aiDialog();
  $('drop').hidden = false;
  backend.host!.onDrag((over, path) => {
    document.body.classList.toggle('dragging', over);
    if (path) void load(path);
  });
  const first = await backend.host!.initialFile();
  if (first) await load(first);
}

start().catch((e) => notice(String(e)));
