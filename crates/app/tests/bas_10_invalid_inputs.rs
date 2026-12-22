//! BAS-10: impossible values are rejected before any file is written. Each case sets one
//! invalid value in the Case Setup wizard's real form state, presses Solve's write
//! (`CaseSetupWizard::write_solved_case`), and checks the write was refused, the error is
//! attached to that very field (`FieldError.location`) with a problem-and-fix message, and the
//! case directory is byte-for-byte unchanged.

use app::screens::case_setup_wizard::CaseSetupWizard;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{
    ErrorLocation, FieldId, MeshPatch, PatchRole, SolverFamily, WizardState,
};
use std::collections::BTreeMap;
use std::path::Path;

type Snapshot = BTreeMap<String, Option<Vec<u8>>>;

fn snapshot(root: &Path) -> Snapshot {
    fn walk(dir: &Path, root: &Path, out: &mut Snapshot) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .to_string();
            if path.is_dir() {
                out.insert(rel, None);
                walk(&path, root, out);
            } else {
                out.insert(rel, Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Snapshot::new();
    walk(root, root, &mut out);
    out
}

fn make_case(dir: &Path) {
    std::fs::create_dir_all(dir.join("system")).unwrap();
    std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
    std::fs::write(
        dir.join("system/controlDict"),
        "FoamFile { version 2.0; format ascii; class dictionary; object controlDict; }\n\
         application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nendTime 100;\n",
    )
    .unwrap();
}

fn valid_state(family: SolverFamily) -> WizardState {
    let mut state = WizardState {
        solver_family: Some(family),
        inlet_velocity_text: "10".into(),
        turbulence_intensity_text: "5".into(),
        turbulence_length_scale_text: "0.001".into(),
        kinematic_viscosity_text: "1e-5".into(),
        reference_lengths_in_project_unit: true,
        ..WizardState::default()
    };
    let patch = |n: &str, t: &str| MeshPatch {
        name: n.into(),
        patch_type: Some(t.into()),
    };
    state.seed_patch_roles(&[
        patch("inlet", "patch"),
        patch("outlet", "patch"),
        patch("wall", "wall"),
    ]);
    for a in state.patch_roles.iter_mut() {
        a.role = match a.patch_name.as_str() {
            "inlet" => Some(PatchRole::Inlet),
            "outlet" => Some(PatchRole::Outlet),
            _ => Some(PatchRole::Wall),
        };
    }
    state.freestream_temperature_text = "288.15".into();
    state.freestream_pressure_text = "101325".into();
    state.gravity_text = "0 -9.81 0".into();
    state.freestream_density_text = "1.225".into();
    state.reference_length_text = "1".into();
    state.reference_area_text = "1".into();
    state.moment_centre_text = ["0".into(), "0".into(), "0".into()];
    state.drag_direction_text = "(1, 0, 0)".into();
    state.lift_direction_text = "(0, 0, 1)".into();
    state.force_axes_typed = true;
    state
}

struct Case {
    name: &'static str,
    family: SolverFamily,
    field: FieldId,
    /// Words the message must contain (the field's name).
    names: &'static str,
    edit: fn(&mut WizardState),
}

const STEADY: SolverFamily = SolverFamily::SteadyIncompressibleRans;
const TRANSIENT: SolverFamily = SolverFamily::TransientIncompressibleRans;
const COMPRESSIBLE: SolverFamily = SolverFamily::SteadyCompressibleRans;
const BUOYANT: SolverFamily = SolverFamily::TransientBuoyantRans;
const REACTING: SolverFamily = SolverFamily::TransientReactingLaminar;

fn forces(s: &mut WizardState) {
    s.force_monitoring = true;
}

macro_rules! case {
    ($name:literal, $fam:expr, $field:expr, $names:literal, |$s:ident| $body:block) => {
        Case {
            name: $name,
            family: $fam,
            field: $field,
            names: $names,
            edit: |$s: &mut WizardState| $body,
        }
    };
}

fn cases() -> Vec<Case> {
    use FieldId::*;
    vec![
        case!(
            "velocity zero",
            STEADY,
            InletVelocity,
            "Inlet velocity",
            |s| { s.inlet_velocity_text = "0".into() }
        ),
        case!(
            "velocity negative",
            STEADY,
            InletVelocity,
            "Inlet velocity",
            |s| { s.inlet_velocity_text = "-3".into() }
        ),
        case!(
            "velocity text",
            STEADY,
            InletVelocity,
            "Inlet velocity",
            |s| { s.inlet_velocity_text = "fast".into() }
        ),
        case!(
            "velocity NaN",
            STEADY,
            InletVelocity,
            "Inlet velocity",
            |s| { s.inlet_velocity_text = "NaN".into() }
        ),
        case!(
            "velocity infinite",
            STEADY,
            InletVelocity,
            "Inlet velocity",
            |s| { s.inlet_velocity_text = "inf".into() }
        ),
        case!(
            "velocity empty",
            STEADY,
            InletVelocity,
            "Inlet velocity",
            |s| { s.inlet_velocity_text = "".into() }
        ),
        case!(
            "intensity zero",
            STEADY,
            TurbulenceIntensity,
            "Turbulence intensity",
            |s| { s.turbulence_intensity_text = "0".into() }
        ),
        case!(
            "intensity negative",
            STEADY,
            TurbulenceIntensity,
            "Turbulence intensity",
            |s| { s.turbulence_intensity_text = "-5".into() }
        ),
        case!(
            "intensity above 100 %",
            STEADY,
            TurbulenceIntensity,
            "Turbulence intensity",
            |s| { s.turbulence_intensity_text = "150".into() }
        ),
        case!(
            "length scale zero",
            STEADY,
            TurbulenceLengthScale,
            "Turbulence length scale",
            |s| { s.turbulence_length_scale_text = "0".into() }
        ),
        case!(
            "length scale negative",
            STEADY,
            TurbulenceLengthScale,
            "Turbulence length scale",
            |s| { s.turbulence_length_scale_text = "-0.01".into() }
        ),
        case!(
            "viscosity zero",
            STEADY,
            KinematicViscosity,
            "Kinematic viscosity",
            |s| { s.kinematic_viscosity_text = "0".into() }
        ),
        case!(
            "viscosity negative",
            STEADY,
            KinematicViscosity,
            "Kinematic viscosity",
            |s| { s.kinematic_viscosity_text = "-1e-5".into() }
        ),
        case!(
            "viscosity text",
            STEADY,
            KinematicViscosity,
            "Kinematic viscosity",
            |s| { s.kinematic_viscosity_text = "1e-5 m2/s".into() }
        ),
        case!(
            "density zero",
            STEADY,
            FreestreamDensity,
            "Freestream density",
            |s| {
                forces(s);
                s.freestream_density_text = "0".into()
            }
        ),
        case!(
            "density negative",
            STEADY,
            FreestreamDensity,
            "Freestream density",
            |s| {
                forces(s);
                s.freestream_density_text = "-1.2".into()
            }
        ),
        case!(
            "density NaN",
            STEADY,
            FreestreamDensity,
            "Freestream density",
            |s| {
                forces(s);
                s.freestream_density_text = "nan".into()
            }
        ),
        case!(
            "drag direction zero vector",
            STEADY,
            DragDirection,
            "Drag direction",
            |s| {
                forces(s);
                s.drag_direction_text = "(0, 0, 0)".into()
            }
        ),
        case!(
            "lift direction zero vector",
            STEADY,
            LiftDirection,
            "Lift direction",
            |s| {
                forces(s);
                s.lift_direction_text = "0 0 0".into()
            }
        ),
        case!(
            "drag direction two numbers",
            STEADY,
            DragDirection,
            "Drag direction",
            |s| {
                forces(s);
                s.drag_direction_text = "(1, 0)".into()
            }
        ),
        case!(
            "drag direction infinite component",
            STEADY,
            DragDirection,
            "Drag direction",
            |s| {
                forces(s);
                s.drag_direction_text = "(inf, 0, 0)".into()
            }
        ),
        case!(
            "lift not perpendicular to drag",
            STEADY,
            LiftDirection,
            "Lift direction",
            |s| {
                forces(s);
                s.lift_direction_text = "(1, 0, 1)".into()
            }
        ),
        case!(
            "reference length zero",
            STEADY,
            ReferenceLength,
            "Reference length",
            |s| {
                forces(s);
                s.reference_length_text = "0".into()
            }
        ),
        case!(
            "reference area negative",
            STEADY,
            ReferenceArea,
            "Reference area",
            |s| {
                forces(s);
                s.reference_area_text = "-2".into()
            }
        ),
        case!(
            "moment centre not a number",
            STEADY,
            MomentCentreY,
            "Moment centre Y",
            |s| {
                forces(s);
                s.moment_centre_text[1] = "mid".into()
            }
        ),
        case!(
            "reference pressure not a number",
            STEADY,
            ReferencePressure,
            "Reference pressure",
            |s| {
                forces(s);
                s.reference_pressure_text = "atm".into()
            }
        ),
        case!(
            "angle of attack 90 degrees",
            STEADY,
            AngleOfAttack,
            "Angle of attack",
            |s| { s.controls.angle_of_attack_text = "90".into() }
        ),
        case!(
            "angle of attack -120 degrees",
            STEADY,
            AngleOfAttack,
            "Angle of attack",
            |s| { s.controls.angle_of_attack_text = "-120".into() }
        ),
        case!(
            "sideslip 95 degrees",
            STEADY,
            Sideslip,
            "Sideslip angle",
            |s| { s.controls.sideslip_text = "95".into() }
        ),
        case!(
            "iterations zero",
            STEADY,
            Iterations,
            "Number of iterations",
            |s| { s.controls.iterations_text = "0".into() }
        ),
        case!(
            "iterations negative",
            STEADY,
            Iterations,
            "Number of iterations",
            |s| { s.controls.iterations_text = "-5".into() }
        ),
        case!(
            "iterations fractional",
            STEADY,
            Iterations,
            "Number of iterations",
            |s| { s.controls.iterations_text = "10.5".into() }
        ),
        case!(
            "relaxation p zero",
            STEADY,
            RelaxationP,
            "Relaxation factor for p",
            |s| { s.controls.relaxation_p_text = "0".into() }
        ),
        case!(
            "relaxation U above 1",
            STEADY,
            RelaxationU,
            "Relaxation factor for U",
            |s| { s.controls.relaxation_u_text = "1.5".into() }
        ),
        case!(
            "residual target p negative",
            STEADY,
            ResidualTargetP,
            "Residual target for p",
            |s| { s.controls.residual_p_text = "-1e-4".into() }
        ),
        case!(
            "residual target U of 1",
            STEADY,
            ResidualTargetU,
            "Residual target for U",
            |s| { s.controls.residual_u_text = "1".into() }
        ),
        case!("end time zero", TRANSIENT, EndTime, "End time", |s| {
            s.controls.end_time_text = "0".into()
        }),
        case!("end time negative", TRANSIENT, EndTime, "End time", |s| {
            s.controls.end_time_text = "-1".into()
        }),
        case!("time step zero", TRANSIENT, TimeStep, "Time step", |s| {
            s.controls.time_step_text = "0".into()
        }),
        case!(
            "time step negative",
            TRANSIENT,
            TimeStep,
            "Time step",
            |s| { s.controls.time_step_text = "-1e-4".into() }
        ),
        case!(
            "time step longer than end time",
            TRANSIENT,
            TimeStep,
            "Time step",
            |s| {
                s.controls.end_time_text = "1".into();
                s.controls.time_step_text = "2".into()
            }
        ),
        case!(
            "write interval zero",
            TRANSIENT,
            WriteInterval,
            "Write interval",
            |s| { s.controls.write_interval_text = "0".into() }
        ),
        case!(
            "write interval longer than end time",
            TRANSIENT,
            WriteInterval,
            "Write interval",
            |s| { s.controls.write_interval_text = "5".into() }
        ),
        case!(
            "Courant limit zero",
            TRANSIENT,
            MaxCourant,
            "Maximum Courant number",
            |s| { s.controls.max_courant_text = "0".into() }
        ),
        case!(
            "Courant limit above the maximum",
            TRANSIENT,
            MaxCourant,
            "Maximum Courant number",
            |s| { s.controls.max_courant_text = "500".into() }
        ),
        case!(
            "temperature zero kelvin",
            COMPRESSIBLE,
            FreestreamTemperature,
            "Freestream temperature",
            |s| { s.freestream_temperature_text = "0".into() }
        ),
        case!(
            "temperature negative kelvin",
            COMPRESSIBLE,
            FreestreamTemperature,
            "Freestream temperature",
            |s| { s.freestream_temperature_text = "-20".into() }
        ),
        case!("gravity of three zeros", BUOYANT, Gravity, "Gravity", |s| {
            s.gravity_text = "0 0 0".into()
        }),
        case!(
            "gravity with two components",
            BUOYANT,
            Gravity,
            "Gravity",
            |s| { s.gravity_text = "0 -9.81".into() }
        ),
        case!(
            "wall temperature negative kelvin",
            BUOYANT,
            WallTemperature,
            "Wall temperature",
            |s| { s.wall_temperature_text = "-5".into() }
        ),
        case!(
            "fuel mass fraction zero",
            REACTING,
            FuelMassFraction,
            "Fuel mass fraction",
            |s| { s.fuel_mass_fraction_text = "0".into() }
        ),
        case!(
            "fuel mass fraction above the maximum",
            REACTING,
            FuelMassFraction,
            "Fuel mass fraction",
            |s| { s.fuel_mass_fraction_text = "0.9".into() }
        ),
        case!(
            "ignition temperature negative kelvin",
            REACTING,
            IgnitionTemperature,
            "Ignition temperature",
            |s| { s.ignition_temperature_text = "-5".into() }
        ),
        case!(
            "absolute pressure negative",
            COMPRESSIBLE,
            FreestreamPressure,
            "Freestream pressure",
            |s| { s.freestream_pressure_text = "-101325".into() }
        ),
        case!(
            "absolute pressure zero",
            COMPRESSIBLE,
            FreestreamPressure,
            "Freestream pressure",
            |s| { s.freestream_pressure_text = "0".into() }
        ),
        case!(
            "probe point with two numbers",
            STEADY,
            ProbeLocations,
            "Probe location",
            |s| {
                s.function_objects.probes = true;
                s.function_objects.probe_locations_text = "(0.5, 0)".into();
            }
        ),
        case!(
            "probes selected with no points",
            STEADY,
            ProbeLocations,
            "Probe locations",
            |s| {
                s.function_objects.probes = true;
                s.function_objects.probe_locations_text = "".into()
            }
        ),
        case!(
            "scheme with dictionary syntax",
            STEADY,
            FieldId::DivScheme,
            "Divergence scheme",
            |s| { s.schemes.div_scheme = "Gauss upwind; }".into() }
        ),
        case!(
            "scheme empty",
            STEADY,
            FieldId::GradScheme,
            "Gradient scheme",
            |s| { s.schemes.grad_scheme = "".into() }
        ),
    ]
}

fn first_sentence_words(message: &str) -> impl Iterator<Item = usize> + '_ {
    message.split(". ").map(|s| s.split_whitespace().count())
}

#[test]
fn valid_baseline_is_written() {
    // Guards the fixture: every family's untouched state writes, so a rejection below is due
    // to the one invalid value alone.
    for family in [STEADY, TRANSIENT, COMPRESSIBLE] {
        let dir = tempfile_dir(&format!("baseline-{family:?}"));
        make_case(&dir);
        let mut wiz = CaseSetupWizard::default();
        wiz.wizard = valid_state(family);
        wiz.length_unit = Some(LengthUnit::Metre);
        wiz.write_solved_case(&dir);
        assert!(wiz.solved, "{family:?}: {:?}", wiz.error_messages);
    }
}

fn tempfile_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-bas10-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn thirty_plus_invalid_inputs_are_rejected_at_the_field_and_write_nothing() {
    let cases = cases();
    assert!(cases.len() >= 30, "only {} cases", cases.len());
    let mut accepted = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let dir = tempfile_dir(&format!("case{i}"));
        make_case(&dir);
        let before = snapshot(&dir);

        let mut state = valid_state(case.family);
        (case.edit)(&mut state);
        let errors = state.all_errors(Some(LengthUnit::Metre));
        let mut wiz = CaseSetupWizard::default();
        wiz.wizard = state;
        wiz.length_unit = Some(LengthUnit::Metre);
        wiz.write_solved_case(&dir);

        // (a) the write is refused.
        if wiz.solved {
            accepted.push(case.name);
        }
        assert!(!wiz.solved, "{}: the write was accepted", case.name);
        // (b) the error sits on that field and names the problem and the fix.
        let on_field: Vec<_> = errors
            .iter()
            .filter(|e| e.location == ErrorLocation::Field(case.field))
            .collect();
        assert!(
            !on_field.is_empty(),
            "{}: no error at {:?}: {errors:?}",
            case.name,
            case.field
        );
        assert!(
            on_field.iter().any(|e| e.message.contains(case.names)),
            "{}: message does not name the field: {on_field:?}",
            case.name
        );
        for e in &on_field {
            assert!(
                e.message.contains("Enter")
                    || e.message.contains("Use ")
                    || e.message.contains("Choose")
                    || e.message.contains("clear"),
                "{}: message has no fix: {}",
                case.name,
                e.message
            );
            assert!(
                first_sentence_words(&e.message).all(|n| n <= 25),
                "{}: sentence too long: {}",
                case.name,
                e.message
            );
        }
        assert!(
            !wiz.error_messages.is_empty(),
            "{}: the Error state shows no message",
            case.name
        );
        // (c) no file written, none changed.
        assert_eq!(
            before,
            snapshot(&dir),
            "{}: the case directory changed",
            case.name
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(accepted.is_empty(), "accepted invalid inputs: {accepted:?}");
}
