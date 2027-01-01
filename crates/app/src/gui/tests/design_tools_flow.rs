//! NUM-11 / PRJ-03: the Study panel's "Study design and optimization" section, driven through the
//! window: open the group, make a Latin hypercube design, use it as the study's cases, and
//! branch a case; the buttons do what the commands do.

use super::tooltip_audit::frame_at;
use super::*;

/// Clicks the on-screen text `label` and returns the clock after.
fn click_text(ctx: &egui::Context, app: &mut OrionApp, clock: &mut f64, label: &str) {
    let mut out = frame_at(ctx, app, vec![], *clock);
    for _ in 0..3 {
        *clock += 0.1;
        out = frame_at(ctx, app, vec![], *clock);
    }
    let rect = texts(&out)
        .into_iter()
        .find(|(t, _)| t == label)
        .unwrap_or_else(|| panic!("'{label}' is not on screen"))
        .1;
    let at = rect.center();
    for events in [
        vec![egui::Event::PointerMoved(at)],
        vec![pointer(at, true)],
        vec![pointer(at, false)],
    ] {
        *clock += 0.1;
        frame_at(ctx, app, events, *clock);
    }
    for _ in 0..3 {
        *clock += 0.1;
        frame_at(ctx, app, vec![], *clock);
    }
}

#[test]
fn test_num_11_the_design_buttons_make_a_design_and_use_it_as_study_cases() {
    use crate::screens::design_tools as dt;
    let (dir, mut app, ctx) = parameters_app("design-tools-flow");
    WINDOW_SIZE.with(|s| s.set(HISTORY_TALL));
    add_parameter(&mut app, "alpha", study::ParameterKind::Alpha, "0", "");
    let mut clock = 1.0;
    for heading in [dt::HEADING, dt::LHS_HEADING.get()] {
        click_text(&ctx, &mut app, &mut clock, heading);
    }
    app.design_tools.lhs_vars = "alpha=-2:8".into();
    app.design_tools.lhs_samples = "6".into();
    click_text(&ctx, &mut app, &mut clock, dt::LHS_WRITE_LABEL.get());
    assert_eq!(app.design_tools.lhs_cases.len(), 6);
    let note = app.design_tools.lhs_note.clone().unwrap().unwrap();
    assert!(note.contains("6 samples"), "{note}");
    // Use in study puts the six cases into the study matrix as a list of cases.
    click_text(&ctx, &mut app, &mut clock, dt::LHS_USE_LABEL.get());
    assert_eq!(app.case_setup.study.matrix.case_rows.len(), 6);
    assert!(app.case_setup.study.matrix.case_rows[0].starts_with("alpha"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn test_prj_03_the_branch_button_branches_the_projects_case() {
    use crate::screens::design_tools as dt;
    let (dir, mut app, ctx) = parameters_app("design-tools-branch");
    WINDOW_SIZE.with(|s| s.set(HISTORY_TALL));
    let case = app.mesh.case_dir.clone();
    crate::branch_case::tests::make_case(&case, 2048);
    let mut clock = 1.0;
    for heading in [dt::HEADING, dt::BRANCH_HEADING.get()] {
        click_text(&ctx, &mut app, &mut clock, heading);
    }
    app.design_tools.branch_value = "35".into();
    click_text(&ctx, &mut app, &mut clock, dt::BRANCH_LABEL.get());
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(25));
        clock += 0.1;
        frame_at(&ctx, &mut app, vec![], clock);
        if app.design_tools.branch_note.is_some() {
            break;
        }
    }
    let note = app.design_tools.branch_note.clone().expect("a result");
    assert!(
        note.as_ref().is_ok_and(|n| n.contains("inlet_speed=35")),
        "{note:?}"
    );
    let out = dt::DesignTools::default_branch_folder(&case, "speed", "35");
    assert!(std::fs::read_to_string(out.join("0/U"))
        .unwrap()
        .contains("(35 0 0)"));
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_dir_all(dir);
}
