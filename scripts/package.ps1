$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$version = (Get-Content -LiteralPath package.json -Raw | ConvertFrom-Json).version
$desktopVersion = (Get-Content -LiteralPath src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
$exeVersion = (Get-Item -LiteralPath src-tauri/target/release/workpartner.exe).VersionInfo.ProductVersion
$cliVersion = & ./src-tauri/target/release/dwp.exe --version
if (($desktopVersion -ne $version) -or ($exeVersion -ne $version) -or ($cliVersion -ne "desktop-work-partner $version" -and $cliVersion -ne "dwp $version")) { throw "Inconsistent versions, rebuild both binaries" }
$name = "WorkPartner-$version-win-x64"
$dest = Join-Path 'release' $name
$files = [ordered]@{
  'workpartner.exe' = 'src-tauri/target/release/workpartner.exe'
  'dwp.exe' = 'src-tauri/target/release/dwp.exe'
  'README.md' = 'README.md'
  'CLIENTS.md' = 'docs/CLIENTS.md'
  'LobeIcons-LICENSE.txt' = 'third_party/LobeIcons-LICENSE.txt'
  'THIRD_PARTY_NOTICES.txt' = 'third_party/THIRD_PARTY_NOTICES.txt'
  'BRANDS.md' = 'third_party/BRANDS.md'
  'agent-hud-LICENSE.txt' = 'third_party/agent-hud-LICENSE.txt'
  'skills/workpartner/SKILL.md' = 'skills/workpartner/SKILL.md'
}
New-Item -ItemType Directory -Force -Path (Join-Path $dest 'skills/workpartner') | Out-Null
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zipPath = [System.IO.Path]::GetFullPath((Join-Path (Get-Location) "$dest.zip"))
$stream = [System.IO.File]::Create($zipPath)
try {
  $zip = New-Object System.IO.Compression.ZipArchive($stream, [System.IO.Compression.ZipArchiveMode]::Create)
  try {
    foreach ($file in $files.Keys) {
      $target = Join-Path $dest $file
      Copy-Item -LiteralPath $files[$file] -Destination $target -Force
      [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Resolve-Path -LiteralPath $target).Path, "$name/$file") | Out-Null
    }
  } finally { $zip.Dispose() }
} finally { $stream.Dispose() }
$hash = [System.Security.Cryptography.SHA256]::Create()
try {
  Write-Output $zipPath
  Write-Output ([BitConverter]::ToString($hash.ComputeHash([IO.File]::ReadAllBytes($zipPath))).Replace('-', ''))
} finally { $hash.Dispose() }
