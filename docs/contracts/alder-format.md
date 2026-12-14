# ORION to ALDER aero exchange (ORN-C-008)

ORION hands a finished case's forces and coefficients to ALDER in the `orion-to-alder` exchange
(schema 0.1, `ALDER/contracts/orion-to-alder/schema.json`). ALDER does not call ORION: the
engineer exports the file and gives it to `alder import orion`.

```
orion export-alder <case> --out <file.toml> [--time latest]
```

`<case>` is a finished ORION case folder. `--time` accepts only `latest`.

| Exit | Meaning |
| --- | --- |
| 0 | the file was written; stdout is its name |
| 1 | a needed value is missing or unreadable; stderr names it and the next action; nothing is written |
| 2 | invalid invocation |

The file is written atomically.

## What is read, and from where

- **Producer:** `tool = "ORION"`, `tool_version` is the ORION semver, `openfoam_version` and
  `openfoam_flavour` (`esi` for `v2406`, `openfoam_org` for `11`) come from the first solver log
  (`log.*`) header that names a version.
- **Case:** folder name, `application` from `system/controlDict`, `cell_count` from the mesh
  `owner` header when present, `alpha_deg` from the `0/U` freestream when it is uniform,
  `result_time` is the last `forceCoeffs` row's time.
- **converged:** true when the last 50 `forceCoeffs` samples settled (the `export-polar` rule:
  CL and CD within 0.5 % of the mean, or within 0.002 / 0.0002). A run with fewer than 50 samples
  is `false`. This is a coefficient check, not the solver's residual check.
- **Frame and reference:** `liftDir`, `dragDir`, `pitchAxis` (lift x drag when absent), `CofR`,
  `Aref`, `lRef`, `magUInf` and `rhoInf` from the case's `forceCoeffs` function object. A
  `forceCoeffs` object without `rhoInf` is refused, and so are forces objects whose `CofR`
  differs from it.
- **Forces:** one entry per `<patch>_forces` object (pressure and viscous force and moment, N and
  N m about `CofR`) plus `__total__`, the sum of the patches. Cases whose forces are per unit
  density (older `rhoInf 1` cases) are refused. Forces are the latest rows each patch's output
  has (OpenFOAM 11 `forces.dat`, v2406 `force.dat` and `moment.dat`).
- **Coefficients:** the last row of `forceCoeffs.dat` or `coefficient.dat`: `cl`, `cd`,
  `cm_pitch`.
- **provenance:** one `computed` entry per source file with its path relative to the case and
  `source_file_sha256`: each forces `.dat` (and `moment.dat`), the coefficients file, and
  `system/controlDict` (reference and frame).

`sectional_loads` are not written (ORN-C-009, ORION ADV-27 not built).

## Checked against ALDER

The output validates against `contracts/orion-to-alder/schema.json` and deserializes in ALDER's
importer. `alder import orion` currently stops after that with "the export has no
sectional_loads": ALDER maps only sectional loads into a contract today, and refuses ALDER's own
`coefficients_only` example the same way.

## Not covered yet

- Sectional loads (ORN-C-009).
- `mach`, `cs`, `cm_roll`, `cm_yaw`.
- Forces and coefficients are read at their latest rows; they match in time when both objects
  write every step or at the end time (ORION's default), which is not checked.
- A GUI button: the export is command-line only for now.
