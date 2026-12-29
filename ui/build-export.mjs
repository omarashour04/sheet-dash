// Puts the built JS and CSS and the WebAssembly calculations into one HTML template.
// The app embeds the template and fills its data block when exporting.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ui = dirname(fileURLToPath(import.meta.url));
const root = join(ui, '..');
execFileSync('cargo', ['build', '--release', '-p', 'sheetdash-wasm', '--target', 'wasm32-unknown-unknown', '--quiet'], { cwd: root, stdio: 'inherit' });

const assets = join(ui, 'dist', 'assets');
const only = (extension) => {
  const files = readdirSync(assets).filter((f) => f.endsWith(extension));
  if (files.length !== 1) throw new Error(`expected one ${extension} file in dist/assets, found ${files.length}`);
  return readFileSync(join(assets, files[0]), 'utf8');
};

// Text that would end the element early, or confuse the HTML parser, is escaped.
const js = only('.js').replace(/<\/script/gi, '<\\/script').replace(/<!--/g, '<\\!--');
const css = only('.css').replace(/<\/style/gi, '<\\/style');
const wasm = readFileSync(join(root, 'target/wasm32-unknown-unknown/release/sheetdash_wasm.wasm')).toString('base64');
const hash = createHash('sha256').update(js, 'utf8').digest('base64');

// default-src 'none' means the file can load nothing from anywhere.
const csp = `default-src 'none'; script-src 'sha256-${hash}' 'wasm-unsafe-eval'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'`;

const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${csp}">
<meta name="viewport" content="width=device-width">
<title>sheet-dash</title>
<style>${css}</style>
</head>
<body>
<div id="root"></div>
<script type="application/json" id="data">__SHEETDASH_DATA__</script>
<script type="application/wasm" id="wasm">${wasm}</script>
<script type="module">${js}</script>
</body>
</html>
`;

mkdirSync(join(ui, 'dist-export'), { recursive: true });
writeFileSync(join(ui, 'dist-export', 'template.html'), html);
console.log(`export template: ${Math.round(html.length / 1024)} KB`);
