// The Settings page: language, appearance, themes, AI, what is remembered.
import type { Host } from './backend';
import type { Step } from './history';
import { t, type Lang } from './i18n';
import { aiSection, showThemes } from './themes';
import type { Settings } from './types';

export type Mode = 'system' | 'light' | 'dark';

export interface Page {
  host: Host;
  version: string;
  mode(): Mode;
  setMode(mode: Mode): void;
  still(): boolean;
  setStill(still: boolean): void;
  /** The language was changed: everything on screen is written again. */
  relabel(settings: Settings): Promise<void>;
  close(): void;
  notice(text: string): void;
  /** Keeps a change so it can be undone. */
  record(step: Step): void;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, props: Partial<HTMLElementTagNameMap[K]> = {}, ...children: (Node | string)[]) {
  const node = document.createElement(tag);
  Object.assign(node, props);
  node.append(...children);
  return node;
}

/** A row of buttons where one is chosen. */
function pick<T extends string>(label: string, choices: [T, string][], current: T, onPick: (value: T) => void) {
  const group = el('div', { className: 'segments', role: 'group', ariaLabel: label });
  for (const [value, text] of choices) {
    const button = el('button', { type: 'button', ariaPressed: String(value === current) }, text);
    button.onclick = () => onPick(value);
    group.append(button);
  }
  return el('div', { className: 'setting' }, el('span', {}, label), group);
}

export async function showSettings(page: Page) {
  const box = document.getElementById('settings')!;
  let settings: Settings;
  try {
    settings = await page.host.settings();
  } catch (e) {
    page.notice(String(e));
    return;
  }
  const again = () => void showSettings(page);
  const scroll = box.parentElement!.scrollTop;

  const back = el('button', { type: 'button', className: 'primary' }, t('back'));
  back.onclick = page.close;

  const speakIn = async (choice: 'auto' | Lang) => {
    await page.relabel(await page.host.setLanguage(choice));
    if (!box.hidden) await showSettings(page);
  };
  const language = pick<'auto' | Lang>(t('language'), [['auto', t('automatic')], ['en', 'English'], ['ar', 'العربية']], settings.language, (choice) => {
    const before = settings.language;
    if (choice === before) return;
    speakIn(choice)
      .then(() => page.record({ file: false, back: () => speakIn(before), forth: () => speakIn(choice) }))
      .catch((e) => page.notice(String(e)));
  });

  const forget = el('button', { type: 'button', disabled: settings.remembered === 0 }, t('forget'));
  forget.onclick = () => {
    // A second click confirms, so one slip doesn't lose everything.
    if (forget.dataset.sure !== 'yes') {
      forget.dataset.sure = 'yes';
      forget.textContent = t('forgetSure');
      return;
    }
    const run = async (work: () => Promise<unknown>) => {
      await work();
      if (!box.hidden) await showSettings(page);
    };
    run(() => page.host.forget())
      .then(() => page.record({ file: false, back: () => run(() => page.host.unforget()), forth: () => run(() => page.host.forget()) }))
      .catch((e) => page.notice(String(e)));
  };

  const card = (title: string, ...children: Node[]) => el('section', { className: 'card' }, el('h3', {}, title), ...children);

  box.replaceChildren(
    el('div', { className: 'card-head' }, el('h2', {}, t('settings')), back),
    card(t('language'), language, el('p', { className: 'note' }, `${t('automatic')}: ${t('automaticText')}. ${t('languageText')}`)),
    card(
      t('appearance'),
      pick<Mode>(t('mode'), [['system', t('likeWindows')], ['light', t('light')], ['dark', t('dark')]], page.mode(), (mode) => {
        page.setMode(mode);
        again();
      }),
      pick<'on' | 'off'>(t('motion'), [['on', t('motionOn')], ['off', t('motionOff')]], page.still() ? 'off' : 'on', (value) => {
        page.setStill(value === 'off');
        again();
      }),
    ),
    card(t('colourTheme'), el('div', { id: 'themes-box' })),
    card(t('useAi'), ...aiSection(settings.program)),
    card(t('remembered'), el('p', {}, t('rememberedText', settings.remembered)), forget),
    card(t('privacy'), el('p', {}, t('privacyText', `\u2066${settings.folder}\u2069`))),
    card(t('aboutApp'), el('p', {}, t('version', page.version))),
  );
  showThemes(true);
  box.parentElement!.scrollTop = scroll;
}
