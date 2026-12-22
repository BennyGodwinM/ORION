//! UIX-03 / PHY-02 / PHY-09: the Case Setup screen shows only the controls of the chosen solver family. For every
//! Physics answer (7 physics types x 2 time treatments x 4 turbulence approaches) the screen
//! offers only the families that fit; with a family chosen, no step shows a control of another
//! family (transient time stepping, compressible thermophysics, phases, species, particles, LES).

use super::tooltip_audit::{controls, frame_at};
use super::*;
use case_writer::physics::{PhysicsChoice, PhysicsType, TimeTreatment, TurbulenceApproach};

/// Words that name a control of a family other than steady incompressible RANS.
const OTHER_FAMILY_TERMS: [&str; 16] = [
    "time step",
    "deltaT",
    "Courant",
    "PIMPLE",
    "outer corrector",
    "Temperature",
    "thermophysical",
    "Specific heat",
    "Prandtl",
    "phase",
    "alpha.",
    "Surface tension",
    "Species",
    "Ignition",
    "Particle",
    "LES delta",
];

/// PHY-10: the terms of `OTHER_FAMILY_TERMS` that belong to another family than `family`: a
/// transient family has time-step controls, a compressible one a temperature.
fn other_family_terms(family: case_writer::wizard_state::SolverFamily) -> Vec<&'static str> {
    const TRANSIENT: [&str; 5] = [
        "time step",
        "deltaT",
        "Courant",
        "PIMPLE",
        "outer corrector",
    ];
    // A reacting family asks for an ignition temperature and writes the species.
    const REACTING: [&str; 2] = ["Ignition", "Species"];
    const THERMO: [&str; 4] = ["Temperature", "thermophysical", "Specific heat", "Prandtl"];
    OTHER_FAMILY_TERMS
        .into_iter()
        .filter(|t| !(family.is_transient() && TRANSIENT.contains(t)))
        .filter(|t| !(family.is_compressible() && THERMO.contains(t)))
        .filter(|t| !(family.is_reacting() && REACTING.contains(t)))
        .filter(|t| !(family.is_les() && *t == "LES delta"))
        .collect()
}

fn all_choices() -> Vec<PhysicsChoice> {
    let mut out = Vec::new();
    for physics in PhysicsType::ALL {
        for time in TimeTreatment::ALL {
            for turbulence in TurbulenceApproach::ALL {
                out.push(PhysicsChoice {
                    physics,
                    time,
                    turbulence,
                });
            }
        }
    }
    out
}

