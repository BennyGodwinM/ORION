//! UIX-04: the audit of the marked hard options. `option_help.txt` lists them; every one must
//! show its help button on a real screen, and each button must open its four-part text.

use super::tooltip_audit::{frame_at, walk_screens};
use super::*;

/// The names of the help buttons ("Help on <label>") on the active screen.
fn help_buttons_shown(ctx: &egui::Context) -> Vec<String> {
    ctx.viewport(|v| {
        let widgets = &v.prev_frame.widgets;
        let mut out = Vec::new();
        for layer in widgets.layer_ids() {
            for w in widgets.get_layer(layer) {
                if let Some(label) = widgets.info(w.id).and_then(|i| i.label.clone()) {
                    if label.starts_with("Help on ") {
                        out.push(label);
                    }
                }
            }
        }
        out
    })
}

/// Every marked hard option whose help button no walked screen showed.
fn options_without_a_button(shown: &[String]) -> Vec<&'static str> {
    crate::option_help::all()
        .iter()
        .filter(|h| !shown.contains(&crate::option_help::button_name(h)))
        .map(|h| h.id.as_str())
        .collect()
}

/// Runs a few frames and adds the help buttons the last one showed.
fn settle_and_collect(
    ctx: &egui::Context,
    app: &mut OrionApp,
    clock: &mut f64,
    shown: &mut Vec<String>,
) -> egui::FullOutput {
    let mut out = frame_at(ctx, app, vec![], *clock);
    for _ in 0..6 {
        *clock += 0.1;
        out = frame_at(ctx, app, vec![], *clock);
        shown.extend(help_buttons_shown(ctx));
    }
    out
}

/// Clicks the on-screen text `label` (a header, a checkbox caption) and settles.
fn click_label(
    ctx: &egui::Context,
    app: &mut OrionApp,
    clock: &mut f64,
    shown: &mut Vec<String>,
    label: &str,
) {
    let out = settle_and_collect(ctx, app, clock, shown);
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
    settle_and_collect(ctx, app, clock, shown);
}

