//! UIX-03: the Case Setup screen shows only the controls of the chosen solver family. For every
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
        offered_any, 10,
        "PHY-10: steady or transient, incompressible or compressible RANS, laminar transient \
         incompressible, and laminar hypersonic (steady or transient), transient buoyant RANS, laminar transient free-surface flow, and laminar transient combustion, each fit one family"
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
