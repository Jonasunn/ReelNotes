# Smíðar uppsetningarforrit ReelNotes: dist\ReelNotes-Setup.exe
# Þarf Rust og Inno Setup 6 (winget install JRSoftware.InnoSetup).
# Keyrt:  powershell -ExecutionPolicy Bypass -File packaging\build-installer.ps1
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")

& (Join-Path $PSScriptRoot "build-windows.ps1")
Set-Location (Join-Path $PSScriptRoot "..")
$out = "dist\ReelNotes-Windows"
if (-not ((Test-Path "$out\ffmpeg.exe") -and (Test-Path "$out\ffprobe.exe"))) {
  throw "ffmpeg.exe og ffprobe.exe vantar. Settu þær í packaging\win-ffmpeg\ eða C:\ffmpeg\bin\."
}
Copy-Item LESTU-MIG.md $out -Force

$iscc = @(
  "$env:ProgramFiles\Inno Setup 7\ISCC.exe",
  "${env:ProgramFiles(x86)}\Inno Setup 7\ISCC.exe",
  "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe",
  "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
  "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
  "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 fannst ekki. Settu það upp: winget install JRSoftware.InnoSetup" }

$isccArgs = @("/Q")
if ($env:APP_VERSION) { $isccArgs += "/DAppVersion=$env:APP_VERSION" }
& $iscc @isccArgs "packaging\rynir-setup.iss"
if ($LASTEXITCODE -ne 0) { throw "Inno Setup mistókst ($LASTEXITCODE)" }
Write-Host "Tilbúið: dist\ReelNotes-Setup.exe"
