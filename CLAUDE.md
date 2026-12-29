# sheet-dash

Windows desktop app in Rust: drop in an Excel or CSV file and a finished, interactive dashboard appears.
The user never picks columns or chart types. `sheet-dash` is a working name.

## Commands and layout
- `core/` Rust library: reads files, labels columns, chooses charts, calculates. `cli/` prints its result as JSON.
- `wasm/` the same calculations for the exported HTML file. It uses `core` without its `read` feature.
- `ui/` TypeScript, Vite and ECharts: one bundle for the window and the export. `app/` the Tauri 2 window.
- `testdata/` generated test files. `tools/` the logo script. `setup/` the Inno Setup installer.
- Test files: `cargo run -p sheetdash-core --example make_testdata` (add `-- --big` for the 100,000-row ones),
  then `tools\make-excel-fixtures.ps1` for the `.xls` and password files (uses Excel).
- Tests: `cargo test`
- CLI: `cargo run --release -p sheetdash-cli -- <file> --timings`

## Rules
- Fully offline: no accounts, no telemetry, no network calls at runtime. Libraries are bundled, no CDN.
- Never modify the source file.
- If something is ambiguous, make the best guess, show the dashboard anyway, and list the guess under "What I assumed".
- Never sum IDs, phone numbers, years or percentages.
- Fixed scoring rules choose the charts, not an AI model. Every number shown is calculated from the data.
- Empty, password-protected or broken files get a friendly message. Never crash.
- Reading, profiling and calculations stay in `core/`, with no UI code. The UI only displays: never redo the maths in TypeScript.
- Never add different currencies together. Total rows in the data are never counted.
- Cell text can contain HTML: escape it everywhere, including chart tooltips and the exported file.
- Look: like sofastdm, with its own logo and with motion. Obey the "reduce animation" setting.
- Target: a 100,000-row file opens in a few seconds. Measure it and report the real number.

## Working here
- Work only in this folder and the vault below. `C:\SIDE BITCHES\fast-dm` (sofastdm) may be read for its look and installer, never changed.
- The project's Rust and npm packages are approved. Ask before installing anything else.
- Use Tauri 2, not the Tauri 3 alpha that `cargo search` shows.
- The first version (M1 to M4) is built in one go. After that: debug and fix with the user, and commit each fix.
- Run the tests before calling anything done, and report every failure.
- Show at most the first 50 lines of terminal output, and only errors and failures from test logs.
- After a file's first version, make targeted edits instead of rewriting it.

## Vault (knowledge base)
`<VAULT>` = `C:\SIDE BITCHES\VAULT\TOOLS\` is this project's only vault. "Ingest",
"file this", "checkpoint", "save to the vault" and "update the wiki" always mean it.
Never create `wiki/` or `raw/` here. Code here, wiki pages there.
- Other projects share this vault. Change only this project's pages and its block in `_hot.md`.
- When starting project work, read `<VAULT>\wiki\_hot.md`, then the project hub below, then `<VAULT>\wiki\index.md` only if needed.
  Read at most 5 wiki pages per query.
- Follow `<VAULT>\CLAUDE.md` for ingest, query and lint, and `<VAULT>\wiki\_schema.md` for page formats.
- `<VAULT>\raw\` is immutable. Copy a source there before ingesting it.
- Results go to `<VAULT>\wiki\analyses\`. Raw logs and data stay here.
- Update `_hot.md` and `log.md` only at checkpoints: after an ingest or lint, after a real
  result, or when asked. Never for a query.
- Project hub: `<VAULT>\wiki\projects\sheet-dash.md`. Design decisions go in its `## Decisions`.
- Building the first version: also read `<VAULT>\wiki\projects\sheet-dash-plan.md` and `sheet-dash-build-spec.md`.
