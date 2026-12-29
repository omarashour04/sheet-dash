// Answers, repeats and undoes the questions in the real app, and checks the answers are remembered.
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
const lines = Array.from({ length: 60 }, (_, i) => [`Item ${i % 5}`, `B${i % 3}`, (i % 7) + 1, (i % 4) + 10]);
const worth = lines.reduce((sum, l) => sum + l[2] * l[3], 0);
const priced = join(folder, 'priced.csv');
writeFileSync(priced, ['Item,Branch,Quantity,Unit price', ...lines].join('\n'));

let failed = 0;
const check = (what, ok, detail = '') => {
  if (!ok) failed++;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${detail ? `: ${detail}` : ''}`);
};

/** Runs the app on the file until `work` is done. */
async function session(port, work, file = source) {
  const app = spawn(resolve(exe), [file], {
    env: { ...process.env, SHEETDASH_HOME: join(folder, 'home'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`, WEBVIEW2_USER_DATA_FOLDER: join(folder, `webview${port}`) },
    stdio: 'ignore',
  });
  let page;
  try {
    page = await connect(port);
    await page.until("document.getElementById('ask')?.open");
    await page.size(1280, 900);
    await page.scheme('light');
    await work(page);
    check('no console problems', !page.problems.length, page.problems.join(' '));
  } finally {
    page?.close();
    app.kill();
  }
}
const strip = "replace(/[\\u2068\\u2069]/g, '')";
const asked = (page) => page.run(`[...document.querySelectorAll('#ask legend')].map((e) => e.textContent.${strip}).join(' | ')`);
const chosen = (page) => page.run(`[...document.querySelectorAll('#ask label:has(:checked)')].map((e) => e.textContent.${strip}).join(' | ')`);
const about = (page) => page.run("document.querySelector('.about select').value");
const pick = (page, question, n) => page.run(`document.querySelectorAll('#ask fieldset')[${question}].querySelectorAll('input')[${n}].click()`);
const go = async (page) => {
  await page.run("document.querySelector('#ask .primary').click()");
  await page.until("!document.getElementById('board').hidden");
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

await session(9341, async (page) => {
  check('asks before any dashboard', await page.run("document.getElementById('board').hidden && document.getElementById('export').hidden"));
  const all = await asked(page);
  check('asks about the date, the main number and Net', /^In Date, which day is .* \| What should this dashboard be about\? \| Should Net be/.test(all), all);
  await wait(900);
  await page.shot(join(folder, 'questions-light.png'));
  await page.scheme('dark');
  await wait(500);
  await page.shot(join(folder, 'questions-dark.png'));
  await page.scheme('light');
  await pick(page, 0, 1);
  await pick(page, 1, 1);
  await go(page);
  check('the answer changes the main number', (await about(page)) === 'Total Sales', await about(page));
  await page.run("document.getElementById('assumed').click()");
  check('says the answers are saved', (await page.run("document.getElementById('saved').textContent")).includes('saved on this PC'));
  await wait(1200);
  await page.shot(join(folder, 'drawer.png'));
});
await session(9342, async (page) => {
  check('asks again after a restart, with the last answer chosen', /Total Sales.*last time/.test(await chosen(page)), await chosen(page));
  await go(page);
  check('one click keeps it', (await about(page)) === 'Total Sales', await about(page));
  await page.run("const s = document.querySelector('.about select'); s.value = 'Net'; s.dispatchEvent(new Event('change'))");
  await page.until("document.querySelector('.about select').value === 'Net' && document.querySelector('.kpi span').textContent.includes('Net')");
  check('the About menu changes the main number', true);
  await page.run("document.getElementById('assumed').click(); document.querySelector('#saved button').click()");
  await page.until("!document.getElementById('saved') && document.querySelector('.about select').value === 'Revenue'");
  await page.run("document.querySelector('#drawer .mine button').click()");
  check('can be asked again from the panel', (await asked(page)).startsWith('In Date'), await asked(page));
  await page.run("document.querySelector('#ask .quiet').click()");
  check('cancelling goes back to the dashboard', await page.run("!document.getElementById('ask').open && !document.getElementById('board').hidden"));
});
await session(
  9343,
  async (page) => {
    check('asks about multiplying first, alone', /^Multiply Quantity by Unit price/.test(await asked(page)) && !(await asked(page)).includes('|'), await asked(page));
    check('and leaves them alone unless told', (await chosen(page)).startsWith('No, leave them'), await chosen(page));
    await wait(900);
    await page.shot(join(folder, 'multiply.png'));
    await pick(page, 0, 1);
    await page.run("document.querySelector('#ask .primary').click()");
    await page.until("document.querySelector('#ask legend').textContent.includes('about')");
    check('then asks the rest', (await asked(page)).startsWith('What should this dashboard be about?'), await asked(page));
    await go(page);
    const kpi = () => page.run("document.querySelector('.kpi').textContent");
    await page.until(`document.querySelector('.kpi').textContent.includes('${worth.toLocaleString('en-US')}')`);
    check('shows what the rows are worth', (await about(page)) === 'Quantity × Unit price', `${await about(page)}, ${await kpi()}`);
    await page.run("document.getElementById('assumed').click(); [...document.querySelectorAll('#drawer button')].find((b) => b.textContent.startsWith('Don')).click()");
    await page.until("![...document.querySelectorAll('.about option')].some((o) => o.value.includes('×')) && document.querySelector('.kpi').textContent.includes('Quantity')");
    check('and can be undone from the panel', true, await kpi());
  },
  priced,
);
console.log(failed ? `${failed} failed` : 'all passed');
process.exitCode = failed ? 1 : 0;
