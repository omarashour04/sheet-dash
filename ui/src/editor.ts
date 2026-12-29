// The side panel that changes one chart: what it shows and how it looks. Rust checks every choice.
import { t, type Word } from './i18n';
import type { Agg, Chart, ChartKind, ChartView, Menu, Sort, Style } from './types';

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

const STYLE_NAMES: Record<Style, Word> = { columns: 'columnsStyle', bars: 'barsStyle', line: 'lineStyle', area: 'areaStyle', donut: 'donutStyle', pie: 'pieStyle', dots: 'dotsStyle' };
const KIND_NAMES: Record<ChartKind, Word> = {
  trend: 'kindTrend', bars: 'kindBars', donut: 'kindBars', stacked: 'kindStacked', weekday: 'kindWeekday', histogram: 'kindHistogram', scatter: 'kindScatter', compare: 'kindCompare',
};

/** What a chart can show, given the columns there are. */
function kinds(menu: Menu): ChartKind[] {
  const dated = menu.date !== null;
  const out: (ChartKind | false)[] = [
    dated && 'trend',
    menu.groups.length > 0 && 'bars',
    dated && menu.groups.some((g) => g.splits) && 'stacked',
    dated && 'weekday',
    menu.measures.length > 0 && 'histogram',
    menu.measures.length > 1 && 'scatter',
  ];
  return out.filter((k): k is ChartKind => k !== false);
}

/** A chart of a kind, keeping what still applies from an earlier one. */
export function fresh(kind: ChartKind, menu: Menu, main: number | null, from?: Chart): Chart {
  const measure = (col: number | null | undefined) => menu.measures.find((m) => m.col === col);
  const group = (col: number | null | undefined) => menu.groups.find((g) => g.col === col);
  let y = from ? from.y : main;
  if (kind === 'histogram' || kind === 'scatter') y = measure(y)?.col ?? measure(main)?.col ?? menu.measures[0]?.col ?? null;
  const chart: Chart = {
    kind,
    title: from?.title ?? '',
    x: null,
    y,
    agg: (y === from?.y ? from?.agg : measure(y)?.agg) ?? 'sum',
    split: null,
    cols: [],
    sort: from?.sort ?? 'largest',
    limit: null,
    color: from?.color ?? null,
    labels: null,
    wide: from?.wide ?? null,
    style: null,
  };
  if (kind === 'trend' || kind === 'weekday' || kind === 'stacked') chart.x = menu.date;
  if (kind === 'bars') chart.x = group(from?.x)?.col ?? group(from?.split)?.col ?? menu.groups[0]?.col ?? null;
  if (kind === 'stacked') chart.split = [from?.split, from?.x].map(group).find((g) => g?.splits)?.col ?? menu.groups.find((g) => g.splits)?.col ?? null;
  if (kind === 'scatter') chart.x = menu.measures.find((m) => m.col !== y)?.col ?? null;
  return chart;
}

export interface Editing {
  chart: Chart;
  view: ChartView;
  menu: Menu;
  main: number | null;
  wide: boolean;
  first: boolean;
  last: boolean;
  change(chart: Chart): void;
  move(by: -1 | 1): void;
  remove(): void;
  close(): void;
}

function picker<T extends string | number>(label: string, choices: [T, string][], current: T, onPick: (value: T) => void) {
  const node = el('select', {}, ...choices.map(([v, text]) => el('option', { value: String(v), selected: v === current }, text)));
  node.setAttribute('aria-label', label);
  node.onchange = () => onPick(choices[node.selectedIndex][0]);
  return el('label', { className: 'field' }, el('span', {}, label), node);
}

function segments<T extends string | number | boolean>(label: string, choices: [T, string][], current: T, onPick: (value: T) => void) {
  const group = el('div', { className: 'segments', role: 'group', ariaLabel: label });
  for (const [value, text] of choices) {
    const button = el('button', { type: 'button', ariaPressed: String(value === current) }, text);
    button.onclick = () => onPick(value);
    group.append(button);
  }
  return el('div', { className: 'field' }, el('span', {}, label), group);
}

