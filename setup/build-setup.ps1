# Builds dist\sheet-dash-Setup-<version>.exe. Needs Rust, Node (with ui\node_modules) and Inno Setup 6.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe"
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is not installed.' }
$version = (Get-Content "$root\app\tauri.conf.json" -Raw | ConvertFrom-Json).version

# Keeps this PC's folder names out of the program and of the WebAssembly it carries.
$sep = [char]0x1f
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$root=sheet-dash${sep}--remap-path-prefix=$env:USERPROFILE=user"

# The UI first: it puts the WebAssembly in the usual target folder, where its script looks for it.
Push-Location "$root\ui"
try {
    & npm.cmd run build
    if ($LASTEXITCODE) { throw 'The UI build failed.' }
} finally { Pop-Location }

# A separate target folder leaves the everyday build cache alone.
$env:CARGO_TARGET_DIR = "$root\target\setup"
& $cargo build --release -p sheet-dash --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'The build failed.' }
Remove-Item Env:CARGO_TARGET_DIR, Env:CARGO_ENCODED_RUSTFLAGS
$exe = "$root\target\setup\release\sheet-dash.exe"

foreach ($file in $exe, "$root\target\wasm32-unknown-unknown\release\sheetdash_wasm.wasm") {
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($file))
    foreach ($private in $env:USERPROFILE, $env:USERPROFILE.Replace('\', '/'), $root, $root.Replace('\', '/')) {
        if ($text.IndexOf($private, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$file contains a private path: $private" }
    }
}
& $iscc /Qp "/DAppVersion=$version" "/DExe=$exe" "$PSScriptRoot\sheet-dash.iss"
if ($LASTEXITCODE) { throw 'Inno Setup failed.' }
Get-Item "$root\dist\sheet-dash-Setup-$version.exe" | Select-Object FullName, Length
