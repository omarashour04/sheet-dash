// The colour themes and the AI connection, shown on the Settings page. Rust checks colours and works out the rest.
import type { Host } from './backend';
import type { Step } from './history';
import { t, type Word } from './i18n';
import type { Resolved, Theme, ThemeMode, Themes } from './types';

interface Setup {
  /** Missing in an exported file. */
  host?: Host;
  fixed?: Resolved | null;
  redraw(): void;
  notice(text: string): void;
  /** Keeps a change so it can be undone. */
  record?(step: Step): void;
}

let setup: Setup;
let all: Resolved[] = [];
/** The chosen theme, and what is on screen while colours are being tried out. */
let chosen: Resolved | null = null;
let shown: Resolved | null = null;
let draft: Theme | null = null;
let previews = 0;

const $ = (id: string) => document.getElementById(id)!;
/** Where the themes are drawn, while the Settings page is open. */
const box = () => { const node = document.getElementById('themes-box'); return node && !$('settings').hidden ? node : null; };
const mode = () => (document.documentElement.dataset.theme === 'dark' ? 'dark' : 'light');

function el<K extends keyof HTMLElementTagNameMap>(tag: K, props: Partial<HTMLElementTagNameMap[K]> = {}, ...children: (Node | string)[]) {
  const node = document.createElement(tag);
  Object.assign(node, props);
  node.append(...children);
  return node;
}

export function applyColours() {
  if (!shown) return;
  for (const [name, value] of Object.entries(shown[mode()])) document.documentElement.style.setProperty(name, value);
  // The editor shows one mode at a time, so switching modes changes what it lists.
  if (box()) build();
}

function show(theme: Resolved) {
  shown = theme;
  for (const [name, value] of Object.entries(theme[mode()])) document.documentElement.style.setProperty(name, value);
  setup.redraw();
}

async function reload() {
  const list: Themes = await setup.host!.themes();
  all = list.all;
  chosen = all.find((t) => t.id === list.current) ?? all[0] ?? null;
  if (chosen) show(chosen);
}

export function setupThemes(with_: Setup) {
  setup = with_;
  if (!setup.host) {
    if (setup.fixed) show(setup.fixed);
    return;
  }
  const load = () => reload().catch((e) => setup.notice(String(e)));
  void load();
  // An AI assistant may have changed the theme while the window was in the background.
  window.addEventListener('focus', () => {
    if (!box()) void load();
  });
}

/** Draws the themes into the Settings page, or with `false` puts back the chosen colours. */
export function showThemes(open: boolean) {
  draft = null;
  if (open) build();
  // Colours that weren't saved go away with the page.
  else if (chosen && shown !== chosen) show(chosen);
}

export const reloadThemes = () => reload().then(() => void (box() && build()));

/** Which theme is chosen and what the user's own themes hold: enough to put them back. */
const snapshot = () => ({ current: chosen?.id ?? '', own: all.filter((t) => !t.builtIn).map((t) => ({ id: t.id, theme: structuredClone(t.theme) })) });

async function restore(wanted: ReturnType<typeof snapshot>) {
  const host = setup.host!;
  await reload();
  for (const now of snapshot().own) {
    if (!wanted.own.some((w) => w.id === now.id)) await host.deleteTheme(now.id);
  }
  await reload();
  const present = snapshot().own;
  for (const w of wanted.own) {
    const now = present.find((p) => p.id === w.id);
    if (!now || JSON.stringify(now.theme) !== JSON.stringify(w.theme)) await host.saveTheme(w.theme);
  }
  await host.useTheme(wanted.current);
  draft = null;
  await reload();
  if (box()) build();
}

/** Runs a theme action, saying what went wrong instead of failing silently. */
async function act(work: () => Promise<void>) {
  const before = snapshot();
  try {
    await work();
    build();
    const after = snapshot();
    if (JSON.stringify(before) !== JSON.stringify(after)) {
      setup.record?.({ file: false, back: () => restore(before), forth: () => restore(after) });
    }
  } catch (e) {
    setup.notice(String(e));
  }
}

async function choose(theme: Resolved) {
  await setup.host!.useTheme(theme.id);
  draft = null;
  await reload();
}

const FIELDS: [keyof Omit<ThemeMode, 'charts'>, Word][] = [
  ['header', 'topBar'], ['accent', 'buttons'], ['page', 'background'], ['card', 'cards'], ['text', 'text'], ['muted', 'softText'],
];

