<p align="center">
  <img src="logo.png" width="128" alt="sheet-dash logo: a smiling spreadsheet under three bars">
</p>

<h1 align="center">sheet-dash</h1>

<p align="center">
  Drop in an Excel or CSV file and get a finished, interactive dashboard.<br>
  For Windows. English and Arabic. Works offline.
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download the latest version</b></a>
</p>

`sheet-dash` is a working name. By Whobuiltdis.

## Install

| File | What it is |
|---|---|
| `sheet-dash-Setup-0.1.0.exe` | Installer. No admin rights needed. Offers Desktop and Start menu shortcuts. |
| `sheet-dash.exe` | The same app without installing: just run it. |

Needs 64-bit Windows 10 or 11 with Microsoft Edge WebView2, which Windows 11 includes.

The files are not code-signed yet, so Windows may say it protected your PC. Choose **More info**, then **Run anyway**.

## Everything it does

### Opens your file
- Drop it on the window or pick it: `.xlsx`, `.xlsm`, `.xltx`, `.xlsb`, `.xls`, `.ods`, `.csv`, `.tsv` and `.txt`.
- Reads Arabic as well as English, including older Arabic CSV files.
- Never changes your file.
- Empty, password-protected or damaged files get a plain message saying what's wrong.

### Makes sense of it
- Finds the header row, and sets "Total" rows aside so nothing is counted twice.
- Recognises dates, money, numbers, percentages, categories, places, IDs and free text.
- Never adds up IDs, phone numbers, years or percentages, and never adds different currencies together.
- Handles workbooks with many sheets and tables: takes apart several tables on one sheet, puts sheets with the same columns together, and links sheets that share an ID (such as orders, customers and regions).

### Asks before it guesses
- A few quick questions before the dashboard, with its guesses already chosen, so one click accepts them.
- **What I assumed** lists every guess, how sure it is, and lets you correct it.
- Remembers your answers for the next file with the same columns. You can forget them all in Settings.

### Builds the dashboard
- Headline totals and averages, each with a small trend line.
- Charts chosen for your data: change over time, comparison by category, split over time, days of the week, how values are spread, and two numbers against each other.
- **What stands out**: short sentences about trends, leaders and unusual values, calculated from your data.
- Filter by date and category, switch what the dashboard is about, and see any chart as a table.

### Lets you change it
- Every chart: its type (columns, bars, line, area, donut, pie, dots), what it shows, how it's grouped and split, order, how many items, colour, labels, width and title.
- Add, move and remove charts.
- **Undo and redo** (Ctrl+Z, Ctrl+Y), and bring back a removed chart.

### Looks how you like
- English or Arabic, laid out right to left.
- Light, dark, or the same as Windows.
- Four colour themes, or make your own, save it as a file and import it.
- Animations can be turned off.

### Exports

| Format | What you get |
|---|---|
| PDF | A4, A3 or one long page |
| PNG or JPEG | The whole dashboard as one picture, in three qualities |
| PowerPoint | A title slide, then one slide per chart |
| Excel | A summary, real Excel charts and the data |
| Web page | Interactive, with filters; opens in any browser without internet |

The Excel and web page exports hold every row of the columns the dashboard uses, so share them with that in mind.

### Sends it to your phone
In **Export**, choose **QR code for phone** and scan it to view or save the web page, PDF or picture.
The phone must be on the same Wi-Fi. The link works only while the window is open, for 10 minutes at
most. If the phone can't open it, allow sheet-dash through Windows Firewall.

### Works with AI assistants
The app is also an MCP server (`sheet-dash.exe --mcp`; setup is under **Use with AI** in Settings).
An assistant can summarise a spreadsheet, make a dashboard from it, and create or switch colour themes.
It never gets the raw rows and cannot change or replace your files. What it does read (column names,
totals, category names and the facts on the dashboard) goes to the company that runs the assistant.

## Privacy
No accounts and no tracking. sheet-dash sends nothing to the internet. The QR code uses your own
Wi-Fi, and an AI assistant sees only what is described above, only if you connect one.

## Build from source

Needs Rust (with `rustup target add wasm32-unknown-unknown`), Node.js, and Inno Setup 6 for the installer.

```powershell
cd ui; npm install; npm run build; cd ..
cargo build --release -p sheet-dash      # the app, in target\release
cargo test --workspace                   # the tests
.\setup\build-setup.ps1                  # the installer, in dist
```

`core` reads the file and does every calculation, `ui` draws it, `app` is the Windows window and `wasm` is the
same calculations for the exported web page.
