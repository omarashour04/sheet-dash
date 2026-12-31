# Checkpoint config: sheet-dash

Read by the haiku-scribe plugin (the `checkpoint` skill and the `scribe` agent).

## Paths
- Repo: `C:\SIDE BITCHES\sheet-dash` (git, remote `origin` = the private GitHub repo `omarashour04/sheet-dash`, branch `main`)
- Notes: the vault `C:\SIDE BITCHES\VAULT\TOOLS` (not git; other projects share it)
  - `CLAUDE.md`: the vault's rules. `wiki\_schema.md`: page formats, read before creating a page.
  - Hub: `wiki\sheet-dash\sheet-dash.md`. Status, decisions, open questions and next action live only here.
  - All pages: `wiki\sheet-dash\`, listed on the hub under `### Pages`
  - Shared: `wiki\overview.md` (links the projects), `wiki\_hot.md`, `wiki\index.md`, `wiki\log.md`. In the last three, write
    page names as plain text, never `[[links]]`
  - `raw\` is immutable: files may be added, never changed or deleted.
- Change only sheet-dash pages, its `_hot.md` block and its own rows elsewhere. Re-read a shared file just
  before editing it, and never rewrite the whole file.

## Push
Always `git push origin main` right after the commit.
Commit on `main` in the repo above. Work done in a `.worktrees\` branch is merged into `main` first (main session).

## Never commit
`.claude/settings.local.json`, `.env`, `target/`, `dist/`, `ui/dist/`, `ui/dist-export/`, `node_modules/`,
`.worktrees/`, `testdata/big_*`. Other Claude sessions often work here: the commit list comes from the
brief, and finished work only. Unfinished work is left out and named in the log entry.

## Check command
None. The scribe instead confirms that each new page has its row on the hub under `### Pages`, and that
the counts in `index.md` are right.

## Style
Plain, short sentences, absolute dates. No invented facts: mark guesses `*(inference)*`. A page stays under
150 lines. Every page carries `projects: [sheet-dash]` and ends with `## Sources`.
Quality reference: `wiki\sheet-dash\sheet-dash-100k-timings.md`.

## Before the brief (main session only)
- Code finished: `cargo test --workspace` passes (report every failure) and `npm run build` in `ui\` is clean.
- `git status --short` and `git log origin/main..main`: cover finished work from every session.

## Order
notes edits → one commit → push → confirm the hub rows and counts.
A checkpoint with no code changes edits the vault and commits nothing.

## Jobs
A page never links a page of another project. When both projects use the same thing, it goes in `wiki\overview.md`.

### checkpoint
1. Hub `wiki\sheet-dash\sheet-dash.md`: rewrite `## Status` and `## Next action` from the brief, add new lines
   under `## Decisions` (never delete one; mark a replaced one as replaced), and update `updated:`.
2. `wiki\_hot.md`: only the sheet-dash block, 5 lines at most, moved to the top of the project blocks.
3. `wiki\log.md`: append an entry (format below).
4. When a feature changed: update its page in `wiki\sheet-dash\` with the brief's text, and `updated:`. The hub's
   `### Pages` lists them. Sessions read these instead of the code, so they must stay right.

### page (a new wiki page)
1. Read `_schema.md`. Create the page at the path the brief gives, with its front-matter and layout.
2. Add its row to the hub under `### Pages`, and update both counts in `wiki\index.md`.
3. Then do the `checkpoint` job.

### ingest
1. Copy the source into `raw\` first. Follow INGEST in the vault's `CLAUDE.md`, with the brief's text.
2. Then the `page` job for the source page.

### commit-only
Commit and push the listed paths.

### log entry format
```
## [YYYY-MM-DD] <ingest | analysis | lint | admin> | sheet-dash <short title>
<1-4 lines: what changed and which pages>
```

## Publish
Only when the brief asks for a GitHub release. The main session does this, not the scribe:
1. Raise `version` in `app\tauri.conf.json` and the crates, then run `powershell -NoProfile -File
   setup\build-setup.ps1` (never with `2>&1`).
2. `gh release create v<version> dist\sheet-dash-Setup-<version>.exe target\setup\release\sheet-dash.exe
   --repo omarashour04/sheet-dash --title "sheet-dash <version>" --notes-file <file>`.
   On laptop A, `gh` is `C:\Users\lenovo\dcms-dev\tools\gh\bin\gh.exe`.
3. Update the file names and features in `README.md`.
