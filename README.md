# sheet-dash

Drop in an Excel or CSV file and get a finished, interactive dashboard. For Windows, and it works offline.

`sheet-dash` is a working name. By Whobuiltdis.

This repository holds the downloads only. There is no source code here.

## Download

Get the latest version from [Releases](../../releases/latest):

| File | What it is |
|---|---|
| `sheet-dash-Setup-0.1.0.exe` | Installer. No admin rights needed. |
| `sheet-dash.exe` | The same app without installing: just run it. |

Needs 64-bit Windows 10 or 11 with Microsoft Edge WebView2, which Windows 11 includes.

The files are not code-signed yet, so Windows may say it protected your PC. Choose **More info**, then **Run anyway**.

## What it does

- Opens `.xlsx`, `.xlsm`, `.xlsb`, `.xls`, `.ods`, `.csv`, `.tsv` and `.txt`. Your file is never changed.
- Asks a few quick questions first, with its guesses already chosen.
- English and Arabic, light and dark, and your own colour themes.
- Charts you can change, with undo and redo.
- Exports to PDF, PNG, JPEG, PowerPoint, Excel or a web page.
- QR code: open or save the dashboard on a phone on the same Wi-Fi.
- AI assistants can use it through `sheet-dash.exe --mcp`.

No accounts and no tracking. Nothing is sent to the internet. The QR code is the one feature that
uses the network: it answers on your own Wi-Fi only while its window is open. If the phone can't
open the link, allow sheet-dash through Windows Firewall.
