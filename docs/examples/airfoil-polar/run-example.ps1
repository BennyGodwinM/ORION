# Runs Example 1 (2D NACA 0012 polar) with ORION and OpenFOAM v2406 in WSL2.
# Usage, in this folder:   .\run-example.ps1 [-Orion C:\path\to\orion.exe] [-OpenFoam Ubuntu:v2406]
param(
    [string]$Orion = "orion",
    [string]$OpenFoam = "Ubuntu:v2406"
)
$ErrorActionPreference = "Stop"
Set-Location -Path $PSScriptRoot
& $Orion --headless sweep.toml --openfoam $OpenFoam
if ($LASTEXITCODE -ne 0) { throw "The sweep did not finish every case (exit code $LASTEXITCODE). See sweep-variants\case-*\run.log." }
& $Orion export-polar --out polar sweep-variants
if ($LASTEXITCODE -ne 0) { throw "export-polar failed (exit code $LASTEXITCODE)." }
Write-Host "Done. Compare polar\polar.csv with expected\polar.csv."
