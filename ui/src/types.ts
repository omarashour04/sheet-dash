// What the Rust side sends. Mirrors core/src/model.rs and core/src/analyze.rs.

export type Kind = 'date' | 'money' | 'number' | 'percent' | 'category' | 'place' | 'id' | 'text';
export type Agg = 'sum' | 'average';
export type DateOrder = 'dayfirst' | 'monthfirst';

export interface Unit { percent: boolean; currency: string }

export interface Filters {
  dates: [number, number] | null;
  cats: { col: number; codes: number[] }[];
}

export interface KpiView { label: string; value: number | null; unit: Unit; spark: (number | null)[] }

export interface Item {
  label: string;
  codes: number[];
  range: [number, number] | null;
  selected: boolean;
  color: number;
  share: number | null;
}

export interface Series { name: string; values: (number | null)[]; color: number; code: number | null; dimmed: boolean }

export type ChartKind = 'trend' | 'bars' | 'donut' | 'stacked' | 'weekday' | 'histogram' | 'scatter' | 'compare';
export type Style = 'columns' | 'bars' | 'line' | 'area' | 'donut' | 'pie' | 'dots';
export type Sort = 'largest' | 'smallest' | 'name';

/** One chart of the arrangement. Columns are named by their position. */
export interface Chart {
  kind: ChartKind;
  title: string;
  x: number | null;
  y: number | null;
  agg: Agg;
  split: number | null;
  cols: number[];
  sort: Sort;
  limit: number | null;
  color: number | null;
  labels: boolean | null;
  wide: boolean | null;
  style: Style | null;
}

/** The columns a chart can be built from. */
export interface Menu {
  measures: { col: number; name: string; agg: Agg; canSum: boolean }[];
  groups: { col: number; name: string; splits: boolean }[];
  date: number | null;
}

export interface ChartView {
  kind: ChartKind;
  title: string;
  unit: Unit;
  col: number | null;
  split_col: number | null;
  items: Item[];
  series: Series[];
  points: [number, number][];
  x_name: string;
  y_name: string;
  x_unit: Unit;
  note: string;
  color: number | null;
  labels: boolean | null;
  wide: boolean | null;
  style: Style;
  /** The ways this chart can be drawn. */
  styles: Style[];
}

export interface FilterView {
  col: number;
  name: string;
  options: { code: number; label: string; count: number; selected: boolean }[];
}

export interface View {
  rows: number;
  total: number;
  kpis: KpiView[];
  charts: ChartView[];
  insights: string[];
  filters: FilterView[];
  date: { name: string; min: number; max: number } | null;
}

export interface Spec { title: string; rtl: boolean; lang: 'en' | 'ar'; measure: number | null; charts: Chart[] }

export type Fix =
  | { type: 'sheet'; options: string[]; current: number }
  | { type: 'header'; current: number }
  | { type: 'kind'; column: string; current: Kind }
  | { type: 'agg'; column: string; current: Agg }
  | { type: 'dateOrder'; column: string; current: DateOrder }
  | { type: 'totals'; keep: boolean }
  | { type: 'multiply'; on: boolean };

export interface Assumption { id: string; text: string; fix?: Fix }

export interface Options {
  sheet: number | null;
  headerRow: number | null;
  kinds: Record<string, Kind>;
  aggs: Record<string, Agg>;
  dateOrders: Record<string, DateOrder>;
  keepTotals: boolean;
  /** The column the dashboard is about. */
  main: string | null;
  /** The category it is split by first. */
  by: string | null;
  /** Whether to work out what each row is worth from its quantity and price. */
  multiply: boolean | null;
}

/** Something Rust was unsure of. `set` holds the corrections an answer makes. */
export interface Question { id: string; text: string; why: string; answered: boolean; choices: { label: string; guess: boolean; set: Options }[] }

export interface ColumnInfo { name: string; kind: Kind; agg: Agg; currency: string; confidence: number; reasons: string[]; aggReason: string; aggSure: boolean }

export interface TableInfo { sheet: string; sheets: string[]; headerRow: number; rows: number; columns: number }

/** Everything a dashboard needs. The exported file has no table, columns or options. */
export interface Dashboard {
  spec: Spec;
  view: View;
  assumptions: Assumption[];
  columns?: ColumnInfo[];
  table?: TableInfo;
  fileName?: string;
  /** The columns whose rows an export would carry. */
  exportColumns?: string[];
  questions?: Question[];
  /** What the dashboard could be about; the first is what it is about now. */
  measures?: string[];
  options?: Options;
  /** The corrections are saved for the next file with these columns. */
  remembered?: boolean;
  menu?: Menu;
  /** The user has arranged the charts. */
  shaped?: boolean;
}

export interface ThemeMode { page: string; card: string; text: string; muted: string; header: string; accent: string; charts: string[] }
export interface Theme { name: string; light: ThemeMode; dark: ThemeMode }
/** A theme worked out by Rust: CSS variables for each mode. */
export interface Resolved { id: string; builtIn: boolean; theme: Theme; light: Record<string, string>; dark: Record<string, string>; warnings: string[] }
export interface Settings {
  language: 'auto' | 'en' | 'ar';
  /** The language to show before any file is open. */
  lang: 'en' | 'ar';
  remembered: number;
  folder: string;
  program: string;
}

export interface Themes { all: Resolved[]; current: string }
