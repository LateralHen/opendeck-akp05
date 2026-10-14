# Build del plugin per Windows (MSVC) e creazione della cartella .sdPlugin + zip da installare in OpenDeck
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$id = 'com.lateralhen.plugins.opendeck-akp05.sdPlugin'

cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build fallito" }

$out = Join-Path 'build' $id
if (Test-Path 'build') { Remove-Item 'build' -Recurse -Force }
New-Item -ItemType Directory -Force $out | Out-Null

Copy-Item -Recurse 'assets' $out
Copy-Item 'manifest.json' $out
Copy-Item 'target\release\opendeck-akp05.exe' (Join-Path $out 'opendeck-akp05-win.exe')

Compress-Archive -Path $out -DestinationPath 'build\opendeck-akp05.plugin.zip' -Force
Write-Host "Pronto: build\opendeck-akp05.plugin.zip"
