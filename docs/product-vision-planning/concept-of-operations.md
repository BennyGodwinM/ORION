# ORION — Concept of Operations (ConOps)

**Document Version:** 1.2
**Date:** 2026-11-17
**Status:** Draft

---

## 1. Purpose & Scope

This document describes how ORION operates from the user's point of view: current-state
pain points, the proposed system, user roles, detailed operational scenarios, system interfaces,
functional summary, operational constraints, and glossary. It is the companion to
`product-vision.md` and the source `/peak-workflow:capture-requirements` derives TOR requirements
from, alongside the project's pre-existing `docs/requirements-specification.md`,
`docs/atomic-requirements-checklist.md`, and `docs/traceability-table.md`.

## 2. Current State ("As-Is")

| Current method | Limitation |
| --- | --- |
| Hand-edit OpenFOAM dictionaries in a text editor | No validation until solver start; syntax errors waste a full launch cycle |
| Run `snappyHexMesh`/`checkMesh` from a terminal | No visual feedback; quality problems discovered only after the mesh finishes |
| Watch solver log scroll in a terminal | No live residual/force plot; must `tail` the log or wait for a post-run script |
| Open results in ParaView as a separate step | Context-switch; no link back to the case that produced them |
| Hand-roll scripts for parameter sweeps and convergence studies | Error-prone, not reusable across projects, no built-in GCI/uncertainty tooling |
| No autosave/undo | A bad edit or crash can cost hours of setup work |

Core pain points:
1. Errors are discovered too late (syntax, mesh quality, boundary conditions) — always after an
   expensive step has already started.
2. No safety net — no undo, no autosave, no crash recovery.
3. No way to know if a result is trustworthy without building custom tooling.
4. The workflow is a patchwork of disconnected tools (text editor, terminal, ParaView, ad hoc
   scripts).

## 3. Proposed System ("To-Be")

ORION presents geometry import, meshing, case setup, run control, monitoring, and
post-processing as one continuous, change-tracked workflow. Every step that can be validated
before an expensive operation starts (mesh quality before solving, case completeness before
running) is validated and blocks with a specific, actionable message rather than letting the
user discover the problem downstream. Every edit goes through a change history that supports
rollback-and-replay, and the project autosaves continuously so a crash costs seconds, not hours.

Live residuals, forces, and field views update while OpenFOAM runs in WSL2, without the user
leaving the application or hand-parsing a log file. Numerical-trust tooling (mesh convergence,
GCI, credibility records) is a first-class part of the workflow, not an afterthought — a result
is accompanied by an explicit statement of how much it can be trusted.

## 4. User Roles & Profiles

| Role | Questions they bring to the app |
| --- | --- |
| CFD engineer | "Did my mesh come out OK?" "Why did the solver fail?" "What changed since the last good run?" |
| Team lead / reviewer | "Can I trust this number?" "What assumptions does this result rest on?" |
| Student / new user | "What do I do next?" "What does this setting actually mean?" |
| Automation engineer | "Can I run 50 of these overnight with no one watching?" |

## 5. Operational Scenarios

### Scenario 1: First Solve
**Actor:** CFD engineer
**Trigger:** Has an STL of a geometry (e.g. an aircraft fuselage) and wants a first RANS result
**Goal:** Go from geometry to a converged, plotted result with no manual file edit

**Steps:**
1. On the Geometry Workspace (S-01), engineer clicks the "New Project" button (Dialog); names
   the project and picks units (mm).
2. On the Geometry Workspace (S-01), clicks the "Import Geometry…" button, selects the STL file.
   The geometry tree shows triangle count and a watertight-check result.
3. If the check finds open-edge loops, clicks the "Repair" button on the Geometry Workspace
   (S-01); the panel reports the count fixed and the resulting volume change. If Repair cannot
   close the surface (e.g. a multi-part export with gaps and overlaps), clicks "Wrap Surface" on
   S-01, sets the wrap resolution, and the panel reports a watertight wrapped surface and its
   largest deviation from the original.
