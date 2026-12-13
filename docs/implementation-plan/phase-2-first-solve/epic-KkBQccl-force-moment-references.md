# Epic KkBQccl: Force & Moment References — Moment Centre, Density, Axes

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-23
**Dependencies:** Epic OD4mavv (Case Setup Wizard — the Boundary Conditions and Review steps this epic extends), Epic cWg5k62 (Geometry, Mesh & Run Depth — the `forceCoeffs1` function object and the live Cl/Cd/Cm plot), Epic QS1WSmb (Results Depth — the per-patch `forces` function objects and the Force Breakdown table)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-22
**Plan branch:** docs/add-force-moment-references
**Source:** Issue #39

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass with the design skills installed at that time for the "Monitor forces and moments" group on the Case Setup Wizard's Boundary Conditions step (S-03: the checkbox, the moment-centre X/Y/Z, freestream density, reference length and area, drag and lift direction fields with their units, the derived pitch axis read-out, and inline errors), its Review-step summary, and the Force Breakdown table's new Drag / Lift / Pitching moment columns and its monitoring-off empty state (S-05).

---

## Description

Every force and moment ORION reports today rests on values the user never chose: the
moment centre is fixed at (0 0 0) (`dict_writer::MOMENT_CENTRE`), `rhoInf` is 1, drag is +x, lift
+y, pitch +z (`DRAG_DIR`, `LIFT_DIR`, `PITCH_AXIS`, `KINEMATIC_RHO_INF` in
`crates/case-writer/src/dict_writer.rs`), and the reference length and area are taken in metres
even in a millimetre project. These are silent defaults for physical parameters, which the
project's numerical rules forbid (issue #39). Worse, OpenFOAM v2406 ignores a `pitchAxis` entry
and uses lift × drag (= −z for the current axes), so the live Cm already has the opposite sign on
v2406 from the Review step's declaration and from OpenFOAM 11 (issue #63).

This epic makes force and moment monitoring an explicit Case Setup choice (PHY-20, PST-08). It is
off by default, so the minimal walkthrough (ConOps S1 step 8) still reaches "Solve" with only inlet
velocity and turbulence intensity. When the user switches it on, the wizard requires, validates,
and writes:
- the moment centre, entered in the project's length unit and written as `CofR` in metres;
- the freestream density as `rho rhoInf; rhoInf <ρ>;`, so incompressible forces are in N;
- the reference length and area, entered in the project unit and its square and written as SI
  `lRef` and `Aref`, with `magUInf` equal to the inlet speed;
- unit-length drag and lift directions, with the pitch axis derived as lift × drag so v2406 and
  OpenFOAM 11 agree.

Post-Processing then reports the following about that centre and along those axes:
- moments, with forces and coefficient files written to at least 12 significant digits;
- Drag, Lift and Pitching-moment columns;
- an explicit empty state when monitoring was off.

**Fixes issue #63** (TOR-03-PgMEjaV): the Cm sign on v2406.

**Supersede follow-up (CR-uPCg8Rh):** TOR-05-2qbyXRx was superseded by TOR-05-vVxfHwY. The 22
citations of the old ID (`tor-lifecycle sweep TOR-05-2qbyXRx`) are retargeted to the successor in
this epic:
- `crates/post-processing/src/forces_reader.rs` (10)
- `crates/app/src/screens/post_processing.rs` (7)
- `crates/app/src/gui/tests.rs` (1)
- `crates/case-writer/src/dict_writer.rs` (1)
- `crates/case-writer/src/forces_function_object.rs` (1)
- `crates/post-processing/src/case_loader.rs` (1)
- `docs/design-notes.md` (1)

That test must arrange a run solved with monitoring on.

**OpenFOAM facts this epic builds on** (read from the installed sources:
`/usr/lib/openfoam/openfoam2406/src/functionObjects/forces/*` and
`/opt/openfoam11/src/functionObjects/forces/*`):
- **Frame:**
  - v2406's `forceCoeffs` builds its frame as `cartesian(CofR, e3 = liftDir, e1 = dragDir)` and
    reports pitch = e2 = lift × drag, ignoring `pitchAxis`.
  - OpenFOAM 11 reads `liftDir`, `dragDir`, and `pitchAxis` independently.
  - The app therefore always writes `pitchAxis` = lift × drag.
