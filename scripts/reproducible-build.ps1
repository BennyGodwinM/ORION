# VER-19: reproducible build recipe for Windows (MSVC). scripts/reproducible-build.sh is the Linux twin.
# Usage: pwsh scripts/reproducible-build.ps1 [-Exe target\release\orion.exe] [-CargoArgs ...]
# Prints the SHA-256 of the built executable.
param(
  [string[]]$CargoArgs = @('--release', '-p', 'app', '--bin', 'orion'),
  [string]$Exe = 'target\release\orion.exe'
)
$ErrorActionPreference = 'Stop'
$src = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $src
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
$sysroot = (rustc --print sysroot).Trim()
# Build id and timestamps come from the commit, never from the machine or clock.
if (-not $env:ORION_BUILD_ID) { $env:ORION_BUILD_ID = (git rev-parse HEAD).Trim() }
if (-not $env:SOURCE_DATE_EPOCH) { $env:SOURCE_DATE_EPOCH = (git log -1 --format=%ct).Trim() }
$env:CARGO_INCREMENTAL = '0'
# /Brepro: deterministic PE timestamp and PDB GUID. /PDBALTPATH: no build-directory path in the PE.
$env:RUSTFLAGS = "--remap-path-prefix=$src=/orion --remap-path-prefix=$cargoHome=/cargo " +
  "--remap-path-prefix=$rustupHome=/rustup --remap-path-prefix=$sysroot=/rust-sysroot " +
  "-C link-arg=/Brepro -C link-arg=/PDBALTPATH:%_PDB%"
[Console]::Error.WriteLine("reproducible build: src=$src ORION_BUILD_ID=$($env:ORION_BUILD_ID)")
cargo build --locked @CargoArgs
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
(Get-FileHash -Algorithm SHA256 $Exe).Hash.ToLower()