4. On the Geometry Workspace (S-01), selects faces in the 3D viewport (click, or box-select) and
   names them as patches (inlet, outlet, wall, farfield) via the right-click context menu.
5. On the Geometry Workspace (S-01), defines a domain box (chord multiples upstream/downstream)
   and clicks "Add Refinement Box" for one refinement region around the geometry.
6. On the Mesh Workspace (S-02), clicks the "Mesh" button — blockMesh then snappyHexMesh run,
   with a live progress indicator and cancel button; snappyHexMesh runs in parallel on the
   project's core count, and the mesh is reconstructed before the quality check.
7. On the Mesh Workspace (S-02), the Mesh Check table shows pass/fail per check; on pass, the
   workflow bar's "Case Setup" tab becomes enabled.
8. On the Case Setup Wizard (S-03), picks "Steady incompressible (simpleFoam)," sets inlet
   velocity and turbulence intensity across the wizard steps, accepts default schemes, and
   clicks "Solve."
9. On Run & Monitoring (S-04), the live residual plot updates every solver iteration, with a
   "Stop" button available.
10. Residuals drop below the convergence criterion; Run & Monitoring (S-04) marks the run
    **Converged** and Post-Processing (S-05) opens automatically.
11. On Post-Processing (S-05), clicks "Add Cut Plane," then clicks a point in the viewport to
    read a field value there.
12. On Post-Processing (S-05), clicks "Export Report…" (values + case metadata) for the design
    file.

**Outcome:** A converged run, a case file that reproduces it exactly, and a report — with no
dictionary ever hand-edited.

**Screens:** S-01 Geometry Workspace, S-02 Mesh Workspace, S-03 Case Setup Wizard, S-04 Run &
Monitoring, S-05 Post-Processing

### Scenario 2: Recovering From a Crash
**Actor:** CFD engineer
**Trigger:** Power loss / forced application stop while editing boundary conditions
**Goal:** Lose as little work as possible

**Steps:**
1. Engineer is editing boundary conditions on the Case Setup Wizard (S-03); autosave has been
   running silently every ~30s (n/a — no screen, background behavior).
2. Machine loses power (n/a — no screen).
3. On relaunch, the Geometry Workspace (S-01) opens with an unclean shutdown detected and shows
   the "Recover Project?" AlertDialog within 3 seconds.
4. Engineer clicks the "Recover" button in that dialog, on S-01.
5. The Geometry Workspace (S-01) — and the project behind it — opens in the state it was in just
   before the crash, with at most the last 60 seconds of edits missing.
6. On S-01, a banner names what (if anything) could not be recovered.

**Outcome:** Work continues within a minute of relaunch, with a bounded, visible loss.

**Screens:** S-01 Geometry Workspace

### Scenario 3: Mesh Quality Gate
**Actor:** CFD engineer
**Trigger:** snappyHexMesh completes but produces poor-quality cells near a sharp feature
**Goal:** Understand and fix (or consciously override) the problem before wasting a solve

**Steps:**
1. On the Mesh Workspace (S-02), mesh finishes; the Mesh Check table shows 3 failed checks (e.g.
   non-orthogonality, skewness, aspect ratio) with exact values.
2. On S-02, engineer clicks a failed check row; the 3D viewport highlights exactly the cells that
   failed it.
3. On S-02, the "Suggested Fix" card offers a fix (e.g. "add a refinement level near this edge")
   drawn from a documented rule set, with an "Apply and Re-mesh" button.
4. Engineer either clicks "Apply and Re-mesh" on S-02, or clicks "Override…" to open the
   AlertDialog, types a one-line justification, and clicks "Override and Solve" — recorded in
   the change history.
5. On S-02, the workflow bar's "Case Setup" tab stays disabled until either the mesh passes or
   an override is recorded.

**Outcome:** No solve ever runs on a mesh whose quality problems weren't seen and consciously
accepted.

**Screens:** S-02 Mesh Workspace

