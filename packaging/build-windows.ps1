# Smíðar ReelNotes fyrir Windows og setur í dist\ReelNotes-Windows (ffmpeg fylgir ef það finnst).
# Keyrt í PowerShell með Rust uppsettu:  powershell -ExecutionPolicy Bypass -File packaging\build-windows.ps1
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
$cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
if (-not $cargo) { $cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe" }
# cargo skrifar framvindu á stderr; það má ekki stöðva skriftuna, aðeins útgangskóðinn skiptir máli.
$ErrorActionPreference = "Continue"
& $cargo build --release 2>&1 | ForEach-Object { "$_" }
$code = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($code -ne 0) { throw "cargo build mistókst" }
$out = "dist\ReelNotes-Windows"
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item target\release\rynir-desktop.exe "$out\ReelNotes.exe" -Force
foreach ($d in @("packaging\win-ffmpeg", "C:\ffmpeg\bin")) {
  if ((Test-Path "$d\ffmpeg.exe") -and (Test-Path "$d\ffprobe.exe")) {
    Copy-Item "$d\ffmpeg.exe", "$d\ffprobe.exe" $out -Force
    break
  }
}
Write-Host "Tilbúið: $out"
