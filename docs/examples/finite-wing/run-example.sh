#!/bin/sh
# Runs Example 3 (finite wing with sectional loads). On Windows use run-example.ps1 instead; this
# is for a Linux shell where `orion` and OpenFOAM v2406 are installed (ORION's Linux build is a
# development build: it works for this headless run but is not a supported platform).
# Usage, in this folder:   ./run-example.sh [path/to/orion] [Ubuntu:v2406]
set -e
cd "$(dirname "$0")"
ORION="${1:-orion}"
OPENFOAM="${2:-Ubuntu:v2406}"
"$ORION" --headless sweep.toml --openfoam "$OPENFOAM"
"$ORION" export-polar --out polar sweep-variants
mkdir -p loads
for n in 1 2 3; do
  case $n in 1) alpha=0;; 2) alpha=4;; 3) alpha=8;; esac
  "$ORION" export-loads "sweep-variants/case-000$n" --out "loads/wing-alpha$alpha-loads.csv" \
    --patches wing_wall --axis y --sections 20 --label "alpha $alpha deg"
done
echo "Done. Compare polar/polar.csv and loads/*-sections.csv with the files in expected/."
