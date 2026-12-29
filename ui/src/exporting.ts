// The Export window: which kind of file, how sharp or how large, and the QR code that sends it to a phone.
import type { Link } from './backend';
import { lang, t, type Word } from './i18n';

export type Format = 'html' | 'pdf' | 'png' | 'jpg' | 'pptx' | 'xlsx';
export type Paper = 'a4' | 'a3' | 'long';

export interface Choice { format: Format; scale: number; paper: Paper }

const FORMATS: [Format, Word, Word][] = [
  ['pdf', 'fmtPdf', 'pdfText'],
  ['png', 'fmtPng', 'pngText'],
  ['jpg', 'fmtJpg', 'jpgText'],
  ['pptx', 'fmtPptx', 'pptxText'],
  ['xlsx', 'fmtXlsx', 'xlsxText'],
  ['html', 'fmtHtml', 'htmlText'],
];

/** The kinds a phone can open. PowerPoint and Excel stay on the PC. */
const FOR_PHONE: Format[] = ['html', 'pdf', 'png', 'jpg'];

const make = <K extends keyof HTMLElementTagNameMap>(tag: K, className = '', text = '') => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text) node.textContent = text;
  return node;
};

function remembered(): Choice {
  try {
    const kept = JSON.parse(localStorage.getItem('export') ?? '') as Choice;
    if (FORMATS.some(([f]) => f === kept.format) && [1, 2, 3].includes(kept.scale) && ['a4', 'a3', 'long'].includes(kept.paper)) return kept;
  } catch {
    // Nothing kept yet.
  }
  return { format: 'pdf', scale: 2, paper: 'a4' };
}

/** Shows the window in `dialog`. Calls `go` if the user asks for the file, or for a QR code of it. */
export function askExport(dialog: HTMLDialogElement, columns: string[], go: (choice: Choice, toPhone: boolean) => void) {
  const choice = remembered();
  const list = columns.join(lang() === 'ar' ? '، ' : ', ');

  const form = make('form');
  form.method = 'dialog';
  const title = make('h2', '', t('exportTitle'));
  title.id = 'export-title';

  const formats = make('div', 'formats');
  const options = make('div', 'export-options');
  const about = make('p', 'export-about');

  const segments = <T extends string | number>(label: Word, choices: [T, Word][], current: T, onPick: (value: T) => void) => {
    const group = make('div', 'segments');
    group.setAttribute('role', 'group');
    group.setAttribute('aria-label', t(label));
    for (const [value, word] of choices) {
      const button = make('button', '', t(word));
      button.type = 'button';
      button.ariaPressed = String(value === current);
      button.onclick = () => {
        group.querySelectorAll('button').forEach((b) => (b.ariaPressed = String(b === button)));
        onPick(value);
      };
      group.append(button);
    }
    const field = make('div', 'field');
    field.append(make('span', '', t(label)), group);
    return field;
  };

  const phone = make('button', '', t('qrButton'));
  phone.value = 'phone';

  const update = () => {
    phone.disabled = !FOR_PHONE.includes(choice.format);
    phone.title = phone.disabled ? t('qrKinds') : '';
    const text = FORMATS.find(([f]) => f === choice.format)![2];
    about.textContent = t(text, list);
    if (choice.format === 'pdf') {
      options.replaceChildren(segments<Paper>('pageSize', [['a4', 'a4'], ['a3', 'a3'], ['long', 'oneLong']], choice.paper, (paper) => (choice.paper = paper)));
    } else if (choice.format === 'png' || choice.format === 'jpg' || choice.format === 'pptx') {
      options.replaceChildren(segments<number>('quality', [[1, 'qStandard'], [2, 'qHigh'], [3, 'qBest']], choice.scale, (scale) => (choice.scale = scale)));
    } else {
      options.replaceChildren();
    }
  };

  for (const [format, name] of FORMATS) {
    const input = make('input');
    input.type = 'radio';
    input.name = 'format';
    input.checked = format === choice.format;
    input.onchange = () => {
      choice.format = format;
      update();
    };
    const label = make('label');
    label.append(input, make('span', '', t(name)));
    formats.append(label);
  }

  const cancel = make('button', 'quiet', t('cancel'));
  cancel.value = 'no';
  const yes = make('button', 'primary', t('chooseWhere'));
  yes.value = 'yes';
  const end = make('div', 'end');
  end.append(cancel, phone, yes);

  form.append(title, formats, about, options, end);
  dialog.replaceChildren(form);
  update();
  dialog.returnValue = 'no';
  dialog.onclose = () => {
    if (dialog.returnValue !== 'yes' && dialog.returnValue !== 'phone') return;
    try {
      localStorage.setItem('export', JSON.stringify(choice));
    } catch {
      // Only means the choice isn't remembered.
    }
    go(choice, dialog.returnValue === 'phone');
  };
  dialog.showModal();
}

/** Black on white whatever the theme, with four quiet squares all round: what phones read best. */
function drawCode(rows: string[]): SVGSVGElement {
  const shape = (name: string, attributes: Record<string, string>) => {
    const node = document.createElementNS('http://www.w3.org/2000/svg', name);
    for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
    return node;
  };
  const size = String(rows.length + 8);
  const svg = shape('svg', { viewBox: `0 0 ${size} ${size}`, class: 'qr', 'shape-rendering': 'crispEdges', role: 'img', 'aria-label': t('qrTitle') }) as SVGSVGElement;
  const d = rows.map((row, y) => [...row].map((dark, x) => (dark === '1' ? `M${x + 4} ${y + 4}h1v1h-1z` : '')).join('')).join('');
  svg.append(shape('rect', { width: size, height: size, fill: '#fff' }), shape('path', { d, fill: '#000' }));
  return svg;
}

/** The QR code of a shared export. `closed` runs when the window goes, which ends the link. */
export function showLink(dialog: HTMLDialogElement, link: Link, holdsRows: boolean, closed: () => void) {
  const title = make('h2', '', t('qrTitle'));
  title.id = 'export-title';
  const code = drawCode(link.qr);
  const address = make('p', 'qr-address', link.url);
  address.dir = 'ltr';
  const notes = [t('qrSame'), t('qrWho', link.minutes), ...(holdsRows ? [t('qrRows')] : []), t('qrBlocked')];
  const done = make('button', 'primary', t('close'));
  done.onclick = () => dialog.close();
  const end = make('div', 'end');
  end.append(done);
  dialog.replaceChildren(title, code, address, ...notes.map((note) => make('p', 'qr-note', note)), end);
  const expiry = setTimeout(() => {
    code.replaceWith(make('p', 'qr-gone', t('qrClosed')));
    address.remove();
  }, link.minutes * 60_000);
  dialog.onclose = () => {
    clearTimeout(expiry);
    closed();
  };
  dialog.showModal();
}
