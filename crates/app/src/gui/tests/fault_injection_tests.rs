//! BAS-06: error messages say what failed and what the user can do, and never show a raw
//! stack trace. Pass criterion: "20 injected faults (for example a missing file, a bad
//! dictionary, no WSL, or a full disk) each cause a clear message with a suggested action."
//!
//! Each fault below is injected through the real code path that reports it (the project open
//! and save paths, the importer, the pre-run check, the stub OpenFOAM backend for solver and
//! mesher failures, the sweep parser, the case exporter) and the text the user would see is
//! run through one shared checker. This module is a child of `gui::tests` (declared there)
//! so it can drive `OrionApp` and reuse that module's helpers.

use super::*;

/// What a fault showed the user.
struct Shown {
    problem: String,
    /// The banner's separate next-action line; `None` for a single sentence-style message.
    action: Option<String>,
}

impl Shown {
    fn banner(b: &ErrorBanner) -> Self {
        Shown {
            problem: b.problem.clone(),
            action: Some(b.next_action.clone()),
        }
    }
    fn text(s: impl Into<String>) -> Self {
        Shown {
            problem: s.into(),
            action: None,
        }
    }
    fn full(&self) -> String {
        match &self.action {
            Some(a) => format!("{} {a}", self.problem),
            None => self.problem.clone(),
        }
    }
}

const ACTION_VERBS: &[&str] = &[
    "choose",
    "check",
    "open",
    "install",
    "free",
    "fix",
    "run",
    "use",
    "click",
    "set",
    "remove",
    "give",
    "try",
    "save",
    "select",
    "enter",
    "close",
    "raise",
    "reinstall",
    "add",
    "start",
    "restore",
    "retry",
    "copy",
    "rename",
    "pick",
    "make",
    "wait",
    "mesh",
    "generate",
    "import",
    "re-run",
    "reopen",
    "recreate",
    "repair",
    "delete",
    "move",
    "write",
    "see",
];

const TRACE_MARKERS: &[&str] = &[
    "panicked",
    "stack backtrace",
    "RUST_BACKTRACE",
    ".rs:",
    "thread '",
    "Os { code",
    "Custom {",
    "kind: ",
];

/// True when some clause of `text` starts with an action verb ("Choose a file", "Fix it, then
/// click Run again").
fn has_action_clause(text: &str) -> bool {
    text.split(['.', ',', ';', ':', '—', '(', ')'])
        .map(|clause| {
            let mut c = clause.trim().to_lowercase();
            for filler in ["then ", "and ", "or ", "first ", "please "] {
                if let Some(rest) = c.strip_prefix(filler) {
                    c = rest.trim().to_string();
                }
            }
            c
        })
        .any(|clause| {
            clause.split_whitespace().next().is_some_and(|w| {
                ACTION_VERBS
                    .contains(&w.trim_matches(|ch: char| !ch.is_alphanumeric() && ch != '-'))
            })
        })
}

/// The one BAS-06 checker: says what failed, says what to do, shows no stack trace.
fn check_message(label: &str, shown: &Shown) {
    let problem = shown.problem.trim();
    assert!(
        problem.split_whitespace().count() >= 3,
        "{label}: no readable statement of what failed: {problem:?}"
    );
    match &shown.action {
        Some(action) => assert!(
            !action.trim().is_empty() && has_action_clause(action),
            "{label}: the next action is missing or has no action verb: {action:?}"
        ),
        None => assert!(
            has_action_clause(problem),
            "{label}: no suggested action in {problem:?}"
        ),
    }
    let all = shown.full();
    for marker in TRACE_MARKERS {
        assert!(
            !all.contains(marker),
            "{label}: shows internal debug text {marker:?}: {all:?}"
        );
    }
    assert!(
        !all.contains("\n   at ") && !all.contains("0x"),
        "{label}: looks like a stack trace: {all:?}"
    );
}

fn banner_of(opt: &Option<ErrorBanner>, label: &str) -> Shown {
    Shown::banner(
        opt.as_ref()
            .unwrap_or_else(|| panic!("{label}: no banner shown")),
    )
}

/// A project saved as `name` in a fresh folder, then closed (its lock released).
fn saved_project(label: &str, name: &str) -> (PathBuf, PathBuf) {
    let dir = unique_dir(label);
    let mut app = test_app();
    open_test_project(&mut app, &dir, name);
    drop(app);
    let file = dir.join(format!("{name}.orion.json"));
    assert!(file.is_file(), "the project file was written");
    (dir, file)
}

/// Opens `file` in a fresh app through File > Open Project and returns the banner.
fn open_banner(file: &Path) -> Shown {
    let mut app = test_app();
    app.open_project_file(file);
    banner_of(&app.project_banner, "open project")
}

