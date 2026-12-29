// Talks to `sheet-dash.exe --mcp` the way an AI assistant does.
//   node tools/check-mcp.mjs target/release/sheet-dash.exe <empty folder>
// Writes only into that folder: themes go there too, so your own are left alone.
import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

const [exe, out] = process.argv.slice(2);
const folder = resolve(out);
rmSync(folder, { recursive: true, force: true });
mkdirSync(folder, { recursive: true });
const source = join(folder, 'clean_sales.xlsx');
copyFileSync('testdata/clean_sales.xlsx', source);
const before = readFileSync(source);

const server = spawn(resolve(exe), ['--mcp'], { env: { ...process.env, SHEETDASH_HOME: join(folder, 'home') } });
const waiting = new Map();
createInterface({ input: server.stdout }).on('line', (line) => {
  const message = JSON.parse(line);
  waiting.get(message.id)?.(message);
});
let id = 0;
const send = (method, params) =>
  new Promise((ok, fail) => {
    const mine = ++id;
    const timer = setTimeout(() => fail(new Error(`no answer to ${method}`)), 20000);
    waiting.set(mine, (m) => {
      clearTimeout(timer);
      ok(m);
    });
    server.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id: mine, method, params })}\n`);
  });
const tool = async (name, args) => {
  const { result } = await send('tools/call', { name, arguments: args });
  return { error: result.isError, text: result.content[0].text };
};

let failed = 0;
const check = (what, ok, detail = '') => {
  if (!ok) failed++;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok || !detail ? '' : `: ${detail}`}`);
};

try {
  const hello = await send('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'check', version: '1' } });
  check('introduces itself', hello.result.serverInfo.name === 'sheet-dash' && hello.result.protocolVersion === '2025-06-18');
  server.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n');
  const { result } = await send('tools/list', {});
  check('lists five tools', result.tools.length === 5, result.tools.map((t) => t.name).join(', '));

  const summary = await tool('summarize_spreadsheet', { path: source });
  const data = summary.error ? {} : JSON.parse(summary.text);
  check('summarises', data.rows === 600 && data.key_numbers?.[0]?.value === 'EGP 3.93M', summary.text.slice(0, 300));
  check('sends no raw rows', summary.text.length < 6000, `${summary.text.length} characters`);

  const theme = await tool('save_theme', { name: 'Night Market', light: { header: '#3b1f5c', accent: '#f2a93b' }, use: true });
  check('saves a theme', !theme.error && JSON.parse(theme.text).chosen, theme.text);
  check('refuses a bad colour', (await tool('save_theme', { name: 'x', light: { page: 'red;} body{' } })).error);
  check('asks before replacing a theme', (await tool('save_theme', { name: 'Night Market' })).error);
  const themes = JSON.parse((await tool('list_themes', {})).text);
  check('lists it as chosen', themes.length === 5 && themes.find((t) => t.chosen)?.id === 'night-market');

  const made = await tool('make_dashboard', { path: source });
  const saved = made.error ? '' : JSON.parse(made.text).saved;
  check('makes a dashboard in the chosen theme', existsSync(saved) && readFileSync(saved, 'utf8').includes('"id":"night-market"'), made.text);
  const again = await tool('make_dashboard', { path: source, theme: 'forest' });
  check('numbers a second one instead of replacing', !again.error && JSON.parse(again.text).saved.endsWith('(2).html'), again.text);
  check('will not replace a file', (await tool('make_dashboard', { path: source, output: saved })).error);
  check('will not write over the spreadsheet', (await tool('make_dashboard', { path: source, output: source })).error);
  check('wants absolute paths', (await tool('make_dashboard', { path: 'testdata/clean_sales.xlsx' })).error);
  const broken = await tool('summarize_spreadsheet', { path: resolve('testdata/password.xlsx') });
  check('explains a protected file', broken.error && broken.text.includes('password'), broken.text);
  check('left the spreadsheet alone', before.equals(readFileSync(source)));
  check('answers unknown methods with an error', (await send('nope/nope', {})).error?.code === -32601);
} finally {
  server.stdin.end();
}
server.on('exit', (code) => {
  console.log(failed || code ? `${failed} failed, exit ${code}` : 'all passed');
  process.exitCode = failed || code ? 1 : 0;
});
