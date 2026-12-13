//! Epic hjPfSiw (issue #76): the distance refinement shells requirements (TOR-02-ejYjM26,
//! TOR-02-YpaSDLh, TOR-02-K2a4FJF, TOR-02-EOJS2ka, TOR-02-nzsfaB6, TOR-02-WZVw1wj), driven through
//! real egui frames and the stub backend on the wing box reference case
//! (`docs/requirements/fixtures/wing-box.md`). A child module of `mesh_workspace`.

use super::resolution_tests::{
    assert_field_error, click_mesh, finish, show, sync, unique_dir, wing_workspace,
};
use super::*;
use crate::screens::mesh_resolution::ResolutionField;

/// The wing box at a 250 mm base with `wing` at Min and Max level `level` (user values).
fn shell_workspace(label: &str, level: u32) -> MeshWorkspace {
    let mut ws = wing_workspace(label, 120);
    sync(&mut ws);
    ws.resolution.base = "250".to_string();
    ws.resolution.base_derived = false;
    ws.resolution.rows[0].min = level.to_string();
    ws.resolution.rows[0].max = level.to_string();
    ws.resolution.rows[0].derived = false;
    ws
}

fn set_shells(ws: &mut MeshWorkspace, inner: &str, ratio: &str, count: &str) {
    ws.resolution.shells_on = true;
    ws.resolution.shell_inner = inner.to_string();
    ws.resolution.shell_ratio = ratio.to_string();
    ws.resolution.shell_count = count.to_string();
}

