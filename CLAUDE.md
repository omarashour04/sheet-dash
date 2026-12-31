# sheet-dash

Windows desktop app in Rust: drop in an Excel or CSV file and a finished, interactive dashboard appears.
It asks a few quick questions first, with its guesses already chosen. `sheet-dash` is a working name.

## Commands and layout
- `core/` Rust library: reads files, labels columns, chooses charts, calculates. `cli/` prints its result as JSON.
- `wasm/` the same calculations for the exported HTML file. It uses `core` without its `read` feature.
- `ui/` TypeScript, Vite and ECharts: one bundle for the window and the export. `app/` the Tauri 2 window.
- `testdata/` generated test files. `tools/` the logo script. `setup/` the Inno Setup installer.
- Test files: `cargo run -p sheetdash-core --example make_testdata` (add `-- --big` for the 100,000-row ones),
  then `tools\make-excel-fixtures.ps1` for the `.xls` and password files (uses Excel).
- Tests: `cargo test`
- CLI: `cargo run --release -p sheetdash-cli -- <file> --timings`
- UI: `npm run build` in `ui/` (also builds the WASM and the export template). Then the app:
  `cargo build --release -p sheet-dash`. AI assistants use it as `sheet-dash.exe --mcp`.
- Checks on the built app (each takes the exe and an output folder): `node tools/check-app.mjs`,
  `tools/check-export.mjs` (opens real file dialogs), `tools/check-mcp.mjs`,
  `tools/check-questions.mjs`. WASM against native: `node tools/check-wasm.mjs`.

## Rules
- Fully offline: no accounts, no telemetry, no network calls at runtime. Libraries are bundled, no CDN.
- Never modify the source file.
- If something is ambiguous, make the best guess, ask about it, and list the guess under "What I assumed".
- Always ask the questions before making the dashboard, in one popup, so one click accepts every guess.
- Never sum IDs, phone numbers, years or percentages.
- Fixed scoring rules choose the charts, not an AI model. Every number shown is calculated from the data.
- Empty, password-protected or broken files get a friendly message. Never crash.
- Reading, profiling and calculations stay in `core/`, with no UI code. The UI only displays: never redo the maths in TypeScript.
- Never add different currencies together. Total rows in the data are never counted.
- Cell text can contain HTML: escape it everywhere, including chart tooltips and the exported file.
- Colour themes are defined and checked in `core/src/theme.rs`, saved in `%APPDATA%\sheet-dash`.
- The MCP server returns summaries, never raw rows, and only creates new files.
- Look: retro pixel style like sofastdm (stepped corners, motion), but its own, more professional colours
  (warm paper, petrol, mustard, rust) and its own logo. Obey the "reduce animation" setting.
- Target: a 100,000-row file opens in a few seconds. Measure it and report the real number.

## Working here
- Work only in this folder and the vault below. `C:\SIDE BITCHES\fast-dm` (sofastdm) may be read for its look and installer, never changed.
- The project's Rust and npm packages are approved. Ask before installing anything else.
- Use Tauri 2, not the Tauri 3 alpha that `cargo search` shows.
- The first version (M1 to M4) is built in one go. After that: debug and fix with the user, and commit each fix.
- Run the tests before calling anything done, and report every failure.
- Show at most the first 50 lines of terminal output, and only errors and failures from test logs.
- After a file's first version, make targeted edits instead of rewriting it.

## Vault first
- Whenever you need information about this project, check the vault first: the project hub, then the feature
  page it links under `## Design`. If the vault answers it, don't look it up in the code.
- Read the code only when the vault doesn't say, or to change or debug it.
- When a feature changes, update its page at the next checkpoint. If the code and a page disagree, the code is
  right: fix the page.

## Vault (knowledge base)
`<VAULT>` = `C:\SIDE BITCHES\VAULT\TOOLS\` is this project's only vault. "Ingest",
"file this", "checkpoint", "save to the vault" and "update the wiki" always mean it.
Never create `wiki/` or `raw/` here. Code here, wiki pages there.
- Other projects share this vault. Change only this project's pages and its block in `_hot.md`.
- When starting project work, read `<VAULT>\wiki\_hot.md`, then the project hub below, then `<VAULT>\wiki\index.md` only if needed.
  Read at most 5 wiki pages per query.
- Follow `<VAULT>\CLAUDE.md` for ingest, query and lint, and `<VAULT>\wiki\_schema.md` for page formats.
- `<VAULT>\raw\` is immutable. Copy a source there before ingesting it.
- Results go to `<VAULT>\wiki\sheet-dash\`. Raw logs and data stay here.
- Update `_hot.md` and `log.md` only at checkpoints: after an ingest or lint, after a real
  result, or when asked. Never for a query.
- Project hub: `<VAULT>\wiki\sheet-dash\sheet-dash.md`. Design decisions go in its `## Decisions`.
  All of the project's pages are in that folder. What the projects share: `<VAULT>\wiki\overview.md`.
- Building the first version: also read `<VAULT>\wiki\sheet-dash\sheet-dash-plan.md` and `sheet-dash-build-spec.md`.
