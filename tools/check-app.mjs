// Runs the real app, opens every test file in it, clicks around and saves screenshots.
// Usage: node tools/check-app.mjs <sheet-dash.exe> <screenshot folder>
import { spawn } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { connect, sleep } from './cdp.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const [exe, out] = process.argv.slice(2).map((p) => resolve(p));
mkdirSync(out, { recursive: true });
const port = 9333;
const app = spawn(exe, [], {
  env: { ...process.env, SHEETDASH_HOME: join(out, 'home'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`, WEBVIEW2_USER_DATA_FOLDER: join(out, 'webview') },
  stdio: 'ignore',
});

const file = (name) => join(root, 'testdata', name);
let page;
/** Drops a file on the window the way Windows would report it, and waits for the result. */
async function drop(name) {
  await page.run(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'tauri://drag-drop', payload: { paths: [${JSON.stringify(file(name))}], position: { x: 1, y: 1 } } })`);
  await sleep(50);
  await page.until(`document.querySelector('#busy').hidden && document.querySelector('#reading').hidden`);
  if (await page.run(`document.querySelector('#ask').open`)) {
    await page.run(`document.querySelector('#ask .primary').click()`);
    await page.until(`!document.querySelector('#board').hidden`);
  }
}
const text = (selector) => page.run(`[...document.querySelectorAll(${JSON.stringify(selector)})].map((e) => e.textContent.trim()).join(' | ')`);

try {
  page = await connect(port);
  await page.until(`!!document.querySelector('#drop') && !document.querySelector('#drop').hidden`);
  await page.size(1280, 800);
  for (const theme of ['light', 'dark']) {
    await page.scheme(theme);
    await sleep(2800);
    await page.shot(join(out, `drop-${theme}.png`));
  }
  await page.scheme('light');

  // The friendly messages.
  for (const name of ['empty.xlsx', 'empty.csv', 'broken.xlsx', 'password.xlsx', 'clean_sales.json']) {
    await drop(name);
    console.log(`${name}: ${await text('#error')}`);
  }
  await page.shot(join(out, 'error.png'));

  for (const name of ['clean_sales.xlsx', 'messy_sales.xlsx', 'arabic_sales.csv', 'grades.xlsx', 'expenses.csv', 'catalog.xlsx']) {
    const stem = name.split('.')[0];
    await drop(name);
    await page.size(1280, 1760);
    for (const theme of ['light', 'dark']) {
      await page.scheme(theme);
      await sleep(1800);
      await page.shot(join(out, `${stem}-${theme}.png`));
    }
    await page.scheme('light');
    console.log(`${name}: ${await text('#meta')} :: ${await text('.kpi strong')}`);
  }

  // Filtering: a category, a bar, a trend column and the table view.
  await page.size(1280, 800);
  await drop('clean_sales.xlsx');
  await sleep(1500);
  console.log('before:', await text('.kpi strong'), await text('.shown'));
  await page.run(`document.querySelector('details.pick summary').click(); document.querySelector('details.pick input').click()`);
  await sleep(1200);
  console.log('one city:', await text('.kpi strong'), await text('.shown'), await text('details.pick summary'));
  await page.shot(join(out, 'filter-dropdown.png'));
  await page.run(`document.querySelector('details.pick').open = false; [...document.querySelectorAll('#filters button')].find((b) => b.textContent === 'Clear filters').click()`);
  await sleep(1200);
  const box = await page.run(`(() => { const r = document.querySelector('#charts .wide .chart').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; })()`);
  await page.click(box[0] + box[2] * 0.5, box[1] + box[3] * 0.5);
  await sleep(1500);
  console.log('clicked a month:', await text('.kpi strong'), await text('.shown'));
  await page.shot(join(out, 'filter-month.png'));
  await page.run(`[...document.querySelectorAll('#filters button')].find((b) => b.textContent === 'Clear filters').click()`);
  await page.run(`document.querySelector('#charts .card-actions button:not(.edit-chart)').click()`);
  await sleep(600);
  console.log('table rows:', await page.run(`document.querySelectorAll('#charts .table:not([hidden]) tbody tr').length`));

  // Correcting a guess.
  await drop('messy_sales.xlsx');
  await page.run(`document.querySelector('#assumed').click()`);
  await sleep(500);
  console.log('assumptions:', await text('#drawer > ul li p'));
  await page.shot(join(out, 'drawer.png'));
  await page.run(`[...document.querySelectorAll('#drawer button')].find((b) => b.textContent.includes('count them')).click()`);
  await sleep(1500);
  console.log('totals counted:', await text('#meta'), await text('.kpi strong'));
  await page.run(`const s = document.querySelector('#drawer select[aria-label="Type of Units"]'); s.value = 'category'; s.dispatchEvent(new Event('change'))`);
  await sleep(1500);
  console.log('Units as category:', await text('.kpi span'));
  await page.run(`document.querySelector('#drawer .card-head button').click()`);

  // The export window, without opening the save window.
  await page.run(`document.querySelector('#export').click()`);
  await sleep(300);
  console.log('export formats:', await text('#export-window .formats label'));
  await page.run(`[...document.querySelectorAll('#export-window input')].at(-1).click()`);
  console.log('web page warning:', await text('.export-about'));
  await page.shot(join(out, 'export-window.png'));
  await page.run(`document.querySelector('#export-window').close('no')`);

  // A chart is changed, and the settings page opens.
  await page.run(`document.querySelectorAll('#charts .edit-chart')[1].click()`);
  await sleep(500);
  console.log('chart types:', await text('#editor .segments[aria-label="Chart type"] button'));
  await page.run(`[...document.querySelectorAll('#editor button')].find((b) => b.textContent === 'Pie')?.click()`);
  await sleep(1500);
  await page.shot(join(out, 'chart-editor.png'));
  await page.run(`document.querySelector('#gear').click()`);
  await sleep(900);
  console.log('settings:', await text('#settings h3'));
  await page.shot(join(out, 'settings.png'));
  await page.run(`document.querySelector('#gear').click()`);

  const outside = page.requests.filter((u) => !/^(https?:\/\/(tauri|ipc)\.localhost|data:)/.test(u));
  console.log('requests outside the app:', outside.length ? outside.join(' ') : 'none');
  console.log('console problems:', page.problems.length ? page.problems.join('\n') : 'none');
} finally {
  page?.close();
  app.kill();
}