/// TOR-02-ejYjM26: shells are off by default with the chord shown; checking the box shows three
/// labelled empty fields (inner distance in mm), and no per-patch shell field.
#[test]
fn test_tor_02_ejyjm26_shells_are_off_by_default_with_the_chord_shown() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("ejyj", 120);
    sync(&mut ws);
    let texts = show(&ctx, &mut ws);
    assert!(!ws.resolution.shells_on);
    assert!(
        texts.contains(&"Use refinement shells".to_string()),
        "{texts:?}"
    );
    assert!(
        texts.contains(&"Refinement shells: off".to_string()),
        "{texts:?}"
    );
    assert!(
        texts.contains(&"Chord: 1000 mm (the geometry's X extent)".to_string()),
        "{texts:?}"
    );
    assert!(!texts.contains(&"Shell count".to_string()));

    ws.resolution.shells_on = true;
    let texts = show(&ctx, &mut ws);
    for label in ["Shell inner distance (mm)", "Growth ratio", "Shell count"] {
        assert!(texts.contains(&label.to_string()), "{label}: {texts:?}");
    }
    assert!(!texts.contains(&"Refinement shells: off".to_string()));
    assert!(
        ws.resolution.shell_inner.is_empty()
            && ws.resolution.shell_ratio.is_empty()
            && ws.resolution.shell_count.is_empty(),
        "no invented defaults"
    );
    assert!(
        !texts.iter().any(|t| t.contains("Shell count (wing)")),
        "no per-patch field"
    );
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-YpaSDLh: 100 mm / 5 / 3 on Max level 5 lists the three shells in mm and chords, and the
/// automatic near-surface row stays shown.
#[test]
fn test_tor_02_ypasdlh_shells_list_and_the_automatic_row_stays() {
    let ctx = egui::Context::default();
    let mut ws = shell_workspace("ypas", 5);
    set_shells(&mut ws, "100", "5", "3");
    let texts = show(&ctx, &mut ws);
    for line in [
        "Shell 1: within 100 mm (0.1 chord), level 4",
        "Shell 2: within 500 mm (0.5 chord), level 3",
        "Shell 3: within 2500 mm (2.5 chords), level 2",
    ] {
        assert!(texts.contains(&line.to_string()), "{line}: {texts:?}");
    }
    assert!(
        texts.iter().any(|t| t.starts_with(
            "Near-surface refinement (added automatically so the surface levels are reached)"
        )),
        "{texts:?}"
    );
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-K2a4FJF: each invalid shell value is refused next to its field with the exact text,
/// focus moves there, and no mesher process starts.
#[test]
fn test_tor_02_k2a4fjf_invalid_shell_values_show_field_errors_and_start_nothing() {
    let ctx = egui::Context::default();
    let mut ws = shell_workspace("k2a4", 4);
    set_shells(&mut ws, "", "", "");
    assert!(!click_mesh(&mut ws, None));
    assert_field_error(
        &ctx,
        &mut ws,
        ResolutionField::ShellInner,
        "Shell inner distance is empty. Enter a distance greater than 0.",
    );
    set_shells(&mut ws, "0", "", "");
    assert!(!click_mesh(&mut ws, None));
    assert_field_error(
        &ctx,
        &mut ws,
        ResolutionField::ShellInner,
        "Shell inner distance must be greater than 0. Enter a positive distance.",
    );
    set_shells(&mut ws, "100", "1", "");
    assert!(!click_mesh(&mut ws, None));
    assert_field_error(
        &ctx,
        &mut ws,
        ResolutionField::ShellRatio,
        "Growth ratio must be greater than 1. Enter a ratio above 1.",
    );
    set_shells(&mut ws, "100", "5", "6");
    assert!(!click_mesh(&mut ws, None));
    assert_field_error(
        &ctx,
        &mut ws,
        ResolutionField::ShellCount,
        "Shell count must be from 1 to 5. Enter a count from 1 to 5.",
    );
    set_shells(&mut ws, "100", "5", "5");
    assert!(!click_mesh(&mut ws, None));
    assert_field_error(
        &ctx,
        &mut ws,
        ResolutionField::ShellCount,
        "Shell count 5 needs 'wing' at a Max level of at least 5, because each shell is one \
         level lower. Lower the shell count to 4 or raise the Max level for 'wing'.",
    );
    assert!(!ws.case_dir.join("system/snappyHexMeshDict").exists());
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-EOJS2ka: shells of 3000 mm / 2 / 5 on Max level 5 are refused with the estimate, the
/// limit and the fix, and no mesher process starts; the standard 100 mm / 5 / 3 case is not.
#[test]
fn test_tor_02_eojs2ka_shells_over_the_cell_limit_are_refused() {
    let mut ws = shell_workspace("eojs", 5);
    set_shells(&mut ws, "3000", "2", "5");
    assert!(!click_mesh(&mut ws, None));
    let banner = ws.error.as_ref().expect("a refusal banner").display_text();
    assert!(
        banner.starts_with("Cannot mesh: the refinement shells would make about "),
        "{banner}"
    );
    assert!(
        banner.contains(
            " cells, above this case's limit of 50000000 cells. Use fewer or thinner shells, or \
             a coarser base cell size."
        ),
        "{banner}"
    );
    let estimate: u64 = banner
        .trim_start_matches("Cannot mesh: the refinement shells would make about ")
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(estimate > 50_000_000, "{banner}");
    assert!(!ws.case_dir.join("system/snappyHexMeshDict").exists());
    assert!(!ws.case_dir.join("system/blockMeshDict").exists());

    set_shells(&mut ws, "100", "5", "3");
    assert!(click_mesh(&mut ws, None), "within the limit starts");
    finish(&mut ws);
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-nzsfaB6: shells survive a save and reopen (the fields show 100, 5, 3), and a project
/// saved before shells existed opens with shells off.
#[test]
fn test_tor_02_nzsfab6_shells_are_kept_with_the_project() {
    let ctx = egui::Context::default();
    let mut ws = shell_workspace("nzsf", 5);
    set_shells(&mut ws, "100", "5", "3");
    let saved = ws.settings_for_save();
    let json = serde_json::to_string(&saved).unwrap();
    let loaded: MeshSettings = serde_json::from_str(&json).unwrap();
    let mut reopened = wing_workspace("nzsf-reopen", 120);
    reopened.restore_settings(&loaded);
    sync(&mut reopened);
    assert!(reopened.resolution.shells_on);
    assert_eq!(
        (
            reopened.resolution.shell_inner.as_str(),
            reopened.resolution.shell_ratio.as_str(),
            reopened.resolution.shell_count.as_str()
        ),
        ("100", "5", "3")
    );

    // A project saved before shells existed has no `shells` key at all.
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value.as_object_mut().unwrap().remove("shells");
    let old: MeshSettings = serde_json::from_value(value).unwrap();
    let mut legacy = wing_workspace("nzsf-legacy", 120);
    legacy.restore_settings(&old);
    sync(&mut legacy);
    let texts = show(&ctx, &mut legacy);
    assert!(!legacy.resolution.shells_on);
    assert!(
        texts.contains(&"Refinement shells: off".to_string()),
        "{texts:?}"
    );
    for w in [&ws, &reopened, &legacy] {
        let _ = std::fs::remove_dir_all(&w.case_dir);
    }
}

/// TOR-02-WZVw1wj: a run's change-history entry records the shells it used, and "Refinement
/// shells: off" for a run without them.
#[test]
fn test_tor_02_wzvw1wj_history_records_the_shells_or_that_they_were_off() {
    let mut ws = shell_workspace("wzvw", 5);
    set_shells(&mut ws, "100", "5", "3");
    let project = unique_dir("wzvw-project");
    std::fs::create_dir_all(&project).unwrap();
    assert!(click_mesh(&mut ws, Some((&project, "demo"))));
    finish(&mut ws);
    ws.resolution.shells_on = false;
    assert!(click_mesh(&mut ws, Some((&project, "demo"))));
    finish(&mut ws);
    let log = std::fs::read_to_string(project.join("demo.history.jsonl")).unwrap();
    let entries: Vec<serde_json::Value> = log
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let described: Vec<&str> = entries
        .iter()
        .filter(|e| e["kind"] == "mesh_resolution")
        .map(|e| e["description"].as_str().unwrap())
        .collect();
    assert_eq!(described.len(), 2);
    assert!(
        described[0]
            .contains("Refinement shells: shell inner distance 100 mm, growth ratio 5, 3 shells"),
        "{}",
        described[0]
    );
    assert!(
        described[1].contains("Refinement shells: off"),
        "{}",
        described[1]
    );
    let _ = std::fs::remove_dir_all(&ws.case_dir);
    let _ = std::fs::remove_dir_all(&project);
}
