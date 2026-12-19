$ErrorActionPreference = 'Stop'

if (Test-Path 'C:/msys64/mingw64/bin/gcc.exe') {
    $env:PATH = "C:/msys64/mingw64/bin;$env:PATH"
}

$root = Split-Path -Parent $PSScriptRoot
$source = Join-Path $root 'target/x86_64-pc-windows-gnu/release/disk-write-gui.exe'
$dist = Join-Path $root 'dist'
$dest = Join-Path $dist 'DiskWriteGUI.exe'

Push-Location -LiteralPath $root
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    # Avoid distributing absolute profile paths in Rust panic locations.
    $flags = @('-C', 'link-arg=-static-libgcc', "--remap-path-prefix=$env:USERPROFILE=profile", "--remap-path-prefix=$root=src")
    if ($previousFlags) { $flags += $previousFlags }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    & cargo build --release --locked --target x86_64-pc-windows-gnu --bin disk-write-gui
    $code = $LASTEXITCODE
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    Pop-Location
}

if ($code -ne 0) { exit $code }
if (-not (Test-Path -LiteralPath $source)) { throw "Build output not found: $source" }

New-Item -ItemType Directory -Force -Path $dist | Out-Null
Copy-Item -LiteralPath $source -Destination $dest -Force

$item = Get-Item -LiteralPath $dest
$hash = [System.BitConverter]::ToString([System.Security.Cryptography.SHA256]::Create().ComputeHash([System.IO.File]::ReadAllBytes($dest))).Replace('-', '')
Write-Host "exe=$dest"
Write-Host "size=$($item.Length) bytes"
Write-Host "sha256=$hash"
