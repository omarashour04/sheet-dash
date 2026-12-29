// Answers, skips and undoes questions in the real app, and checks the answers are remembered.
//   node tools/check-questions.mjs target/release/sheet-dash.exe <output folder>
import { spawn } from 'node:child_process';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { connect } from './cdp.mjs';

const [exe, out] = process.argv.slice(2);
const folder = resolve(out, 'questions');
rmSync(folder, { recursive: true, force: true });
mkdirSync(folder, { recursive: true });
const rows = Array.from({ length: 60 }, (_, i) => `${((i * 7) % 12) + 1}/${((i * 5) % 12) + 1}/2025,B${i % 3},${100 + ((i * 37) % 800)},${90 + ((i * 53) % 800)},${5 + (i % 40)}`);
const source = join(folder, 'doubt.csv');
writeFileSync(source, ['Date,Branch,Revenue,Total Sales,Net', ...rows].join('\n'));

let failed = 0;
const check = (what, ok, detail = '') => {
  if (!ok) failed++;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${detail ? `: ${detail}` : ''}`);
};

/** Runs the app on the file until `work` is done. */
async function session(port, work) {
  const app = spawn(resolve(exe), [source], {
    env: { ...process.env, SHEETDASH_HOME: join(folder, 'home'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`, WEBVIEW2_USER_DATA_FOLDER: join(folder, `webview${port}`) },
    stdio: 'ignore',
  });
  let page;
  try {
    page = await connect(port);
    await page.until("document.getElementById('board')?.hidden === false");
    await page.size(1280, 900);
    await page.scheme('light');
    await work(page);
    check('no console problems', !page.problems.length, page.problems.join(' '));
  } finally {
    page?.close();
    app.kill();
  }
}
const asked = (page) => page.run("document.getElementById('ask').hidden ? '' : document.querySelector('#ask h3').textContent.replace(/[\\u2068\\u2069]/g, '')");
const about = (page) => page.run("document.querySelector('.about select').value");
const press = (page, n) => page.run(`document.querySelectorAll('#ask .choices button')[${n}].click()`);
const change = (page, before) => page.until(`(document.getElementById('ask').hidden ? '' : document.querySelector('#ask h3').textContent.replace(/[\\u2068\\u2069]/g, '')) !== ${JSON.stringify(before)}`);

await session(9341, async (page) => {
  const first = await asked(page);
  check('asks about the date first', first.startsWith('In Date, which day is'), first);
  await new Promise((r) => setTimeout(r, 1500));
  await page.shot(join(folder, 'question-light.png'));
  await page.scheme('dark');
  await new Promise((r) => setTimeout(r, 800));
  await page.shot(join(folder, 'question-dark.png'));
  await page.scheme('light');
  await press(page, 1);
  await change(page, first);
  const second = await asked(page);
  check('then what it is about', second === 'What should this dashboard be about?', second);
  await press(page, 1);
  await change(page, second);
  check('the answer changes the main number', (await about(page)) === 'Total Sales', await about(page));
  const third = await asked(page);
  check('then Net', third.startsWith('Should Net be'), third);
  await page.run("document.querySelector('#ask .quiet').click()");
  check('skipping the last one closes the card', (await asked(page)) === '');
  await page.run("document.getElementById('assumed').click()");
  check('says corrections are saved', (await page.run("document.querySelector('.mine').textContent")).includes('saved on this PC'));
  await page.shot(join(folder, 'drawer.png'));
});
await session(9342, async (page) => {
  check('remembers the answers after a restart', (await about(page)) === 'Total Sales', await about(page));
  check('asks a skipped question again', (await asked(page)).startsWith('Should Net be'), await asked(page));
  const units = "const s = document.querySelector('.about select'); s.value = 'Net'; s.dispatchEvent(new Event('change'))";
  await page.run(units);
  await page.until("document.querySelector('.about select').value === 'Net' && document.querySelector('.kpi span').textContent.includes('Net')");
  check('the About menu changes the main number', true);
  await page.run("document.getElementById('assumed').click(); document.querySelector('.mine button').click()");
  await page.until("!document.querySelector('.mine') && document.querySelector('.about select').value === 'Revenue'");
  check('undoing starts over', (await asked(page)).startsWith('In Date'), await asked(page));
});
console.log(failed ? `${failed} failed` : 'all passed');
process.exitCode = failed ? 1 : 0;
