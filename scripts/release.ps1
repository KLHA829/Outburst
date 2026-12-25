# Builds the installer into dist\, with its SHA-256.
#   powershell -ExecutionPolicy Bypass -File scripts\release.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:Path = "$cargo\bin;$env:Path"
if (-not (Test-Path node_modules)) { cmd /c "npm install --no-audit --no-fund" }
node scripts\licenses.js
if ($LASTEXITCODE) { throw 'licenses failed' }

# Keeps the builder's user name and folders out of the exe.
$env:RUSTFLAGS = "--remap-path-prefix=$root=outburst --remap-path-prefix=$cargo=cargo"
$env:CFLAGS = "/d1trimfile:$env:USERPROFILE\"  # the same for C code
# A folder of its own, so a copy running from target\release doesn't lock the DLLs.
$env:CARGO_TARGET_DIR = "$root\target\installer"
cmd /c "npx tauri build 2>&1"
if ($LASTEXITCODE) { throw 'build failed' }

New-Item -ItemType Directory -Force dist | Out-Null
$version = (Get-Content app\tauri.conf.json -Raw -Encoding UTF8 | ConvertFrom-Json).version
$setup = Get-Item "target\installer\release\bundle\nsis\Outburst_${version}_x64-setup.exe"
Copy-Item $setup dist -Force
$hash = (Get-FileHash "dist\$($setup.Name)").Hash.ToLower()
"$hash  $($setup.Name)" | Set-Content "dist\SHA256SUMS.txt" -Encoding ASCII
Write-Host "dist\$($setup.Name)  $hash"