### Scenario 4: Trusting the Result
**Actor:** Team lead / reviewer (consuming) + CFD engineer (producing)
**Trigger:** A result is about to be cited in a design review
**Goal:** Attach an explicit numerical-credibility statement to the result

**Steps:**
1. On History & Trust (S-06), engineer clicks "New Convergence Study…," picks the case, sets a
   refinement ratio (e.g. √2) from the select control.
2. ORION generates 2 additional meshes at that ratio and queues all 3 runs (n/a — no screen
   during the queued runs themselves; progress surfaces back on S-06).
3. On completion, S-06 shows the computed Richardson extrapolation and Grid Convergence Index
   (GCI) for the chosen output quantities.
4. On S-06, the study summary shows a **Pass/Fail** verdict against a stated tolerance, plus the
   asymptotic-range check.
5. Engineer clicks "View Credibility Record" on S-06: mesh convergence (done), iterative
   convergence (done), code verification basis (library reference), validation basis (reference
   case + tolerance). Any missing item is marked **Not Done**, not silently omitted.
6. Engineer clicks "Attach to Report" on S-06; the record appears in the Report Preview on
   Post-Processing (S-05), attached to the report exported in Scenario 1.

**Outcome:** The reviewer sees a credibility record, not just a number.

**Screens:** S-06 History & Trust, S-05 Post-Processing

### Scenario 5: Undoing a Mistake
**Actor:** CFD engineer
**Trigger:** Realizes a boundary-condition change made several edits ago was wrong
**Goal:** Remove just that change, keeping everything made after it

**Steps:**
1. On History & Trust (S-06), opens the Change History table, showing all 50 edits in order
   with old/new values.
2. On S-06, finds the bad edit (change #37 of 50) and clicks its "Suppress this change" button.
3. If no dependent change exists, S-06 rebuilds the case by replaying all other changes in
   order, skipping #37, and shows a diff against the current case (exactly the fields that
   changed).
4. If a later change depended on #37 (e.g. a boundary condition referencing a patch #37 created),
   S-06 shows the "Dependency conflict" AlertDialog naming that dependency and offering "Resolve
   and Suppress" rather than silently breaking.
5. Engineer clicks "Resolve and Suppress" (or, with no conflict, the suppression completes
   directly); the case updates to the corrected state on S-06, and the suppression itself is
   recorded in the history.

**Outcome:** One bad decision is removed without redoing 13 edits of unrelated work.

**Screens:** S-06 History & Trust

### Scenario 6: Headless Overnight Run
**Actor:** Automation engineer
**Trigger:** Needs to run 20 variant cases (e.g. an angle-of-attack sweep) unattended overnight
**Goal:** Queue and run all 20 with no GUI interaction, inspect results in the morning

**Steps:**
1. From a terminal, runs `orion run-script sweep.toml --headless` naming the base case and
   the parameter sweep (n/a — no screen, CLI mode).
2. The tool validates the script, generates 20 case variants on disk, and queues them (2
   concurrent, per a configured limit) (n/a — no screen, CLI mode).
3. Progress and failures are written to stdout/a log file; a failing case does not stop the
   others (n/a — no screen, CLI mode).