- **Precision:** both versions write function-object files at `IOstream` precision, which
  `controlDict` `writePrecision` sets (default 6); v2406 also accepts a per-object
  `writePrecision`. TOR-05-V23A6L9 and TOR-05-OmeMQqU need at least 12 digits.
- **Density:**
  - With `rho rhoInf`, both versions scale the kinematic pressure by `rhoInf` (forces in N).
  - `forceCoeffs` uses `rhoInf` for the dynamic pressure.
  - `forces_reader` currently labels `rhoInf == 1` as "per unit density". TOR-05-OmeMQqU
    requires N / N·m for every density the user entered, including exactly 1, so the units must
    come from the case's own monitoring settings, not from that heuristic.
- **The app never recomputes the moment transfer.** Moments are OpenFOAM's `forces` output about
  `CofR`; Drag / Lift / Pitching moment are dot products of those vectors with the case's own
  axes.

**Real-solver validation (not the stub backend).** Use the wing box reference case
(`docs/requirements/fixtures/wing-box.md`) meshed and solved on OpenFOAM v2406 and on OpenFOAM 11:
- **TOR-05-V23A6L9:** two runs with centres (0, 0, 0) and (0.25, 0, 0.05) m (wing box in
  metres). Check M' = M − r × F and Cm within the stated magnitude bounds, using 12-digit output.
- **TOR-03-PgMEjaV / issue #63:** the same case on both versions reports pitch axis (0 1 0) and
  the same Cm sign and value.
- **TOR-05-OmeMQqU:** two runs at 1.225 and exactly 1 kg/m³. Forces and moments scale by 1.225
  within 1e-9 of their magnitude, and both are labelled N / N·m.

Each version's run uses its own dialect (`simpleFoam` / `foamRun -solver incompressibleFluid`).
Use a scratch folder outside `%TEMP%\orion-case`. Running OpenFOAM 11 from inside the app
needs Epic 5VCJdAl (Settings > OpenFOAM). Until that lands, the OpenFOAM 11 runs execute the
app-written case by hand in WSL `Ubuntu` (`/opt/openfoam11/etc/bashrc`). That is the same case
files, only the launch differs.

**Coordination:**
- Epic 5VCJdAl also touches the run path and error banners.
- Epic wrFr73e touches `crates/meshing/src/case_writer.rs` and the Mesh Workspace, not the case
  writer's function objects.
- Rebase onto `develop` often.

## Requirements Anchors

> The TOR requirement IDs listed below are the acceptance criteria and verification baseline for
> this epic. Each ID maps to a Gherkin scenario in the referenced feature file, which is the only
> place its title and text live.
> `/peak-workflow:start-epic` reads each TOR's Given/When/Then to drive implementation and tests.
> `/peak-workflow:wrapup-epic` independently verifies each TOR's Given/When/Then is satisfied.

