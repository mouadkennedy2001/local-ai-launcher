# Generates SHA256SUMS.txt for all release artifacts in a directory.
param([string]$DistDir = (Join-Path $PSScriptRoot '..\dist'))

$ErrorActionPreference = 'Stop'
$DistDir = [System.IO.Path]::GetFullPath($DistDir)
if (-not (Test-Path -LiteralPath $DistDir)) {
    throw "Distribution directory not found: $DistDir"
}
$files = Get-ChildItem -LiteralPath $DistDir -File |
    Where-Object { $_.Name -ne 'SHA256SUMS.txt' } |
    Sort-Object Name
if (-not $files) { throw "No artifacts found in $DistDir" }
$lines = foreach ($f in $files) {
    $hash = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $($f.Name)"
}
$out = Join-Path $DistDir 'SHA256SUMS.txt'
[System.IO.File]::WriteAllLines($out, $lines, (New-Object System.Text.UTF8Encoding($false)))
$lines | ForEach-Object { Write-Host $_ }
Write-Host "Wrote $out"
