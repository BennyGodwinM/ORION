# ORION — Design Decision Notes

> **Note:** Refreshed 2026-11-22 after Epics 5VCJdAl (Settings > OpenFOAM installation choice) and
> KkBQccl (user-set force and moment references) merged (5VCJdAl Complete; KkBQccl Implemented, wrapup pending). Decisions 96–102 record 5VCJdAl and 103–110
> record KkBQccl. Decisions 55, 56, 72, 79, and 93 and the Known Issues were corrected to the as-built
> state, and the moment-centre, `Ubuntu`-hardcoding, and coefficient-layout Known Issues were resolved.
> Earlier refresh: Epic KbcEj8T (Numerical Trust) completed, on top of Epics
> QS1WSmb (Results Depth — Derived Fields & Force Breakdown) and cWg5k62 (Geometry, Mesh & Run
> Depth). The cWg5k62 wrapup corrections are reflected in decisions 25, 52–54 and 70–74 and the
> Known Issues list. Epic OD4mavv's wrapup made the case writer a complete steady RANS case
> (decisions 31–33, 59–61). Epic YptOlU9's wrapup corrections are reflected in decisions 16, 35, and
> 36 and the Known Issues list (sweep parameters applied, case path translated, failure
> classification, one per-project Run History file). Earlier epics: REIorbV (Mesh Generation),
> notBBDU (Change History), jNF7Dy7 (Post-Processing, including its wrapup decisions 42, 43, 65–69),
> l44GpCB, 5SBgt9C, and mVeMcNZ. Decisions are drawn from the CLAUDE.md baseline, session handoffs,
> and the as-built source. Decisions 47–58 record the as-built meshing, parallel-run, and
> results-depth corrections; decisions 75–91 were added with Epic KbcEj8T's refresh (75–83 restate
> the cWg5k62/QS1WSmb choices from that refresh, 84–91 are KbcEj8T's own). Run
> `/peak-workflow:refresh-docs` after completing further epics to consolidate new decisions.
> The QS1WSmb wrapup refresh adds decisions 92–95 (derived-field timing, forces settings and units,
> the Force Breakdown layout, total-pressure units), records the origin-fixed moment centre (decision 56),
> and removes two stale Known Issues (the `prepare_study` UI-thread copy and the brute-force wrap).

---

These notes capture design decisions and rationale that complement the Architecture Document.

---

## 1. Language Split: Rust Core, Narrow C++ Interop

**Decision:** The application and job-orchestration layers are Rust. OpenCASCADE and VTK are
wrapped behind a narrow C++ interface rather than used directly from the Rust layer. (The C++
interface is not yet present in the tree; it is built with the geometry and visualization epics.)

**Rationale:** `docs/implementation-plan.md` §2.1 (ARC-01, ARC-10) requires a single native
executable with no Python, .NET, Java, or Electron component, and a per-module CI build. Keeping
the C++ surface narrow limits the blast radius of the two heavyweight C++ geometry/visualization
libraries on build time, binary size, and memory safety.

## 2. Stub Backend Before Real Solver Integration

**Decision:** A stub OpenFOAM backend implementing the same interface as the real WSL2 bridge is
built in Phase 0, before most feature work.

**Rationale:** Lets integration and fault-injection tests run fast and without WSL2/OpenFOAM
installed, and de-risks the WSL2 bridge contract early (`docs/implementation-plan.md` §7.2 risk
register: "Reading the solver files while the solver writes them gives partial data").

## 3. No Web Rendering Layer

**Decision:** The UI is a native Rust GUI with its own GPU viewport, not an Electron/web-based
shell. No shadcn/Tailwind design system applies; a native theme-token system is chosen in Phase 1.

**Rationale:** ARC-01 explicitly excludes Electron from the dependency scan, driven by install
size and cold-start requirements (ARC-02, ARC-03) that a Chromium-based shell would jeopardize.

## 4. Offline-First, No Telemetry

**Decision:** The full workflow (import → mesh → solve → plot) must complete with the network
off, and the application sends no project data externally without an explicit user action.

**Rationale:** INT-22, INT-23, and VER-22 require this for locked-down engineering environments;
it also keeps proprietary CAD/CFD data on the user's machine by default.

## 5. UI Toolkit: egui/eframe, not a Component Library

**Decision:** The GPU viewport uses `wgpu` 0.20 through `egui-wgpu` 0.28 (a minimal 3D mesh view
built in Epic REIorbV, decision 24); the UI is built with `egui` + `eframe` 0.28.1 (with the `wgpu`
feature enabled), `egui_dock` 0.13.0 for docking, `muda` 0.13.5 for the native Windows menu bar, and
`rfd` 0.14.1 for native file dialogs. Theme tokens live in one file (`crates/app/src/theme.rs`), not
per-widget literals.

**Rationale:** Immediate-mode `egui` pairs directly with `wgpu` with no intermediate retained
widget tree, keeping the dependency surface small and native (decision 3 above). `muda` and `rfd`
exist specifically because `egui` alone has no real OS menu bar or native file dialog — both are
required by the UX Baseline's Desktop conventions (TOR-01-pjmjYL8, TOR-01-3pa5mhK).

## 6. Shared Native Target: The Geometry Workspace Pattern

**Decision:** Each screen separates a plain state struct (validation, state transitions,
progress thresholds) from its `egui` rendering. The `render_*` methods on the state struct are
called both by the application shell (`gui.rs`) and by the integration tests, so tests drive the
production code path rather than a stand-in.

**Rationale:** Keeps UX-contract logic unit-testable without a windowing system. The walking
skeleton's first verification failed 14 TORs whose tests mirrored expected behavior instead of
exercising it; the shared `render_*` path is the fix that made the tests meaningful
(`crates/app/src/screens/geometry_workspace.rs`, `crates/app/tests/geometry_workspace.rs`).

## 7. Theme Contrast Is Checked Against What Is Rendered

**Decision:** Theme tokens are chosen so that the control boundary (`line`) and accent clear
WCAG's 3:1 non-text minimum against the panel background (`fill`), not the window background
(`paper`). `egui_visuals()` applies `line` and `accent` to the real widget strokes, and the
contrast test reads those applied strokes.

**Rationale:** Panels render against `fill`. Checking the raw token values against `paper` passed
while the rendered controls did not meet the minimum. The palette was darkened (light theme) and
lightened (dark theme) to pass (`crates/app/src/theme.rs`, `test_rendered_visuals_carry_contrast`).
Body text is checked against 4.5:1 under the same rule (TOR-01-BFxMmJO).

## 8. Single Instance by Focus Signal, Not by Second Window

**Decision:** An OS-level single-instance lock identifies the first instance. A second launch
connects to a loopback TCP listener on `127.0.0.1` owned by the first instance, then exits before
creating a window. The first instance requests focus and un-minimizes its window on receipt.

**Rationale:** TOR-01-mT5p854 requires a second launch to restore the existing window rather than
start a second instance. The second process exits before it creates a window
(`crates/app/src/single_instance.rs`, `crates/app/src/gui.rs`).

## 9. Window State Persistence With Visible-Display Clamp

**Decision:** Window size, position, and maximized state are read from the live viewport each
frame and persisted through `eframe` storage (key `orion-window-state`). On restore, a
position that falls outside every connected display is moved onto the primary display.

**Rationale:** TOR-01-vMMxqON. Persisting placeholder values would restore the wrong window
geometry; the clamp keeps a saved position from opening off-screen after a display change
(`crates/app/src/gui.rs`: `save`, `clamp_to_visible_display`).

## 10. Backend Interface: Separate Arguments, Named Errors

**Decision:** The `Backend` trait takes distribution, program, and arguments as separate values.
The real bridge calls `.arg()` for each argument. Failures are typed (`BackendError::Unreachable`
carrying the distribution name, `ProcessError`), and the stub has a forced-unreachable mode for
error-path tests.

**Rationale:** The CLAUDE.md Security Baseline forbids building shell strings from user input, so
case paths cannot be injected into `wsl.exe` arguments. A named error lets screens show the
distribution the user must fix, per the error-message standard (`crates/wsl2-bridge/src/lib.rs`,
`crates/stub-backend/src/lib.rs`).

## 11. Test Fault Injection Compiled Out of Release Builds

**Decision:** Fault and latency switches (`ORION_TEST_FAULT`, `ORION_TEST_LATENCY_MS`)
are read only in debug builds. `TestSwitches::from_env()` always returns the all-disabled default
in release.

**Rationale:** A packaged install must never be driven by test switches
(`crates/app/src/test_support.rs`).

## 12. Plain-Text, Level-First Logging

**Decision:** Logs go to stderr as plain text with ANSI disabled. Each line begins with the level
name (`DEBUG`, `INFO`, `WARN`, `ERROR`), followed by the message.

**Rationale:** Tool Hygiene logging convention (CLAUDE.md) requires human-readable plain text, and
level-first lines are greppable and parse cleanly in automation. The first version used a
timestamp-first colorized line and was changed during rework (`crates/app/src/logging.rs`,
`LevelFirstFormat`; TOR-01-p7EFKC0).

## 13. Native Menu Uses Standard Roles; Undo Is Real as of Epic l44GpCB

**Decision:** Edit menu items (Undo, Redo, Cut, Copy, Paste, Select All) use `muda`'s predefined
roles so the OS handles them. Ctrl+Z and Ctrl+Y (or Ctrl+Shift+Z) are handled by `egui`'s key handling against a
real `project_store::undo::UndoStack<ProjectState>` (Epic l44GpCB) — not the walking skeleton's
original in-memory demo stack, which only ever remembered "opened the New Project dialog."

**Rationale:** Predefined roles give standard behavior and accelerators for free (TOR-01-pjmjYL8,
TOR-01-i2wX5oD). TOR-08-DCa18VD required exact state matching across 100 undo/100 redo steps, so
the demo stack had to become real rather than stay a placeholder. It is a snapshot stack (full
`ProjectState` snapshots), not a diff/patch scheme — see decision 28.

## 14. Layout Floor and Single Heading

**Decision:** The app enforces a 1024x768 minimum window size (`MIN_WINDOW_SIZE`). The workflow bar
wraps rather than clipping. Each screen has one `H1` whose text matches the window title. The
brand mark in the workflow bar is plain text, not a heading.

**Rationale:** UX Baseline layout floor and navigation requirements (TOR-01-4yTl4vG,
TOR-01-x9cOO3y). A second heading-styled brand mark would create a second page H1.

## 15. Build Environment: Windows 11 SDK Required

**Decision:** Linking requires the Windows 11 SDK component `Microsoft.VisualStudio.Component.Windows11SDK.22621`
on the build machine. It was installed during the walking skeleton.

**Rationale:** Environment constraint discovered during the walking skeleton; recorded so a fresh
machine does not fail on first build.

## 16. Headless Run-Script Deferred to Run Control (Built by Epic YptOlU9)

**Decision:** `run-script --headless` was first wired at the CLI level only, with its stdout
discipline and error wording deferred to Epic YptOlU9 (Run Control & Monitoring). YptOlU9 now
implements the sweep (decision 37) and its stdout/exit-code behavior.

**Rationale:** The two TORs that name this command (TOR-01-wCJb3Tc, TOR-01-3Vko3rn) were written
against a command that did not exist until the Run Control epic. Waived by the owner on
2026-11-12 with that successor recorded in the tracing sidecar; the successor is now built. The
top-level `orion --headless <script>` is shorthand for `run-script <script> --headless`
(`crates/app/src/cli.rs`), and the sweep behaves the same with or without the flag.

## 17. STL Import, Watertight Check, and Repair Implemented Natively in Rust

**Decision:** `crates/geometry/` is a pure-Rust lib crate (no FFI) implementing STL parsing
(ASCII and binary, with vertex welding and bounded allocation), an open-edge-loop watertight check
using an O(E) ordered boundary walk, and fan-triangulation repair. No `cpp/` directory exists yet;
the OpenCASCADE/VTK interop layer is added with the epics that need it.

**Rationale:** STL is a plain triangle-soup format with no need for a B-rep kernel.
OpenCASCADE's real job — STEP import (GEO-02/03) — is Phase 8a, far outside Epic 5SBgt9C's
anchors. Pulling in the C++ interop layer for a format that needs none of it would be a
shortcut-shaped risk, not a saving (`crates/geometry/src/stl.rs`, `watertight.rs`, `repair.rs`).

## 18. Import Filter Lists STEP, but Only STL Is Parsed

**Decision:** The native "Import Geometry…" file dialog filter is `("Geometry", ["stl", "step",
"stp"])`, matching TOR-01-3pa5mhK. Only STL is parsed. A `.step` or `.stp` file (or any other
extension) is rejected with the named error "Could not import this file: unsupported format.
Choose an STL file." and a Retry action that reopens the import dialog.

