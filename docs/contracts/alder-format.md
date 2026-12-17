# ORION to ALDER aero exchange (ORN-C-008)

ORION hands a finished case's forces and coefficients to ALDER in the `orion-to-alder` exchange
(schema 0.1, `ALDER/contracts/orion-to-alder/schema.json`). ALDER does not call ORION: the
engineer exports the file and gives it to `alder import orion`.

```
orion export-alder <case> --out <file.toml> [--time latest] [--surface NAME]
                   [--patches a,b] [--axis y] [--sections 20] [--label NAME]
```

`<case>` is a finished ORION case folder. `--time` accepts only `latest`. `--surface` is the ALDER
surface name the sectional loads are filed under (the importer matches it to a surface of the
contract; default: the patch names joined with `+`). `--patches`, `--axis`, `--sections` and
`--label` are the `export-loads` options below.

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

- **sectional_loads:** one entry (ORN-C-009, ADV-27, MIL-11), cut from the latest time's surface
  pressure as `export-loads` does (below): `surface`; `eta`, the strip centres as a fraction of
  the extent of the patches' face centres along the axis (0 at the smallest coordinate, so a
  half-span model runs root to tip; a full-span model runs tip to tip); `normal_force_per_span_n_m`,
  the force along `liftDir` per metre of strip width; `moment_per_span_nm_m`, the moment about the
  pitch axis per metre of width about each strip's quarter-chord point (`axis_frac_chord` 0.25;
  the chord is estimated as the strip's extent of face centres along `dragDir`);
  `integrated_normal_force_n`, Σ strip force along `liftDir`; `integration_tolerance`, its
  relative difference from the lift of the same patches in the forces output (pressure only when
  the face loads are pressure only; 0 when a patch has no forces object). The strips add up to
  the surface total by construction. Provenance adds the SHA-256 of `<time>/p` (and of
  `<time>/wallShearStress` when used).

## Surface and sectional loads for a structural tool (ADV-27, MIL-11)

```
orion export-loads <case> --out <loads.csv> [--patches a,b] [--axis y] [--sections 20] [--label NAME]
```

Writes `loads.csv` (one row per wall face) and `loads-sections.csv` next to it (`<stem>-sections.csv`),
atomically; stdout gets the two file names. Exit codes as above.

- Face force on the body: `(p - pRef) * rho * A * n`, `n` the unit normal out of the fluid (into
  the body), as the `forces` function object computes it; `rho` is `rhoInf` for a kinematic
  pressure, 1 for pascals; `pRef` from the forces object (default 0). The face pressure is the
  owner cell's value. When the latest time directory holds a `wallShearStress` field (ASCII;
  `simpleFoam -postProcess -func wallShearStress -latestTime`) the viscous traction
  `-wallShearStress * rho * A` is added; otherwise the loads are pressure only and the header says
  so.
- `loads.csv` columns: `face,patch,x,y,z,ax,ay,az,p,fx,fy,fz` (face centre in m, area vector in
  m2, `p` in Pa, force in N). `#` header lines give the load-case label (`--label`, default the
  case folder name), result time, patches, the flight condition (`rhoInf`, `magUInf`, angle of
  attack from `0/U`), the reference values and directions, the axes (the case frame, i.e. the
  mesh's own x, y, z), and the total force, which is the sum of the rows.
- `loads-sections.csv`: `--sections` (default 20) equal strips along `--axis` (default `y`, the
  span axis; `x` or `z` for a body axis) between the smallest and largest face-centre coordinate.
  Columns `section,axis_min_m,axis_max_m,station_m,width_m,faces,fx,fy,fz,mx,my,mz,normal_force_per_m,chord_m`:
  strip force, moment about `CofR`, and `n'`, the force along `liftDir` per metre of width. The
  strip width is the nominal `(max - min) / N`; face centres stop half a face short of the true
  edge, so `n'` is slightly biased in the two end strips. Header lines repeat the label and flight
  condition and give the total force and the sum of the sections.

## Checked against ALDER

The output validates against `contracts/orion-to-alder/schema.json` and `alder import orion`
accepts it (checked on a real OpenFOAM v2406 pitzDaily run, `--surface wing` against ALDER's
`light_twin_far23` contract). The importer maps only `n'` (as `cl_c_over_cref`); it does not map
the moment distribution, and it doubles the half-span integral to compare with
`integrated_normal_force_n`, so a half-span model's export draws a "does not match" note.

## Checked on a real wing (MIL-11)

A finite NACA 0012 wing (chord 1 m, half-span 2 m, 5 degrees incidence, symmetry plane at the
root, 111k cells, Re 1e6, simpleFoam kEpsilon with wall functions, OpenFOAM v2406) with a
`forces` object on the `wing` patch: 20 spanwise strips along y sum to 39.2081 N of lift and
5.3587 N of drag, which differ from the `forces` output (pressure plus viscous) by 1.1e-5 % and
5.0e-6 % (limit 0.5 %). Without a `wallShearStress` field the pressure-only lift (39.2439 N)
differs from the total lift by 0.09 %. Opt-in test:
`ORION_REAL_WING_CASE=<case> cargo test -p post-processing --test real_surface_loads -- --ignored`.

## Not covered yet

- Strips are cut by face centre, not by clipping faces at strip edges.
- `mach`, `cs`, `cm_roll`, `cm_yaw`.
- Forces and coefficients are read at their latest rows; they match in time when both objects
  write every step or at the end time (ORION's default), which is not checked.
- A GUI button: the export is command-line only for now.