4. The process exits 0 if all cases ran to completion (even if some didn't converge), 1 if any
   case failed, timed out or was cancelled, and 2 on an invalid invocation (n/a — no screen, CLI mode).
5. Next morning, the engineer opens the project in the GUI; on Run & Monitoring (S-04), all 20
   runs appear in the Run History table with their actual logs, exactly as if run interactively.

**Outcome:** A scripted run produces identical, inspectable project state to an interactive one.

**Screens:** S-04 Run & Monitoring

## 6. System Interfaces & Data Flows

| Data source | Direction | Notes |
| --- | --- | --- |
| STL/STEP geometry files | In | User-supplied CAD export |
| OpenFOAM case dictionaries | Out (written by app) | Plain text, hand-editable as an escape hatch, re-importable |
| WSL2 / OpenFOAM process (v2406, OF11) | Out → solver, In ← logs/time directories | Via the WSL2 bridge; stub backend substitutes in tests |
| Project file (.sfoam / folder) | In/Out | Autosaved; zip-portable; contains case, change history, run history |
| VTK export | Out | For ParaView interop |
| Report export | Out | PDF/HTML with values, metadata, credibility record |

```
STL/STEP ──▶ [Geometry] ──▶ [Mesh] ──▶ [Case Setup] ──▶ [WSL2/OpenFOAM] ──▶ [Live Monitor]
                                                               │                    │
                                                               ▼                    ▼
                                                      [Run History/Logs] ──▶ [Post-Processing] ──▶ [Report]
                      (all steps write to) [Change History] ◀── (undo/rollback reads from)
```

## 7. Functional Summary

| Area | MVP functions |
| --- | --- |
| Project Management | New/save/open, autosave, crash recovery, undo/redo, change history + rollback/replay, run queue + history, locking |
| Geometry | STL import, watertight check + repair, surface wrap, patch naming/selection, domain + refinement shapes |
| Meshing | blockMesh/snappyHexMesh wrappers, parallel snappyHexMesh, mesh-quality gate + override, size estimate |
| Case Setup | Steady incompressible RANS wizard, boundary-condition validation, scheme/solver defaults |
| Run Control | Run/stop/restart, parallel decomposition, queueing, failure diagnosis |
| Live Monitoring | Live residuals/forces, picking/query, context menus |
| Post-Processing | Field reader (incl. externally-run cases), cut planes, derived quantities |
| Numerical Trust | Mesh convergence/GCI, credibility record |

## 8. Operational Constraints & Assumptions

| Constraint | Detail |
| --- | --- |
| Platform | Windows 10/11 only (desktop app); WSL2 with Ubuntu required for the real OpenFOAM backend |
| Users | Single user per project, no accounts, no multi-user collaboration in MVP (no sign-in — see CLAUDE.md shape block: attribution via local file ownership only) |
| Network | App must complete the full workflow with network off; no telemetry; update checks (if any) are user-triggered only |
| Data freshness | All data is local and synchronous — no background sync, no "another device" view of the same project |
| Solver versions | OpenFOAM v2406 and OpenFOAM 11, both supported; dictionary syntax differences handled per-version by the case writer |
| Licensing | OpenFOAM is GPL and run as an external process (not linked); its notice must appear in the About window |
| Hardware | A mid-range GPU is assumed for the 3D viewport (5M-triangle mesh at 30 FPS target) |

This product does not switch mains power, heat, or any physical equipment, so the "What Must
Never Happen" hazard table does not apply.

## 9. Glossary

| Term | Definition |
| --- | --- |
| blockMesh / snappyHexMesh | OpenFOAM's structured and surface-conforming mesh generators |
| checkMesh | OpenFOAM's mesh-quality diagnostic utility |
| Patch | A named boundary face group (inlet, outlet, wall, etc.) |
| Residual | A solver's per-iteration measure of how far a field is from satisfying its equation |
| y-plus | Dimensionless wall distance used to judge boundary-layer mesh resolution |
| GCI | Grid Convergence Index — a Richardson-extrapolation-based estimate of discretization error |
| MRF / AMI | Multiple Reference Frame / Arbitrary Mesh Interface — OpenFOAM's two rotating-zone techniques |
| Credibility record | ORION's explicit record of what numerical-trust checks were and weren't done for a result |
| Change history | The ordered log of edits a project has had, supporting undo and selective rollback/replay |
| WSL2 | Windows Subsystem for Linux v2 — runs the real OpenFOAM solver on Windows |
| Stub backend | A fake OpenFOAM used in tests that writes known logs/time directories without a real solve |
| Surface wrap | Replacing a dirty or multi-part surface with a single watertight surface that follows it within a set resolution |
| Decomposition | Splitting a mesh or case into per-core parts (decomposePar) so a mesher or solver runs in parallel, then joining them back (reconstructPar) |
| Material point | The point that tells snappyHexMesh which side of the geometry is the fluid region to mesh |