#[test]
fn test_uix_03_family_selector_offers_only_fitting_families() {
    let dir = unique_dir("uix03-selector");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Family Audit");
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    app.active_tab = 2;
    let mut clock = 1.0;
    let choices = all_choices();
    assert_eq!(choices.len(), 56);
    let mut offered_any = 0;
    for choice in choices {
        app.case_setup.wizard.physics = Some(choice);
        let mut out = frame_at(&ctx, &mut app, vec![], clock);
        for _ in 0..2 {
            clock += 0.1;
            out = frame_at(&ctx, &mut app, vec![], clock);
        }
        let fitting = case_writer::wizard_state::SolverFamily::fitting(choice);
        let selector = painted(&out, "Solver family");
        assert_eq!(
            selector,
            !fitting.is_empty(),
            "{choice:?}: the family selector shows only when a family fits"
        );
        if fitting.is_empty() {
            assert!(
                painted(
                    &out,
                    &crate::screens::case_setup_wizard::no_family_message(choice)
                ),
                "{choice:?}: says which answers the wizard can set up"
            );
        } else {
            offered_any += 1;
        }
    }
    assert_eq!(
        offered_any, 12,
        "PHY-10: steady or transient, incompressible or compressible RANS, laminar transient \
         incompressible, and laminar hypersonic (steady or transient), transient buoyant RANS, laminar transient free-surface flow, transient incompressible LES, transient incompressible DES, and laminar transient combustion, each fit one family"
    );
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn test_uix_03_no_control_of_another_family_on_any_case_setup_step() {
    use case_writer::wizard_state::SolverFamily;
    let dir = unique_dir("uix03-steps");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Family Audit");
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    app.active_tab = 2;
    let mut problems = Vec::new();
    let mut checked = 0;
    for family in SolverFamily::ALL {
        app.case_setup.start(
            family,
            &[MeshPatch {
                name: "domain".to_string(),
                patch_type: Some("patch".to_string()),
            }],
        );
        // Every option of every step in view: advanced options, force monitoring and the
        // optional function objects on.
        app.case_setup.options_view.show_advanced = true;
        app.case_setup.wizard.force_monitoring = true;
        app.case_setup.wizard.function_objects.probes = true;
        let mut clock = 1.0;
        for step in 0..4 {
            app.case_setup.step_index = step;
            let mut out = frame_at(&ctx, &mut app, vec![], clock);
            for _ in 0..3 {
                clock += 0.1;
                out = frame_at(&ctx, &mut app, vec![], clock);
            }
            let mut words: Vec<String> = text_list(&out);
            words.extend(controls(&ctx).into_iter().map(|c| c.label));
            checked += words.len();
            for w in words {
                for term in other_family_terms(family) {
                    if w.to_lowercase().contains(&term.to_lowercase()) {
                        problems.push(format!("{family:?} step {step}: '{w}' ({term})"));
                    }
                }
            }
        }
    }
    assert!(checked > 100, "only {checked} texts read");
    assert!(problems.is_empty(), "{problems:#?}");
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// A control (named by a word of its label) and the families that may show it. `must` is whether
/// each family that may show it does show it on one of the four steps (so the audit is not
/// satisfied by a screen that shows nothing).
struct FamilyControl {
    word: &'static str,
    shown_by: fn(case_writer::wizard_state::SolverFamily) -> bool,
    must: bool,
}

const FAMILY_CONTROLS: [FamilyControl; 22] = [
    // Steady iteration controls belong to the steady families.
    FamilyControl {
        word: "Number of iterations",
        shown_by: |f| !f.is_transient(),
        must: true,
    },
    FamilyControl {
        word: "Relaxation factor",
        shown_by: |f| !f.is_transient(),
        must: true,
    },
    FamilyControl {
        word: "SIMPLEC",
        shown_by: |f| !f.is_transient(),
        must: true,
    },
    FamilyControl {
        word: "Residual target",
        shown_by: |f| !f.is_transient(),
        must: true,
    },
    // Time marching belongs to the transient ones.
    FamilyControl {
        word: "End time",
        shown_by: |f| f.is_transient(),
        must: true,
    },
    FamilyControl {
        word: "Write interval",
        shown_by: |f| f.is_transient(),
        must: true,
    },
    FamilyControl {
        // The review step also names the scheme a family uses, as a summary line.
        word: "Time scheme",
        shown_by: |f| f.is_transient(),
        must: true,
    },
    // Turbulence inputs belong to the families with a turbulence model.
    FamilyControl {
        word: "Turbulence intensity",
        // An LES case (default settings) has no inflow fluctuations or k equation to size.
        shown_by: |f| !f.is_laminar() && !f.is_les(),
        must: true,
    },
    FamilyControl {
        word: "Turbulence length scale",
        shown_by: |f| !f.is_laminar() && !f.is_les(),
        must: true,
    },
    FamilyControl {
        word: "Wall treatment",
        shown_by: |f| !f.is_laminar() && !f.is_les(),
        must: true,
    },
    // PHY-03: the large-eddy simulation inputs belong to the LES family alone.
    FamilyControl {
        word: "SGS model",
        shown_by: |f| f.is_les(),
        must: true,
    },
    FamilyControl {
        word: "Averaging start time",
        shown_by: |f| f.is_scale_resolving(),
        must: true,
    },
    FamilyControl {
        word: "Inflow turbulence",
        shown_by: |f| f.is_scale_resolving(),
        must: true,
    },
    // PHY-04: the detached-eddy simulation inputs belong to the DES family alone.
    FamilyControl {
        word: "DES variant",
        shown_by: |f| f.is_des(),
        must: true,
    },
    FamilyControl {
        word: "Separated-region cell size",
        shown_by: |f| f.is_des(),
        must: true,
    },
    // A perfect-gas state belongs to the compressible ones.
    FamilyControl {
        word: "Freestream temperature",
        shown_by: |f| f.is_compressible(),
        must: true,
    },
    FamilyControl {
        word: "Freestream pressure",
        shown_by: |f| f.is_compressible(),
        must: true,
    },
    // Gravity belongs to the buoyant and the free-surface family.
    FamilyControl {
        word: "Gravity",
        shown_by: |f| f.uses_gravity(),
        must: true,
    },
    FamilyControl {
        word: "Wall temperature",
        shown_by: |f| f.is_buoyant(),
        must: true,
    },
    // The mixture and starting temperature belong to the reacting family alone.
    FamilyControl {
        word: "Fuel mass fraction",
        shown_by: |f| f.is_reacting(),
        must: true,
    },
    FamilyControl {
        word: "Ignition temperature",
        shown_by: |f| f.is_reacting(),
        must: true,
    },
    FamilyControl {
        word: "Kinematic viscosity",
        shown_by: |f| !f.has_fixed_fluid(),
        must: true,
    },
];

/// UIX-03 / PHY-02: for each of the 10 solver families, every Case Setup step (advanced options, force
/// monitoring and probes on) shows the controls of that family and none of another: a steady
/// family has no time stepping, a transient one no iteration targets, a laminar one no
/// turbulence input, an incompressible one no gas state, and gravity and the wall temperature
/// appear only where the physics uses them.
#[test]
fn test_uix_03_each_family_shows_its_own_controls_and_no_other_family_s() {
    use case_writer::wizard_state::SolverFamily;
    // A tall window, so no control is scrolled out of the painted list.
    WINDOW_SIZE.with(|s| s.set(TALL_WINDOW));
    let dir = unique_dir("uix03-own");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Family Audit");
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    app.active_tab = 2;
    let mut problems = Vec::new();
    let mut shown = 0;
    let mut absent = 0;
    for family in SolverFamily::ALL {
        app.case_setup.start(
            family,
            &[MeshPatch {
                name: "domain".to_string(),
                patch_type: Some("patch".to_string()),
            }],
        );
        app.case_setup.options_view.show_advanced = true;
        app.case_setup.wizard.force_monitoring = true;
        app.case_setup.wizard.function_objects.probes = true;
        let mut clock = 1.0;
        let mut words: Vec<String> = Vec::new();
        for step in 0..4 {
            app.case_setup.step_index = step;
            let mut out = frame_at(&ctx, &mut app, vec![], clock);
            for _ in 0..3 {
                clock += 0.1;
                out = frame_at(&ctx, &mut app, vec![], clock);
            }
            words.extend(text_list(&out));
            words.extend(controls(&ctx).into_iter().map(|c| c.label));
        }
        for control in &FAMILY_CONTROLS {
            let there = words.iter().any(|w| w.contains(control.word));
            let allowed = (control.shown_by)(family);
            match (allowed, there) {
                (false, true) => problems.push(format!(
                    "{family:?} shows '{}', a control of another family",
                    control.word
                )),
                (true, false) if control.must => {
                    problems.push(format!("{family:?} does not show '{}'", control.word))
                }
                (true, true) => shown += 1,
                (false, false) => absent += 1,
                _ => {}
            }
        }
    }
    assert!(
        shown >= 50,
        "only {shown} controls were found where they belong"
    );
    assert!(
        absent >= 40,
        "only {absent} controls were checked as absent"
    );
    WINDOW_SIZE.with(|s| s.set(SCREEN));
    assert!(problems.is_empty(), "{problems:#?}");
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// PHY-09: a single-phase incompressible case (steady or transient RANS, laminar, LES or DES)
/// shows no phase-fraction control and no solid-region (conjugate heat transfer) control on any
/// Case Setup step; the options for heat transfer and a free surface appear only for the family
/// that chooses them (gravity for the buoyant and the free-surface family alone). ORION offers no
/// solid-region (conjugate) case, so no family shows one.
#[test]
fn test_phy_09_single_phase_incompressible_shows_no_phase_or_solid_controls() {
    use case_writer::wizard_state::SolverFamily;
    WINDOW_SIZE.with(|s| s.set(TALL_WINDOW));
    let dir = unique_dir("phy09");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Phase Audit");
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    app.active_tab = 2;
    let single_phase_incompressible = [
        SolverFamily::SteadyIncompressibleRans,
        SolverFamily::TransientIncompressibleRans,
        SolverFamily::TransientIncompressibleLaminar,
        SolverFamily::TransientIncompressibleLes,
        SolverFamily::TransientIncompressibleDes,
    ];
    let forbidden = [
        "phase",
        "alpha.",
        "volume fraction",
        "solid",
        "conjugate",
        "surface tension",
        "gravity",
        "wall temperature",
    ];
    let mut problems = Vec::new();
    let mut read = 0;
    for family in SolverFamily::ALL {
        app.case_setup.start(
            family,
            &[MeshPatch {
                name: "domain".to_string(),
                patch_type: Some("patch".to_string()),
            }],
        );
        app.case_setup.options_view.show_advanced = true;
        app.case_setup.wizard.force_monitoring = true;
        app.case_setup.wizard.function_objects.probes = true;
        let mut clock = 1.0;
        let mut words: Vec<String> = Vec::new();
        for step in 0..4 {
            app.case_setup.step_index = step;
            let mut out = frame_at(&ctx, &mut app, vec![], clock);
            for _ in 0..3 {
                clock += 0.1;
                out = frame_at(&ctx, &mut app, vec![], clock);
            }
            words.extend(text_list(&out));
            words.extend(controls(&ctx).into_iter().map(|c| c.label));
        }
        read += words.len();
        for term in forbidden {
            let there = words.iter().any(|w| w.to_lowercase().contains(term));
            if single_phase_incompressible.contains(&family) && there {
                problems.push(format!("{family:?} shows '{term}'"));
            }
            // The families that choose gravity show it.
            if term == "gravity" && family.uses_gravity() && !there {
                problems.push(format!("{family:?} does not show gravity"));
            }
        }
    }
    WINDOW_SIZE.with(|s| s.set(SCREEN));
    assert!(read > 500, "only {read} texts read");
    assert!(problems.is_empty(), "{problems:#?}");
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}
