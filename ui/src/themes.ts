// The Themes panel and the "Use with AI" dialog. Rust checks colours and works out the rest.
import type { Host } from './backend';
import type { Resolved, Theme, ThemeMode, Themes } from './types';

interface Setup {
  /** Missing in an exported file. */
  host?: Host;
  fixed?: Resolved | null;
  redraw(): void;
  notice(text: string): void;
}

let setup: Setup;
let all: Resolved[] = [];
/** The chosen theme, and what is on screen while colours are being tried out. */
let chosen: Resolved | null = null;
let shown: Resolved | null = null;
let draft: Theme | null = null;
let previews = 0;

const $ = (id: string) => document.getElementById(id)!;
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
  // The panel edits one mode at a time, so switching modes changes what it lists.
  if (!$('themes-panel')?.hidden) build();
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
    if ($('themes-panel').hidden) void load();
  });
}

export function themePanel(open: boolean) {
  const panel = $('themes-panel');
  if (!open && panel.hidden) return;
  panel.hidden = !open;
  $('themes').setAttribute('aria-expanded', String(open));
  draft = null;
  if (open) build();
  // Colours that weren't saved go away with the panel.
  else if (chosen && shown !== chosen) show(chosen);
}

/** Runs a theme action, saying what went wrong instead of failing silently. */
async function act(work: () => Promise<void>) {
  try {
    await work();
    build();
  } catch (e) {
    setup.notice(String(e));
  }
}

async function choose(theme: Resolved) {
  await setup.host!.useTheme(theme.id);
  draft = null;
  await reload();
}

const FIELDS: [keyof Omit<ThemeMode, 'charts'>, string][] = [
  ['header', 'Top bar'], ['accent', 'Buttons'], ['page', 'Background'], ['card', 'Cards'], ['text', 'Text'], ['muted', 'Soft text'],
];

function build() {
  if (!chosen || !setup.host) return;
  const host = setup.host;
  const current = chosen;
  draft ??= { ...structuredClone(current.theme), name: current.builtIn ? `My ${current.theme.name}` : current.theme.name };
  const editing = draft;
  const side = mode();

  const close = el('button', { className: 'quiet', type: 'button' }, 'Close');
  close.onclick = () => themePanel(false);

  const swatches = all.map((t) => {
    const button = el('button', { type: 'button' }, el('span', {}, t.theme.name));
    button.setAttribute('aria-pressed', String(t.id === current.id));
    for (const colour of [t.theme[side].header, t.theme[side].accent, ...t.theme[side].charts.slice(0, 3)]) {
      const block = el('i');
      block.style.background = colour;
      button.append(block);
    }
    button.onclick = () => void act(() => choose(t));
    return button;
  });

  const bring = el('button', { type: 'button' }, 'Import a theme file…');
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
      if (mine !== previews || $('themes-panel').hidden) return;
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

  const save = el('button', { type: 'button', className: 'primary' }, 'Save theme');
  save.onclick = () =>
    void act(async () => {
      await host.saveTheme(editing);
      draft = null;
      await reload();
    });
  const share = el('button', { type: 'button' }, 'Save as a file…');
  share.onclick = () => void act(async () => void (await host.shareTheme(editing)));
  const remove = el('button', { type: 'button', className: 'quiet', hidden: current.builtIn }, `Delete “${current.theme.name}”`);
  remove.onclick = () => {
    // A second click confirms, so one slip doesn't lose a theme.
    if (remove.dataset.sure !== 'yes') {
      remove.dataset.sure = 'yes';
      remove.textContent = 'Click again to delete it';
      return;
    }
    void act(async () => {
      await host.deleteTheme(current.id);
      draft = null;
      await reload();
    });
  };

  const panel = $('themes-panel');
  const scroll = panel.scrollTop;
  panel.replaceChildren(
    el('div', { className: 'card-head' }, el('h2', {}, 'Themes'), close),
    el('div', { className: 'swatches' }, ...swatches),
    el('div', { className: 'end' }, bring),
    el('h3', {}, 'Make your own'),
    el('p', { className: 'note' }, `These are the ${side} mode colours. Use the ${side === 'dark' ? 'Light' : 'Dark'} button to set the others.`),
    el('label', { className: 'name-field' }, 'Name', name),
    el('div', { className: 'colours' }, ...FIELDS.map(([key, label]) => picker(label, editing[side][key], (v) => (editing[side][key] = v)))),
    el('div', { className: 'colours' }, ...editing[side].charts.map((colour, i) => picker(`Chart ${i + 1}`, colour, (v) => (editing[side].charts[i] = v)))),
    warnings,
    el('div', { className: 'choices' }, save, share, remove),
  );
  panel.scrollTop = scroll;
}

export async function aiDialog() {
  const dialog = $('ai-dialog') as HTMLDialogElement;
  const path = await setup.host!.programPath();
  const config = JSON.stringify({ mcpServers: { 'sheet-dash': { command: path, args: ['--mcp'] } } }, null, 2);
  const command = `claude mcp add sheet-dash -- "${path}" --mcp`;

  const block = (title: string, text: string) => {
    const copy = el('button', { type: 'button' }, 'Copy');
    copy.onclick = async () => {
      try {
        await navigator.clipboard.writeText(text);
        copy.textContent = 'Copied';
      } catch {
        copy.textContent = 'Select the text and press Ctrl+C';
      }
    };
    return el('section', {}, el('p', {}, title), el('pre', {}, text), copy);
  };
  const close = el('button', { type: 'button', className: 'primary' }, 'Done');
  close.onclick = () => dialog.close();

  dialog.replaceChildren(
    el('h2', {}, 'Let an AI do it'),
    el('p', {}, 'Connect an AI assistant on this PC, then ask it things like “make a dashboard from sales.xlsx” or “make me a dark green theme”.'),
    block('Claude Code: run this once.', command),
    block('Claude Desktop and others: add this to their MCP settings.', config),
    el(
      'p',
      { className: 'note' },
      'What the assistant reads goes to the company that runs it: column names, totals, category names and the facts on the dashboard. It never gets the raw rows, and it cannot change or replace your files.',
    ),
    el('div', { className: 'end' }, close),
  );
  dialog.showModal();
}