#[test]
fn test_uix_04_every_hard_option_shows_its_help_button() {
    let mut shown = Vec::new();
    walk_screens(&mut |_name, _dialog, ctx, app, clock| {
        *clock += 0.1;
        frame_at(ctx, app, vec![], *clock);
        shown.extend(help_buttons_shown(ctx));
    });

    // The states the walk does not reach, in a tall window so every control is on screen.
    WINDOW_SIZE.with(|s| s.set(HISTORY_TALL));
    let dir = unique_dir("option-help-states");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Option Help");
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    let mut clock = 1.0;
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    let stl = dir.join("cube.stl");
    std::fs::write(
        &stl,
        geometry::fixtures::two_overlapping_parts_with_gaps_stl(),
    )
    .unwrap();
    app.geometry.import_from_path(&stl);
    app.active_tab = 0;
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    for _ in 0..30 {
        settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    }

    // Geometry: the wrap panel and a named patch.
    app.geometry.wrap_dialog_open = true;
    app.geometry.select_face(0, false);
    app.geometry.name_selected_as_patch("inlet");
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);

    // Mesh Workspace: the rotating zone switched on.
    app.active_tab = 1;
    app.mesh.rotor_enabled = true;
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);

    // Case Setup: the flow-condition calculator open, forces and probes monitored.
    app.case_setup.start(
        SolverFamily::SteadyIncompressibleRans,
        &[MeshPatch {
            name: "domain".to_string(),
            patch_type: Some("patch".to_string()),
        }],
    );
    app.active_tab = 2;
    app.case_setup.wizard.force_monitoring = true;
    app.case_setup.wizard.force_axes_typed = true;
    app.case_setup.wizard.function_objects.probes = true;
    for step in 0..4 {
        app.case_setup.step_index = step;
        let out = settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
        if texts(&out)
            .iter()
            .any(|(t, _)| t == "Flow condition calculator")
        {
            click_label(
                &ctx,
                &mut app,
                &mut clock,
                &mut shown,
                "Flow condition calculator",
            );
        }
    }
    // PHY-10: a transient compressible family's freestream state and time controls.
    app.case_setup.wizard.solver_family = Some(SolverFamily::TransientCompressibleRans);
    for step in 1..3 {
        app.case_setup.step_index = step;
        settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    }

    // ADV-05: a radiative-equilibrium wall's emissivity and surroundings temperature.
    app.case_setup.wizard.wall_thermal =
        case_writer::wall_thermal::WallThermalKind::RadiativeEquilibrium;
    app.case_setup.step_index = 1;
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);

    // PHY-10: a buoyant family's gravity and wall temperature.
    app.case_setup.wizard.solver_family = Some(SolverFamily::TransientBuoyantRans);
    app.case_setup.step_index = 1;
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);

    // PHY-10: a reacting family's fuel mass fraction and ignition temperature.
    app.case_setup.wizard.solver_family = Some(SolverFamily::TransientReactingLaminar);
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);

    // PHY-03: a large-eddy simulation's SGS model, filter width, inflow turbulence and
    // averaging start.
    app.case_setup.wizard.solver_family = Some(SolverFamily::TransientIncompressibleLes);
    app.case_setup.step_index = 1;
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);

    // PHY-04: a detached-eddy simulation's variant and the grey-area inputs.
    app.case_setup.wizard.solver_family = Some(SolverFamily::TransientIncompressibleDes);
    app.case_setup.step_index = 1;
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);

    // Run & Monitor: stopping on a monitored quantity.
    app.active_tab = 3;
    app.run_monitoring.convergence_enabled = true;
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    let _ = std::fs::remove_dir_all(dir);
    force_stop_launch(app);

    // Post-Processing: a loaded result with a cut plane and every view toggle on.
    let (dir, case_dir, mut app, ctx) = s05_app("option-help-post");
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    write_reference_case(&case_dir);
    app.active_tab = 4;
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    app.post_processing.wait_for_load();
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    click_label(
        &ctx,
        &mut app,
        &mut clock,
        &mut shown,
        crate::screens::post_processing::ADD_CUT_PLANE_LABEL.get(),
    );
    app.post_processing.plane_inputs.normal = crate::screens::post_processing::PlaneNormal::Custom;
    app.post_processing.show_contours = true;
    app.post_processing.show_iso_surface = true;
    app.post_processing.show_streamlines = true;
    app.post_processing.volume.show = true;
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);

    let _ = std::fs::remove_dir_all(dir);
    force_stop_launch(app);

    // Case Setup's Study panel: parameters (one with a hinge row, one expression), study results
    // read from real case folders, and the derivatives, validation, droplet and pipe panels open.
    let (dir, mut app, ctx) = parameters_app("option-help-study");
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    WINDOW_SIZE.with(|s| s.set(HISTORY_TALL));
    let study_dir = crate::study_run::study_dir(&dir, "Study");
    for (i, alpha) in [0.0, 4.0, 8.0].into_iter().enumerate() {
        let case = study_dir.join(format!("case-{:03}", i + 1));
        std::fs::create_dir_all(case.join("postProcessing/fc/0")).unwrap();
        std::fs::write(
            case.join(crate::study_run::CASE_RECORD),
            format!(r#"{{"label":"alpha = {alpha}","parameters":{{"alpha":{alpha}}}}}"#),
        )
        .unwrap();
        std::fs::write(
            case.join("postProcessing/fc/0/forceCoeffs.dat"),
            format!("# Time Cd Cl Cm\n500 0.01 {} 0.02\n", alpha * 0.1),
        )
        .unwrap();
    }
    app.case_setup.study.options_view.show_advanced = true;
    add_parameter(&mut app, "alpha", study::ParameterKind::Alpha, "0", "");
    add_parameter(&mut app, "flap", study::ParameterKind::Flap, "0", "");
    // ADV-22: a blade pitch with a hinge shows its rotor row.
    add_parameter(&mut app, "pitch", study::ParameterKind::BladePitch, "0", "");
    if let Some(p) = app
        .case_setup
        .study
        .set
        .parameters
        .iter_mut()
        .find(|p| p.name == "pitch")
    {
        let mut hinge = study::Hinge::new("blade");
        hinge.blades = 3;
        p.hinge = Some(hinge);
    }
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    // It is taken out again so the headings below sit where they did without it.
    app.case_setup
        .study
        .set
        .parameters
        .retain(|p| p.name != "pitch");
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    for heading in [
        crate::screens::study_derivatives::HEADING,
        crate::screens::study_validation::HEADING,
        crate::screens::droplet_tracking::HEADING,
        crate::screens::pipe_flow::HEADING,
        crate::screens::advanced_templates::HEADING,
        crate::screens::design_tools::HEADING,
        crate::screens::design_tools::LHS_HEADING.get(),
        crate::screens::design_tools::SURROGATE_HEADING.get(),
        crate::screens::design_tools::OPTIMIZE_HEADING.get(),
        crate::screens::design_tools::BRANCH_HEADING.get(),
        crate::screens::design_tools::COMPARE_HEADING.get(),
    ] {
        click_label(&ctx, &mut app, &mut clock, &mut shown, heading);
    }
    // ADV-03 / 09 / 17 / 29 / 30 / 40: each advanced template shows its own help button.
    for template in crate::screens::advanced_templates::Template::ALL {
        app.adv_templates.template = template;
        settle_and_collect(&ctx, &mut app, &mut clock, &mut shown);
    }

    WINDOW_SIZE.with(|s| s.set(SCREEN));
    let _ = std::fs::remove_dir_all(dir);
    force_stop_launch(app);

    shown.sort();
    shown.dedup();
    let missing = options_without_a_button(&shown);
    assert!(
        missing.is_empty(),
        "hard options whose help button no screen state showed: {missing:?}"
    );
}

/// Every `.rs` file under `dir`, recursively.
fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn test_uix_04_every_button_id_is_listed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_sources(&root, &mut files);
    let listed: Vec<&str> = crate::option_help::all()
        .iter()
        .map(|h| h.id.as_str())
        .collect();
    let mut called: Vec<String> = Vec::new();
    for file in files {
        // The module itself and the audit mention ids in text and tests, not in screens.
        let text = std::fs::read_to_string(&file).unwrap();
        if !text.contains("option_help::button(") {
            continue;
        }
        // An id passed straight to the button.
        let direct = "option_help::button(ui, \"";
        let mut rest = text.as_str();
        while let Some(at) = rest.find(direct) {
            rest = &rest[at + direct.len()..];
            let id = rest.split('"').next().unwrap();
            assert!(
                listed.contains(&id),
                "{} calls option_help::button with '{id}', which option_help.txt does not list",
                file.display()
            );
        }
        // An id chosen some other way (a `match`, a helper's argument) appears as a literal.
        for id in &listed {
            if text.contains(&format!("\"{id}\"")) {
                called.push((*id).to_string());
            }
        }
    }
    let unused: Vec<&&str> = listed
        .iter()
        .filter(|id| !called.iter().any(|c| c == **id))
        .collect();
    assert!(
        unused.is_empty(),
        "listed options no screen draws a help button for: {unused:?}"
    );
}
