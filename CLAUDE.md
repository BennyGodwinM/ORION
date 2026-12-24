# ORION

## Project Overview

ORION (OpenFOAM Research and Integrated Optimization Navigator; formerly StokesFOAM) is a Windows-native GUI for OpenFOAM: geometry import and repair, meshing
(blockMesh/snappyHexMesh), case setup across RANS/LES/compressible/multiphase solver families,
run control with live residual and field monitoring, post-processing, and numerical-trust
tooling (GCI, uncertainty, credibility records). It is built for aerospace design and research engineers, across every flow regime, who currently
hand-edit OpenFOAM dictionaries, and it replaces that manual workflow with a guided,
change-tracked, crash-safe pipeline from geometry to validated results. It drives OpenFOAM
(v2406 and OpenFOAM 11) running under WSL2.

## Tech Stack

- **Application and job layers:** Rust (`rayon` for parallel work, a WSL2 bridge for driving
  OpenFOAM). Required by `implementation-plan.md` §2.1 (ARC-01, ARC-10) — a dependency scan must
  find no Python, .NET, Java, or Electron component in the shipped build.
- **Geometry/visualization interop:** C++, behind a narrow interface only, wrapping OpenCASCADE
  (geometry kernel) and VTK (mesh/field data, viewport rendering). Linked into the Rust build via
  an FFI boundary (`cxx` or hand-written bindgen) decided in Phase 0.
- **GPU viewport:** `wgpu` (Vulkan/DX12 backend on Windows). Resolved by Epic mVeMcNZ
  (implementation-plan.md §2.1 requires 5M triangles at ≥30 FPS).
- **UI toolkit:** `egui` + `eframe` (immediate-mode, native, no browser/Electron view), with
  `egui_dock` for the docking panel layout, `muda` for the native Windows menu bar, and `rfd`
  for native file dialogs. Resolved by Epic mVeMcNZ (UIX-23/26/29/31 require a theme-token
  system and single-stroke-width icon set; no web rendering layer exists, so shadcn/Tailwind do
  not apply). Theme tokens live in `crates/app/src/theme.rs`.
- **Storage:** project files are a folder/zip of plain-text OpenFOAM-compatible dictionaries plus
  a JSON/TOML change-history log (PHY-35, PRJ-01) — no database.
- **OpenFOAM:** v2406 and OpenFOAM 11, run via WSL2 (Ubuntu). A stub backend with the same
  interface stands in for fast tests (implementation-plan.md §2.1, §7.1).

## Local Environment

- **Start:** `cargo run --` (launches the GUI). A headless/scripted mode exists for automation
  (INT-02/03/04) — `cargo run -- --headless <script>` once built.
- **Tests:** `cargo test` (`crates/`). Integration tests use the stub OpenFOAM backend
  (implementation-plan.md §1.3) so they run without WSL2; system/validation tests additionally
  need WSL2 with OpenFOAM v2406 and OpenFOAM 11 installed.
- Verification runs against the real, running project with its real local data. Never mock the
  project's own file formats or the stub backend's logs to make a check pass. Host-side unit and
  integration tests may use the stub OpenFOAM backend; any requirement about the real solver is
  verified against the real WSL2 backend (nightly/weekly per the reference-case catalogue in
  `docs/implementation-plan.md` §7.1).

## Tool Hygiene & Operability

This section declares the project's conventions for the load-bearing tool-hygiene practices.
Each line is a baseline TOR requirement source — `/peak-workflow:capture-requirements` will
ensure at least one TOR exists per active line. Lines marked `N/A` are skipped. Project type and
Version single source of truth are declarations, not TOR sources.

**Project type:** Hybrid (native Windows desktop GUI, plus a command-line/scripted mode for
headless automation — INT-02, INT-03, INT-04, RUN-14, RUN-15).

**Version exposure:** GUI: Help > About opens an in-app About dialog showing `ORION
v<semver>`, read from the build's embedded `Cargo.toml` version (`env!("CARGO_PKG_VERSION")`).
CLI mode: `--version` flag printing `orion v<semver>` to stdout, exit 0.

**Version stamped at log startup:** The first log line emitted on process startup includes the
tool name and semantic version, in the Logging format below (plain text:
`ORION v0.1.0 starting`).

**Version single source of truth:** `Cargo.toml [package.version]` (workspace root).

