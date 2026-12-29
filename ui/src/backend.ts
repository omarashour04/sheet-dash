// Where the numbers come from: the Rust process in the app, or the same Rust as WebAssembly in an export.
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import type { Format, Paper } from './exporting';
import { lang, systemLanguage, t, type Lang } from './i18n';
import type { Chart, Dashboard, Filters, Options, Resolved, Settings, Theme, Themes, View } from './types';

/** What the page tells Rust about an export it prepared. */
export interface Job {
  parts: [number, number, number, number][];
  paper: Paper;
  background: [number, number, number];
  filters: Filters;
  colours: string[];
}

/** A link a phone on the same Wi-Fi can open: the address, its QR code as rows of 0s and 1s, and how long it lasts. */
export interface Link { url: string; qr: string[]; minutes: number }

export interface Host {
  pick(): Promise<string | null>;
  load(path: string): Promise<Dashboard>;
  refix(options: Options): Promise<Dashboard>;
  /** Arranges the charts as given; null goes back to the automatic ones. */
  setCharts(charts: Chart[] | null, options: Options): Promise<Dashboard>;
  /** Asks where to save an export; null when the user cancels. */
  chooseExport(format: Format): Promise<string | null>;
  /** Lays the page out for pictures at a width, height and sharpness; null puts it back. */
  emulate(size: [number, number, number] | null): Promise<void>;
  /** Writes the chosen export and says where it went. */
  writeExport(job: Job): Promise<string>;
  /** Makes a web page, PDF or picture and answers for it on the local network. */
  share(format: Format, job: Job): Promise<Link>;
  stopShare(): Promise<void>;
  initialFile(): Promise<string | null>;
  onDrag(handler: (over: boolean, path: string | null) => void): void;
  themes(): Promise<Themes>;
  useTheme(id: string): Promise<void>;
  previewTheme(theme: Theme): Promise<Resolved>;
  saveTheme(theme: Theme): Promise<Resolved>;
  /** Asks for a theme file; null when the user cancels. */
  importTheme(): Promise<Resolved | null>;
  shareTheme(theme: Theme): Promise<string | null>;
  deleteTheme(id: string): Promise<void>;
  settings(): Promise<Settings>;
  setLanguage(choice: 'auto' | Lang): Promise<Settings>;
  /** Forgets every saved correction and chart arrangement. */
  forget(): Promise<Settings>;
  /** Takes back the last `forget`. */
  unforget(): Promise<Settings>;
}

export interface Backend {
  query(filters: Filters): Promise<View>;
  /** Missing in an exported file. */
  host?: Host;
}

export function appBackend(): Backend {
  return {
    query: (filters) => invoke<View>('query', { filters }),
    host: {
      pick: () => invoke<string | null>('pick'),
      load: (path) => invoke<Dashboard>('load', { path }),
      refix: (options) => invoke<Dashboard>('refix', { options }),
      setCharts: (charts, options) => invoke<Dashboard>('set_charts', { charts, options }),
      chooseExport: (format) => invoke<string | null>('choose_export', { format }),
      emulate: (size) => invoke<void>('emulate', { size }),
      writeExport: (job) => invoke<string>('write_export', { job }),
      share: (format, job) => invoke<Link>('share', { format, job }),
      stopShare: () => invoke<void>('stop_share'),
      initialFile: () => invoke<string | null>('initial_file'),
      themes: () => invoke<Themes>('themes', { lang: lang() }),
      useTheme: (id) => invoke<void>('use_theme', { id }),
      previewTheme: (theme) => invoke<Resolved>('preview_theme', { theme, lang: lang() }),
      saveTheme: (theme) => invoke<Resolved>('save_theme', { theme }),
      importTheme: () => invoke<Resolved | null>('import_theme'),
      shareTheme: (theme) => invoke<string | null>('share_theme', { theme }),
      deleteTheme: (id) => invoke<void>('delete_theme', { id }),
      settings: () => invoke<Settings>('settings', { system: systemLanguage() }),
      setLanguage: (choice) => invoke<Settings>('set_language', { choice }),
      forget: () => invoke<Settings>('forget'),
      unforget: () => invoke<Settings>('unforget'),
      onDrag(handler) {
        void getCurrentWebview().onDragDropEvent(({ payload }) => {
          if (payload.type === 'enter' || payload.type === 'over') handler(true, null);
          else if (payload.type === 'drop') handler(false, payload.paths[0] ?? null);
          else handler(false, null);
        });
      },
    },
  };
}

interface Exports {
  memory: WebAssembly.Memory;
  alloc(len: number): number;
  dealloc(ptr: number, len: number): void;
  load(ptr: number, len: number): number;
  query(ptr: number, len: number): bigint;
}

/** Loads the module and the data embedded in an exported file. */
export async function exportBackend(data: string, wasmBase64: string): Promise<{ backend: Backend; dashboard: Dashboard; theme: Resolved | null }> {
  const bytes = Uint8Array.from(atob(wasmBase64), (c) => c.charCodeAt(0));
  const { instance } = await WebAssembly.instantiate(bytes);
  const wasm = instance.exports as unknown as Exports;
  const send = (text: string): [number, number] => {
    const encoded = new TextEncoder().encode(text);
    const ptr = wasm.alloc(encoded.length);
    new Uint8Array(wasm.memory.buffer, ptr, encoded.length).set(encoded);
    return [ptr, encoded.length];
  };
  if (wasm.load(...send(data)) !== 1) throw new Error(t('damaged'));
  const query = async (filters: Filters): Promise<View> => {
    const packed = wasm.query(...send(JSON.stringify(filters)));
    const ptr = Number(packed >> 32n);
    const len = Number(packed & 0xffffffffn);
    const view = JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, ptr, len))) as View;
    wasm.dealloc(ptr, len);
    return view;
  };
  const { spec, assumptions, theme } = JSON.parse(data);
  return { backend: { query }, dashboard: { spec, assumptions, view: await query({ dates: null, cats: [] }) }, theme };
}