function build() {
  const panel = box();
  if (!panel || !chosen || !setup.host) return;
  const host = setup.host;
  const current = chosen;
  draft ??= { ...structuredClone(current.theme), name: current.builtIn ? t('myTheme', current.theme.name) : current.theme.name };
  const editing = draft;
  const side = mode();

  const swatches = all.map((item) => {
    const button = el('button', { type: 'button' }, el('span', {}, item.theme.name));
    button.setAttribute('aria-pressed', String(item.id === current.id));
    for (const colour of [item.theme[side].header, item.theme[side].accent, ...item.theme[side].charts.slice(0, 3)]) {
      const block = el('i');
      block.style.background = colour;
      button.append(block);
    }
    button.onclick = () => void act(() => choose(item));
    return button;
  });

  const bring = el('button', { type: 'button' }, t('importTheme'));
  bring.onclick = () =>
    void act(async () => {
      const added = await host.importTheme();
      if (!added) return;
      draft = null;
      await reload();
    });

  const warnings = el('ul', { className: 'warnings' });
  const warn = (list: string[]) => warnings.replaceChildren(...list.map((w) => el('li', {}, w)));
  warn(shown?.warnings ?? []);

  const preview = async () => {
    const mine = ++previews;
    try {
      const next = await host.previewTheme(editing);
      if (mine !== previews || !box()) return;
      show(next);
      warn(next.warnings);
    } catch (e) {
      setup.notice(String(e));
    }
  };
  const picker = (label: string, value: string, set: (v: string) => void) => {
    const input = el('input', { type: 'color', value });
    input.oninput = () => {
      set(input.value);
      void preview();
    };
    return el('label', {}, input, label);
  };

  const name = el('input', { type: 'text', value: editing.name, maxLength: 40, dir: 'auto' });
  name.oninput = () => (editing.name = name.value);

  const save = el('button', { type: 'button', className: 'primary' }, t('saveTheme'));
  save.onclick = () =>
    void act(async () => {
      await host.saveTheme(editing);
      draft = null;
      await reload();
    });
  const share = el('button', { type: 'button' }, t('saveFile'));
  share.onclick = () => void act(async () => void (await host.shareTheme(editing)));
  const remove = el('button', { type: 'button', className: 'quiet', hidden: current.builtIn }, t('deleteTheme', current.theme.name));
  remove.onclick = () => {
    // A second click confirms, so one slip doesn't lose a theme.
    if (remove.dataset.sure !== 'yes') {
      remove.dataset.sure = 'yes';
      remove.textContent = t('deleteSure');
      return;
    }
    void act(async () => {
      await host.deleteTheme(current.id);
      draft = null;
      await reload();
    });
  };

  panel.replaceChildren(
    el('div', { className: 'swatches' }, ...swatches),
    el('div', { className: 'end' }, bring),
    el('h3', {}, t('makeOwn')),
    el('p', { className: 'note' }, t(side === 'dark' ? 'darkColours' : 'lightColours')),
    el('label', { className: 'name-field' }, t('name'), name),
    el('div', { className: 'colours' }, ...FIELDS.map(([key, label]) => picker(t(label), editing[side][key], (v) => (editing[side][key] = v)))),
    el('div', { className: 'colours' }, ...editing[side].charts.map((colour, i) => picker(t('chartColour', i + 1), colour, (v) => (editing[side].charts[i] = v)))),
    warnings,
    el('div', { className: 'choices' }, save, share, remove),
  );
}

/** What to paste into an AI assistant so it can use this program. */
export function aiSection(path: string): HTMLElement[] {
  const config = JSON.stringify({ mcpServers: { 'sheet-dash': { command: path, args: ['--mcp'] } } }, null, 2);
  const command = `claude mcp add sheet-dash -- "${path}" --mcp`;

  const block = (title: string, text: string) => {
    const copy = el('button', { type: 'button' }, t('copy'));
    copy.onclick = async () => {
      try {
        await navigator.clipboard.writeText(text);
        copy.textContent = t('copied');
      } catch {
        copy.textContent = t('copyByHand');
      }
    };
    return el('section', {}, el('p', {}, title), el('pre', { dir: 'ltr' }, text), copy);
  };
  return [el('p', {}, t('aiText')), block(t('aiClaudeCode'), command), block(t('aiOthers'), config), el('p', { className: 'note' }, t('aiNote'))];
}
