# ORION cross-project contracts

What ORION needs from, and provides to, Benny's other tools (AVIDES, ALDER, and any script that drives ORION).
This file is read by the session that manages contracts and requirements across the tools.

- **Source of truth:** [`contracts.yaml`](contracts.yaml) (same content, machine-readable). This page is regenerated from it.
- **Scope rule:** ORION never edits another repository. Anything ORION needs from another tool is listed as **needs**, for that tool's own sessions to act on.
- **Updated:** 2026-12-19, refreshed nightly, midnight US Pacific.
- **Priority** is for ORION's own progress: P0 blocks ORION's current phase, P1 next, P2 later.
- **Sources checked:** ORION develop @ 5569674; AVIDES main @ df4ee5d (read-only); ALDER main @ 08a2b0c (read-only); interface-contracts not readable from ORION sessions (see ORN-C-012).

## Summary

| ID | Title | Direction | Counterpart | Status | Priority |
|---|---|---|---|---|---|
| [ORN-C-001](#orn-c-001) | Import AVIDES geometry as STL (model.stl from its OpenVSP step) | needs | AVIDES | open | P1 |
| [ORN-C-002](#orn-c-002) | AVIDES states the length unit and axis convention of exported geometry | needs | AVIDES | open | P1 |
| [ORN-C-003](#orn-c-003) | Import AVIDES geometry as STEP (model.stp) | needs | AVIDES | open | P1 |
| [ORN-C-004](#orn-c-004) | AVIDES provides reference values and flight condition per design point | needs | AVIDES | open | P1 |
| [ORN-C-006](#orn-c-006) | ORION headless command line for other tools to drive | provides | any | **complete** ✅ | P1 |
| [ORN-C-008](#orn-c-008) | ORION writes the ALDER aero exchange file (forces and coefficients) | provides | ALDER | **complete** ✅ | P1 |
| [ORN-C-010](#orn-c-010) | ALDER accepts producer.tool "ORION" (schema still says const "StokesFOAM") | needs | ALDER | **complete** ✅ | P1 |
| [ORN-C-011](#orn-c-011) | Every exchange file carries provenance (tool, version, OpenFOAM flavour/version, hashes) | provides | any | **complete** ✅ | P1 |
| [ORN-C-013](#orn-c-013) | ORION reads a design-point file (unit, axes, reference values, flight condition) | provides | any | **complete** ✅ | P1 |
| [ORN-C-005](#orn-c-005) | ORION sends CFD polars to AVIDES (aero_cfd.toml, plus polar.csv/polar.json) | provides | AVIDES | **complete** ✅ | P2 |
| [ORN-C-007](#orn-c-007) | ORION exports a portable OpenFOAM case (system/, constant/, 0/, Allrun) | provides | any | **complete** ✅ | P2 |
| [ORN-C-009](#orn-c-009) | ORION exports spanwise sectional loads for ALDER | provides | ALDER | **complete** ✅ | P2 |
| [ORN-C-012](#orn-c-012) | Shared schemas readable from ORION sessions | needs | any | **complete** ✅ | P2 |

## Contracts

### ORN-C-001

**Import AVIDES geometry as STL (model.stl from its OpenVSP step)**

- Direction: needs (AVIDES → ORION)
- Status: open  ·  Priority: P1
- Why: AVIDES sizes the aircraft and its OpenVSP tool writes model.stl; ORION's first job is geometry import, so this is the shortest path from an AVIDES design to a CFD case. ORION's STL reader exists (crates/geometry/src/stl.rs) but has not been checked against a real AVIDES export, so it is not marked complete.
- Done when: An AVIDES model.stl opens in ORION with the triangle count of the file and a bounding box matching the AVIDES geometry in metres.
- Evidence: `AVIDES/crates/acd-tools/src/tools/openvsp.rs`, `crates/geometry/src/stl.rs`
- ORION requirements: GEO-01

### ORN-C-002

**AVIDES states the length unit and axis convention of exported geometry**

- Direction: needs (AVIDES → ORION)
- Status: open  ·  Priority: P1
- Why: STL carries no units or axes. ORION meshes in metres and sets lift/drag directions from the model axes, so a wrong guess silently scales or rotates every force. A unit and axis statement (sidecar file or manifest next to model.stl/model.stp) removes the guess. Benny decided (2026-12-19) that ORION assumes no default frame for AVIDES geometry: it uses the unit and axes only when a file states them, and otherwise asks the user to check. ORION's side is done (ORN-C-013: it reads `<stem>.design-point.json` next to the geometry and turns the mesh into its axes); this stays open until AVIDES writes the file.
- Done when: Each AVIDES geometry export names its length unit and +x/+y/+z directions in a machine-readable file ORION can read (format: docs/contracts/design-point-format.md, `geometry` block).
- Evidence: `AVIDES/crates/acd-tools/src/tools/openvsp.rs`, `crates/case-writer/src/units.rs`, `crates/case-writer/src/design_point.rs`, `docs/contracts/design-point-format.md`
- ORION requirements: GEO-01, GEO-02, PHY-16

### ORN-C-003

**Import AVIDES geometry as STEP (model.stp)**

- Direction: needs (AVIDES → ORION)
- Status: open  ·  Priority: P1
- Why: STEP keeps exact surfaces and named parts (wing, fuselage, tail), which ORION needs to name patches and tessellate at the user's tolerance. ORION's side is done: STEP import (GEO-02, PR 512) runs OpenCASCADE in the orion-step helper, which now reports each solid (else shell) with the name the file gives it, and ORION makes one wall patch per body (checked with a real OpenCASCADE-written STEP whose solids are named ACD_Wing, ACD_Fuselage, ACD_HTail). It stays open only because no real AVIDES/OpenVSP model.stp has been opened yet (OpenVSP cannot be installed in ORION's cloud sessions, and AVIDES's OpenVSP hook is itself unexecuted), so whether OpenVSP names its bodies is unconfirmed.
- Done when: An AVIDES model.stp opens in ORION with one patch per OpenVSP component.
- Evidence: `AVIDES/crates/acd-tools/src/tools/openvsp.rs`, `crates/step-import/cpp/step_shim.cpp`, `crates/app/src/screens/geometry_workspace.rs`, `crates/app/tests/step_import_real.rs`
- ORION requirements: GEO-02

### ORN-C-004

**AVIDES provides reference values and flight condition per design point**

- Direction: needs (AVIDES → ORION)
- Status: open  ·  Priority: P1
- Why: ORION's force coefficients need Sref, reference chord, span, moment reference point, speed, density, Mach and angle of attack (case-writer ForceReferences). AVIDES already computes these for its sizing point; taking them from a file avoids retyping numbers and keeps CFD coefficients on the same reference as the sizing. ORION's side is done (ORN-C-013: Case Setup > Import design point fills these fields, lists the file key each value came from and keeps it in the change history). AVIDES has no export holding them yet (its solution.json, avides-solution/1, carries only the wing area), so this stays open until AVIDES writes the file.
- Done when: An AVIDES export (JSON or TOML, SI units) holds these values; ORION fills its reference and inflow fields from it and shows where each value came from (format: docs/contracts/design-point-format.md, `reference` and `flight_condition` blocks).
- Evidence: `crates/case-writer/src/wizard_state.rs`, `crates/case-writer/src/design_point.rs`, `docs/contracts/design-point-format.md`, `AVIDES/schemas/solution.schema.json`
- ORION requirements: PHY-16, PHY-22, PRJ-09

### ORN-C-005

**ORION sends CFD polars to AVIDES (aero_cfd.toml, plus polar.csv/polar.json)**

- Direction: provides (ORION → AVIDES)
- Status: complete  ·  Priority: P2
- Why: AVIDES sizes from a drag polar and its roadmap item #202 plans OpenFOAM RANS beside SU2. Benny decided on 2026-12-13 that ORION sends the polar to AVIDES (AVIDES does not drive ORION), so ORION writes the `[aero_cfd]` table AVIDES already reads (cd0, k1, cl_alpha_per_deg, source) using AVIDES's own fit, plus the full polar. P2 because ORION is primarily a standalone app (Benny, 2026-12-13).
- Done when: `orion export-polar <cases> --out <dir>` writes aero_cfd.toml with only the keys of AVIDES's AeroCfd (deny_unknown_fields) and within its validate() range, and polar.csv / polar.json (schema orion-polar 1.0) with alpha, CL, CD, Cm, converged flag, ORION and OpenFOAM versions. Format: docs/contracts/polar-format.md. Checked against a real OpenFOAM 11 five-angle airfoil polar; not yet loaded by AVIDES itself.
- Evidence: `AVIDES/crates/acd-core/src/aero_cfd.rs`, `AVIDES/crates/acd-tools/src/tools/su2.rs`, `crates/run-control/src/polar.rs`, `docs/contracts/polar-format.md`
- ORION requirements: INT-13, PRJ-04, ADV-23

### ORN-C-006

**ORION headless command line for other tools to drive**

- Direction: provides (ORION → any)
- Status: complete  ·  Priority: P1
- Why: Lets AVIDES or any script run ORION cases without the GUI, with a stable exit-code and stdout contract, instead of each tool learning OpenFOAM itself.
- Done when: `orion run-script <sweep> --headless`: exit 0 all cases ran, 1 any case failed, 2 invalid invocation; stdout holds only result lines, stderr diagnostics; `orion --version` prints `orion v<semver>`.
- Evidence: `crates/app/src/cli.rs`
- ORION requirements: INT-02, INT-03

### ORN-C-007

**ORION exports a portable OpenFOAM case (system/, constant/, 0/, Allrun)**

- Direction: provides (ORION → any)
- Status: complete  ·  Priority: P2
- Why: A tool that runs OpenFOAM itself (AVIDES #202) can start from a case ORION set up and meshed, so setup is done once.
- Done when: The export runs with ./Allrun from a plain WSL terminal on another machine.
- Evidence: `crates/app/src/case_export.rs`
- ORION requirements: PRJ-07, INT-06

### ORN-C-008

**ORION writes the ALDER aero exchange file (forces and coefficients)**

- Direction: provides (ORION → ALDER)
- Status: complete  ·  Priority: P1
- Why: ALDER already ships an importer for this file (schema stokesfoam-to-alder v0.1) but ORION has no exporter, so the importer has no real input. ORION already reads every value the schema asks for (post-processing forces_reader, run-control force_coeffs).
- Done when: `orion` writes a file that validates against orion-to-alder schema.json v0.1 and `alder import orion` accepts, with provenance SHA-256 of each source .dat file.
- Evidence: `ALDER/contracts/orion-to-alder/schema.json`, `crates/run-control/src/alder_export.rs`, `docs/contracts/alder-format.md`
- ORION requirements: INT-13, ADV-27

### ORN-C-009

**ORION exports spanwise sectional loads for ALDER**

- Direction: provides (ORION → ALDER)
- Status: complete  ·  Priority: P2
- Why: ALDER's spanwise load distribution needs it (schema field sectional_loads, marked PLANNED). It is ORION's ADV-27, a later phase, so P2 for ORION now.
- Done when: Integrated sectional force matches the CFD surface force within 0.5 percent.
- Evidence: `ALDER/contracts/orion-to-alder/schema.json`, `crates/post-processing/src/surface_loads.rs`, `crates/run-control/src/case_loads.rs`, `crates/post-processing/tests/real_surface_loads.rs`, `docs/contracts/alder-format.md`
- ORION requirements: ADV-27

### ORN-C-010

**ALDER accepts producer.tool "ORION" (schema still says const "StokesFOAM")**

- Direction: needs (ALDER → ORION)
- Status: complete  ·  Priority: P1
- Why: StokesFOAM was renamed ORION (PR 224). The schema fixes producer.tool to "StokesFOAM", so ORION would have to write its old name to pass validation. ORION will not edit ALDER; ALDER should accept "ORION" (keeping "StokesFOAM" for old files) and may rename the schema/command to orion-to-alder.
- Done when: A file with producer.tool = "ORION" validates and imports.
- Evidence: `ALDER/contracts/orion-to-alder/schema.json`, `ALDER/crates/alder-core/src/import/orion.rs`
- ORION requirements: none

### ORN-C-011

**Every exchange file carries provenance (tool, version, OpenFOAM flavour/version, hashes)**

- Direction: provides (ORION → any)
- Status: complete  ·  Priority: P1
- Why: Downstream tools (ALDER flags unconverged or estimated data) must know which ORION and OpenFOAM produced a number and whether ORION judged it converged. One rule for all ORION exports avoids each format inventing its own.
- Done when: Each ORION export names tool "ORION", its semver, openfoam_flavour (openfoam_org|esi), OpenFOAM version, converged flag, and SHA-256 of each source file.
- Evidence: `ALDER/contracts/orion-to-alder/schema.json`, `docs/contracts/polar-format.md`, `docs/contracts/alder-format.md`, `crates/run-control/src/export_provenance.rs`
- ORION requirements: VER-11, INT-13

### ORN-C-012

**Shared schemas readable from ORION sessions**

- Direction: needs (any → ORION)
- Status: complete  ·  Priority: P2
- Why: ALDER's README points to BennyGodwinM/interface-contracts for versioned shared schemas, but ORION sessions cannot read that repo, so this file was built from ALDER's own schema copy. Either grant read access or copy released schemas here.
- Done when: ORION sessions can read the current shared schemas, or a copy lives in docs/contracts/.
- Evidence: `ALDER/contracts/README.md`, `ALDER/contracts/orion-to-alder/schema.json`
- ORION requirements: none

### ORN-C-013

**ORION reads a design-point file (unit, axes, reference values, flight condition)**

- Direction: provides (ORION → any)
- Status: complete  ·  Priority: P1
- Why: ORN-C-002 and ORN-C-004 need AVIDES to state the geometry frame and reference values, but ORION never edits AVIDES. Publishing the exact file ORION reads (and reading it now) means AVIDES only has to write it; until then a user can write it by hand.
- Done when: A `<stem>.design-point.json` next to an STL sets its unit and turns it into ORION's axes on import; Case Setup > Import design point (JSON) fills the reference and inflow fields and shows the file key each value came from.
- Evidence: `docs/contracts/design-point-format.md`, `crates/case-writer/src/design_point.rs`, `crates/app/src/screens/geometry_workspace.rs`, `crates/app/src/screens/case_setup_wizard.rs`
- ORION requirements: GEO-01, GEO-04, PHY-16, PRJ-09

## Changelog

Every added or removed contract states why.

- 2026-12-19: **update** ORN-C-003. Why: ORION side done after STEP import landed (PR 512): the STEP helper reports one body per solid/shell with its STEP name and ORION makes one patch per body, tested with a real named multi-solid STEP. Kept open until a real AVIDES/OpenVSP model.stp is opened (no OpenVSP available to ORION sessions).
- 2026-12-19: **add** ORN-C-013. Why: ORION now defines and reads the design-point file (orion-design-point/1) that ORN-C-002 and ORN-C-004 ask AVIDES for, so AVIDES only has to write it. Added as complete: the reader, the geometry-import axes/unit step and the Case Setup import are on develop with tests.
- 2026-12-19: **update** ORN-C-002, ORN-C-004. Why: ORION's side is done (ORN-C-013). Still open: AVIDES writes no such file yet (checked AVIDES main df4ee5d; solution.json carries only the wing area). Benny decided 2026-12-19 that ORION assumes no default frame for AVIDES geometry and asks the user when no file states it.
- 2026-12-19: **none** ORN-C-001. Why: Still open: OpenVSP could not be installed in ORION's cloud session (download blocked), so no real AVIDES model.stl exists to check against; AVIDES's own OpenVSP hook is also marked unexecuted.
- 2026-12-17: **none** . Why: Nightly check, no contracts added, removed or changed. ORION's work since the last refresh (PRs 351-408: mesh import, iso-surfaces, streamlines, volume rendering, rotating zones, run warnings, MIL-08 derivatives, MIL-09 axes, PDF report, command palette and more) is internal to ORION and no counterpart states a need for it. ALDER's changes (alder-contract schema 0.7-0.18 under its CR-06: gyroscopic, rolling, gust, control surface and wing box inputs) are designer inputs to ALDER's own contract, not ORION's orion-to-alder exchange. AVIDES's only change was its own nightly refresh.
- 2026-12-17: **none** ORN-C-009. Why: Stays complete. PR 370 added a real finite-wing check of the sectional loads (MIL-11) on OpenFOAM v2406, which strengthens the evidence; ALDER's tracker still lists ORN-2 'in progress' from a source-only read.
- 2026-12-17: **none** ORN-C-001, ORN-C-002, ORN-C-003, ORN-C-004. Why: Still open, all waiting on AVIDES (geometry frame/units item 6 still blocked on Benny).
- 2026-12-16: **none** . Why: Nightly check, no contracts added, removed or changed. ORION's work since the last refresh (OpenFOAM-matching y+, force moment centre and axes, binary field reading, exact plot read-out, multi-block blockMesh O-grid; PRs 339-349) is internal to ORION and no counterpart consumes it. AVIDES's changes since (CCBlade, Nastran/Code_Aster, TiGL STEP, sync settings) state no new need from ORION.
- 2026-12-16: **none** ORN-C-008, ORN-C-009. Why: Stay complete. ALDER's own tracker (docs/contracts/REQUIREMENTS.md, 2026-12-15) lists them as ORN-1/ORN-2 'in progress' because it read ORION's exporter in source only; ORION's side was run end to end through `alder import orion` in PR 322, so nothing changes here.
- 2026-12-16: **none** ORN-C-001, ORN-C-002, ORN-C-003, ORN-C-004. Why: Still open, all waiting on AVIDES (geometry frame/units item 6 still blocked on Benny).
- 2026-12-15: **none** . Why: Nightly check, no contracts added, removed or changed. ORION's new outputs since the last refresh (orion spectrum CSV, orion average stdout, orion compare difference .vtu, the Run Monitoring averages; PRs 330-336) are standalone results that no counterpart consumes, so they are not contracts.
- 2026-12-15: **none** ORN-C-002. Why: Still open: AVIDES's interface-contracts item 6 (geometry frame and units for exported geometry) is blocked waiting on Benny, so AVIDES still states no frame or unit for model.stl/model.stp.
- 2026-12-15: **none** ORN-C-005. Why: Stays complete on ORION's side (orion export-polar writes AVIDES's [aero_cfd] table). AVIDES lists reading it back as its own todo (interface-contracts item 7); nothing for ORION to do.
- 2026-12-15: **none** ORN-C-008, ORN-C-009. Why: Stay complete. ALDER's interface-contracts notes that its importer's handling of a frame mismatch is undocumented; ORION already writes an explicit frame, so nothing changes here.
- 2026-12-14: **changed** ORN-C-011. Why: Marked complete: one shared provenance rule (run_control::export_provenance) now feeds every exchange export. polar.json (orion-polar 1.1) adds openfoam_flavour, a top-level converged flag, and per point the OpenFOAM version/flavour and the SHA-256 of each source file (forceCoeffs .dat, controlDict, 0/U); the export-loads CSVs add ORION version, OpenFOAM version/flavour, converged and per-file SHA-256 lines; export-alder already met it. aero_cfd.toml keeps only the keys AVIDES accepts (deny_unknown_fields) and points to polar.json for provenance.
- 2026-12-14: **changed** ORN-C-009. Why: Marked complete: `orion export-loads` and `orion export-alder` now write sectional loads (ADV-27, MIL-11; docs/contracts/alder-format.md). On a real OpenFOAM v2406 pitzDaily run the face export's pressure force matches the forces function object per patch within 3e-5 percent, and 20 strips sum to the total within 3e-14 (acceptance is 0.5 percent). Not yet checked on a 3D lifting wing.
- 2026-12-14: **changed** ORN-C-008. Why: Marked complete: export-alder now writes sectional_loads, the export validates against ALDER's orion-to-alder schema.json and `alder import orion` accepts it (writes aero.sectional) on a real pitzDaily export, which was the reason it stayed open.
- 2026-12-14: **changed** ORN-C-008. Why: Built `orion export-alder <case> --out <file.toml>` (docs/contracts/alder-format.md): forces per wall patch and total, CL/CD/Cm, frame, references, ORION and OpenFOAM identity, converged flag, and SHA-256 of each source .dat file and of controlDict. Checked on a fixture and on a real OpenFOAM v2406 pitzDaily run: the file validates against ALDER's orion-to-alder schema.json (jsonschema) and deserializes in ALDER's importer, which passes its reference and frame checks. Left OPEN because `alder import orion` still refuses any export without sectional_loads ("no sectional_loads ... nothing to put in aero.sectional"), including ALDER's own coefficients_only example; with sectional_loads added by hand the same file imports. It closes when ALDER maps forces/coefficients or ORION writes sectional_loads (ORN-C-009).
- 2026-12-14: **none** ORN-C-011. Why: Left open. export-alder meets it (tool ORION, semver, openfoam_flavour, OpenFOAM version, converged, SHA-256 per source file), but export-polar's polar.json has no openfoam_flavour, no top-level converged flag per export beyond per-point, and hashes the case inputs rather than each source .dat file.
- 2026-12-14: **changed** ORN-C-010. Why: Marked complete: ALDER now ships contracts/orion-to-alder/schema.json with producer.tool const "ORION", and its importer (alder import orion) accepts "ORION" and the old "StokesFOAM" (ALDER commit f078e1b). Evidence paths updated.
- 2026-12-14: **changed** ORN-C-012. Why: Marked complete: ALDER's public repo now carries the shared schemas under contracts/ (alder-contract, avides-to-alder, orion-to-alder), which ORION sessions can read with a plain clone, so no copy in docs/contracts/ is needed.
- 2026-12-14: **changed** ORN-C-011. Why: Evidence moved to ALDER's contracts/orion-to-alder/schema.json, which now requires tool, tool_version, openfoam_flavour and openfoam_version. Still open: ORION has no ALDER exporter yet (ORN-C-008).
- 2026-12-14: **none** . Why: No contracts added or removed tonight. ORION's new exports (VTK .vtu, per-cell CSV, PNG; PRs 313 and 316) are standalone outputs that no counterpart consumes, so they are not contracts.
- 2026-12-13: **changed** ORN-C-005. Why: Benny decided ORION sends CFD polars to AVIDES (not AVIDES calling ORION's CLI). Built as `orion export-polar` writing AVIDES's existing [aero_cfd] table with AVIDES's own fit; marked complete. Kept at P2 because Benny said ORION is primarily standalone.
- 2026-12-13: **added** ORN-C-001, ORN-C-002, ORN-C-003, ORN-C-004, ORN-C-005, ORN-C-006, ORN-C-007, ORN-C-008, ORN-C-009, ORN-C-010, ORN-C-011, ORN-C-012. Why: First version, from a read of ORION develop and the AVIDES and ALDER repos; each entry's rationale says why it exists.
- 2026-12-13: **removed-from-draft** shared theme palette and logo/brand items. Why: Benny clarified on 2026-12-13 that the contract covers interfaces between the tools, not branding.
