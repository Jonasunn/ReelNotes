# Pakkar kóða ReelNotes í dist\Rynir-Mac-smidi.zip til að smíða á Mac.
# Keyrt:  powershell -ExecutionPolicy Bypass -File packaging\pakka-fyrir-mac.ps1
# Skriftur fá Unix-keyrsluheimild í zip-skránni svo hægt sé að tvísmella á þær í Finder.
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

$root = (Get-Location).Path
$zipPath = Join-Path $root "dist\Rynir-Mac-smidi.zip"
New-Item -ItemType Directory -Force (Join-Path $root "dist") | Out-Null
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }

# (slóð í zip, skrá á diski, keyranleg?)
$items = New-Object System.Collections.Generic.List[object]
$items.Add(@("Rynir-Mac-smidi/Smida-Rynir-a-Mac.command", "packaging\Smida-Rynir-a-Mac.command", $true))
$items.Add(@("Rynir-Mac-smidi/MAC-LEIDBEININGAR.md", "packaging\MAC-LEIDBEININGAR.md", $false))
foreach ($f in @("Cargo.toml", "Cargo.lock", "build.rs", "LESTU-MIG.md", "MECHANICS.md", "mechanics.json")) {
  if (Test-Path $f) { $items.Add(@("Rynir-Mac-smidi/kodi/$f", $f, $false)) }
}
foreach ($dir in @("src", "packaging")) {
  Get-ChildItem $dir -Recurse -File | ForEach-Object {
    $rel = $_.FullName.Substring($root.Length + 1).Replace('\', '/')
    if ($rel -like "packaging/win-ffmpeg/*") { return }
    if ($_.Name -eq "app_test.txt") { return }
    $exec = $_.Extension -in @(".sh", ".command") -or ($rel -like "packaging/mac-ffmpeg/*")
    $items.Add(@("Rynir-Mac-smidi/kodi/$rel", $_.FullName, $exec))
  }
}

$textExt = @(".sh", ".command", ".rs", ".toml", ".md", ".json", ".plist", ".lock", ".iss", ".ps1")
$zip = [System.IO.Compression.ZipFile]::Open($zipPath, "Create")
try {
  foreach ($it in $items) {
    $name, $src, $exec = $it
    $bytes = [System.IO.File]::ReadAllBytes((Resolve-Path $src))
    $ext = [System.IO.Path]::GetExtension($src).ToLower()
    if ($ext -in @(".sh", ".command")) {
      # Mac-skriftur þola ekki Windows-línuskil (CRLF) eða BOM.
      $t = [System.Text.Encoding]::UTF8.GetString($bytes).TrimStart([char]0xFEFF).Replace("`r`n", "`n")
      $bytes = (New-Object System.Text.UTF8Encoding $false).GetBytes($t)
    }
    $entry = $zip.CreateEntry($name, [System.IO.Compression.CompressionLevel]::Optimal)
    $mode = if ($exec) { 0x81ED } else { 0x81A4 }   # 100755 / 100644
    $entry.ExternalAttributes = $mode -shl 16
    $s = $entry.Open(); $s.Write($bytes, 0, $bytes.Length); $s.Close()
  }
} finally { $zip.Dispose() }

# Merkja færslurnar sem „búnar til á Unix“ svo Mac lesi heimildirnar.
$data = [System.IO.File]::ReadAllBytes($zipPath)
for ($i = 0; $i -le $data.Length - 46; $i++) {
  if ($data[$i] -eq 0x50 -and $data[$i+1] -eq 0x4B -and $data[$i+2] -eq 0x01 -and $data[$i+3] -eq 0x02) {
    $data[$i+5] = 3
    $i += 45
  }
}
[System.IO.File]::WriteAllBytes($zipPath, $data)
Write-Host "Tilbúið: $zipPath ($($items.Count) skrár)"