**Logging convention:**
- Levels: DEBUG / INFO / WARN / ERROR (`tracing` level names)
- Format: human-readable plain text
- Configured at: `src/main.rs` (or the app crate's logging-init module)

**Exit code convention:** 0 — success; 1 — operational failure (solver crash, file not found,
WSL2 unreachable); 2 — invalid invocation (bad flags, missing required script argument).

**stdout / stderr discipline:** stdout — parseable automation output (headless/scripted mode
results); stderr — diagnostics, progress, log output, errors.

**Error message standard:** User-facing errors name the problem AND the next user action (BAS-06,
BAS-10). GUI example: "Could not start the solver: WSL2 distribution 'Ubuntu' was not found. Open
Settings > OpenFOAM to choose a distribution." CLI example: `Error: case directory
'C:\cases\foo' has no system/controlDict. Run 'orion check <path>' for details.`

## UX Baseline

This section declares the interaction conventions every screen must meet. It covers UX, not
visual style. Each line marked TOR is a baseline TOR requirement source —
`/peak-workflow:capture-requirements` ensures at least one TOR exists per active line, and
`/peak-workflow:wrapup-epic` checks every line on each UI epic. Lines marked `N/A` are skipped.

**Design system:** Not shadcn/Tailwind — there is no web rendering layer (ARC-01 explicitly
excludes Electron). The native UI toolkit is `egui` + `eframe` (with `egui_dock`, `muda`, `rfd`),
and its theme tokens live in `crates/app/src/theme.rs` (resolved by Epic mVeMcNZ; see UIX-23, UIX-26, UIX-29, UIX-31 in
`docs/implementation-plan.md` §2.2 for the required behavior: dark/light/follow-system switch
under 1 s, docking layout restore within 1 pixel, one icon set with one stroke width, zero
third-party brand assets).

**Screen states:** (TOR) Every data-bearing screen renders explicit loading, empty, error, and
populated states, each distinguishable by visible text. (WCAG 2.2 SC 4.1.3)

**Keyboard & focus:** (TOR) Every interactive control is reachable and operable by keyboard
alone with no keyboard trap; the focused control always shows a visible focus indicator that is
not hidden behind sticky UI; modal dialogs move focus inside on open, keep Tab within, and
return focus to the invoking control on close. (WCAG 2.2 SC 2.1.1, 2.1.2, 2.4.3, 2.4.7, 2.4.11)

**Forms:** (TOR) Every form field has a programmatically associated label; every validation
error is shown in text next to the field naming the problem and the fix; focus moves to the
first invalid field on a failed submission. (WCAG 2.2 SC 1.3.1, 3.3.1, 3.3.2, 3.3.3)

**Destructive actions:** (TOR) Every irreversible action (delete run, overwrite case, suppress a
change) requires an explicit confirmation whose safe option is the default and is triggered by
Escape. (WCAG 2.2 SC 3.3.4)

**Progress feedback:** (TOR) Any operation longer than 1 second shows a visible progress
indicator within 1 second; any operation longer than 10 seconds can be cancelled (BAS-07, BAS-08;
WCAG 2.2 SC 4.1.3).

**Layout floor:** (TOR) Every window is usable at the minimum window size of 1024 x 768 with no
clipped controls, and refuses to shrink below it. The default layout is validated at 1920x1080
(BAS-15) and at 200% scaling on 4K.

**Contrast:** (TOR) Body text has a contrast ratio of at least 4.5:1 (3:1 for large text);
control boundaries and focus indicators at least 3:1 against adjacent colors (UIX-24).
(WCAG 2.2 SC 1.4.3, 1.4.11)

**Reduced motion:** (TOR) When the OS reduce-motion preference is set, non-essential animation
is disabled or replaced by an instant transition. (WCAG 2.2 SC 2.3.3, 2.2.2)

**Navigation:** (TOR) Every screen has a unique window/panel title, a single visible heading
matching it, and a primary navigation (workflow bar, UIX-02) whose current state is marked.
(WCAG 2.2 SC 2.4.2, 2.4.6, 3.2.3)

**Responsiveness budget:** Every interaction is acknowledged on screen within 200 ms; UI frame
time stays under 50 ms during import, meshing, and solving (BAS-07, BAS-08).

**Undo:** Reversible actions offer Undo (Ctrl/Cmd+Z or an "Undo" control) through the change
history (PHY-35/36/38), and unsaved form input survives an accidental reload of the same screen
via autosave (REL-01/02/04).

**Desktop conventions:** (each bullet is a TOR)
- Application menu with Windows' standard menus (File / Edit / View / Help) using standard roles
  for Undo, Redo, Cut, Copy, Paste, Select All, Close, Minimize, Quit. Help > About is the in-app
  item declared under Version exposure.
- Keyboard accelerators: primary commands use standard Windows shortcuts; every menu item with a
  shortcut displays it (BAS-05).
- Window size, position, maximized state, and docking layout are restored on relaunch, clamped to
  a visible display (BAS-14, UIX-26).
- A second launch focuses and restores the existing window instead of starting a second instance.
- Open / Save / Import / Export use native Windows file dialogs with file-type filters (STL,
  STEP, OpenFOAM case folder, VTK).

## Security Baseline

These are coding-standard reminders that apply to every epic. They are NOT requirements —
TORs verify positive observable behavior, and "do not X" invariants are hard to express as
Given/When/Then. They MUST be respected during implementation and reviewed during
`/peak-workflow:wrapup-epic`.

**No `shell=True` / `eval` with user input.**
Never pass user-supplied data to a shell interpreter without escaping. When driving WSL2 or
OpenFOAM, build argument lists (e.g. `std::process::Command` with separate `.arg(...)` calls);
never interpolate case paths or user text into a shell string passed to `cmd /c` or `wsl.exe -e
sh -c "..."`. Never build file paths or dictionary contents by unescaped string concatenation
from user input.

**Do not log secrets or PII.**
This project has no accounts and holds no credentials of its own; project files may still
contain machine paths or usernames in error text. Review log output during
`/peak-workflow:wrapup-epic` for accidental leakage of local file-system paths that reveal more
than needed.

**No secrets committed to the repo.**
`.env`, credential files, private keys, and any configuration containing real secrets must
be in `.gitignore`. There are currently none in this project (no network services, no cloud
accounts); if HPC/cluster credentials (INT-15) are added later, they follow this rule.

`/peak-workflow:wrapup-epic` includes these as default review items unless the project type
makes them inapplicable.

## Peak Workflow

- Product vision: `docs/product-vision-planning/product-vision.md` and concept of operations:
  `docs/product-vision-planning/concept-of-operations.md` — written by `/peak-workflow:discover`
- Requirements baseline: `docs/requirements/` (a pre-existing full specification and traceability
  table are already in `docs/requirements-specification.md`, `docs/atomic-requirements-checklist.md`,
  and `docs/traceability-table.md` — `/peak-workflow:capture-requirements` should treat these as
  primary source material to derive TOR `.feature.md` files from, not duplicate from scratch)
- Implementation plan: `docs/implementation-plan/` — run `/peak-workflow:status` for the
  dashboard. `docs/implementation-plan.md` (the existing 11-phase plan) is the source
  `/peak-workflow:plan-project` should read when deriving epics and phases.
- Commands: `/peak-workflow:discover`, `/peak-workflow:mockup`, `/peak-workflow:capture-requirements`,
  `/peak-workflow:plan-project`, `/peak-workflow:add`, `/peak-workflow:triage <issue|description>`,
  `/peak-workflow:start-epic <id>`, `/peak-workflow:wrapup-epic <id>`, `/peak-workflow:pause`,
  `/peak-workflow:quick-fix <issue|description>`, `/peak-workflow:refresh-docs`,
  `/peak-workflow:status`, `/peak-workflow:setup`, `/peak-workflow:upgrade`,
  `/peak-workflow:new-project`

**Recommended skills (at setup):** `frontend-design@claude-plugins-official` (not installed —
optional; applies to visual-design judgment even for a native, non-web UI). shadcn and
`playwright-cli` are `N/A` — this project has no web-rendered UI (ARC-01 excludes Electron), so
neither shadcn/Tailwind nor Playwright-based browser verification applies. UI verification uses a
scripted native UI test harness, chosen in Phase 0/1 (see `docs/implementation-plan.md` §1.3
"System" test level).

## Verification & Quality Gates

**Test directories:** crates/

Run every applicable check before marking an epic Implemented or Complete:

- **Build:** `cargo build --release`
- **Tests:** `cargo test` (`crates/`) — unit/property/integration/golden-file tests against the
  stub backend; system/validation tests additionally need WSL2 with OpenFOAM installed
- **Lint / format:** `cargo clippy -- -D warnings` / `cargo fmt`
- **Run the tool:** `cargo run -- --version` → `orion v0.1.0`, exit 0 (walking-skeleton
  epic); domain inputs (e.g. running the pitzDaily tutorial end to end) apply once the owning
  epic ships
- **Visual / console (UI only):** `egui::Context`-level tests exercising synthetic input
  (keyboard focus, form validation) under `cargo test`; manual/visual review of `cargo run`
  (no Playwright — no web rendering layer)
- **Validation (nightly/weekly):** the reference-case catalogue in `docs/implementation-plan.md`
  §7.1, run against the real WSL2 OpenFOAM backend

## Important Reminders

- No Electron, Python, .NET, or Java in the shipped build — a dependency scan enforces this
  (ARC-01).
- The real OpenFOAM backend runs under WSL2; a stub backend with the same interface exists so
  fast tests don't need WSL2 installed (`docs/implementation-plan.md` §1.3, §7.2 risk register).
- The application must complete its full workflow with the network off (INT-22, VER-22) — no
  outgoing project data, no telemetry, no update check beyond what the user explicitly triggers.
- OpenFOAM is GPL-licensed and is driven as an external process, not linked — the About window
  must show its notice (INT-20).
- Reading solver output files while OpenFOAM is still writing them must not corrupt reads or
  crash the GUI — see the risk register in `docs/implementation-plan.md` §7.2 ("Reading the
  solver files while the solver writes them gives partial data").
- The code-signing certificate for the Windows installer should be ordered early (Phase 0) —
  lead time can be weeks (`docs/implementation-plan.md` §7.2 risk register, VER-16).

## Reference Materials

- `docs/requirements-specification.md` — full requirements specification (source of truth for
  requirement text)
- `docs/atomic-requirements-checklist.md` — atomic, testable requirement checklist
- `docs/implementation-plan.md` — 11-phase build order, gates, reference-case catalogue, risk
  register
- `docs/traceability-table.md` — requirement ID → phase → test level → reference case, plus the
  364-requirement coverage summary

## GitHub Project Board

The [ORION project board](https://github.com/users/BennyGodwinM/projects/2) (GitHub
Projects v2, "Team planning" layout) is the single roadmap and current-work view. It is linked
to this repo and to the 11 phase milestones (Phase 0 through 9, with 8a/8b).

**Fields:**

| Field | Values | Set from |
| --- | --- | --- |
| Status | Backlog, Ready, In progress, In review, Done | Epic/issue lifecycle state |
| Priority | P0, P1, P2 | The TOR priority of the epic's anchor requirements (P0 if any anchor is P0, else the highest present) |
| Size | XS, S, M, L, XL | Rough epic size at planning time (T-shirt, not hours) |
| Estimate | number | Optional, filled in once an epic is actively being scoped |
| Iteration | 2-week iterations, starting 2026-11-12 | The iteration an epic is actually being worked in; unscheduled work has no iteration |
| Milestone | Phase 0–9 / 8a / 8b | The implementation-plan phase the epic belongs to |

**Views:** Roadmap (by Milestone/phase), Prioritized backlog (by Priority), Current iteration,
Next iteration, In review, My items. These are the default "Team planning" template views —
do not add ad hoc new views; extend an existing one before creating another.

**Keeping it up to date (convention, not automation):** GitHub Projects v2 has no API hook that
auto-fills these fields on issue creation, so this is a habit every session must follow by hand:

- When `/peak-workflow:plan-project` or `/peak-workflow:add` creates an epic's GitHub issue, add
  it to this project and set Status=Backlog, Priority (from its anchors), Milestone (its phase),
  and Size, in the same session, before moving on.
- When `/peak-workflow:start-epic` begins an epic, set its Status to "In progress" and assign it
  to the current Iteration.
- When `/peak-workflow:wrapup-epic` marks an epic Implemented/Complete, set its Status to "In
  review" then "Done".
- Quick-fix issues (`/peak-workflow:quick-fix`) get Status and Priority but no Milestone (they
  are not epics) and no Iteration unless actively being worked.
- A stale item (Backlog/Ready with no Priority, or "In progress" for more than 2 iterations with
  no update) is a signal to re-check it, not to leave as-is.

## Git Workflow

- **Base branch:** `develop`. Epic, docs, and quick-fix branches are cut from it and merge back
  into it.
- **Release branch:** `main`. Receives only release merges from `develop` and tagged releases.
- **Default branch:** `develop` on GitHub, so pull requests target it without `--base`.
- **Branch protection:** `main` and `develop` both require a pull request with one approval, and
  refuse force-pushes and deletion. Administrators may bypass.
- Epic branches: `feature/epic-<id>-<short-name>`. Quick-fix branches: `hotfix/issue-<N>-<slug>`
  (tied to a GitHub issue) or `hotfix/<slug>`.
- Merges use `--no-ff` to preserve history.
- Claude asks before every push to a remote.
- Never commit: `.env` and `.env.*` (except `.env.example`), credential and key files, `target/`.

**Remote:** https://github.com/BennyGodwinM/ORION (private) — default branch `develop`;
branch protection not available on this plan (private repo on GitHub's free tier — upgrade to
GitHub Pro or make the repo public to enable it).

## CRITICAL: Verification Before Commit Rule

**NEVER commit code changes before verification!**

A successful build (compile) does NOT equal working code. The workflow MUST be:

1. **Implement** — Make the code changes
2. **Lint** — Run `cargo clippy -- -D warnings` to verify formatting and static analysis
3. **Build** — Run `cargo build --release`
4. **Verify** — Run the tool with a known input (`cargo run -- --version`, or a tutorial case
   once solver integration exists) and confirm the expected output
5. **Commit** — ONLY after verification passed

**Why this matters:**
- Compiled code ≠ correct behavior
- OpenFOAM case-file changes need an actual run to verify, not just a type check
- Committing untested code pollutes git history with potential bugs

**Verification Workflow Example:**
```bash
cargo clippy -- -D warnings
cargo build --release
cargo run -- --version                            # Verify
git add <files> && git commit -m "feat: ..."       # Commit after verification
```

## Release Protocol

**Prerequisites:** Must be on `develop` branch with a clean working tree.

**Steps:**

1. **Finalize CHANGELOG** — Change `## [X.Y.Z] — UNDER DEVELOPMENT` → `## [X.Y.Z] — YYYY-MM-DD` in `CHANGELOG.md`
   - Rename `## [Unreleased]` → `## [X.Y.Z]` in `KNOWN-ISSUES.md` (VER-13; `- None known.` if there are none). Check with
     `cargo run -p spec-check -- release-docs X.Y.Z --release`; the installer workflow refuses a tag without both.
   - Commit: `chore: release vX.Y.Z`

2. **Merge to `main`**
   ```bash
   git checkout main && git pull origin main
   git merge develop --no-ff -m "Merge branch 'develop' into main for release vX.Y.Z"
   ```

3. **Tag the release** (on `main`)
   ```bash
   git tag -a vX.Y.Z -m "Release vX.Y.Z - Brief description"
   ```

4. **Merge back to `develop`**
   ```bash
   git checkout develop && git merge main --no-ff
   ```

5. **Post-release version bump** (on `develop`)
   - Bump the version in `Cargo.toml [package.version]` → next version
   - Add `## [X.Y+1.0] — UNDER DEVELOPMENT` to `CHANGELOG.md`
   - Commit: `chore: bump version for next development cycle`

6. **Push** (ASK USER FIRST)
   ```bash
   git push origin main && git push origin develop && git push origin vX.Y.Z
   ```

**Note:** CI is GitHub Actions (`.github/workflows/ci.yml`, added by Epic mVeMcNZ): fmt, clippy,
and test on `windows-latest` (cargo-cached) for every non-draft pull request and every push to
`main`. Docs/requirements-only changes (`docs/**`, `*.md`) skip CI, and a newer push to the same PR
cancels the older run. Actions minutes are limited (private repo, Windows bills at 2x), so run the
full local gates before pushing, and push a PR branch only when it is ready for review.
Branch protection is not enabled on this repository (private repo on GitHub's free
plan), so steps 2–6 push directly to `main` and `develop` with no gate; enable protection (upgrade
to GitHub Pro or make the repo public) before adding collaborators who should go through pull
requests instead.