export function editor({ chart, view, menu, main, wide, first, last, change, move, remove, close }: Editing): HTMLElement[] {
  const set = (part: Partial<Chart>) => change({ ...chart, ...part });
  const done = el('button', { className: 'quiet', type: 'button' }, t('done'));
  done.onclick = close;
  const nodes: HTMLElement[] = [el('div', { className: 'card-head' }, el('h2', {}, t('editChart')), done)];

  if (view.styles.length > 1) {
    nodes.push(segments<Style>(t('chartType'), view.styles.map((s) => [s, t(STYLE_NAMES[s])]), view.style, (style) => set({ style })));
  }

  const kind: ChartKind = chart.kind === 'donut' ? 'bars' : chart.kind;
  const offered = kinds(menu);
  if (!offered.includes(kind)) offered.push(kind);
  nodes.push(picker<ChartKind>(t('shows'), offered.map((k) => [k, t(KIND_NAMES[k])]), kind, (k) => change(fresh(k, menu, main, chart))));

  if (kind !== 'compare') {
    // -1 stands for counting the rows.
    const values: [number, string][] = menu.measures.map((m) => [m.col, m.name]);
    if (kind !== 'histogram' && kind !== 'scatter') values.push([-1, t('rowCount')]);
    nodes.push(
      picker(t('value'), values, chart.y ?? -1, (col) => {
        const y = col < 0 ? null : col;
        set({ y, agg: menu.measures.find((m) => m.col === y)?.agg ?? 'sum', ...(kind === 'scatter' && y === chart.x ? { x: chart.y } : {}) });
      }),
    );
  }
  const summed = menu.measures.find((m) => m.col === chart.y);
  if (summed?.canSum && kind !== 'histogram' && kind !== 'scatter') {
    nodes.push(segments<Agg>(t('how'), [['sum', t('sumIt')], ['average', t('averageIt')]], chart.agg, (agg) => set({ agg })));
  }
  if (kind === 'bars') {
    nodes.push(picker(t('groupBy'), menu.groups.map((g): [number, string] => [g.col, g.name]), chart.x ?? -1, (x) => set({ x, limit: null })));
    nodes.push(segments<Sort>(t('order'), [['largest', t('largest')], ['smallest', t('smallest')], ['name', t('byName')]], chart.sort, (sort) => set({ sort })));
    const most: [number, string][] = [[0, t('automatic')], ...[3, 5, 8, 10, 15, 20].map((n): [number, string] => [n, String(n)])];
    const round = view.style === 'pie' || view.style === 'donut';
    nodes.push(picker(t('atMost'), round ? most.slice(0, 3) : most, chart.limit ?? 0, (n) => set({ limit: n || null })));
  }
  if (kind === 'stacked') {
    const splits = menu.groups.filter((g) => g.splits).map((g): [number, string] => [g.col, g.name]);
    nodes.push(picker(t('splitBy'), splits, chart.split ?? -1, (split) => set({ split })));
  }
  if (kind === 'scatter') {
    const others = menu.measures.filter((m) => m.col !== chart.y).map((m): [number, string] => [m.col, m.name]);
    nodes.push(picker(t('across'), others, chart.x ?? -1, (x) => set({ x })));
  }

  // Slices and the parts of a split chart already have a colour each.
  if (view.style !== 'pie' && view.style !== 'donut' && kind !== 'stacked') {
    const group = el('div', { className: 'segments colours', role: 'group', ariaLabel: t('colour') });
    for (let slot = 0; slot < 5; slot++) {
      const button = el('button', { type: 'button', ariaPressed: String((chart.color ?? 0) === slot), style: `--swatch: var(--c${slot + 1})` });
      button.setAttribute('aria-label', t('chartColour', slot + 1));
      button.onclick = () => set({ color: slot });
      group.append(button);
    }
    nodes.push(el('div', { className: 'field' }, el('span', {}, t('colour')), group));
  }
  if (kind !== 'scatter') {
    const usual = view.style === 'pie' || view.style === 'donut' || view.style === 'bars' || (kind === 'compare' && view.items.length <= 8);
    nodes.push(segments<boolean>(t('valuesOn'), [[true, t('shown')], [false, t('hidden')]], chart.labels ?? usual, (labels) => set({ labels })));
  }
  nodes.push(segments<boolean>(t('width'), [[false, t('half')], [true, t('full')]], wide, (w) => set({ wide: w })));

  const title = el('input', { type: 'text', value: chart.title, placeholder: view.title, maxLength: 120, dir: 'auto' });
  title.onchange = () => set({ title: title.value });
  nodes.push(el('label', { className: 'field' }, el('span', {}, t('chartTitle')), title));

  const earlier = el('button', { type: 'button', disabled: first }, t('earlier'));
  earlier.onclick = () => move(-1);
  const later = el('button', { type: 'button', disabled: last }, t('later'));
  later.onclick = () => move(1);
  const gone = el('button', { type: 'button' }, t('removeChart'));
  gone.onclick = remove;
  nodes.push(el('div', { className: 'mine choices' }, earlier, later, gone));
  return nodes;
}
