# Runs Example 3 (finite wing with sectional loads) with ORION and OpenFOAM v2406 in WSL2.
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
New-Item -ItemType Directory -Force -Path loads | Out-Null
$cases = @(@(1, 0), @(2, 4), @(3, 8))
foreach ($c in $cases) {
    $n = $c[0]; $alpha = $c[1]
    & $Orion export-loads ("sweep-variants\case-000{0}" -f $n) --out ("loads\wing-alpha{0}-loads.csv" -f $alpha) --patches wing_wall --axis y --sections 20 --label ("alpha {0} deg" -f $alpha)
    if ($LASTEXITCODE -ne 0) { throw "export-loads failed for case $n (exit code $LASTEXITCODE)." }
}
Write-Host "Done. Compare polar\polar.csv and loads\*-sections.csv with the files in expected\."