/// Starts a solver run on the S-04 case and returns the error banner S-04 shows.
fn run_and_get_error(app: &mut OrionApp, ctx: &egui::Context) -> Shown {
    let output = frames_until_visible(ctx, app, &[RUN_BUTTON.get()]);
    press_and_release(ctx, app, &output, RUN_BUTTON.get());
    for _ in 0..400 {
        frame(ctx, app, vec![]);
        if app.run_monitoring.error.is_some() {
            return banner_of(&app.run_monitoring.error, "run");
        }
        // F30: a run that failed after it began iterating shows the same banner over its
        // kept residual plot, warnings and log.
        if app.run_monitoring.run_status() == Some(run_control::session::RunStatus::Failed)
            && app.run_monitoring.run_message.is_some()
        {
            return banner_of(&app.run_monitoring.run_message, "run");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the run showed no error");
}

fn half_gb(_: &Path) -> std::io::Result<u64> {
    Ok(512 * 1024 * 1024)
}

/// BAS-06 (P0): 20 injected faults each cause a clear message with a suggested action, and none
/// shows a raw stack trace.
#[test]
fn test_bas_06_twenty_injected_faults_each_show_a_clear_message_with_a_suggested_action() {
    let mut results: Vec<(&'static str, Shown)> = Vec::new();
    let mut add = |label: &'static str, shown: Shown| {
        check_message(label, &shown);
        results.push((label, shown));
    };

    // 1. Open a project file that does not exist.
    let dir = unique_dir("bas06-missing");
    add(
        "open: project file missing",
        open_banner(&dir.join("ghost.orion.json")),
    );

    // 2. Open a file that is not a project file.
    let notes = dir.join("notes.txt");
    std::fs::write(&notes, "hello").unwrap();
    add("open: not a project file", open_banner(&notes));

    // 3. Open a project file holding invalid JSON.
    let (d3, f3) = saved_project("bas06-badjson", "badjson");
    std::fs::write(&f3, "{ this is not json").unwrap();
    add("open: invalid JSON", open_banner(&f3));

    // 4. Open a project file whose contents changed after it was saved (checksum mismatch).
    let (d4, f4) = saved_project("bas06-damaged", "damaged");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&f4).unwrap()).unwrap();
    value["saved_at_unix_ns"] = serde_json::json!(7);
    std::fs::write(&f4, serde_json::to_vec(&value).unwrap()).unwrap();
    add("open: damaged (checksum mismatch)", open_banner(&f4));

    // 5. Open a project file that fails validation (history file names of another project).
    let (d5, f5) = saved_project("bas06-invalid", "invalid");
    let mut state: crate::project_state::ProjectState =
        project_store::autosave::load_stamped(&f5).unwrap().0;
    state.history_files = Some(crate::project_state::HistoryFiles::for_project(
        "someone-else",
    ));
    project_store::autosave::save_stamped(&f5, &state, 1).unwrap();
    add("open: project fails validation", open_banner(&f5));

    // 6. Open a project another window already has open.
    let (d6, f6) = saved_project("bas06-locked", "locked");
    let elsewhere = project_store::lock::acquire_lock(&f6).unwrap();
    add("open: project open in another window", open_banner(&f6));
    elsewhere.release();

    // 7. Project folder disappears before a save (the project cannot be written).
    let d7 = unique_dir("bas06-unsaveable");
    let mut app7 = test_app();
    open_test_project(&mut app7, &d7, "unsaveable");
    std::fs::remove_dir_all(&d7).unwrap();
    app7.save_project();
    add(
        "save: project folder gone",
        banner_of(&app7.project_banner, "save"),
    );

    // 8. A handling-marking file that cannot be read.
    let d8 = unique_dir("bas06-marking");
    std::fs::write(d8.join("marked.marking.json"), "not json").unwrap();
    let mut app8 = test_app();
    app8.open_project(d8.clone(), "marked".to_string());
    add(
        "open: handling marking unreadable",
        banner_of(&app8.project_banner, "marking"),
    );

    // 9. Import a geometry file that is missing.
    let mut app9 = test_app();
    app9.geometry.import_from_path(&dir.join("no-such.stl"));
    add(
        "import: geometry file missing",
        banner_of(&app9.geometry.error, "import"),
    );

    // 10. Import a corrupt STL.
    let corrupt = dir.join("corrupt.stl");
    std::fs::write(&corrupt, "solid x\nfacet normal 0 0 0\nvertex 1 two 3\n").unwrap();
    let mut app10 = test_app();
    app10.geometry.import_from_path(&corrupt);
    add(
        "import: corrupt STL",
        banner_of(&app10.geometry.error, "import"),
    );

    // 11. Import a file of an unsupported format.
    let step = dir.join("part.step");
    std::fs::write(&step, "ISO-10303-21;").unwrap();
    let mut app11 = test_app();
    app11.geometry.import_from_path(&step);
    add(
        "import: unsupported format",
        banner_of(&app11.geometry.error, "import"),
    );

    // 12. Run a case with no 0/U initial field.
    let (d12, _, case12, mut app12, ctx12) = s04_app("bas06-no-u");
    std::fs::remove_file(case12.join("0/U")).unwrap();
    add(
        "run: case missing 0/U",
        run_and_get_error(&mut app12, &ctx12),
    );

    // 13. Run a case whose fvSchemes dictionary is incomplete.
    let (d13, _, case13, mut app13, ctx13) = s04_app("bas06-schemes");
    std::fs::write(
        case13.join("system/fvSchemes"),
        "ddtSchemes { default steadyState; }\n",
    )
    .unwrap();
    add(
        "run: incomplete fvSchemes",
        run_and_get_error(&mut app13, &ctx13),
    );

    // 14. Run with a full disk (under 1 GB free on the project's drive).
    let (d14, _, _, mut app14, ctx14) = s04_app("bas06-disk");
    app14.run_monitoring.disk_probe = half_gb;
    add("run: disk full", run_and_get_error(&mut app14, &ctx14));

    // 15. Run with no OpenFOAM installation in the WSL2 distribution.
    let (d15, _, _, mut app15, ctx15) = s04_app("bas06-no-openfoam");
    with_installations(
        &mut app15,
        &FixtureProbe::new().with_distribution("Ubuntu"),
        None,
    );
    add(
        "run: no OpenFOAM installed",
        run_and_get_error(&mut app15, &ctx15),
    );

    // 16. Mesh with no WSL2 distribution at all.
    let (d16, _, mut app16, ctx16, _) = s02_app("bas06-no-wsl", 1);
    let no_wsl = FixtureProbe::new();
    no_wsl.set_wsl_missing(true);
    with_installations(&mut app16, &no_wsl, None);
    click_mesh_button(&ctx16, &mut app16);
    add(
        "mesh: WSL2 not installed",
        banner_of(&app16.mesh.error, "mesh"),
    );

    // 17. The mesher (snappyHexMesh) exits with an error.
    let (d17, _, mut app17, ctx17, _) = s02_app("bas06-mesher", 1);
    let failing = Mutex::new(Some(
        StubBackend::new()
            .with_simulated_decomposition(1, "constant/polyMesh")
            .with_golden_snappy_log()
            .with_program_exit_code("snappyHexMesh", 1),
    ));
    app17.mesh_backend = Box::new(move |_| Box::new(failing.lock().unwrap().take().unwrap()));
    click_mesh_button(&ctx17, &mut app17);
    frames_until(&ctx17, &mut app17, "the mesh run failing", |app| {
        app.mesh.state != MeshState::Loading
    });
    add(
        "mesh: mesher exits with an error",
        banner_of(&app17.mesh.error, "mesh"),
    );

    // 18. The solver crashes (exit code 139).
    let (d18, _, _, mut app18, ctx18) = s04_app("bas06-crash");
    queue_stub_backends(
        &mut app18,
        vec![StubBackend::new()
            .with_output_per_poll(vec![iteration_lines(1, 0.5, 0.5)])
            .with_exit_code(139)],
    );
    add("run: solver crashes", run_and_get_error(&mut app18, &ctx18));

    // 19. The WSL2 distribution becomes unreachable mid-run.
    let (d19, _, _, mut app19, ctx19) = s04_app("bas06-lost-wsl");
    queue_stub_backends(
        &mut app19,
        vec![StubBackend::new()
            .with_output_per_poll(vec![iteration_lines(1, 0.5, 0.5)])
            .with_unreachable_after_output()],
    );
    add(
        "run: WSL2 lost mid-run",
        run_and_get_error(&mut app19, &ctx19),
    );

    // 20. Queue a folder that is not an OpenFOAM case.
    let (d20, _, _, mut app20, ctx20) = s04_app("bas06-queue");
    let not_a_case = d20.join("not-a-case");
    std::fs::create_dir_all(&not_a_case).unwrap();
    app20.queue_folder_dialog = Box::new(move || Some(not_a_case.clone()));
    let add_case = crate::screens::run_queue::ADD_CASE_LABEL;
    let out = frames_until_visible(&ctx20, &mut app20, &[add_case.get()]);
    click_text_at(&ctx20, &mut app20, TALL_WINDOW, &out, add_case.get());
    add(
        "queue: folder is not a case",
        Shown::text(app20.run_queue.problem.clone().expect("queue refusal")),
    );

    // 21. Headless sweep file not found.
    let sweep_err = |path: &Path| {
        Shown::text(
            run_control::sweep::parse_sweep_file(path)
                .expect_err("the sweep file is refused")
                .to_string(),
        )
    };
    add(
        "sweep: file not found",
        sweep_err(&dir.join("missing.toml")),
    );

    // 22. Headless sweep file with invalid TOML.
    let bad_toml = dir.join("bad.toml");
    std::fs::write(&bad_toml, "concurrency = = 2\n").unwrap();
    add("sweep: invalid TOML", sweep_err(&bad_toml));

    // 23. Headless sweep case that fails the pre-run check (no 0/U in the case folder).
    let case23 = dir.join("bad-case");
    std::fs::create_dir_all(case23.join("system")).unwrap();
    std::fs::write(
        case23.join("system/controlDict"),
        "application simpleFoam;\n",
    )
    .unwrap();
    add(
        "sweep: case fails pre-run check",
        Shown::text(run_control::sweep::preflight_failure(&case23).expect("the case is refused")),
    );

    // 24. Export the case to a destination that cannot be written (below a plain file).
    let (d24, _, case24, mut app24, _) = s04_app("bas06-export");
    let blocker = d24.join("blocker");
    std::fs::write(&blocker, "a file").unwrap();
    let target = blocker.join("exported");
    app24.case_export_dialog = Box::new(move |_| Some(target.clone()));
    // The case has a mesh, so the export gets as far as writing the destination.
    std::fs::create_dir_all(case24.join("constant/polyMesh")).unwrap();
    app24.export_case_command();
    add(
        "export: destination not writable",
        banner_of(&app24.project_banner, "export"),
    );

    // 25. Export a case that does not exist yet.
    let mut app25 = test_app();
    app25.export_case_command();
    add(
        "export: nothing to export",
        banner_of(&app25.project_banner, "export"),
    );

    let labels: std::collections::BTreeSet<&str> = results.iter().map(|(l, _)| *l).collect();
    assert!(
        labels.len() >= 20 && labels.len() == results.len(),
        "BAS-06 needs 20 distinct faults, got {}",
        labels.len()
    );
    for (label, shown) in &results {
        eprintln!("FAULT {label} => {}", shown.full());
    }
    for d in [
        dir, d3, d4, d5, d6, d7, d8, d12, d13, d14, d15, d16, d17, d18, d19, d20, d24,
    ] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// REL-09: a filling disk shows a low-disk warning once (not again on every save after it is
/// dismissed); under 1 GB the save names the problem and the project file keeps its bytes.
#[test]
fn test_rel_09_low_and_full_disk_banners_on_save() {
    use project_store::disk_space::GB;
    use std::sync::atomic::{AtomicU64, Ordering};
    static FREE: AtomicU64 = AtomicU64::new(20 << 30);
    fn probe(_: &std::path::Path) -> std::io::Result<u64> {
        Ok(FREE.load(Ordering::SeqCst))
    }
    let dir = unique_dir("rel09-banners");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "disk");
    app.writer.set_disk_probe(probe);
    app.save_project();
    assert_eq!(app.project_banner, None);

    FREE.store(3 * GB, Ordering::SeqCst);
    app.save_project();
    let banner = app.project_banner.take().expect("low-disk warning");
    assert_eq!(
        banner.problem,
        "Disk space is low: only 3.0 GB is free on the disk, and ORION stops saving below 1 GB."
    );
    assert!(banner.next_action.contains("Free some space"), "{banner:?}");
    // Dismissed: the next save on the same low disk does not raise it again.
    app.save_project();
    assert_eq!(app.project_banner, None);

    let file = project_store::project_file::project_file_path(&dir, "disk");
    let before = std::fs::read(&file).unwrap();
    FREE.store(GB / 2, Ordering::SeqCst);
    app.save_project();
    let banner = app.project_banner.take().expect("full-disk error");
    assert_eq!(
        banner.problem,
        "The project could not be saved: only 0.5 GB is free on the disk, so ORION did not \
         write it and the file on disk is unchanged."
    );
    assert_eq!(std::fs::read(&file).unwrap(), before, "REL-09.3");

    // The disk recovers, then fills again: the warning shows again.
    FREE.store(20 * GB, Ordering::SeqCst);
    app.save_project();
    FREE.store(4 * GB, Ordering::SeqCst);
    app.save_project();
    assert!(app.project_banner.is_some());
    let _ = std::fs::remove_dir_all(&dir);
}
