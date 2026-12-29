# Uses Excel to make the two test files Rust can't write: a real .xls and a password-protected .xlsx.
# It starts its own hidden Excel and closes only that one.
$ErrorActionPreference = 'Stop'
$data = Join-Path (Split-Path $PSScriptRoot) 'testdata'
$source = Join-Path $data 'clean_sales.xlsx'
$xls = Join-Path $data 'old_format.xls'
$locked = Join-Path $data 'password.xlsx'
foreach ($f in $xls, $locked) { if (Test-Path $f) { Remove-Item $f -Confirm:$false } }

$excel = New-Object -ComObject Excel.Application
try {
    $excel.Visible = $false
    $excel.DisplayAlerts = $false
    $book = $excel.Workbooks.Open($source, 0, $true)
    $book.SaveAs($xls, 56)                       # Excel 97-2003
    $book.SaveAs($locked, 51, 'secret')          # password to open
    $book.Close($false)
}
finally {
    $excel.Quit()
    [void][Runtime.InteropServices.Marshal]::ReleaseComObject($excel)
}
Get-Item $xls, $locked | ForEach-Object { '{0}  {1} bytes' -f $_.Name, $_.Length }
