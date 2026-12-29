// Themes, the save and import dialogs and the exported file, in the real app and then in Edge with no network.
//   node tools/check-export.mjs target/release/sheet-dash.exe <output folder>
import { execFile, spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { promisify } from 'node:util';
import { connect, sleep } from './cdp.mjs';

const [exe, out] = process.argv.slice(2);
const folder = resolve(out, 'export');
rmSync(folder, { recursive: true, force: true });
mkdirSync(folder, { recursive: true });
const exported = join(folder, 'exported.html');
const themeFile = join(folder, 'sea.json');
writeFileSync(themeFile, JSON.stringify({ name: 'Sea', light: { header: '#0b3d5c', accent: '#f0b429' } }));

let failed = 0;
const check = (what, ok, detail = '') => {
  if (!ok) failed++;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${detail ? `: ${detail}` : ''}`);
};
const dialog = async (pid, path) =>
  (await promisify(execFile)('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'tools/file-dialog.ps1', '-ProcessId', String(pid), '-Path', path])).stdout.trim();
const env = (port, name) => ({
  ...process.env,
  SHEETDASH_HOME: join(folder, 'home'),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
  WEBVIEW2_USER_DATA_FOLDER: join(folder, name),
});

const app = spawn(resolve(exe), [resolve('testdata/clean_sales.xlsx')], { env: env(9335, 'webview') });
try {
  const page = await connect(9335);
  await page.until("document.getElementById('ask')?.open");
  await page.run("document.querySelector('#ask .primary').click()");
  await page.until("document.getElementById('board')?.hidden === false");
  await page.size(1280, 800);
  await page.scheme('light');
  const $ = (id) => `document.getElementById('${id}')`;
  const click = (expression) => page.run(`${expression}.click()`);
  const bar = () => page.run("getComputedStyle(document.documentElement).getPropertyValue('--bar').trim()");
  const button = (text) => `[...document.querySelectorAll('button')].find((b) => b.textContent.startsWith(${JSON.stringify(text)}))`;

  await click($('themes'));
  await page.until("document.querySelectorAll('.swatches button').length === 4");
  await page.shot(join(folder, 'themes-panel.png'));
  for (const name of ['Forest', 'Brick', 'Graphite']) {
    await click(button(name));
    await page.until(`document.querySelector('.swatches button[aria-pressed="true"]')?.textContent === '${name}'`);
    await click($('themes'));
    await sleep(900);
    await page.shot(join(folder, `theme-${name.toLowerCase()}.png`));
    await click($('themes'));
    await page.until("document.querySelectorAll('.swatches button').length >= 4");
  }

  // Try a colour, close without saving: the old one must come back.
  const before = await bar();
  const pickColour = (value) => page.run(`(() => { const i = document.querySelector('.colours input[type=color]'); i.value = '${value}'; i.dispatchEvent(new Event('input')); })()`);
  await pickColour('#7a1f5c');
  await page.until("getComputedStyle(document.documentElement).getPropertyValue('--bar').trim() === '#7a1f5c'");
  check('a colour previews at once', true);
  await click($('themes'));
  check('closing without saving puts it back', (await bar()) === before, await bar());

  await click($('themes'));
  await pickColour('#512b1d');
  await click(button('Save theme'));
  await page.until("document.querySelectorAll('.swatches button').length === 5");
  check('a made theme is saved and chosen', (await bar()) === '#512b1d' && existsSync(join(folder, 'home/themes/my-graphite.json')));

  await click(button('Import a theme file'));
  check('import dialog', true, await dialog(app.pid, themeFile));
  await page.until("document.querySelectorAll('.swatches button').length === 6");
  check('an uploaded theme is used', (await bar()) === '#0b3d5c', await bar());
  await page.shot(join(folder, 'theme-imported.png'));
  await click($('themes'));

  await click($('ai'));
  await page.until("document.getElementById('ai-dialog').open");
  check('shows how to connect an AI', await page.run("document.getElementById('ai-dialog').textContent.includes('--mcp')"));
  await page.shot(join(folder, 'ai-dialog.png'));
  await page.run("document.getElementById('ai-dialog').close()");

  await click($('export'));
  await page.until("document.getElementById('warn').open");
  await click("document.querySelector('#warn button[value=yes]')");
  check('save dialog', true, await dialog(app.pid, exported));
  await page.until("document.getElementById('status').textContent.startsWith('Saved')");
  const said = await page.run("document.getElementById('status').textContent");
  check('the dashboard is saved where asked', existsSync(exported), existsSync(exported) ? `${Math.round(readFileSync(exported).length / 1024)} KB` : said);
  check('no problems in the app', page.problems.length === 0, page.problems.join(' | '));
  page.close();
} finally {
  app.kill();
}

const edge = spawn('C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', ['--headless=new', '--remote-debugging-port=9336', `--user-data-dir=${join(folder, 'edge')}`, 'about:blank']);
try {
  const page = await connect(9336);
  await page.send('Network.emulateNetworkConditions', { offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0 });
  await page.size(1280, 900);
  await page.scheme('light');
  await page.send('Page.navigate', { url: pathToFileURL(exported).href });
  await page.until("document.getElementById('board')?.hidden === false");
  await sleep(1500);
  const rows = () => page.run("document.querySelector('.shown').textContent");
  check('the file opens with no network', (await rows()) === '600 rows', await rows());
  check('it keeps the chosen colours', (await page.run("getComputedStyle(document.documentElement).getPropertyValue('--bar').trim()")) === '#0b3d5c');
  check('app-only buttons are hidden', await page.run("['open', 'export', 'themes', 'ai'].every((id) => document.getElementById(id).hidden)"));
  await page.shot(join(folder, 'exported.png'));
  await page.run("document.querySelector('details.pick input').click()");
  await page.until("document.querySelector('.shown').textContent.includes(' of ')");
  check('filtering works in the file', true, await rows());
  check('nothing was fetched', page.requests.every((u) => u.startsWith('file:') || u.startsWith('data:') || u === 'about:blank'), page.requests.filter((u) => !u.startsWith('file:')).join(' '));
  check('no problems in the file', page.problems.length === 0, page.problems.join(' | '));
  page.close();
} finally {
  edge.kill();
}
console.log(failed ? `${failed} failed` : 'all passed');
process.exit(failed ? 1 : 0);
