// Asks the WebAssembly module and the native code the same questions and compares the answers.
// Needs: cargo build --release -p sheetdash-wasm --target wasm32-unknown-unknown
//        cargo build --release -p sheetdash-cli
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const wasm = readFileSync(join(root, 'target/wasm32-unknown-unknown/release/sheetdash_wasm.wasm'));
const cli = join(root, 'target/release/sheetdash.exe');
const run = (args) => JSON.parse(execFileSync(cli, args, { encoding: 'utf8', maxBuffer: 1 << 28 }));
const { instance } = await WebAssembly.instantiate(wasm);
const x = instance.exports;

function call(fn, value) {
  const bytes = new TextEncoder().encode(JSON.stringify(value));
  const ptr = x.alloc(bytes.length);
  new Uint8Array(x.memory.buffer, ptr, bytes.length).set(bytes);
  return x[fn](ptr, bytes.length);
}

function ask(filters) {
  const packed = call('query', filters);
  const ptr = Number(packed >> 32n), len = Number(packed & 0xffffffffn);
  const out = new TextDecoder().decode(new Uint8Array(x.memory.buffer, ptr, len));
  x.dealloc(ptr, len);
  return JSON.parse(out);
}

// Key order differs between the two printers; values must not.
const canonical = (value) => JSON.stringify(value, (_, v) => (v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort()) : v));

let checked = 0, failed = 0;
const files = ['clean_sales.xlsx', 'messy_sales.xlsx', 'arabic_sales.csv', 'grades.xlsx', 'expenses.csv', 'catalog.xlsx'];
for (const file of files) {
  const path = join(root, 'testdata', file);
  if (call('load', run([path, '--payload'])) !== 1) throw new Error(`${file}: payload refused`);
  const first = ask({ dates: null, cats: [] });
  const questions = [{ dates: null, cats: [] }];
  for (const f of first.filters) questions.push({ dates: null, cats: [{ col: f.col, codes: [f.options[0].code] }] });
  if (first.date) questions.push({ dates: [first.date.min, first.date.min + 45], cats: [] });
  if (first.date && first.filters.length) {
    questions.push({ dates: [first.date.min + 30, first.date.max], cats: [{ col: first.filters[0].col, codes: [first.filters[0].options[1].code] }] });
  }
  for (const q of questions) {
    // The export renumbers columns, so the native side is asked about the same trimmed data.
    const native = nativeAnswer(path, file, q);
    checked++;
    const a = canonical(ask(q)), b = canonical(native);
    if (a !== b) {
      failed++;
      const at = [...a].findIndex((c, i) => c !== b[i]);
      console.log(`${file} ${JSON.stringify(q)} differs: ${a.slice(Math.max(0, at - 60), at + 60)} | ${b.slice(Math.max(0, at - 60), at + 60)}`);
    }
  }
}

// Native column numbers differ from the trimmed ones, so translate by name both ways.
function nativeAnswer(path, file, q) {
  const full = run([path]);
  const trimmed = run([path, '--payload']).dataset.columns.map((c) => c.name);
  const names = full.columns.map((c) => c.name);
  if (full.view.charts.some((c) => c.y_name === 'Overall average') && !names.includes('Overall average')) names.push('Overall average');
  const toFull = (i) => names.indexOf(trimmed[i]);
  const view = run([path, '--view', '--filters', JSON.stringify({ dates: q.dates, cats: q.cats.map((c) => ({ col: toFull(c.col), codes: c.codes })) })]);
  const back = (i) => (i === null ? null : trimmed.indexOf(names[i]));
  for (const c of view.charts) { c.col = back(c.col); c.split_col = back(c.split_col); }
  for (const f of view.filters) f.col = back(f.col);
  return view;
}

console.log(`${checked - failed} of ${checked} questions answered the same by WebAssembly and native code`);
process.exit(failed ? 1 : 0);
