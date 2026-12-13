# ORION interface contract (what ORION must implement for sibling tools)

Maintained by the Tool Contracts project (repo `BennyGodwinM/interface-contracts`), regenerated nightly at 00:00
America/Los_Angeles. **Do not edit by hand**; it is overwritten. ORION's own requirements files are separate and not touched.
Every item says why it exists, which contract and version it comes from, and its priority.

ORION was StokesFOAM until the rename (see CHANGELOG [Unreleased]). The contract is still named `stokesfoam-to-alder` and its
`producer.tool` constant is still `"StokesFOAM"`; this is logged as an open conflict, so **do not change the constant
unilaterally**; the owner decides (C11). Snapshot: 2026-12-13, ORION 0.1.0, main at c42b6a6.

Priority: P0 blocks interoperation, P1 needed for the first end-to-end run, P2 improves it.

| ID | Requirement | Why | Contract / version | Priority | Status |
|---|---|---|---|---|---|
| OR-1 | Write a `stokesfoam-to-alder` export (TOML or JSON) per case, validating against `contracts/stokesfoam-to-alder/schema.json`. | ALDER's importer consumes it; today only raw OpenFOAM postProcessing files exist and they differ by flavour. | stokesfoam-to-alder 0.1.0 | P1 | open |
| OR-2 | Fill `frame` (`lift_dir`, `drag_dir`, `pitch_axis`, `centre_of_rotation_m`) and `reference` (`area_m2`, `length_m`, `speed_ms`, `density_kgm3`) from the forceCoeffs setup. | ALDER rotates into its own axes (x aft, y right, z up) and needs the normalisation to re-derive coefficients. | stokesfoam-to-alder 0.1.0 | P1 | open |
| OR-3 | Export `forces[]` per wall patch (+ optional `__total__`) with pressure and viscous parts separate, in N and N·m about the centre of rotation, and `coefficients` (cl, cd, cm_pitch required) read by header name from both OpenFOAM flavours. | The contract mirrors what ORION already reads from forces.dat / force.dat+moment.dat and forceCoeffs.dat / coefficient.dat. | stokesfoam-to-alder 0.1.0 | P1 | open |
| OR-4 | Fill `producer` (tool, tool_version, `openfoam_flavour` openfoam_org or esi, `openfoam_version`) and `case` (name, solver, result_time, alpha_deg, mach, cell_count, `converged` from the numerical-trust checks), plus `provenance` with source files and SHA-256. | Traceability; OpenFOAM version stamping in outputs is unconfirmed today. | stokesfoam-to-alder 0.1.0 | P1 | open |
| OR-5 | Add a schema/format version to exports and to the project file (`<name>.orion.json`). | Consumers cannot detect incompatible changes; no project schema version found. | stokesfoam-to-alder 0.1.0 (export); none yet (project file) | P1 | open |
| OR-6 | ADV-27: export sectional (spanwise) surface loads that integrate to within 0.5% of the CFD force, as `sectional_loads[]` (eta from root 0 to 1, strictly increasing; axis_frac_chord; integrated normal force). Define format, units (SI) and frame, which the spec leaves unspecified. | ALDER needs spanwise distribution for structural loads; this is the only structural-load hook and it is planned, not built. | stokesfoam-to-alder 0.1.0 (planned section) | P1 | open (ADV-27 not started) |
| OR-7 | Document the headless/batch entry (`run-script --headless`, `export-case`) including the sweep file schema and exit codes. | Lets another tool or session drive ORION without the GUI. | none yet | P2 | open |
| OR-8 | Accept STL geometry in project units from AVIDES' OpenVSP export; STEP import stays planned. | STL is the only working inbound geometry path. | none yet | P2 | open |
| OR-9 | Return aero results to AVIDES in the `[aero_cfd]` shape (cd0, k1, cl_alpha_per_deg, source). | AVIDES already takes a CFD polar this way from SU2. | none yet | P2 | open |
| OR-10 | Frame/units declaration: state ORION's case frame explicitly (x chord/downstream, y span, z up) and always export SI. | Frames and units differ between tools. | stokesfoam-to-alder 0.1.0 | P2 | **blocked: frame convention awaiting owner (conflict C1)** |

## Removed / not required (with reason)
- Exporting porous-part forces is not required. Reason: the contract states they are not exported.
- Raw postProcessing files are not the interface. Reason: names differ per flavour; consumers read the export.

Full evidence and open conflicts: `docs/requirements/` in interface-contracts.
