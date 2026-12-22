#!/bin/sh
# Runs Example 1 (2D NACA 0012 polar). On Windows use run-example.ps1 instead; this is for a
# Linux shell where `orion` and OpenFOAM v2406 are installed (ORION's Linux build is a
# development build: it works for this headless run but is not a supported platform).
# Usage, in this folder:   ./run-example.sh [path/to/orion] [Ubuntu:v2406]
set -e
cd "$(dirname "$0")"
ORION="${1:-orion}"
OPENFOAM="${2:-Ubuntu:v2406}"
"$ORION" --headless sweep.toml --openfoam "$OPENFOAM"
"$ORION" export-polar --out polar sweep-variants
echo "Done. Compare polar/polar.csv with expected/polar.csv."