**Rationale:** The filter follows the requirement's wording, so the dialog matches the spec. The
rejection message is the TOR-01-fYqRRO5 wording (Change Record CR-9oIJVxO superseded the earlier
requirement specifically to drop its "Choose an STL or STEP file." text, which misled users into retrying a format
that can't parse until Phase 8a), and `ErrorBanner` carries the Retry action label so the user has
a next step. The filter is in `crates/app/src/gui.rs` (`geometry_import_filter`).

## 19. Patch Face Selection: Context Menu and Box-Select on a Top-Down Preview

**Decision:** A face group is named as a patch from the right-click context menu (TOR-01-38BVSPM).
A rectangle drag on the 2D top-down (XY) mesh preview names many faces as one patch in a single
action (TOR-01-HVR247g). Faces are selected by their projected centroid, using
`geometry::patch::faces_in_box`. Shift-click on a contiguous index range is not used.

**Rationale:** The earlier index-range stand-in selected faces by list order rather than by
position, so "box-select" did not mean a spatial region. A spatial box-select works on the 2D
preview now and carries over to a 3D viewport later, where only the picking input changes. True
mouse-ray picking against a 3D viewport is still unscoped and has no TOR in this epic
(`crates/app/src/screens/geometry_workspace.rs`, `crates/geometry/src/patch.rs`).

## 20. Domain "Chord" Approximated as Bounding-Box X-Extent, in Project Units

**Decision:** `DomainBox::dimensions(chord)` multiplies the chord length by the upstream and
downstream chord counts. The chord is the imported mesh's bounding-box X-extent. Entered lengths are
interpreted in the project's unit through `Units::to_meters` (mm, m, or in) and converted by
`GeometryWorkspace::domain_dimensions_meters`. No unit is assumed before a project exists.

**Rationale:** TOR-01-Mni3Uff requires sizing the domain in "chords," but a raw STL carries no
chord-line definition, so the bounding-box X-extent is a disclosed stand-in until a per-airfoil
chord definition is required by a future TOR. Interpreting lengths in the project unit prevents a
silent scale error between the entered value and the OpenFOAM case in meters
(`crates/geometry/src/domain.rs`, `crates/app/src/project.rs`).

## 21. Project File Writes Are Atomic and Autosaved as of Epic l44GpCB

**Decision:** `project::create()` still validates the name (`project::name_problem` rejects an
empty name, path separators and other reserved characters, control characters, and a trailing
period) before anything is written. What changes in Epic l44GpCB: the moment a project exists,
`project.rs` writes a full `project_state::ProjectState` through `project_store::atomic_write`
(write-temp-then-rename, `sync_all` before rename, never a partial file). Every later edit, undo/redo,
and autosave is queued on the one ordered `BackgroundWriter` worker, so writes never block the UI
thread, and an autosave (60 seconds by default, REL-01) plus crash recovery exist on top (see decisions 28–30).

**Rationale:** The project name becoming part of a file path is still why `name_problem` exists
(CLAUDE.md Security Baseline). TOR-01-SSU1p1F only ever required a project file to exist after
"Create" — this epic's own anchors (TOR-08-4IgNFBl, TOR-08-YN7t1Kz) are what actually require the
write to be crash-atomic and the file's schema to be the full, reopenable project state rather
than just `{name, units}`.

## 22. Geometry Import Runs on a Background Thread

**Decision:** `GeometryWorkspace::begin_import` starts the STL parse on a background thread.
`poll_import` is called each frame and moves the screen to the populated or error state, and
`cancel_import` stops a long import. `import_from_path` is a blocking wrapper for headless use and
tests.

**Rationale:** A large STL parse on the UI thread would freeze the window, which breaks the
responsiveness budget (frame time under 50 ms during import). Running the parse off-thread makes
the Loading state (TOR-01-1Dpr8YH, progress shown within 1 s, cancel after 10 s) real rather than
cosmetic. The walking skeleton's Loading state had no real work behind it
(`crates/app/src/screens/geometry_workspace.rs`).

## 23. Extended the `Backend` Trait In This Epic, Not a Later One

**Decision:** `wsl2_bridge::Backend` gained `poll_output`, `try_wait`, and `cancel` here, rather
than waiting for a dedicated "backend plumbing" epic. `Wsl2Bridge` now pipes stdout/stderr into a
background reader thread and keeps its spawned `Child`; `StubBackend` gained
`with_output`/`with_exit_code`/`with_delay_polls` builders.

**Rationale:** `docs/architecture.md`'s own Backend-trait section already named Mesh Generation
and Run Control as the two epics expected to add this (the trait doc comment referred to a
`poll_output` that didn't exist yet). Mesh generation cannot show progress, detect a failing
stage, or honor Cancel without it — this was required plumbing, not scope creep
(`crates/wsl2-bridge/src/lib.rs`, `crates/stub-backend/src/lib.rs`).

## 24. A Minimal Real 3D Viewport, Built Here — and a Latent Renderer Bug Found Along the Way

**Decision:** `crates/app/src/viewport.rs`'s `MeshViewport` renders the mesh with `egui-wgpu`
0.28 (`CallbackTrait`, not the convenience `CallbackFn` wrapper — that type doesn't exist in this
version): flat-shaded triangles (one directional light, no depth testing — see Known Issues), an
orbit camera (drag to rotate, scroll to zoom), and per-triangle highlight recoloring for
`TOR-02-Yo3vqyT`.

**Rationale:** No prior epic built an actual 3D mesh-rendering viewport — `mVeMcNZ` only used
`wgpu` as `eframe`'s window-rendering backend, and `docs/architecture.md` listed the GPU viewport
as "Planned... not a direct dependency yet." TOR-02-Yo3vqyT's Then clause names "the 3D viewport"
explicitly, and no epic (then or now) is scoped to build one, so this was raised via the Deferral
gate and resolved as Fix now, scoped to exactly what the TOR needs — not a polished viewport.

**A real latent bug surfaced while wiring it up:** `eframe`'s default Cargo features include
`glow`, not `wgpu` — `app/Cargo.toml` only ever declared `eframe = "0.28"` with no explicit
features, so `eframe::Renderer::default()` was resolving to `Glow` the entire time, regardless of
`CLAUDE.md`'s Tech Stack row naming `wgpu` as the GPU viewport technology. `frame.wgpu_render_state()`
would have silently returned `None` forever had this not been caught — nothing before this epic
needed custom GPU rendering, so nothing exercised the gap. Fixed by adding
`eframe = { version = "0.28", features = ["wgpu"] }` (`eframe::Renderer::default()` resolves to
`Wgpu` once both `glow` and `wgpu` features are present — no explicit `renderer:` field needed in
`NativeOptions`).

## 25. Minimal OpenFOAM Case Writer, Scoped to Meshing Only

**Decision:** `crates/meshing/src/case_writer.rs` writes only `system/controlDict`,
`system/blockMeshDict`, `system/snappyHexMeshDict`, and `constant/triSurface/geometry.stl` — no
`fvSchemes`/`fvSolution`, which the meshing utilities (`blockMesh`/`snappyHexMesh`/`checkMesh`)
never read.

**Rationale:** `docs/architecture.md` already flagged that no epic writes any OpenFOAM case file
yet. Writing solver-only dicts here would preempt Case Setup Wizard's (Epic OD4mavv) scope; this
epic writes exactly what its own TORs' Given clauses need to run blockMesh/snappyHexMesh/checkMesh
against a real case directory.

**Extended (Epics cWg5k62 and QS1WSmb):** the same case writer now also writes `system/decomposeParDict`
for parallel meshing (cWg5k62). Forces and forceCoeffs function objects are appended to `controlDict`
by `case-writer` (decision 56), not by `meshing`, so `meshing` stays the owner of the mesh dicts only.

**Extended again (Epic cWg5k62 wrapup):** the `snappyHexMeshDict` now switches on `castellatedMesh`,
`snap`, and `addLayers`, carries `locationInMesh`, and holds boundary-layer settings for every wall patch
(decisions 70 and 71). The "no fvSchemes" scope above still holds.

## 26. Change-History Override Entries Seed a Minimal JSONL Log, Not the Rich Store

**Decision:** `crates/app/src/change_log.rs` appends one JSON line per override to
`<project_dir>/<name>.history.jsonl`. `crates/change-history` (Epic notBBDU) is not built here.

**Rationale:** TOR-02-JUj2d4X (the live successor recorded in CR-v5kztRF) requires the override to be "record[ed] in the change history," but
the rich store is explicitly Epic notBBDU's (Phase 3), which depends on OD4mavv, which depends on
this epic — building it here would create a backwards dependency. This matches `CLAUDE.md`'s
already-stated Storage convention ("a JSON/TOML change-history log", PHY-35/PRJ-01); Epic
notBBDU reads and extends this same file rather than replacing it.

**Superseded (Epic notBBDU):** `crates/change-history` now exists. `crates/app/src/change_log.rs`
was deleted — its `append_entry`/`now_rfc3339`/`ChangeLogEntry` moved into the new crate verbatim
(`ChangeLogEntry` renamed `ChangeEntry`, with every new field `#[serde(default)]` so files
written by this epic's code still parse). The `.history.jsonl` file itself was never replaced,
only extended, exactly as planned above — see design-notes entry 40.

## 27. `crates/project-store` Is Generic Over the Caller's State Type

**Decision:** `crates/project-store` (atomic writes, autosave, lock detection, undo/redo,
run-locking) takes no dependency on `crates/app`, `geometry`, or `meshing` — every function is
generic over `T: Serialize`/`DeserializeOwned`/`Clone`. The actual `ProjectState` composite type
(naming `app::project::Project` and the two screens directly) is defined in
`crates/app/src/project_state.rs` instead.

**Rationale:** The epic's original plan sketched `ProjectState` living inside `project-store`
itself, but that type needs `app::project::Project` — which would make `project-store` depend on
`app`, while `app` also needs to depend on `project-store` for the primitives. A generic
reliability crate with no domain or app-specific types avoids the cycle outright and is the more
reusable shape regardless (any future state type gets atomic writes/autosave/undo for free).

## 28. Undo/Redo Detection Is One Generic Frame-Level Hook, Not Per-Action Wiring

**Decision:** `OrionApp::with_undo_snapshot` fingerprints `ProjectState` immediately before and after
rendering the active screen each frame; if the fingerprint changed, it pushes the *before* snapshot onto
`undo: UndoStack<ProjectState>` and queues an atomic re-save of the project. Undo and redo also save the
project file. Individual actions (patch naming, domain/refinement edits, a completed mesh run, an override, …)
do not each call `undo.push` themselves. Ctrl+O and Ctrl+Z are handled through egui input, because winit's
loop does not dispatch muda menu accelerators; the native menu displays the accelerator.

**Rationale:** Most of those mutations happen inside `GeometryWorkspace`/`MeshWorkspace`'s own
`render_populated_state` methods, which `gui.rs` calls with no per-mutation callback. Rather than threading a
"something changed" signal out of every widget method, a per-frame fingerprint catches every one of them
uniformly, with no risk of a newly-added action forgetting to call `push`. The mesh is shared between
snapshots, so the per-frame cost stays small.

## 29. Crash Detection Is a Lock File; Recovery Is Two Rotating Autosave Segments

**Decision:** Opening a project (including a relaunch that reloads the last project) creates or re-takes
`<name>.lock`; it is removed only in `eframe::App::on_exit` (called on a clean shutdown only — never on a
force-kill or power cut), so its presence at the next launch means the previous run didn't exit cleanly.
Autosave writes the full `ProjectState` to one of two alternating files, `<name>.recovery-a.json` /
`<name>.recovery-b.json`, never both at once, through the background writer. Autosave is suspended while the
"Recover Project?" decision is pending. Recovery takes the newest readable of segment A, segment B, and the
project file, ordered by each file's recorded write time; Discard leaves the project closed and its files
untouched. Recovery times on the banner are shown in UTC.

**Rationale:** This is the simplest mechanism that satisfies all of TOR-08-9pSr1Ek (detection),
TOR-08-jXiRL4l (losing at most one 30s interval, under the 60s bound), and TOR-08-LkkHBWw (a named fallback
and a banner when the latest segment is unreadable) without incremental diffs or a database. Suspending
autosave while the prompt is open prevents an empty state from overwriting the segments Recover needs.

## 30. Run Locks Are Persisted and Enforced in Run History

**Decision:** A run's `locked` flag is persisted with the run history. Run History rows offer Lock/Unlock,
Re-run, and Delete (Delete asks for confirmation, with the safe option as the default). A locked run's Re-run
and Delete are refused, and the UI names the reason ("this run is locked"). The refusal logic is
`project_store::run_lock::Run` (`attempt_rerun`/`attempt_delete`).

**Rationale:** TOR-08-HqCeiax's Then clause requires the refusal and its reason to be visible to the user,
which needs the run list that Run Control (Epic YptOlU9) provides. An earlier draft of this epic shipped the
lock as a data primitive with no caller; the wrapup connected it to Run History so the app actually uses it.

## 31. Boundary Conditions Are Per-Patch Roles, Not a Generic Per-Patch Field Model

**Decision:** Every mesh patch gets one of `{Inlet, Outlet, Wall, Freestream}`
(`case_writer::wizard_state::PatchRole`); only `Inlet` patches read the wizard's one global inlet
velocity/turbulence-intensity field. The patch list comes from the real `constant/polyMesh/boundary`.
Constraint patch types (`empty`, `symmetry`, …) need no role, and a Wall role on a non-wall patch is
rejected. TOR-03-uvQrkP0's "a case with one boundary patch missing a required field... naming the
missing patch and field" is satisfied by treating the role itself as that per-patch required field,
not by giving every patch its own numeric value.

**Freestream (Epic OD4mavv wrapup):** blockMesh's single outer `domain` patch is both inflow and outflow,
so it cannot honestly be Inlet or Outlet alone. The Freestream role writes `freestreamVelocity` and
`freestreamPressure` for it (`dict_writer.rs`).

**Rationale:** The wireframe (`S-03-case-setup-wizard.html`) shows only global Boundary Conditions
fields (inlet velocity, turbulence intensity), not per-patch values; a full per-patch
arbitrary-BC-type-and-value system is Run Control/Post-Processing territory and no anchor TOR
here requires it. This is the minimal model that satisfies both the wireframe's global fields and
the per-patch naming TOR-03-uvQrkP0 needs.

## 32. `SolverFamily` and `SchemeDefaults` Are a Real Choice of One and a Fixed Documented Table

**Decision:** `SolverFamily` is an enum with one variant, `SteadyIncompressibleRans` — the
selector is real UI (TOR-03-gpGbgWg needs it visible) offering exactly that one choice, not a
second ("Transient incompressible") the wireframe shows only as wireframe content.
`SchemeDefaults::default()` returns one fixed, named, documented set of simpleFoam-appropriate
schemes (`kEpsilon` / `Gauss upwind` / `Gauss linear` / `Gauss linear corrected`), written
whenever the user doesn't override them. The user can select `kOmegaSST` instead (`TurbulenceModel::ALL`),
which writes `0/omega` and `omegaWallFunction` in place of `0/epsilon`.

**Rationale:** No anchor TOR names a second solver family or a scheme-recommendation engine
computed from the mesh/flow regime; TOR-03-IKDRVS2 only requires that *a* declared default gets
written, not that it be computed. The turbulence-model choice is the one scheme-level control a user
is likely to change, so it is exposed rather than hidden behind the default.

## 33. Case Setup Has No Loading State and Writes Into the Existing Case Directory

**Decision:** `case_setup_wizard.rs` has no background thread — `dict_writer::write_case` runs
synchronously on the UI thread. It writes the complete RANS file set (`system/fvSchemes`,
`system/fvSolution`, both OpenFOAM property-file sets, `constant/momentumTransport` and
`constant/turbulenceProperties`, and `0/{U,p,k,nut}` plus `0/epsilon` or `0/omega`) into the same
`MeshWorkspace::case_dir` Epic REIorbV's `meshing::case_writer` already established, never a second
case location. It also adds `application simpleFoam;` and `solver incompressibleFluid;` to
`system/controlDict` if missing, through `ensure_top_level_entry`, so each version reads its own.

**Rationale:** The Screens table lists only empty/error/populated for S-03 (no Loading) — writing
a few dozen small OpenFOAM dict files is fast enough to do synchronously, unlike STL parsing or
a real solver run. `system/controlDict` and the mesh dicts already exist from Epic REIorbV;
`crates/case-writer` merges into `controlDict` rather than rewriting it.

## 34. `RunSession::poll` Is Called Once Per UI Frame, Never a Background Thread

**Decision:** Unlike `meshing::runner::run_mesh_sequence` (which needs its own thread because it
blocks internally across three sequential stages), `run_control::session::RunSession::poll` is
driven directly from `OrionApp::render_run_monitoring`, once per frame, with no
`std::thread::spawn` of its own.

**Rationale:** `Backend::poll_output`/`try_wait` are already non-blocking — the real
`Wsl2Bridge`'s own reader threads already live inside the `Backend` implementation. Adding a
second thread on top would only add synchronization for no benefit; this is simpler than Mesh
Generation's pattern, not a smaller version of it.

## 35. Failures Are Classified by Where They Happen: Start, Lost Distribution, or Solver Exit

**Decision:** `run_control::session::RunFailure` has four cases, and each gets its own banner:
- A start-time `BackendError::Unreachable` (the distribution is missing when the run starts) becomes
  `RunFailure::Unreachable` and shows "Could not start the solver: WSL2 distribution '…' was not found",
  with the next action (Settings > OpenFOAM).
- A distribution lost mid-run (a failed `try_wait`, or `wsl.exe` exiting -1) is the only path that shows
  "The solver process stopped unexpectedly: WSL2 distribution became unreachable" (`solver_stopped_unexpectedly`).
- A solver that exits non-zero is `RunFailure::ProgramExited`, shown as `ErrorBanner::solver_crashed`,
  which cites the exit code and the log.
- A non-distribution start error (`BackendError::ProcessError`) is `RunFailure::StartFailed`.

**Rationale:** A solver crash must not read as a WSL2 problem, so each failure names what happened and the
next action (error-message standard). The lost-distribution case stays distinct from a start-time failure
because only a mid-run loss means the solver process itself was stopped by the environment.

## 36. Headless Sweep Scripts List Combinations Explicitly, Not a Cartesian-Product Grid

**Decision:** A sweep script is `base_case`, `concurrency`, and one `[[combinations]]` TOML
array-of-tables row per case — not smaller parameter lists crossed into a grid.

**Rationale:** TOR-04-QSCqMYm's Given says "a sweep script naming a base case and 20 parameter
combinations" — 20 rows, not 20 derived from crossing smaller lists. This also sidesteps ever
needing to decide how a cartesian grid's dimensions pair positionally with "exactly one case
fails" test scenarios (TOR-04-UKZ58Gn). A case variant is a copy of `base_case` plus a
`sweep_params.json` recording that row's values. The four supported parameters are applied to the variant's
dictionaries: `end_time` to `system/controlDict` `endTime`, `delta_t` to `deltaT`, `write_interval` to
`writeInterval`, and `kinematic_viscosity` to `nu` in `constant/transportProperties` (or
`constant/physicalProperties` for OpenFOAM 11). Any other name, or a non-numeric value, is refused with exit 2
and a message that lists the allowed names. The explicit list keeps the sweep to parameters the user can name
and check, not arbitrary dictionary injection.

## 37. Sweep Exit Code: 0 When Every Case Ran to Completion, 1 When Any Failed, Timed Out or Was Cancelled

**Decision:** `run-script --headless` exits 0 when every case ran to completion, whether or not it
converged; 1 when any case failed (its mesh failed the quality gate, its solver crashed or could
not start), timed out or was cancelled (also on a setup failure); 2 on an invalid invocation (a
missing or invalid sweep file, a bad flag). A case that ran to completion without converging is
not a failure.

**Rationale:** This is the exit-code scenario TOR-04-dOtQK8Z, which superseded the earlier exit-code scenario
(Change Record CR-hK3vYm9). The earlier reading (exit 0 whatever each case's outcome) hid failed
and stopped cases from automation. It matches CLAUDE.md's convention: 1 is an operational failure
(solver crash, mesh refused), 2 is an invalid invocation. stdout stays the one result line per
case; stderr names each failure and a summary error with the next action.

## 38. `meshing::case_writer`'s `controlDict` `endTime` Raised From 1 to 1000

**Decision:** `endTime` in the mesh dicts' `controlDict` is now 1000, not 1.

**Rationale:** `endTime=1` was harmless while only `blockMesh`/`snappyHexMesh`/`checkMesh` (which
never read it) consumed this file. A real `simpleFoam` run would always stop after one iteration
regardless of `residualControl`, making TOR-04-TOXhzlQ's convergence Given ("residuals are
decreasing toward the convergence criterion") physically unreachable.
`residualControl` (`p` 1e-3, `U` 1e-4 — already written by `case-writer::dict_writer`) makes
`simpleFoam` exit on its own once met, well before 1000, so this only changes behavior for an
actual solve, never for meshing.

## 39. Run History Is a Single JSON Array, Not an Append-Only Log

**Decision:** `run_control::history::RunHistory` is persisted as one JSON file
(`<name>.runs.json`) holding the full `Vec<RunRecord>`, saved via
`project_store::atomic_write::save_json` — not an append-only JSONL log like
`change_log.rs`'s.

**Rationale:** A run's status changes in place as it progresses (Running → Converged/Finished/
Failed/Stopped); an append-only log would need either a second "latest status" index or
re-scanning the whole file to find the current state of each run, for no benefit over just
rewriting the small JSON array each time (reusing the exact primitive `ProjectState` already
uses for save/reopen).

## 40. Cell Centers Come From the Real `polyMesh`, Not Remembered Block-Mesh Parameters

**Decision:** `post_processing::poly_mesh::load_poly_mesh` reads
`constant/polyMesh/{points,faces,owner,neighbour}` directly off disk and computes each cell's
center as the average of the centers of every face that touches it (`owner` for all faces,
`neighbour` for internal faces) — a documented simplification of the true volume-weighted
centroid.

**Rationale:** TOR-05-jOrfkkV's Given ("a case run from a plain WSL terminal, not through the
application") means Post-Processing cannot assume anything about how the mesh was generated —
remembering `meshing::case_writer`'s own block-mesh parameters would silently break on exactly
the case this TOR names. Reading the real mesh geometry works for any OpenFOAM case, regardless
of its origin. Real-mesh centroid accuracy is the nightly/weekly validation gate's job, in the
same spirit as `meshing::quality_parser`'s own "fixed, documented, not validated this session"
disclaimer.

## 41. The Cut Plane Is Axis-Aligned, and Drawn as a 2D Overlay, Not a 3D-Rendered Quad

**Decision:** `cut_plane::CutPlane` is `{ axis: X|Y|Z, offset: f64 }`, not an arbitrary 3-point
plane; `PostProcessing::draw_viewport_overlay` paints it (and the picked point), projected through the viewport's own camera (`world_to_screen`), with `egui`'s own
2D painter directly on `MeshViewport`'s existing rect — no second `wgpu` render pipeline.

**Rationale:** No TOR or wireframe control names plane orientation — the wireframe's "Add Cut
Plane" button has no orientation picker — so the simplest plane that still makes ray-intersection
well-defined is the right scope. `MeshViewport`'s pipeline is a fixed flat-shaded-triangle format
from Epic REIorbV; adding a second blended primitive type to it is real GPU-pipeline work no
TOR's Then clause asks for (the Then only checks the point readout's *value*, never how the
plane itself is rendered). This keeps `MeshViewport`'s existing, already-tested rendering path
completely unchanged — `MeshWorkspace::ui` still calls the same `ui()` method it always did; the
new `ui_with_response` (which senses clicks) is a sibling, not a replacement.

## 42. Point-Picking Is Ray–Plane Intersection, Not Mesh Ray Casting

**Decision:** A viewport click unprojects to a world-space ray
(`OrbitCamera::screen_to_ray`, via the inverse view-projection matrix) and intersects it with the
analytic cut plane in closed form (`cut_plane::ray_plane_intersection`); the resulting point's
field values are reconstructed from the nearest-centred cell (`cut_plane::nearest_cell`, a linear scan) plus its gradient times the offset (`derived_fields::reconstruct_scalar_at`).

**Rationale:** Since the plane is axis-aligned and known analytically, this needs no BVH or
triangle raycasting against the mesh — a closed-form intersection is exact and trivial to test.
The nearest-cell lookup is intentionally unaccelerated; this epic's test meshes are tiny, and a
real large mesh's lookup performance is a later concern no TOR raises.

## 43. The Empty State Follows the Latest Run History Record, Not the Disk Alone

**Decision:** `PostProcessing::maybe_open` reads the case's latest Run History record (`RunSignal::from_history`). A Running, Failed, or Stopped record keeps the Empty state, which links back to Run & Monitoring. Only when no record exists for the case (a case built outside the application) does the on-disk time directory decide, and then only as a proxy for "a run has happened here". The check is re-evaluated when the history changes or the tab is entered, not every frame.

**Rationale:** The Empty state should answer what the user needs to know: did the run they started finish, or is it still going or failed? The Run History record answers that exactly, so a Failed or Stopped run never opens Post-Processing as if it had converged. The disk-only fallback keeps TOR-05-jOrfkkV working for a case ORION did not start, since it has no record. The earlier file-existence rule could not tell these apart (wrapup of jNF7Dy7, TOR-05-QgkX7gX).

## 44. Change History Is Append-Only End to End; Suppression Is Derived, Never a Stored Flag

**Decision:** `crates/change-history::ChangeLog` never rewrites an earlier entry. Suppressing a
change, or resolving a dependency conflict, appends a new entry (`kind: "suppression"` /
`"dependency_resolution"`) that *marks* an earlier one rather than editing it in place. Whether
change #N is currently suppressed (`is_suppressed`) and what it currently references
(`effective_patch_referenced`) are both derived by replaying the log, not read from a mutable
field on the original entry. "Restore this change" follows the same rule: it appends a
`"restoration"` entry rather than clearing the suppression flag.

**Rationale:** The pre-existing `change_log.rs` test (`test_append_entry_is_additive`, moved into
this crate) already asserts "a true append, never an overwrite" as a trust property of the log —
mutating an entry's `suppressed` flag in place to implement TOR-06-iTPXv3J/XJQfbcf/yOALijI would
have broken that property for the sake of this epic's own TORs. Deriving state from the full
replay instead keeps the on-disk log tamper-evident (every past state is reconstructible from the
unmodified entries) while still satisfying TOR-06-gIrS165's "the suppression itself [is] a new
entry" literally rather than figuratively.

## 45. Dependency Detection Is Patch-Name Matching, Not a Generic Field Graph

**Decision:** A change can optionally declare `patch_created`/`patch_referenced` (both
`Option<String>`); `ChangeLog::dependents_of` finds every live change whose effective
`patch_referenced` equals another change's `patch_created`.

**Rationale:** TOR-06-XJQfbcf's own example ("change #41 references a patch created by change
#37") is a patch-name dependency, and no TOR in this epic asks for a more general field-level
dependency graph (e.g. "change B edited a field change A also touched"). A generic graph would
be unused machinery; this two-field model is the minimal shape the TOR's Given/When/Then
actually exercises, and a later epic can extend `ChangeEntry` further if a richer dependency
kind is ever required.

## 46. History & Trust's File Read Is Synchronous; `Loading` Exists but Is Never Visibly Reached

**Decision:** `HistoryTrust::open` reads `<name>.history.jsonl` synchronously (no background
thread, unlike the Mesh/Geometry Workspaces' long-running external processes) and resolves
straight through `ScreenState::Loading` to Empty/Populated/Error within the same call.

**Rationale:** The S-06 wireframe's switcher includes a Loading state with its own region text
("Loading change history…"), and `CLAUDE.md`'s UX Baseline requires every data-bearing screen to
render all four states — so the state, its text, and `render_loading_state` all exist and are
directly unit-tested. But a local file read of this size has no observable latency worth a
background thread and a second render pass; unlike Mesh Workspace's `blockMesh`/`snappyHexMesh`
run, there is nothing here for a progress indicator or a Cancel control (CLAUDE.md's
Progress feedback rule) to attach to.

## 47. checkMesh Output Is Parsed From the Real Format, and an Empty Table Is an Error

**Decision:** `meshing::quality_parser::parse_checkmesh_output` reads the `checkMesh` text as OpenFOAM
prints it, and every checkMesh-derived value is shown exactly as printed. Zero parsed checks, a missing
summary line, or an unreadable value returns an error. It is never treated as a pass.

**Rationale:** The first version parsed an invented line format, so real output produced zero rows, and
`all()` over an empty list unlocked Case Setup. A failing gate that silently passes is the worst outcome
for a numerical-trust tool, so an unreadable result must stop the workflow (REIorbV wrapup, TOR-02-O3QQncJ,
TOR-02-eWkXWt8). The named limits (non-orthogonality 70°, skewness 4, aspect ratio 1000, volume ratio 0.01)
cite OpenFOAM's checkMesh source (`crates/meshing/src/quality_parser.rs`).

## 48. OpenFOAM Programs Run Through an Argument-Only WSL Invocation

**Decision:** Every OpenFOAM program starts as `wsl.exe -d <distribution> --exec bash -c <fixed script>
orion-openfoam <bashrc> <program> <args…>` (built by `wsl2_bridge::openfoam_exec_argv`). The fixed
script sources the OpenFOAM `bashrc` and `exec`s the program. User data (case path, arguments) is passed
only as positional parameters.

**Rationale:** Before this, a meshing run could not reach the real backend: the raw Windows `-case` path
was passed through, and the OpenFOAM environment was never loaded. `--exec` avoids a Windows-side shell
entirely, and the CLAUDE.md Security Baseline forbids interpolating case paths into a `wsl.exe -e sh -c`
string. The shared metacharacter check is defense in depth, not the primary control
(`crates/wsl2-bridge/src/lib.rs`). The default bashrc is `/usr/lib/openfoam/openfoam2406/etc/bashrc`, and the
distribution name is still hardcoded to `Ubuntu` (see Known Issues).

## 49. Failed Cells Are Mapped From the polyMesh and Checkmesh Sets, Not From Triangle Indices

**Decision:** Clicking a failed check highlights the cells that check names. `meshing::poly_topology::PolyTopology::load`
reads `constant/polyMesh` plus the `checkMesh -writeSets` sets, and `failed_cells_for_check` maps a set to its
cells and faces. `MeshViewport::set_highlighted_cells` draws exactly those cells' faces.

**Rationale:** The first version used checkMesh's volume-cell IDs as STL triangle indices, which highlighted the
wrong geometry. This was a TOR-02-Yo3vqyT failure found at wrapup. Mapping through the real polyMesh is the same
trust rule as Post-Processing (decision 40): read what OpenFOAM actually wrote. Checkmesh set-file names
(`-writeSets`) are taken from OpenFOAM source, not a live run, and are confirmed by the nightly validation gate.

## 50. The Suggested Fix Changes a Setting Before Re-meshing

**Decision:** `meshing::suggested_fix::suggest_fix` carries a concrete change: when non-orthogonal cells lie at a
sharp feature (a dihedral edge above 30°, from `sharp_feature_edges`), it raises the surface refinement level
there (`level (0 1);` in the next `snappyHexMeshDict`). "Apply and Re-mesh" applies that change before the run.

**Rationale:** The first version re-ran with unchanged settings, so the "fix" changed nothing (TOR-02-tJ0k0k0 at
wrapup). The rule is still one documented pattern, not a general optimizer (see Known Issues). It is also checked
geometrically, not just by failed-check name.

## 51. Modal Focus Is Filtered Before Each Frame; Tab Bodies Scroll; `error` Has Its Own Token

**Decision:** The Mesh Workspace's modal Override dialog disables the background and filters Tab through
`OrionApp::raw_input_hook` (which delegates to `MeshWorkspace::filter_modal_input`), so focus cannot leave
the dialog. The History & Trust suppress and dependency-conflict dialogs are filtered the same way (Epic notBBDU). Every tab body renders inside a vertical `ScrollArea`, so a 1024×768 window never clips a
control. Error text uses a dedicated `error` theme token that clears 4.5:1 against `fill` and `paper` in both themes.

**Rationale:** A focus trap inside `egui`'s per-widget focus logic does not stop Tab from escaping a modal, so the
filter runs at the input level. The `ScrollArea` is the UX Baseline layout floor (CLAUDE.md, TOR-01-4yTl4vG). The
contrast test reads the rendered visuals, following decision 7, not just the raw token value.

## 52. A Watertight Surface Wrap Is a Voxel-Grid Boundary, Not a Surface Fit

**Decision:** `geometry::wrap::wrap_surface` is a voxel-band wrap. With wrap resolution `h`, the surface is voxelised
on cubes of edge `s = h / 2.5`; a cell is occupied only when all 8 corners lie within `t = h − s/√2` of the original
surface. The wrapped surface is the boundary of the occupied set, so it is closed (0 open-edge loops) for any input,
including one Repair left open. Every point of the wrapped surface is within `h` of the original, not just its
vertices. The wrap reports the two-way (Hausdorff) deviation, sampled every `h/16` on both surfaces.

**Rationale:** The guarantee holds by construction, so the TOR's closed-and-bounded requirement does not depend on
how well the wrap resembles the input. An approximate fit was acceptable because the TOR bounds the deviation but does
not demand a tight one. Distance queries go through a uniform-grid triangle index, and only voxels next to the surface are visited, so the
cost scales with surface area rather than bounding-box volume (decision 74 covers the background run).

## 53. One Core Stays on the Serial Path; More Cores Add Decompose and Reconstruct Stages

**Decision:** With `num_cores == 1`, `meshing::runner` and `run_control::session` keep their pre-existing single-process
sequences exactly. Only `num_cores > 1` enters the decompose → parallel → reconstruct staging (`decomposePar`,
`snappyHexMesh -parallel`, `reconstructParMesh`; and `Decomposing`/`Solving`/`Reconstructing` in `RunSession`).
Default core count is physical cores − 1.

**Rationale:** Every earlier TOR assumed serial execution, so making the parallel path additive means no prior tested
behavior changed. The alternative, rewriting the sequencing for all cases, would have forced re-verification of every
earlier TOR. The default count comes from `wsl2_bridge::physical_core_count()` (decision 73), not logical cores, and
is tested by injecting 8 physical cores and seeing 7.

## 54. Monitored-Quantity Convergence Stops the Run Through the Existing Cancel, and Keeps the Last Write

**Decision:** A monitored quantity (Cl, Cd, or Cm) converges when its spread over a window falls under the user's tolerance
(`run_control::convergence::is_converged`). That starts a FinalWrite stage: `controlDict` gets `stopAt writeNow;`, the solver writes its current
time directory (per processor when parallel), and the run waits up to `FINAL_WRITE_TIMEOUT` (120 s) before it is
stopped. A timeout is stated on screen. Afterwards `stopAt` is restored, `startFrom latestTime;` is set, and a
parallel run is reconstructed.

**Rationale:** TOR-04-vLvHbD1 requires a final write. The first version ended the run with a plain kill and relied on
`writeInterval 1`, which left no final write for a parallel run and skipped `reconstructPar`. Asking the solver for
its own write (`stopAt writeNow;`) makes the final state come from OpenFOAM, and the bounded wait with a stated
fallback keeps the UI from hanging. The residual criterion still works independently.

## 55. Force Coefficients Are Parsed in Both OpenFOAM Layouts, Detected From the File Name

**Decision:** `run_control::force_coeffs::ForceCoeffsFileFormat` reads OpenFOAM 11's `forceCoeffs.dat` (`Time Cm Cd Cl …`)
and ESI OpenFOAM v2406's `coefficient.dat`. The format is detected from the file name.
`find_force_coeffs_file` looks for either name. v2406's aircraft pitching moment is the `CmPitch` column, not `Cm`.
The real v2406 header is `Time Cd Cd(f) Cd(r) Cl Cl(f) Cl(r) CmPitch …`, not the documented column set, so the
columns are read by name from the file's `# Time …` header (decision 106). Epic KkBQccl confirmed this on a real run.

**Rationale:** The two versions write different layouts, and CLAUDE.md targets both. The v2406 column set comes from OpenFOAM's
published function-object documentation, not a live v2406 run, so the nightly validation gate must confirm it.

## 56. Forces and forceCoeffs Share One `functions {}` Block in `controlDict`

**Decision:** `case-writer` appends the `forces` function object (one block per Wall-role patch) and the `forceCoeffs`
function object into one `functions {}` block via `case-writer::functions_block`. A second writer inserts into an existing block
rather than adding a sibling. The forces moment centre was first the origin constant `dict_writer::MOMENT_CENTRE`, and the same
value was written as `CofR` in both blocks. Epic KkBQccl replaced the constant with the user's moment
centre (decision 103), which both blocks now write as `CofR` when force monitoring is on.

**Rationale:** OpenFOAM does not merge two sibling `functions {}` blocks. Two epics (QS1WSmb and cWg5k62) both write this file, so
the merge rule makes them mergeable in either order. The moment centre is a parameter, which Epic KkBQccl then exposed as a user control
without rewriting the writer.

## 57. Derived Fields Use Divided Differences, and Wall Quantities Assume a No-Slip Linear Profile

**Decision:** Vorticity, Q-criterion, and velocity gradients use directional divided differences along each cell's `cell_neighbours`
links (central when both sides exist, one-sided otherwise). Wall shear stress and y+ assume a no-slip wall and a linear tangential
profile from the wall face to the owner cell's center. `nu` is read from `constant/transportProperties` (v2406) or
`constant/physicalProperties` (OpenFOAM 11).

**Rationale:** A one-sided divided difference is exact for an affine field whatever the step size, and it needs no boundary-face value
(a flux-based Green-Gauss reconstruction would need one). That fits this MVP's near-structured `snappyHexMesh` output. The reference
fixture, a 10-cell rigid rotation, reconstructs exactly, so the analytic check holds to floating-point precision. A non-positive or
missing `nu` yields a named "unavailable" message, never a default value (CLAUDE.md, no silent fallbacks). A wall patch is any
`constant/polyMesh/boundary` entry with `type wall;`, not Case Setup's Wall role, so a case built outside the app still gets
wall-based fields and forces.

## 58. Forces Output Has Two Layouts, and a Malformed Mesh Is Rejected at Load

**Decision:** `post_processing::forces_reader::read_patch_forces` tries OpenFOAM 11's nested-parens `forces.dat` first, then v2406's
flat `force.dat`/`moment.dat`. A patch with no output in either layout shows a named message naming both expected paths.
`load_poly_mesh` validates owner/faces counts, vertex indices, that every point is finite (NaN and infinity are rejected), and each boundary patch's face range (with `checked_add`) before anything
is built from them, returning `PostProcessingError::Incomplete`.

**Rationale:** An unreadable forces file should be reported, not dropped, so the Force Breakdown table never silently omits a patch. A
partially written or malformed mesh must produce the screen's Error/Retry state, the same behavior TOR-05-NdYX1ws requires for a
partial time-directory write, rather than a silently wrong derived field. Layout and format parsing are checked against hand-written
fixtures; a real solver run is the validation gate's job.

## 59. The Written Case Is a Complete Steady RANS Case for Both OpenFOAM Versions

**Decision:** One written case runs unedited under OpenFOAM v2406 (ESI) and OpenFOAM 11 (Foundation).
It carries both property-file sets: `transportProperties` and `turbulenceProperties` for v2406, and
`physicalProperties` and `momentumTransport` for OpenFOAM 11. Each version ignores the other's files.
`fvSolution` has solvers and relaxation for p, U, k, and epsilon or omega, plus a `SIMPLE {}` block for
v2406 and a `PIMPLE {}` block for OpenFOAM 11. `fvSchemes` includes `div((nuEff*dev2(T(grad(U)))))`.
The 0/ fields carry `0/nut`, `0/epsilon` or `0/omega` with their own dimensions, and wall functions
(`nutkWallFunction`, `kqRWallFunction`, `epsilonWallFunction` / `omegaWallFunction`) on Wall-role patches.

**Rationale:** The wrapup of Epic OD4mavv found that the first writer produced a case `simpleFoam` could not
run: no k/epsilon solvers or relaxation, no `nut` field, no viscosity file, `epsilon` reusing k's value and
dimensions, no `omega` for kOmegaSST, zeroGradient on walls, and the blockMesh `domain` patch missing from
every field file (TOR-03-2PuprqL). The fix is per-file keyword tests for both turbulence models. Those tests
check text, not a solver run, so a real run stays the nightly WSL2 gate's job.

## 60. Viscosity and Length Scale Are Declared, Visible Defaults; Inlet Velocity and Intensity Are Not

**Decision:** Kinematic viscosity defaults to air at 20 °C (ν = 1.5e-5 m²/s) and the turbulence length
scale defaults to 0.07 × the geometry chord. Both appear in their field with a "Default: …" hint and are
editable. Without a known chord, the length scale stays empty and required. Inlet velocity and turbulence
intensity have no default. The earlier silent values (0.0 m/s velocity, 5 % intensity) were removed.
The inflow k, epsilon, and omega follow from intensity and length scale: `k = 1.5 (U I)²`,
`epsilon = C_mu^0.75 k^1.5 / L`, `omega = k^0.5 / (C_mu^0.25 L)`, with C_mu = 0.09.

**Rationale:** CLAUDE.md forbids silent fallbacks for physical parameters. Declaring a default and showing it
makes the value the user's, not the code's. TOR-03-IKDRVS2's Given sets only velocity and intensity, so
the two prefills keep that path solvable. The owner chose this at wrapup over making both required fields.
Air at 20 °C is from Çengel & Cimbala Table A-9, and the 0.07 × chord length scale is from Versteeg &
Malalasekera §9.10 (both cited in `wizard_state.rs`).

## 61. Known Limits of the Case Writer's Scope

**Decision:** The written case covers steady incompressible RANS only (`SolverFamily` has one variant).
Its patch handling covers Inlet, Outlet, Wall, and Freestream. Constraint patches (`empty`, `symmetry`, …)
are written from their mesh type and need no role.

**Rationale:** No anchor TOR asks for transient, compressible, or multiphase setup; those solver families are
out of OD4mavv's scope. The role model is the minimum that makes every patch of a real blockMesh/snappyHexMesh
case writable (decision 31).

## 62. Case Edits Are Recorded on Completion, Not per Keystroke

**Decision:** The Case Setup Wizard records an edit when it completes: focus loss or Enter in a text field,
a selection change, Reset, step navigation, or leaving the tab. Undo and redo record their own edits. Project
load and crash recovery only re-baseline the queue and never append history. `flush_case_history` writes the
queued edits in one atomic `append_entries`; if the write fails, the edits are re-queued and written ahead of
the next committed edit rather than dropped.

**Rationale:** TOR-06-euXu5ZG needs every edit with its old and new value, but a per-keystroke entry would
flood the log with intermediate text and make "old value" meaningless for a field the user is still typing
in. Recording on completion gives one entry per deliberate change. Re-queueing on failure keeps the
"never silently lost" promise without making the UI thread wait on a retry loop.

## 63. Suppression Replays Every Other Live Edit; Rows Stay Oldest-First

**Decision:** `ChangeLog::rebuild_full` rebuilds the case from the whole log minus the suppressed change(s).
Each field starts from its first recorded `old_value`, and live edits then apply last-write-wins. The result
is all-or-nothing: rebuilt values are checked, appended to disk, and only then applied to the live wizard and
project, which rewrites the dictionaries if the case was already written. The diff shown to the user lists
exactly the fields whose values changed (before → after). Table rows stay oldest-first so each row's position
matches its "#".

**Rationale:** Starting from the first `old_value` returns a field to its pre-history value when the suppressed
change was its only edit, which is what "as if that change had never been made" requires. Last-write-wins
keeps later edits to the same field in effect. Writing to disk before applying in memory means a failed write
leaves the live case unchanged. The earlier version computed the rebuild but never applied it, which the notBBDU
wrapup found and fixed (TOR-06-iTPXv3J).

## 64. Only Field Edits Are Suppressible; Override and Meta Entries Show a Dash

**Decision:** Only entries of kind `field_edit` (with a field and a new value) can be suppressed. Mesh-quality
override entries (`mesh_quality_override`), suppression, restoration, and dependency-resolution entries show "—"
in the Suppress column, and `rebuild_full` skips them. `ChangeEntry::is_suppressible` is the single test for this.

**Rationale:** An override is a gate decision (it unlocks Case Setup), not a case-field edit, so replaying the
log without it changes no case value. Suppressing a meta entry would have no defined replay effect. Keeping
the rows visible, but not actionable, preserves the audit trail.

## 65. Case Loading Runs Off the UI Thread, Can Be Cancelled, and Names Each Failure

**Decision:** `post_processing::case_loader::load_case` reads the mesh, the result fields, `nu`, and the solver name on a background thread, checking a shared cancel flag between steps. The Loading state shows progress from its first frame and offers Cancel once the load has taken 10 seconds (`CANCEL_AFTER`). Each failure has its own `CaseLoadError` variant and message: `DecomposedOnly` (only processor directories exist), `NoResults` (no results written yet), `MeshMissing`, `MeshUnreadable`, `Incomplete` (a missing `U` or `p`, or a damaged field file), and `Cancelled`.

**Rationale:** Parsing a large polyMesh and its fields on the UI thread would break the 50 ms frame budget and leave Cancel unusable. Separate variants give the user a different next action for each case (reconstruct a parallel run, start a run, or restore a damaged mesh), which the error-message standard requires (TOR-05-NdYX1ws).

## 66. Each Viewport Owns Its GPU Buffer, and Post-Processing Colours the Boundary by Field

**Decision:** `MeshViewport` keeps its vertex buffer per viewport (`vertex_buffers`, keyed by viewport id). `set_colored_mesh` uploads the boundary surface with one colour per triangle, taken from the selected field through the `FIELD_COLORMAP` theme tokens. The Mesh Workspace and Post-Processing each hold their own `MeshViewport`.

**Rationale:** A single shared buffer let one screen show the other's mesh. Per-viewport buffers keep each screen's case independent, and the colours come from theme tokens rather than literals, as the theme-token rule in `theme.rs` requires.

## 67. Field Units and the Solver Come From the Case Files, Never From a Default

**Decision:** Each field's unit label comes from its own `dimensions [...]` entry. A field file without one is labelled `UNITS_UNKNOWN`, shown by name rather than guessed. The solver name is read from the `application` entry in `system/controlDict`; if that entry is unreadable, the error is kept and shown, not replaced by a default. The report states "no point picked" when no point was chosen, rather than reporting a value at the origin.

**Rationale:** CLAUDE.md forbids silent defaults for physical parameters. The first Post-Processing version hard-coded `simpleFoam` in the report and reported a pick at (0, 0, 0) when none had been made. Both were wrong for a report meant to describe the run that actually happened (wrapup of jNF7Dy7, TOR-05-7Bqk6Wh).

## 68. Disabled Workflow-Bar Tabs Are Drawn as Labels

**Decision:** A workflow-bar tab whose gate is closed (`OrionApp::tab_enabled` is false) is drawn with `ui.add_enabled(false, egui::Label)`, not as a disabled button. Open tabs stay ordinary buttons.

**Rationale:** In egui 0.28 a disabled button briefly took Tab focus and then dropped it, so Tab jumped back to the first tab and Post-Processing could not be reached by keyboard. A label is not in the focus order, so Tab moves straight to the next enabled tab (wrapup of jNF7Dy7, the UX Baseline keyboard rule).

## 69. RunRecord Carries the Converged Iteration

**Decision:** `RunRecord` gained an optional `final_iteration`, which Run & Monitoring sets from the last residual sample when a run ends. Older history files without the field still load, because the field defaults when absent.

**Rationale:** Post-Processing needs to state the iteration at which the run converged, and the run's own record is the only place that value is kept. The field is optional so an existing `<project>.runs.json` is never rejected (wrapup of jNF7Dy7).

## 70. Boundary Layers Are Enabled on Every Wall Patch, With Declared Editable Settings

**Decision:** `snappyHexMeshDict` sets `addLayers true` and gives each wall patch its own `nSurfaceLayers` entry.
The settings are `LayerSettings`: 3 layers, expansion ratio 1.2, final layer 0.3, minimum 0.1, all relative to the
local cell size (`relativeSizes true`). These values are visible on the Mesh Workspace, marked "Default:", editable,
and validated before any dict is written. The Layer Coverage table reports, per wall patch, the average layers and
the achieved thickness as a percentage of the requested thickness, read from snappyHexMesh's own `printLayerInfo` table.

**Rationale:** The first version never enabled layer addition and parsed a log line that snappyHexMesh does not
print, so Layer Coverage could not be trusted. The requirement was amended to what the real report contains
(CR-Si9rL7G, TOR-02-u3UOhXx); the earlier "% of faces with the full layer count" is not printed by snappyHexMesh.
The defaults follow OpenFOAM's motorBike tutorial, with three layers rather than one so a wall has a resolved
near-wall profile. Showing them as editable values follows CLAUDE.md's rule against unseen defaults for physical
parameters (`crates/meshing/src/case_writer.rs`, `LayerSettings`; `crates/meshing/src/layer_coverage.rs`).

## 71. `locationInMesh` Is the Validated Material Point, in the Geometry's Own Unit

**Decision:** `snappyHexMeshDict` writes `locationInMesh` from the material point the Mesh Workspace has already
validated (inside the domain and outside the geometry). The point is written in the geometry's own unit, the same
system as the STL and `blockMeshDict` (`scale 1`).

**Rationale:** snappyHexMesh needs a point inside the fluid region to decide which side of the surface to keep. Using
the validated point means meshing cannot start with a point that would keep the wrong region. Keeping one unit for
the whole case is what makes the STL, the blocks, and the point agree. That unit is a cross-cutting decision with
its own Known Issue below.

## 72. `forceCoeffs1` Is Written From Wizard Inputs at Case Write

**Decision (as built by Epic cWg5k62; amended by KkBQccl):** `case-writer`'s `write_case` adds a `forceCoeffs1` function
object to `controlDict` from the wizard's validated inputs. `magUInf` is the inlet velocity. Epic KkBQccl made the
force references user-entered with no chord prefill, and the object is written only when force monitoring is on
(decision 103). `rhoInf` is now the user's freestream density, not a fixed 1. A re-write replaces the earlier
`forceCoeffs1`.

**Rationale:** The function-object helper existed but had no production caller, so no real run wrote `forceCoeffs`
and the Cl/Cd/Cm plot stayed empty (TOR-04-PAzJ5Rl). Writing it from the same validated inputs as the solver's
freestream means the coefficients are normalised with the case's own speed and reference length. A declared
`lRef` and `Aref` are never silent: KkBQccl requires the user to enter them with no prefill, following decision 60's rule (decision 103).

## 73. The Default Core Count Is Physical Cores − 1, Shared, and Never Silently Guessed

**Decision:** `wsl2_bridge::physical_core_count()` reads Windows' `GetLogicalProcessorInformationEx` with
`RelationProcessorCore`. The default is physical cores − 1. One project core count is persisted and shared by the
Mesh Workspace and Run & Monitoring. If detection fails, the core-count field shows the reason and Run and Mesh are
refused until the user fixes the value.

**Rationale:** The earlier default used logical cores, with an `unwrap_or(2)` that silently replaced a failed
detection. That made the default wrong on hyper-threaded machines and hid the failure (TOR-04-RGQuJRC). Two
separate core counts could also disagree between meshing and solving. This refines decision 53, whose default
was described in terms of logical cores in the first version.

## 74. The Surface Wrap Runs in the Background and Its Deviation Is Measured

**Decision:** `GeometryWorkspace::submit_wrap` starts the wrap on a background thread. Progress is shown while it
runs, and a "Cancel wrap" control stops it through a shared cancel flag. The reported deviation is the two-way
Hausdorff distance, sampled on both surfaces, and it is checked by an independent brute-force sampler in the tests.
The resolution is entered in mm and converted through the project unit.

**Rationale:** The first version ran the wrap on the UI thread, measured deviation only at wrapped vertices with the
same distance function it had used to build the surface (so the check was not independent), and passed a mm value as
mesh units (the original wrap requirement, since superseded by TOR-01-puC1MPt). Each of those would let an unverified surface look verified. The background run keeps
the window responsive, as decision 22 requires for import.

## 75. Surface Wrap Is a Voxel Grid, Watertight by Construction

**Decision:** When `Repair` cannot close a surface, the Geometry Workspace's Wrap Surface panel
replaces it with a voxel-grid wrap at the user's resolution. A grid cell is occupied only when all
eight of its corners lie within that resolution of the original surface. Every empty cell the occupied
band encloses is then filled (issue #44), so the wrapped surface, the boundary between occupied and unoccupied
cells, is one outer shell with no inner cavity. Through-holes stay open. The panel reports two deviations,
each labelled: the largest deviation of the wrapped surface from the original, which is bounded by the
resolution (TOR-01-puC1MPt), and the largest deviation of the original from the wrapped surface, which is not
bounded (walls of overlapping parts end up buried inside the filled solid) and is shown so a bridged slot is never
hidden. The panel's second line says so on screen ("not bounded by the wrap resolution; includes walls buried
inside the wrapped solid").

**A closed internal void in a real part is filled, by design.** A sealed cavity inside a part (a hollow casting, a
closed tank) is not told apart from the empty core the band leaves inside every solid, so the wrap fills it. Why: the
wrap exists to give external flow one outer surface to mesh around. A fluid cannot reach a sealed void, and keeping
its inner shell is what made a material point in the core pass the inside check and let snappyHexMesh mesh the
cavity (issue #44). A user who needs an internal sealed volume should not wrap that part, and should repair it
instead. Gaps narrower than about twice the band depth (2.86 mm at a 2 mm wrap resolution) are bridged for the same
reason: the wrap treats them as closed, and the original-to-wrapped line shows how far that moved the surface.

**Rationale:** Because every emitted vertex is bounded by the resolution, the result is structurally
closed (zero open-edge loops) for any occupancy pattern. The bound is provable, while a tight fit is
not. TOR-01-puC1MPt and TOR-01-15Ha9W0 require the bound, not a tight fit. Distance queries use a uniform-grid triangle index (`TriangleIndex`), so each band query visits only nearby
grid cells, and the wrap runs on a background thread (decision 74) (`crates/geometry/src/wrap.rs`).

## 76. The Parallel Path Is Added Beside the Serial Path, Not in Place of It

**Decision:** `num_cores` of 1 never enters a decompose or reconstruct step, in either
`meshing::runner::run_mesh_sequence` or `run_control::session::RunSession`. Only `num_cores > 1`
uses the new `DecomposePar` / `ReconstructParMesh` and `Decomposing` / `Solving` / `Reconstructing`
stages.

**Rationale:** Every earlier TOR and test assumed serial execution. Keeping the serial path
unchanged means no tested behavior moved, and the parallel change is purely additive
(`crates/meshing/src/runner.rs`, `crates/run-control/src/session.rs`).

## 77. Monitored-Quantity Convergence Is Independent of the Residual Criterion

**Decision:** A run is Converged when a chosen quantity (Cl, Cd, or Cm) has a spread under
`tolerance_percent` of its mean across the last `window` samples. This evaluator is separate from
the residual criterion and may fire first. Stopping uses the existing `cancel()` path. No extra
checkpoint step is added.

**Rationale:** TOR-04-vLvHbD1 names a monitored quantity, not residuals. The case's
`writeInterval 1` already writes a time directory every iteration, so a stopped run can be resumed
from its last write without new code (`crates/run-control/src/convergence.rs`).

## 78. One Shared `functions {}` Block in `controlDict`

**Decision:** Every writer that adds a function object to `system/controlDict` (the per-patch
`forces` objects, the `forceCoeffs` object) merges into one existing `functions {}` block. It finds
the block with a balanced-brace scan and inserts into it rather than appending a sibling. The
`decomposeParDict` and `forceCoeffs` writers live in `crates/case-writer`, so meshing and run-control
share them.

**Rationale:** OpenFOAM does not merge two sibling `functions {}` dictionaries, and only one would be
read. Merging makes the two writers' order irrelevant (`crates/case-writer/src/functions_block.rs`,
`dict_writer.rs`).

## 79. Force Output Is Read in Whichever Layout the Installed OpenFOAM Writes

**Decision:** The two OpenFOAM targets name and lay out function-object output differently. OpenFOAM
11 writes `postProcessing/<name>/<time>/forces.dat` in nested parentheses, and `forceCoeffs.dat` with
`Time Cm Cd Cl …` columns. ESI v2406 writes flat `force.dat` and `moment.dat` files, and
`coefficient.dat` with `CmPitch` in place of `Cm`. The readers try the nested or named layout first
and then the other. If a patch's output exists in neither layout, the message names that patch and
both expected paths.

**Rationale:** `CLAUDE.md` targets both versions, and neither layout had been confirmed against a
real run when this was written. Epic KkBQccl confirmed both on real v2406 and OpenFOAM 11 runs (decisions 103–106). A silent empty table would look like zero force
(`crates/post-processing/src/forces_reader.rs`, `crates/run-control/src/force_coeffs.rs`).

## 80. Velocity Gradients Use Directional Divided Differences, Not Green-Gauss

**Decision:** Each gradient component is a divided difference along the dominant axis of each
`cell_neighbours` link. It is central when both neighbours exist and one-sided when only one does.
Vorticity and Q-criterion are built from these gradients.

**Rationale:** A Green-Gauss flux reconstruction needs a face value at every face, including
boundary faces. Boundary condition types are not modeled here. A one-sided difference of an affine
field is exact at any step size, so it reconstructs the reference fixture exactly and is a reasonable
approximation for the smooth fields that post-processing shows
(`crates/post-processing/src/derived_fields.rs`).

## 81. Wall Shear and y+ Need a Valid Kinematic Viscosity, or the UI Says So

**Decision:** `nu` is read from `constant/transportProperties` (v2406) or
`constant/physicalProperties` (OpenFOAM 11). A non-positive value is rejected. If neither file gives
a valid `nu`, wall shear stress and y+ are unavailable. The selected field then shows a named
"unavailable: no valid kinematic viscosity" message rather than a default value or a silently
missing field.

**Rationale:** The project rule against silent fallbacks for physical parameters (`CLAUDE.md`
Numerical Rules). A missing viscosity would otherwise produce plausible-looking but wrong
wall quantities (`crates/post-processing/src/derived_fields.rs`).

## 82. Mesh Consistency Is Checked at Load

**Decision:** `load_poly_mesh` checks that the owner and faces counts match, that every face vertex
index is in range, and that every patch's `startFace..startFace+nFaces` lies inside `faces`, using
`checked_add`. Failures return `PostProcessingError::Incomplete`. The face-center, face-normal, and
wall-face helpers return errors instead of skipping out-of-range indices.

**Rationale:** A partially written or malformed mesh should reach the screen's Error state with
Retry. It must never produce a silently wrong or partial derived field, which is the same failure
mode TOR-05-NdYX1ws covers (`crates/post-processing/src/poly_mesh.rs`).

## 83. Wall Patches Are Read From the Mesh Boundary File, Not App State

**Decision:** A wall patch is any `constant/polyMesh/boundary` entry with `type wall;`. This is
independent of `case-writer`'s own Wall role.

**Rationale:** Consistent with decisions 40 and 43. A case built entirely outside the application
still gets correct wall-based fields and a Force Breakdown (TOR-05-jOrfkkV, TOR-05-vVxfHwY).

## 84. The GCI Follows Celik et al. (2008) With Measured Cell Counts

**Decision:** The representative cell size is `h = N^(-1/d)` for `N` cells, taken from the measured
counts in `constant/polyMesh/owner`. The refinement ratios `r21` and `r32` come from those measured
meshes, not from the requested ratio, because snappyHexMesh never produces exactly `r³` times the
cells. The order iteration handles `r21 ≠ r32`. The safety factor is `Fs = 1.25`. App studies use
`d = 3`.

**Rationale:** The method is validated two ways: against the published worked example (Table 1)
within 1 % (MSH-39), and against a manufactured 2:1 solution to 1e-9. Named `GciError`s replace
silent defaults for a zero difference, a zero fine value, a non-finite input, a ratio not greater
than 1, or a non-converging iteration (`crates/numerical-trust/src/gci.rs`).

## 85. All Three Runs Share One Queue, and a GCI Waits for All Three

**Decision:** The original case is solved again in `mesh-0` rather than reusing an earlier run, so
all three results share solver settings and run conditions. A GCI is shown only after all three cases
succeed. Any failure stops the study with a named reason. A run that does not meet its convergence
criteria still gives a usable value. Its iterative convergence is reported separately in the
credibility record.

**Rationale:** A GCI computed from runs with different settings or a partly failed study would
overstate confidence (`crates/numerical-trust/src/study.rs`).

## 86. Refined Meshes Are Made by Scaling the Background Mesh

**Decision:** `prepare_study` copies the case to `convergence-study-<id>/mesh-0..2`. It multiplies the
blockMesh background cell counts by `r` and `r²`, and omits `polyMesh`, `postProcessing`, processor
directories, and non-zero time directories. snappyHexMesh refinement levels are relative to the
background mesh, so scaling the background scales the whole mesh. Both refined meshes are then meshed
again. The copy runs on a background thread: `submit_form` spawns `prepare_study_cancellable`, so the UI
frame is not blocked and the study can be cancelled while it copies.

**Rationale:** Refinement levels stay consistent across the three meshes without rewriting any
refinement settings. Copying solver output would make a study depend on earlier runs
(`crates/numerical-trust/src/study.rs`, `prepare_study`).

## 87. The Asymptotic-Range Check Is Shown With Its Band

**Decision:** The asymptotic-range check tests whether `GCI_32 / (r21^p · GCI_21)` lies within ±10 %
of 1 (`ASYMPTOTIC_BAND`). The band is displayed beside the result.

**Rationale:** A bare "Pass" with no stated threshold cannot be checked by a reviewer. Showing the
band keeps the verdict explainable (`crates/numerical-trust/src/verdict.rs`, TOR-07-oj6yD5f).

## 88. Starting a Study Writes No Change-History Entry

**Decision:** Creating a convergence study does not append a `ChangeLog` entry.

**Rationale:** A study does not edit the case. A "Suppress this change" action on it would have no
meaning, and no TOR requires the entry (`crates/numerical-trust/src/study.rs`).

## 89. Credibility Bases Are Chosen per Run, and Tolerances Come Only From the Specification

**Decision:** Each run has its own saved basis choices in `<project>.credibility.json`. Mesh
convergence comes from the latest completed study for the case. Iterative convergence comes from the
selected run's `Converged` status. Reference-library entries carry only tolerances from the
specification's acceptance criteria (MSH-39, PHY-20/PST-08, MSH-13, MSH-07, ADV-04). A basis that
cites an unknown library id is a named error and is never shown as Done. The credibility card always
lists all four items, and any missing one reads "Not Done".

**Rationale:** The record must not claim evidence that does not exist, and no tolerance may be
invented. Catalogue cases with no stated tolerance are left out
(`crates/numerical-trust/src/credibility.rs`, `reference_library.rs`).

## 90. Attach to Report Passes Plain Lines, Not a Crate Dependency

**Decision:** The credibility card hands its report lines to the app, which stores them on the
Post-Processing screen. `post_processing::report::append_credibility_section` takes plain strings.
The confirmation toast is a timed text line (4 s).

**Rationale:** `numerical-trust` depends on `post-processing`, so `post-processing` cannot depend on
`numerical-trust` without a cycle. The app had no toast widget yet, so a timed text line was used
(`crates/post-processing/src/report.rs`, `crates/app/src/screens/credibility_record.rs`).

## 91. S-06 Scrolls as One Body, and Its Region Titles Are Not Headings

**Decision:** The History & Trust body, containing the Change History, convergence, and credibility
regions, renders in one vertical `ScrollArea`. Region titles are strong labels, not headings, so the
screen keeps one visible heading.

**Rationale:** With about 20 change entries, the credibility card and Attach to Report were below
the 1024x768 minimum window and could not be reached (UX Baseline layout floor). A second heading on
the screen would break the navigation rule (decision 14).

## 92. Derived Fields Are Computed Once per Load, and a Gradient Is Never Silently Zero

**Decision:** `post_processing::derived_fields::compute_derived_fields` runs once on the background case loader
(`case_loader::load_case`) and stores every derived field. `PostProcessing` never recomputes a field per frame.
The S-05 screen keeps its view text in a `ViewCache`, rebuilt by `refresh_view` when an input changes (load,
field colouring, cut plane, pick, field selection), not on each redraw. A gradient is never a guessed zero: a
cell with no neighbour along an axis the mesh resolves is a `GradientError`. Only an axis with no neighbour link
anywhere (`resolved_axes`, the empty direction of a one-cell-thick case) has a zero gradient by definition.
Wall shear and y+ refuse a non-positive wall distance or `nu`.

**Rationale:** A per-frame recomputation would break the responsiveness budget, and the cache keeps per-frame
file I/O off the screen. A zero gradient on a resolved axis would give a plausible but wrong vorticity or
Q-criterion, which is the silent fallback CLAUDE.md forbids (`crates/post-processing/src/derived_fields.rs`,
`crates/app/src/screens/post_processing.rs`).

## 93. Forces Settings Are Read Back From the Written Case, and Force Units Follow From p

**Decision:** `forces_reader::read_forces_settings` reads `CofR` and `rhoInf` from each `<patch>_forces` block in
`system/controlDict`. `read_force_breakdown` reads each wall patch's force rows once per load (and again only on
Reload Results). `ForceUnits` is chosen from `p`'s dimensions and `rhoInf`: a kinematic `p` with `rhoInf = 1`
gives "per unit density" (m⁴/s², m⁵/s²); a kinematic `p` with another `rhoInf` gives newtons scaled by that
density; a `p` in Pa gives newtons. A kinematic `p` with no `rho rhoInf;` entry, or a `p` in any other unit, is
a named error rather than a guessed unit. Since Epic KkBQccl, a `rhoInf 1` with the ORION density marker
reads as newtons, and one without the marker reads as per unit density (decision 105).

**Rationale:** The table header and units note must describe what the solver actually wrote, not an assumed
setting. Reading `CofR` and `rhoInf` from the case, and refusing an unrecognised value, follows CLAUDE.md's rule
against silent defaults for physical parameters (`crates/post-processing/src/forces_reader.rs`).

## 94. The Force Breakdown Is a Collapsible Long Table, Not a Summary Card

**Decision:** The Force Breakdown is a collapsible section, closed by default. Its table has the columns Patch,
Quantity (Force or Moment), Part (Pressure, Viscous, Total), and x, y, z. It sits in one horizontal scroll area,
with a group of rows per wall patch and a Total group. The section header states the moment centre and the
units note. Empty and error states are explicit text, and the error state offers Reload Results.

**Rationale:** One value per cell in a long table stays readable at the 1024×768 minimum. The horizontal scroll
area keeps very long patch names from clipping, and collapsing the section keeps the Populated state compact
while the user works on the fields (`crates/app/src/screens/post_processing.rs`, `render_force_breakdown`).

## 95. Total Pressure Is Refused for a Non-Kinematic p

**Decision:** Total pressure (`p + ½|U|²`) is computed only when `p` is kinematic (`[0 2 -2 0 0 0 0]`). For any
other unit of `p`, the field shows a named "unavailable" message that gives the unit found and the kinematic unit
expected. No value is converted.

**Rationale:** Adding a dynamic head to a pressure in another unit would produce a number with mixed units.
Refusing it, rather than converting, follows CLAUDE.md's no-silent-fallback rule
(`crates/post-processing/src/derived_fields.rs`, `total_pressure` and its "unavailable" message).

---

## 96. An OpenFOAM Installation Is Identified by Distribution and Linux Folder; Only v2406 and 11 Are Accepted

**Decision:** An installation is the pair of WSL2 distribution and Linux folder (`OpenFoamInstallation`). Its version
is read from that folder's own `etc/bashrc` (`WM_PROJECT_VERSION`), never from the folder name. Only v2406 and 11 are
accepted: `FoundInstallation::supported` returns nothing for any other version, so it is never offered for meshing or running.

**Rationale:** Folder names are chosen by the user or by a package and can mislead. Reading the version from the
installation keeps the solver dialect (decision 101) tied to what is really there. Epic 5VCJdAl's Key Decisions;
`crates/wsl2-bridge/src/installation.rs`.

## 97. No Default Installation: Every Backend Is Built for an Explicit Installation

**Decision:** `Wsl2Bridge::for_installation` is the only constructor. Refusals (no installation, several with none
chosen, a missing choice) are decided before any backend exists, so no process starts in WSL.

**Rationale:** The earlier code hardcoded the distribution `Ubuntu` and one bashrc (`DEFAULT_OPENFOAM_BASHRC`). A
default would be a silent choice of solver version, which CLAUDE.md forbids for physical configuration. Epic 5VCJdAl
removed both; the `Ubuntu` Known Issues below are resolved for that reason.

## 98. The Choice Is One Atomic `app-state.json` Entry, Read by the GUI and the CLI

**Decision:** The chosen installation and the added ones live under `openfoam: { chosen, added }` in the GUI's
atomic `app-state.json`. The headless CLI reads the same file.

**Rationale:** One store means a scripted run uses the installation the user picked in the GUI, with no second
setting to keep in step. The file is written atomically, like the project file (decision 21).

## 99. A Single Detected Installation Is Chosen Automatically; Several With None Chosen Is Refused

**Decision:** At startup and on Refresh, if exactly one installation is found and none is chosen, it is chosen and
saved. If several are found and none is chosen, nothing is chosen, and Mesh, Run, and `run-script --headless` refuse
with text that says how to choose one.

**Rationale:** Automatic choice removes a step when there is no real ambiguity (TOR-04-bUeOlDv). With several
installations the application does not guess which version the user wants (TOR-04-b66ezBU, TOR-04-Dlcn7iN,
TOR-04-LbVVre3).

## 100. A Chosen Installation That Disappears Is Named Missing and Never Replaced

**Decision:** If the chosen installation no longer exists, the screen, Mesh, Run, and headless runs name it as
missing and say how to choose another. The application never switches to another installation by itself, even one of
the same version.

**Rationale:** Switching silently would change which solver and version produced the results. The user chose a
specific installation (TOR-04-wjEjkTu, TOR-04-GAvLFt0, TOR-04-uNb7Htu). Verified on the real WSL2 install by removing
the chosen one.

## 101. Each Version Keeps Its Own Solver Command, Selected From the Installation

**Decision:** `SolverCommand` maps the installation's version to its launch: `simpleFoam` for v2406, and
`foamRun -solver incompressibleFluid` for OpenFOAM 11. Interactive runs, convergence studies, and headless runs all
take the command from the chosen installation.

**Rationale:** OpenFOAM 11 runs its incompressible solver through `foamRun`, so the v2406 name cannot be used for both.
One case definition ran to `End` on both versions with relative L2 = 0 against a hand run (TOR-04-FYjFDY2,
TOR-04-3mOGcaL).

## 102. Probes Use Fixed Scripts; User Paths Are Positional Arguments and Never Shell Text

**Decision:** Detection (`DETECT_SCRIPT`, `FOLDER_PROBE_SCRIPT`) is a fixed string. A folder chosen with Browse… is
passed to it as a positional parameter. Browse… accepts only `\\wsl.localhost\<distribution>\…` folders that contain
`etc/bashrc`, and it maps them to a Linux path.

**Rationale:** The Security Baseline forbids interpolating user text into a shell string. A folder named with shell
characters is run through the share listing, the probe, and blockMesh as data; a real test confirmed the marker file
the name tried to create is never written (TOR-04-jhW5K1V).

## 103. Force Monitoring Is an Explicit, Off-by-Default Case Setup Choice

**Decision:** The wizard's "Monitor forces and moments" checkbox is off until the user turns it on. Off writes no
force function object and removes the ones ORION wrote (`forceCoeffs1` and `<patch>_forces`), keeping any
user-written function object (for example `myprobe_forces`). On, the wizard requires, with no prefill: the moment
centre (project unit), freestream density, reference length and area, and the drag and lift directions. These are
written in SI.

**Rationale:** Force coefficients need references that only the user knows, so they are not guessed (CLAUDE.md, no
silent fallbacks; TOR-03-U7VCOFp, TOR-03-N4s1gMg, TOR-03-vR41Xtr). This supersedes the origin-constant moment centre
(decision 56) and the `rhoInf = 1` and chord-prefilled `lRef` of decision 72.

## 104. The Pitch Axis Is Derived as Lift × Drag and Written Explicitly

**Decision:** The user never enters the pitch axis. It is computed as lift × drag and written to `pitchAxis`, so
OpenFOAM 11 uses the same frame OpenFOAM v2406 derives itself (`cartesian(CofR, e3=liftDir, e1=dragDir)`).

**Rationale:** Left implicit, the two versions used different pitch axes and so different Cm signs (issue #63). On real
runs the pitch axis is (0 1 0) on both versions, and Cm has the same sign on both (TOR-03-PgMEjaV).

## 105. A Density Marker Tells a Deliberate Density Apart From a Legacy `rhoInf 1`

**Decision:** Each force block written with monitoring on carries the comment line `// ORION: rhoInf is the
freestream density …` (`DENSITY_MARKER`). The reader's copy of that string is pinned to the writer's by a test. A
block with `rhoInf 1` and the marker means newtons. A block with `rhoInf 1` and no marker (a project written before
this epic) means per unit density.

**Rationale:** Without the marker, a deliberate density of exactly 1 kg/m³ and a legacy unit-density file cannot be
told apart, so the units shown would be wrong for one of them (TOR-05-OmeMQqU).

## 106. Coefficient and Force Columns Are Read by Name From the File Header

**Decision:** The readers take columns from the `# Time …` header line of each output file, not from a fixed position.
Real v2406 `coefficient.dat` is `Time Cd Cd(f) Cd(r) Cl Cl(f) Cl(r) CmPitch …`, which differs from the documented set
in decision 55.

**Rationale:** With the documented positions, the live plot showed Cd(r) as Cl and Cl(f) as Cm on v2406. Reading by
name is correct for both versions' real layouts, and the test uses the real headers (TOR-05-vVxfHwY).

## 107. Force Output Precision Is Raised for Both Versions, and the Earlier Value Is Recorded

**Decision:** On v2406 each force object sets `writePrecision 12`. OpenFOAM 11 honours only the global `controlDict`
`writePrecision`, so with monitoring on it is raised to 12, and the previous value is recorded in a
`// ORION: raised for force output (was: …)` line. Switching monitoring off restores it.

**Rationale:** The forces must carry at least 12 significant digits for the moment check to hold (TOR-05-V23A6L9).
The trade-off is that field files are also written at 12 digits while monitoring is on.

## 108. Solver Output Is Read Only Once a Line Is Complete

**Decision:** The force readers parse only lines that end in a newline, so a line still being written is never read.
v2406's `force.dat` and `moment.dat` are paired by their latest common time.

**Rationale:** The solver writes these files while the GUI reads them (risk register, `docs/implementation-plan.md` §7.2).
A half-written line would otherwise give a wrong force for one time step. The fix followed the PR #96 review.

## 109. Legacy Metre References Are Converted Once; Monitoring Stays Off

**Decision:** A project whose `lRef` and `Aref` were stored in metres is converted once to the project unit on load.
Its monitoring stays off until the user switches it on, so re-solving an old project writes no force objects until
the user enters the moment centre and density.

**Rationale:** Old projects have no moment centre or density, and CLAUDE.md forbids supplying them silently
(TOR-03-U7VCOFp).

## 110. Moment Results Are Reported About the User's Centre, With Units From the Density Marker

**Decision:** Post-Processing reports moments about the moment centre read from `CofR`, in N·m. Forces are in N for any
density, including exactly 1 (with the marker). It adds an "Along the case axes" table (Drag, Lift, Pitching moment)
and an explicit monitoring-off empty state.

**Rationale:** The table header must describe the centre and units the solver actually used (decision 93). A
moment about another point is different data, so the centre is shown on screen (TOR-05-V23A6L9, TOR-05-iCIHWPF,
TOR-05-38fDxPS, TOR-05-OmeMQqU).

## 111. Refinement Shells Merge With the Automatic Near-Surface Block as a Union; the Block Stays Visible

snappyHexMesh takes one `refinementRegions … mode distance` entry per geometry, and ORION already
writes one: the automatic near-surface block (`case_writer::near_surface_refinement`, Epic wrFr73e), added so
the surface levels are reached. User shells (Epic hjPfSiw, issue #76) go into the same entry, so
`refinement_shells::merged_levels` writes at every distance the **higher** of the two levels, then drops entries
that repeat the level of the one before (the wing box at 100 mm / ratio 5 / 3 writes `(0.015625 5) (0.1 4)
(0.5 3) (2.5 2)`). A shell can therefore only ever refine more than the automatic block, never less, so the
surface levels are still reached. The block stays on S-02 as a separate read-only row, so the user sees what is
added beyond their shells. Shells are per surface (the geometry), off by default (`MeshSettings::shells` is `None`,
which a project saved before the epic also loads as), at most 5, and shell `k` is at `d0·r^(k−1)` and level
`Max level − k`, where Max level is the lowest Max level of any surface region (the geometry-wide `level`).
Before any file is written, `estimate_cells` (the domain at the base size plus each distance band, from the
geometry's bounding box grown by the band distance and clipped to the domain) is checked against
`MAX_GLOBAL_CELLS`; the bounding box overstates a thin body's near bands, so the estimate errs high and the
message says "about". "Chord" is the geometry's X extent, the definition the domain box uses; the shells, like
the domain, assume +X is the chord axis.

## Known Issues and Deferred Work

- **Repair assumes planar or convex holes:** fan triangulation does not orient the new triangles'
  winding, so non-planar or concave holes may close with inconsistent normals. Surfaces that repair
  cannot close can be replaced by the voxel wrap instead (decisions 52 and 75).
- **Box-select is 2D only:** patch naming's box-select still runs on the Geometry Workspace's 2D
  top-down preview. A real 3D viewport now exists (Mesh Workspace's `MeshViewport`, Epic
  REIorbV) — moving box-select onto it is still unbuilt, not blocked on a missing viewport
  anymore.
- **Undo/redo snapshot detection is frame-level, not instantaneous mid-frame:** a mutation is
  only pushed to the undo stack once the frame that caused it finishes rendering — no TOR
  requires finer granularity, but it means two unrelated edits in the same frame (not reachable
  through the real UI, which only processes one click per frame) would collapse into one undo
  step.
- **"Save and reopen with zero differences" (TOR-08-YN7t1Kz) scopes to editable project state,
  not the change-history log:** `ProjectState` covers the geometry and mesh screens' own state;
  the separate `<name>.history.jsonl` audit trail (originally Epic REIorbV's `change_log.rs`,
  now `crates/change-history`, Epic notBBDU) is intentionally not part of the save/reopen
  comparison — it is an append-only log, not editable state to round-trip.
- **No literal OS-level crash test:** TOR-08-4IgNFBl's "1,000 simulated power cuts" and
  TOR-08-9pSr1Ek/jXiRL4l's "force-stopped" are tested by exercising the atomic-write and
  recovery-segment primitives directly (a structural proof, not a sampled one) — a real
  Task-Manager "End Task" test is a manual verification step, not a fast unit test.
- **The written case is in the geometry's own unit:** the case (STL, `blockMeshDict` with `scale 1`, refinement
  boxes, `locationInMesh`) is written in the geometry's unit, so a millimetre project produces a non-SI case. This
  is a cross-cutting unit decision beyond Epic cWg5k62 and is not yet resolved.
- **Layer settings and the snappyHexMesh log format need the nightly gate:** the layer defaults (decision 70) come
  from the motorBike tutorial, and the `printLayerInfo` table and `nProcs : N` banner were checked against a golden
  fixture, not a live OpenFOAM v2406 or OpenFOAM 11 run.
- **A monitored-quantity stop can time out its final write:** it waits up to 120 s (decision 54). On timeout the
  solver is stopped and the screen says so, so the last time directory may not contain the final state.
- **Force reference inputs are the user's:** with monitoring on, the moment centre, density, `lRef`, `Aref`, and the
  directions have no default and no chord prefill (decision 103), so the coefficients are only as meaningful as those
  inputs. KkBQccl checked one real case on v2406 and OpenFOAM 11, not every case.
- **The 3D viewport has no depth testing:** the paint callback draws into `egui`'s own shared,
  color-only render pass, which has no depth attachment to give a depth-testing pipeline. A
  concave or self-occluding mesh may show triangles in submission order rather than true
  visibility order (`crates/app/src/viewport.rs`).
- **`checkMesh` output parsing is validated against golden fixtures, not a live run:**
  `meshing::quality_parser::parse_checkmesh_output` matches the real checkMesh text format (see
  decision 47), tested against golden logs under `crates/stub-backend/fixtures/`. Confirming it
  against a live `checkMesh` run on OpenFOAM v2406 and 11 is the nightly/weekly validation gate's job
  (`docs/implementation-plan.md` §7.1). The "Face volume ratio" line is the least certain, so Volume ratio
  is optional in the parser.
- **Suggested-fix rule table has one documented pattern:** `meshing::suggested_fix::suggest_fix`
  covers non-orthogonality failing at a sharp feature (decision 50). It does not analyze any other
  failure pattern, and the sharp-feature test is a dihedral-angle threshold (30°), not a full feature
  extraction.
- **Dependency matching is by patch name, so it can over-block:** an older role edit for the same patch
  counts as a dependency of a newer one, so a suppression can be blocked by a change that does not
  really depend on it. It never misses a real dependency (decision 45).
- **The S-06 wireframe's "last edit … ago" header meta is not implemented, and the Change History table
  is oldest-first** where the wireframe is newest-first (rows keep their "#" position, decision 63).
- **The surface wrap has a size ceiling:** it runs in the background with progress and Cancel (decision 74),
  but a resolution whose voxel band would exceed `MAX_CANDIDATE_VOXELS` (60 million) is refused with a
  coarser resolution named as the fix. A very large import at a fine resolution can still take a long time.
  The deviation figure is a sampled two-way bound (every `h/16`), not an exact Hausdorff distance.
- **Parallel meshing and solving are verified against the stub only:** `decomposePar`,
  `snappyHexMesh -parallel`, `reconstructParMesh`, and the Decomposing/Solving/Reconstructing stages are
  exercised with simulated processor directories (`StubBackend::with_simulated_decomposition`). Their real
  behavior against OpenFOAM is the nightly validation gate's job.
- **Derived fields are verified against hand-written fixtures:** the wall-model shear/y+ (decision 57) is exact
  for the analytic reference fixtures but unconfirmed against a real OpenFOAM run. The forces output layouts
  (decision 58) were confirmed on real v2406 and OpenFOAM 11 runs in Epic KkBQccl.
- **The written case is verified on one real case per version only:** Epic 5VCJdAl's headless run wrote the case
  and ran it to `End` on v2406 (`simpleFoam`) and on OpenFOAM 11 (`foamRun -solver incompressibleFluid`, decision 101),
  matching hand runs. The app launches OpenFOAM 11 through `foamRun`, not by the name `simpleFoam`. Whether the
  SIMPLE vs PIMPLE settings are right under OpenFOAM 11 is not reviewed beyond that one run. The nightly gate should
  add more cases.
- **Wizard patch names are the real mesh's, not the geometry's:** the wizard reads
  `constant/polyMesh/boundary` after meshing, so it is unaffected by snappyHexMesh naming differences.
  Before meshing it uses the planned names, which may differ from the real ones.
- **Re-run on an unlocked run starts a new solver run in the current case folder,** not in the run's own
  case folder.
- **Recovery banner times are UTC:** the project has no time-zone library, so "Changes after HH:MM:SS UTC"
  is not local time.
- **Planned dependencies not yet present:** `rayon` and the C++ OpenCASCADE/VTK interface are
  declared in the stack but absent from the tree. (`wgpu` is now a direct dependency — see
  decision 24.)
- **`RunMonitoring`'s session/history are not part of `ProjectState` either:** the same gap as
  above, for the same reason — no TOR in Epic YptOlU9 required an in-flight run or the live plot
  to survive a relaunch. `RunHistory` itself does survive relaunch (it is its own file,
  `<name>.runs.json`, loaded fresh in `begin_run`), but the currently-selected screen state does
  not.
- **Headless sweeps need a `project` and write into that project's file:** a sweep file must name its
  `project`, and its cases are recorded in that project's `<project_name>.runs.json` (the same file the
  GUI reads, via `history_file_for_project`). A sweep whose project cannot be found is refused with exit 2
  rather than written somewhere else. Each record keeps its own case folder, and a run's log is opened only
  from inside that case folder.
- **The disk fallback for a case with no Run History record is file-existence only** (decision 43): such a case is judged by any numbered time directory, so a folder with no OpenFOAM content makes a real `open` attempt, which fails with a named error rather than staying Empty. No TOR exercises this.
- **Cell centers and field values are not cached between loads:** every `open` (a Converged event, a tab visit once a run exists, or Retry) re-reads and re-parses the polyMesh and field files on the background loader. That is fine at this epic's test scale; a real 842,000-cell case's load time is a later performance concern no TOR raises.
- **The point value uses the nearest-centred cell, not a true point-in-cell test:** it is exact for the hex meshes ORION produces; other cell shapes are not validated.
- **The coloured boundary is checked by triangle count and colours in tests:** the rendered picture itself needs a manual `cargo run` look.
- **Parallel meshing and solving are unverified against a real solver:** the `decomposePar` →
  parallel `snappyHexMesh` → `reconstructParMesh` sequence, the `RunSession` stage machine, and the
  y-plus estimate (`Cf = 0.026 Re^(-1/7)`) are documented engineering estimates. Confirmation belongs
  to the nightly/weekly reference-case gate (`docs/implementation-plan.md` §7.1).
- **Layer-coverage log format is fixture-tested only:** `meshing::layer_coverage` recognizes one
  documented line shape. Real `snappyHexMesh` output varies across OpenFOAM versions and has not
  been checked against a real run.
- **The v2406 coefficient layout is confirmed on one real run:** the documented `coefficient.dat` column set was
  wrong, and the reader now reads the real header (decision 106). The `force.dat`/`moment.dat` layout was also
  read from a real v2406 run (Epic KkBQccl). Other v2406 cases with other function objects are not covered by that test.
- **2D cases are not supported by the GCI study:** `numerical-trust::study` hard-codes `dimension: 3`,
  and `rescale_block_mesh_cells` also refines the one-cell empty direction. A 2D case such as
  pitzDaily would get wrong refinement ratios and a two-cell-thick refined mesh. The fix needs a
  design decision: detect the empty direction, refine only the others, and derive `d` from the mesh.
- **A failed save at study start is ignored:** `submit_form` calls `let _ = self.store.save(…)`. The
  end-of-study save does report its errors.
- **The credibility mesh-convergence item is not tied to the run's mesh revision:** it takes the
  case's latest completed study, not one matched to the selected run's mesh.
- **An existing study folder is reused silently:** if `<project>.convergence.json` is removed,
  `prepare_study` copies into an existing `convergence-study-<id>/` without warning.
- **`numerical-trust` emits no `tracing` events:** study start, finish, and failure are not logged.
- **GCI study not run on a real solver:** the host tests use a scripted backend and a fake solver
  that writes the same `owner` and `forceCoeffs.dat` files. A √2 study on a real case belongs to the
  nightly reference-case gate (Roache grid convergence data set, `docs/implementation-plan.md` §7.1).
- **Wireframe deviations on S-06 (PASS):** "New Convergence Study…" sits in the region header rather
  than the page header. Ratio and tolerance are set in a form dialog. The result line adds `p` and
  the asymptotic ratio and band.
- **Intermittent menu test:** `gui::tests::test_standard_menus_and_roles` failed once in about six
  full `cargo test -p app` runs and passed on rerun. It builds a native `muda` menu, which the GCI
  epic does not touch. It may be a native menu race between parallel test threads.
- **Mesh or Run refusal banners stay stale until relaunch (issue #98):** after a Mesh or Run refusal, S-02 and
  S-04 keep the refusal banner and their Mesh/Run control stays hidden, even once a usable installation is chosen.
  Only a relaunch clears it. No anchor TOR states the after-fix behaviour (Epic 5VCJdAl review).
- **Real-solver test work-arounds (issues #80, #95):** the real force test meshes on two cores, because a one-core
  `snappyHexMesh -parallel` aborts on v2406 (#80). On OpenFOAM 11 it runs `reconstructPar -constant` by hand, because
  `reconstructParMesh` only prints a deprecation notice (#95). Remove both work-arounds once those issues are fixed.
- **Pre-existing solver issue (#79):** a parallel solve after a parallel mesh refuses stale `processor*` folders. The
  convergence study hit it on its second solve, and S-02 hits it through the shared `%TEMP%\orion-case`.
- **Not seen on screen (Epic 5VCJdAl):** the "no WSL2 distribution at all" state (TOR-04-AIcOrC3), which would mean
  uninstalling WSL, and the S-04 Run refusals (TOR-04-Dlcn7iN, TOR-04-RwbAli4, TOR-04-GAvLFt0 Run). Both rest on the
  egui-context tests and on inspection of the code path.
- **Mesh with no geometry is a silent no-op, and a project saved before the `geometry` field can't be reopened:**
  `start_mesh_run` returns early when no geometry is imported, and a project saved before the `geometry` field
  existed fails to load with "missing field `geometry`" (observed in Epic 5VCJdAl's verification).
- **The real-meshing test cube yields only a `domain` patch:** the ignored real tests pass, but they do not exercise
  wall patches, so wall-based force output is covered only by the stub and fixture tests.