| TOR ID | Feature File |
|--------|--------------|
| TOR-03-U7VCOFp | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-N4s1gMg | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-Wd0rSt2 | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-vR41Xtr | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-M4puXO2 | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-CalFuzr | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-PgMEjaV | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-hwXMIep | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-96e74mF | `docs/requirements/03-case-setup.feature.md` |
| TOR-05-vVxfHwY | `docs/requirements/05-post-processing.feature.md` |
| TOR-05-V23A6L9 | `docs/requirements/05-post-processing.feature.md` |
| TOR-05-iCIHWPF | `docs/requirements/05-post-processing.feature.md` |
| TOR-05-38fDxPS | `docs/requirements/05-post-processing.feature.md` |
| TOR-05-OmeMQqU | `docs/requirements/05-post-processing.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-03 Case Setup Wizard | `docs/product-vision-planning/ux/wireframes/S-03-case-setup-wizard.html` | extends — "Monitor forces and moments" group on Boundary Conditions (fields, units, derived pitch axis, inline errors), Review-step summary |
| S-05 Post-Processing | `docs/product-vision-planning/ux/wireframes/S-05-post-processing.html` | extends — Force Breakdown Drag / Lift / Pitching moment columns, N / N·m units, monitoring-off empty state |

## Key Components

### Case writing (`crates/case-writer/`)
- `src/wizard_state.rs`: new monitoring toggle and fields, all validated with no prefill and
  errors naming the problem and the unit:
  - moment centre X/Y/Z in the project unit;
  - freestream density, > 0;
  - reference length and area in the project unit and its square, replacing today's metre-only
    `reference_length_text` / `reference_area_text` and the chord prefill;
  - drag and lift directions: length ≥ 1e-9, unit vectors with |d̂·l̂| ≤ 1e-6.

  The fields join the change-history `HISTORY_FIELDS` and project persistence. The project unit
  reaches the wizard from the project (`crates/app/src/project.rs` `Units` →
  `meshing::case_writer::LengthUnit`, the same single conversion as #38).
- `src/dict_writer.rs`:
  - Remove `MOMENT_CENTRE`, `DRAG_DIR`, `LIFT_DIR`, `PITCH_AXIS` and `KINEMATIC_RHO_INF`.
  - `force_coeffs_config` and `append_force_coeffs_function_object` write `CofR` (m), `rho rhoInf`
    with the user's `rhoInf`, `lRef` / `Aref` (SI), `magUInf` (the inlet speed), unit `dragDir` and
    `liftDir`, and `pitchAxis` = lift × drag.
  - Set `writePrecision` ≥ 12 for the force function objects (per-object on v2406 and
    `controlDict` precision for OpenFOAM 11; verify which the case needs on both).
  - With monitoring off, write no `forces` or `forceCoeffs` object.
- `src/forces_function_object.rs`: per-patch `forces` objects take `CofR` and `rhoInf` from the
  wizard instead of `(0 0 0)` and `1`.

### Post-processing (`crates/post-processing/`)
- `src/forces_reader.rs`:
  - Units come from the case's monitoring settings (N / N·m for any entered density, including
    1). This replaces the `Some(1.0) => PerUnitDensity` heuristic.
  - Read the drag/lift/pitch axes from the case.
  - Compute Drag = F·d̂, Lift = F·l̂, Pitching moment = M·p̂.
  - Report "monitoring off" when the case has no forces objects, as distinct from a broken case.
- `src/case_loader.rs`: retarget the TOR citation and carry the monitoring state.

### App (`crates/app/`)
- `src/screens/case_setup_wizard.rs`:
  - The "Monitor forces and moments" group on the Boundary Conditions step: checkbox, fields with
    units, derived pitch-axis read-out, focus to the first invalid field.
  - The Review-step lines ("Force and moment monitoring: off", or the values with units), replacing
    today's fixed "drag +x, lift +y, pitch axis +z, moment centre (0, 0, 0)" text.
  - Selectables go through `crate::widgets::selectable` (`clippy.toml`).
- `src/screens/post_processing.rs`: the Force Breakdown Drag / Lift / Pitching moment columns, the
  moment-centre caption from the case, and the monitoring-off empty state text from
  TOR-05-38fDxPS.
- `src/screens/run_monitoring.rs`: the live Cl/Cd/Cm plot (TOR-04-PAzJ5Rl) reads v2406's `CmPitch`
  and OpenFOAM 11's `Cm` column consistently. Check, do not assume.
- `src/gui/tests.rs`: retarget the TOR-05-2qbyXRx test to TOR-05-vVxfHwY with monitoring on, and
  add `egui` tests for the new fields, errors, focus, and empty state.
- `src/project_state.rs`: persist the new wizard fields (owned with the persistence work; keep the
  hunk small).

### Docs
- `docs/design-notes.md`: retarget the TOR-05-2qbyXRx citation, and note the pitch-axis and
  precision decisions.
