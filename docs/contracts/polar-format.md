# ORION CFD polar export (ORN-C-005)

ORION sends CFD drag polars to AVIDES (Benny's decision, 2026-12-13). AVIDES does not call
ORION: the engineer runs the cases in ORION, exports the polar, and gives AVIDES the
`[aero_cfd]` table it already reads.

```
orion export-polar <case>... --out <dir>
```

Each `<case>` is a finished ORION case folder, one per angle of attack. A folder with no
`system/controlDict` is treated as a folder of cases (for example a sweep's variants folder) and
each sub-folder that is a case is read.

| Exit | Meaning |
| --- | --- |
| 0 | the files were written (warnings, if any, are on stderr) |
| 1 | a case could not be read; stderr names it and nothing is written |
| 2 | invalid invocation |

stdout lists the file names written, one per line. stderr has warnings and errors.

## How a point is computed

- **Angle of attack and sideslip** come from the case's own freestream, `0/U`
  `internalField uniform (Ux Uy Uz)`: `alpha = atan2(Uz, Ux)`, `beta = asin(Uy / |U|)`, using
  ORION's axes (x downstream, y span, z up; `wizard_state::flow_direction`).
- **Coefficients** are read from the case's `forceCoeffs` output (the newest
  `postProcessing/*/<time>/forceCoeffs.dat` or `coefficient.dat`) with the references of the
  `forceCoeffs` object in `system/controlDict`.
- **Wind axes.** When `dragDir`/`liftDir` are body axes (for example `dragDir (1 0 0)` at
  alpha 5 degrees) the CD and CL are rotated so CD is along the freestream and CL is
  perpendicular to it in the lift-drag plane. A case with sideslip (freestream out of that
  plane) is refused. Cm is the pitching moment as written.
- **Value** is the mean of the last 50 samples (`samples_averaged` says when there were fewer).
- **Converged** is true when there were 50 samples and both CL and CD settled over them: the
  range is within 0.5 % of the mean or within 0.002 (CL) / 0.0002 (CD), whichever is larger.
  This is a coefficient check made at export time, not the solver's residual check.

## Fit

The fit is the one AVIDES uses for its SU2 polar (`acd-tools` `su2::fit_polar`), reproduced so
the numbers mean the same thing on both sides:

- `CL = cl0 + cl_alpha_per_deg * alpha_deg` (least squares),
- `CD = a0 + a1 CL + a2 CL^2` (least squares), reported as `k1 = a2` and
  `cd0 = a0 - a1^2 / (4 a2)`, the minimum drag.

Two points give a polar symmetric about CL = 0. One point, or a fit where CD does not rise with
CL^2 (`k1 <= 0`), gives no fit.

## Files

### `aero_cfd.toml` (what AVIDES reads)

Written only when there is a fit that AVIDES accepts (`0 < cd0 < 1`, `0 < k1 < 2`,
`acd-core` `AeroCfd::validate`). It holds only keys AVIDES's `AeroCfd` knows
(`deny_unknown_fields`):

```toml
[aero_cfd]
cd0 = 0.020000
k1 = 0.050000
cl_alpha_per_deg = 0.100000
source = "ORION v0.1.0 CFD polar, 4 cases, alpha 0.00 to 6.00 deg, 2026-12-13T08:00:00Z"
```

Paste it into the AVIDES project file. It replaces `aero.cd0` and `aero.k1` there. The
coefficients are on ORION's reference area: set the case's reference area (Aref) to the AVIDES
wing reference area, and for a half model halve it.

### `polar.csv`

```
# ORION v0.1.0 (build 1a2b3c4d5e6f), 2026-12-13T08:00:00Z
# OpenFOAM: 11-abc (openfoam_org)
# WSL2 distribution: Ubuntu
# case_inputs_sha256: SHA-256 of each case's 0/, constant/ and system/ files
# SHA-256 of each source file a point was read from: polar.json points[].source_files
case,alpha_deg,beta_deg,speed_mps,CL,CD,Cm,last_iteration,samples_averaged,converged,case_inputs_sha256
```

The `# ` lines are the configuration identity (MIL-03); read the file with `#` as the comment
character (for example pandas `comment="#"`). Then one row per case, sorted by angle of attack.

### `polar.json` (schema `orion-polar` 1.1)

```json
{
  "schema": "orion-polar",
  "schema_version": "1.1",
  "producer": {"tool": "ORION", "version": "0.1.0", "build_id": "1a2b3c4d5e6f",
               "openfoam_version": "11", "openfoam_flavour": "openfoam_org",
               "wsl_distribution": "Ubuntu", "created_utc": "..."},
  "axes": "wind",
  "coefficient_basis": "mean of the last forceCoeffs samples (see samples_averaged)",
  "settle_window": 50,
  "converged": true,
  "references": {"reference_area_m2": 1.0, "reference_length_m": 1.0,
                 "moment_centre_m": [0.25, 0, 0], "rho_inf_kg_m3": 1.225, "speed_mps": 40},
  "points": [{"case": "a0", "alpha_deg": 0, "beta_deg": 0, "speed_mps": 40, "CL": 0, "CD": 0.02,
              "Cm": 0, "last_iteration": 500, "samples_averaged": 50, "converged": true,
              "case_inputs_sha256": "64 hex characters",
              "openfoam_version": "11", "openfoam_flavour": "openfoam_org",
              "source_files": [
                {"covers": "coefficients",
                 "path": "postProcessing/forceCoeffs/0/coefficient.dat", "sha256": "..."},
                {"covers": "references", "path": "system/controlDict", "sha256": "..."},
                {"covers": "freestream", "path": "0/U", "sha256": "..."}]}],
  "fit": {"model": "...", "cd0": 0.02, "k1": 0.05, "cl_alpha_per_deg": 0.1, "cl0": 0.0},
  "warnings": []
}
```

`references` are the first case's; a case with a different reference area, length or moment
centre gets a warning. `openfoam_version` (`v2406`, `11`) is read from the first solver log header that names
one, else `null`. `wsl_distribution` is the one chosen in Settings > OpenFOAM, else `null`.
`case_inputs_sha256` is the SHA-256 of the case's `0/`, `constant/` and `system/` files
(`post_processing::provenance`), so a point can be tied to the exact inputs that made it.
`openfoam_flavour` is `esi` (OpenCFD, `v2406`) or `openfoam_org` (Foundation, `11`), the
names ALDER's orion-to-alder schema uses; `null` with no version. The top-level `converged` is
`true` only when every point settled. `source_files` (ORN-C-011) gives the SHA-256 of each file
a point was read from, by path relative to its case folder, so a number can be traced to the
exact output that produced it. `fit` is `null` when there is none.

Version 1.1 only adds keys to 1.0 (`openfoam_flavour`, `converged`, per-point
`openfoam_version`, `openfoam_flavour` and `source_files`); a 1.0 reader still works.

## Loads CSV provenance (`orion export-loads`)

Both loads files (`<name>.csv` and `<name>-sections.csv`) start with `# ` lines that carry the
same provenance (ORN-C-011): `ORION v<semver> surface loads ...`, `openfoam: v2406 (esi)` (or
`unknown` with no solver log), `converged: true|false|unknown` (the polar's settle check on the
case's forceCoeffs output; `unknown` without one) and one
`source <covers>: <case-relative path> sha256 <hash>` line per file read: the result time's `p`
(and `wallShearStress` when viscous traction is included), the mesh files in
`constant/polyMesh/` and `system/controlDict`.

## Handling marking (MIL-07)

When a case sits in a project's case folder (`<dir>/<name>.case`) and that project has a
handling marking (`<dir>/<name>.marking.json`, set in ORION under History & Trust > Handling
marking), every polar file carries it:

- `polar.csv` and `aero_cfd.toml`: the marking lines first, each after `# ` (the CUI banner,
  the DoDI 5230.24 distribution statement, the DoDD 5230.25 export-control warning, in that
  order), and `# CUI` again as the last line when CUI is set. Readers that skip `#` lines and
  TOML parsers are unaffected.
- `polar.json`: a top-level `"marking"` list holding the same lines.

With no marking set, none of this appears and the files are byte-for-byte as above. Cases from
projects with different distribution statements are refused (exit 1, nothing written); the CUI
banner and the export warning are carried when any case's project has them.

## Not covered yet

- Mach number: ORION's incompressible cases have none. A compressible polar adds it later.
- A spanwise or per-component breakdown (that is ALDER's ORN-C-009).
- A GUI button: the export is command-line only for now.
