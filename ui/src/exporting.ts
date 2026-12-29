// The Export window: which kind of file, and how sharp or how large.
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

function remembered(): Choice {
  try {
    const kept = JSON.parse(localStorage.getItem('export') ?? '') as Choice;
    if (FORMATS.some(([f]) => f === kept.format) && [1, 2, 3].includes(kept.scale) && ['a4', 'a3', 'long'].includes(kept.paper)) return kept;
  } catch {
    // Nothing kept yet.
  }
  return { format: 'pdf', scale: 2, paper: 'a4' };
}

/** Shows the window in `dialog`. Calls `go` if the user asks for the file. */
export function askExport(dialog: HTMLDialogElement, columns: string[], go: (choice: Choice) => void) {
  const choice = remembered();
  const list = columns.join(lang() === 'ar' ? '، ' : ', ');

  const make = <K extends keyof HTMLElementTagNameMap>(tag: K, className = '', text = '') => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text) node.textContent = text;
    return node;
  };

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

  const update = () => {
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
  end.append(cancel, yes);

  form.append(title, formats, about, options, end);
  dialog.replaceChildren(form);
  update();
  dialog.returnValue = 'no';
  dialog.onclose = () => {
    if (dialog.returnValue !== 'yes') return;
    try {
      localStorage.setItem('export', JSON.stringify(choice));
    } catch {
      // Only means the choice isn't remembered.
    }
    go(choice);
  };
  dialog.showModal();
}
