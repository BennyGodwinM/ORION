//! VER-09: every setting with a declared range takes its limit values and refuses values outside
//! them (VER-09.1: out-of-range values accepted = 0; VER-09.2: limit values rejected = 0).
//!
//! The lists cannot silently fall behind: the application settings are walked from
//! `app_settings::DEFS`, the Case Setup fields from `FieldId::ALL` (generated from the enum),
//! the study parameter limits from `ParameterKind::ALL`, and each is matched exhaustively; the
//! mesh settings structs are destructured, so a new field stops this file compiling.
//!
//! "Unbounded" below means the application declares no limit on that side: a very large value
//! is taken and only non-numbers are refused.

use app::app_settings::{self as settings, Kind};
use app::screens::run_monitoring as run;
use case_writer::units::LengthUnit;
use case_writer::wall_thermal::WallThermalKind;
use case_writer::wizard_state::{
    ErrorLocation, FieldId, SolverFamily, WizardState, MAX_COURANT, MAX_FLOW_ANGLE_DEG,
    MAX_FUEL_MASS_FRACTION, MAX_IGNITION_TEMPERATURE, MAX_ITERATIONS, PERPENDICULAR_TOLERANCE,
};
use meshing::case_writer as mesh;

/// One end of a range.
#[derive(Clone, Copy, Debug)]
enum Bound {
    /// The limit itself is valid.
    In(f64),
    /// The limit itself is not valid; everything inside it is.
    Out(f64),
    /// No declared limit.
    Open,
}
use Bound::{In, Open, Out};

/// The largest magnitude tried on an unbounded side.
const HUGE: f64 = 1e12;

#[derive(Default)]
struct Tally {
    ranges: usize,
    accepted_checks: usize,
    refused_checks: usize,
    /// VER-09.2: limit (or just-inside) values refused.
    limit_refused: Vec<String>,
    /// VER-09.1: out-of-range values accepted.
    outside_accepted: Vec<String>,
}

impl Tally {
    fn valid(&mut self, name: &str, text: &str, ok: bool) {
        self.accepted_checks += 1;
        if !ok {
            self.limit_refused.push(format!("{name}: '{text}'"));
        }
    }

    fn invalid(&mut self, name: &str, text: &str, ok: bool) {
        self.refused_checks += 1;
        if ok {
            self.outside_accepted.push(format!("{name}: '{text}'"));
        }
    }

    /// A real-number setting read from text.
    fn real(&mut self, name: &str, lo: Bound, hi: Bound, accepts: &dyn Fn(&str) -> bool) {
        self.ranges += 1;
        let text = |v: f64| format!("{v:?}");
        for (bound, outward) in [(lo, -1.0), (hi, 1.0)] {
            let step_out = |v: f64| {
                if outward < 0.0 {
                    v.next_down()
                } else {
                    v.next_up()
                }
            };
            let step_in = |v: f64| {
                if outward < 0.0 {
                    v.next_up()
                } else {
                    v.next_down()
                }
            };
            match bound {
                In(limit) => {
                    self.valid(name, &text(limit), accepts(&text(limit)));
                    for v in [step_out(limit), limit + outward * limit.abs().max(1.0)] {
                        self.invalid(name, &text(v), accepts(&text(v)));
                    }
                }
                Out(limit) => {
                    let inside = step_in(limit);
                    self.valid(name, &text(inside), accepts(&text(inside)));
                    for v in [
                        limit,
                        step_out(limit),
                        limit + outward * limit.abs().max(1.0),
                    ] {
                        self.invalid(name, &text(v), accepts(&text(v)));
                    }
                }
                Open => {
                    let v = text(outward * HUGE);
                    self.valid(name, &v, accepts(&v));
                }
            }
        }
        for bad in ["NaN", "inf", "-inf", "infinity", "ten"] {
            self.invalid(name, bad, accepts(bad));
        }
    }

    /// A whole-number setting read from text. `Open` as `hi` means no declared limit.
    fn whole(&mut self, name: &str, lo: u64, hi: Option<u64>, accepts: &dyn Fn(&str) -> bool) {
        self.ranges += 1;
        self.valid(name, &lo.to_string(), accepts(&lo.to_string()));
        let below = (i128::from(lo) - 1).to_string();
        self.invalid(name, &below, accepts(&below));
        match hi {
            Some(hi) => {
                self.valid(name, &hi.to_string(), accepts(&hi.to_string()));
                let above = (i128::from(hi) + 1).to_string();
                self.invalid(name, &above, accepts(&above));
            }
            None => self.valid(name, "1000000", accepts("1000000")),
        }
        for bad in ["1.5", "NaN", "inf", "ten", ""] {
            self.invalid(name, bad, accepts(bad));
        }
    }

    /// The same, for a value held as a number (a struct field) rather than typed.
    fn held(&mut self, name: &str, lo: Bound, hi: Bound, accepts: &dyn Fn(f64) -> bool) {
        self.real(name, lo, hi, &|t| t.parse::<f64>().is_ok_and(accepts));
    }

    /// A `u32`/`u64` struct field: values the type cannot hold cannot be set at all.
    fn held_whole(&mut self, name: &str, lo: u64, hi: Option<u64>, accepts: &dyn Fn(u64) -> bool) {
        self.ranges += 1;
        self.valid(name, &lo.to_string(), accepts(lo));
        if lo > 0 {
            self.invalid(name, &(lo - 1).to_string(), accepts(lo - 1));
        }
        match hi {
            Some(hi) => {
                self.valid(name, &hi.to_string(), accepts(hi));
                self.invalid(name, &(hi + 1).to_string(), accepts(hi + 1));
            }
            None => self.valid(name, "1000000", accepts(1_000_000)),
        }
    }

    fn finish(self, what: &str) {
        println!(
            "VER-09 {what}: {} ranges, {} limit values, {} out-of-range values; refused limits {}, \
             accepted outside {}",
            self.ranges,
            self.accepted_checks,
            self.refused_checks,
            self.limit_refused.len(),
            self.outside_accepted.len()
        );
        assert!(
            self.limit_refused.is_empty() && self.outside_accepted.is_empty(),
            "VER-09.2 limit values refused: {:#?}\nVER-09.1 out-of-range values accepted: {:#?}",
            self.limit_refused,
            self.outside_accepted
        );
    }
}

// ---- Application settings (Settings > All settings, settings.txt) --------------------------

/// Whether a setting's typed text is taken.
type Accepts = Box<dyn Fn(&str) -> bool>;

/// The run panel's own check of the setting, where Settings hands its value to that panel: it
/// must hold the same range as Settings.
fn panel_check(name: &str) -> Option<Accepts> {
    let criterion = |tolerance: &str, window: &str| {
        let mut panel = run::RunMonitoring::default();
        panel.convergence_enabled = true;
        panel.convergence_tolerance_percent = tolerance.to_string();
        panel.convergence_window = window.to_string();
        panel.apply_convergence_criterion().is_ok()
    };
    Some(match name {
        settings::DIVERGENCE_LIMIT => Box::new(|t| run::divergence_limit_problem(t).is_none()),
        settings::COURANT => Box::new(|t| run::courant_warning_problem(t).is_none()),
        settings::WALL_TIME => Box::new(|t| run::wall_time_problem(t).is_none()),
        settings::MEMORY_CAP => Box::new(|t| run::memory_cap_problem(t).is_none()),
        settings::STORAGE_LIMIT => Box::new(|t| run::storage_limit_problem(t).is_none()),
        settings::TOLERANCE => Box::new(move |t| criterion(t, "100")),
        settings::WINDOW => Box::new(move |t| criterion("0.1", t)),
        settings::CONTOUR_LEVELS => Box::new(|t| {
            let mut panel = app::screens::post_processing::PostProcessing::default();
            panel.contour_levels_text = t.to_string();
            panel.contour_level_count().is_ok()
        }),
        settings::AUTOSAVE => {
            Box::new(|t| app::screens::general_settings::parse_autosave_seconds(t).is_ok())
        }
        _ => return None,
    })
}

#[test]
fn test_ver_09_every_application_setting_holds_its_range() {
    let mut t = Tally::default();
    for d in &settings::DEFS {
        let stored = |text: &str| settings::check(d, text).is_ok();
        let mut checks: Vec<(String, Accepts)> = vec![(d.name.to_string(), Box::new(stored))];
        if let Some(panel) = panel_check(d.name) {
            checks.push((format!("{} (panel)", d.name), panel));
        }
        for (name, accepts) in &checks {
            let name = name.as_str();
            match d.kind {
                Kind::Choice(options) => {
                    t.ranges += 1;
                    for option in options {
                        t.valid(name, option, accepts(option));
                    }
                    for bad in ["", "no such choice"] {
                        t.invalid(name, bad, accepts(bad));
                    }
                }
                Kind::Toggle => {
                    t.ranges += 1;
                    for good in ["on", "off", "true", "false", "yes", "no"] {
                        t.valid(name, good, accepts(good));
                    }
                    for bad in ["", "maybe", "1"] {
                        t.invalid(name, bad, accepts(bad));
                    }
                }
                Kind::Whole(min, max) => {
                    t.whole(name, min.into(), Some(max.into()), accepts.as_ref())
                }
                Kind::Positive | Kind::PositiveOrNone => {
                    t.real(name, Out(0.0), Open, accepts.as_ref())
                }
                Kind::UpToOrNone(max) => t.real(name, Out(0.0), In(max), accepts.as_ref()),
                Kind::RangeOrNone(min, max) => t.real(name, In(min), In(max), accepts.as_ref()),
                Kind::Text => {
                    t.ranges += 1;
                    t.valid(name, "", accepts(""));
                    t.valid(name, "a folder", accepts("a folder"));
                    t.invalid(name, "a\u{7}b", accepts("a\u{7}b"));
                }
            }
        }
        // `none` (no limit) is valid exactly where the setting offers it.
        let offers_none = matches!(
            d.kind,
            Kind::PositiveOrNone | Kind::UpToOrNone(_) | Kind::RangeOrNone(..)
        );
        if offers_none {
            t.valid(d.name, "none", stored("none"));
        }
    }
    t.finish("application settings");
}

// ---- Case Setup wizard fields ---------------------------------------------------------------

enum Field {
    /// A number, in SI, for a case of this family.
    Real(SolverFamily, Bound, Bound),
    Whole(u64, u64),
    /// Three numbers or a scheme name: the accepted and the refused texts.
    Text(
        SolverFamily,
        &'static [&'static str],
        &'static [&'static str],
    ),
}

fn field(id: FieldId) -> Field {
    use SolverFamily as F;
    let steady = F::SteadyIncompressibleRans;
    let transient = F::TransientIncompressibleRans;
    let compressible = F::SteadyCompressibleRans;
    let positive = |family| Field::Real(family, Out(0.0), Open);
    let any = |family| Field::Real(family, Open, Open);
    let angle = Field::Real(steady, Out(-MAX_FLOW_ANGLE_DEG), Out(MAX_FLOW_ANGLE_DEG));
    let residual = Field::Real(steady, Out(0.0), Out(1.0));
    let relaxation = Field::Real(steady, Out(0.0), In(1.0));
    let scheme = Field::Text(
        steady,
        &["Gauss linear"],
        &["", "a;b", "{x}", "\"q\"", "a\nb"],
    );
    match id {
        FieldId::InletVelocity
        | FieldId::TurbulenceLengthScale
        | FieldId::KinematicViscosity
        | FieldId::ReferenceLength
        | FieldId::ReferenceArea
        | FieldId::FreestreamDensity => positive(steady),
        FieldId::TurbulenceIntensity => Field::Real(steady, Out(0.0), In(100.0)),
        FieldId::MomentCentreX
        | FieldId::MomentCentreY
        | FieldId::MomentCentreZ
        | FieldId::ReferencePressure => any(steady),
        FieldId::DragDirection => Field::Text(
            steady,
            &["1 0 0", "(1, 0, 0)", "1e-9 0 0", "1e150 0 0"],
            &[
                "",
                "0 0 0",
                "9e-10 0 0",
                "1e200 0 0",
                "NaN 0 0",
                "inf 0 0",
                "1 0",
            ],
        ),
        FieldId::LiftDirection => Field::Text(
            steady,
            // The perpendicularity limit (with drag 1 0 0) is checked below.
            &["0 0 1", "0 0 1e-9"],
            &["", "0 0 0", "0 0 9e-10", "1 0 0", "0 0 inf", "0 1"],
        ),
        FieldId::DivScheme | FieldId::GradScheme | FieldId::LaplacianScheme => scheme,
        FieldId::AngleOfAttack | FieldId::Sideslip => angle,
        FieldId::Iterations => Field::Whole(1, MAX_ITERATIONS),
        FieldId::ResidualTargetP | FieldId::ResidualTargetU | FieldId::ResidualTargetTurbulence => {
            residual
        }
        FieldId::RelaxationP | FieldId::RelaxationU | FieldId::RelaxationTurbulence => relaxation,
        FieldId::ProbeLocations => Field::Text(
            steady,
            &["(0, 0, 0)", "-1e12 0 1e12; 1 1 1"],
            &["", "1 2", "NaN 0 0", "inf 0 0"],
        ),
        // The time step and write interval may not be longer than the end time (1000 s here).
        FieldId::TimeStep | FieldId::WriteInterval => Field::Real(transient, Out(0.0), In(1000.0)),
        FieldId::EndTime => positive(transient),
        FieldId::MaxCourant => Field::Real(transient, Out(0.0), In(MAX_COURANT)),
        FieldId::FreestreamTemperature | FieldId::FreestreamPressure => positive(compressible),
        FieldId::Gravity => Field::Text(
            F::TransientBuoyantRans,
            &["0 -9.81 0", "0 0 1e-300", "1e12 0 0"],
            &["", "0 0 0", "NaN 0 0", "inf 0 0", "0 -9.81"],
        ),
        FieldId::WallTemperature => positive(F::TransientBuoyantRans),
        FieldId::WallEmissivity => Field::Real(compressible, Out(0.0), In(1.0)),
        FieldId::SurroundingsTemperature => positive(compressible),
        FieldId::FuelMassFraction => Field::Real(
            F::TransientReactingLaminar,
            Out(0.0),
            In(MAX_FUEL_MASS_FRACTION),
        ),
        FieldId::IgnitionTemperature => Field::Real(
            F::TransientReactingLaminar,
            Out(0.0),
            In(MAX_IGNITION_TEMPERATURE),
        ),
        // Not before 0 and before the end time (1000 s here).
        FieldId::AveragingStart => Field::Real(F::TransientIncompressibleLes, In(0.0), Out(1000.0)),
        FieldId::SeparatedCellSize | FieldId::ShearLayerThickness => {
            positive(F::TransientIncompressibleDes)
        }
    }
}

/// A case of `family` with every input valid, so only the field under test can be refused.
fn wizard(family: SolverFamily, id: FieldId) -> WizardState {
    let mut w = WizardState {
        solver_family: Some(family),
        ..Default::default()
    };
    w.prefill_declared_defaults(Some(1.0));
    w.force_monitoring = true;
    w.force_axes_typed = true;
    w.function_objects.probes = true;
    w.wall_thermal = match id {
        FieldId::WallTemperature => WallThermalKind::Isothermal,
        FieldId::WallEmissivity | FieldId::SurroundingsTemperature => {
            WallThermalKind::RadiativeEquilibrium
        }
        _ => WallThermalKind::Adiabatic,
    };
    for (f, text) in [
        (FieldId::InletVelocity, "10"),
        (FieldId::TurbulenceIntensity, "5"),
        (FieldId::MomentCentreX, "0"),
        (FieldId::MomentCentreY, "0"),
        (FieldId::MomentCentreZ, "0"),
        (FieldId::FreestreamDensity, "1.225"),
        (FieldId::ReferenceLength, "1"),
        (FieldId::ReferenceArea, "1"),
        (FieldId::DragDirection, "1 0 0"),
        (FieldId::LiftDirection, "0 0 1"),
        (FieldId::ProbeLocations, "0 0 0"),
        (FieldId::EndTime, "1000"),
        (FieldId::TimeStep, "0.001"),
        (FieldId::WriteInterval, "1"),
        (FieldId::MaxCourant, "0.5"),
        (FieldId::AveragingStart, "0"),
    ] {
        *w.field_text_mut(f) = text.to_string();
    }
    // The end time's own lower limit is under test: nothing may be longer than it.
    if id == FieldId::EndTime {
        for f in [FieldId::TimeStep, FieldId::WriteInterval] {
            *w.field_text_mut(f) = format!("{:?}", 0f64.next_up());
        }
    }
    w
}

fn wizard_accepts(family: SolverFamily, id: FieldId, text: &str) -> bool {
    let mut w = wizard(family, id);
    *w.field_text_mut(id) = text.to_string();
    !w.all_errors(Some(LengthUnit::Metre))
        .iter()
        .any(|e| e.location == ErrorLocation::Field(id))
}

#[test]
fn test_ver_09_every_case_setup_field_holds_its_range() {
    let mut t = Tally::default();
    for &id in FieldId::ALL {
        let name = format!("{id:?}");
        match field(id) {
            Field::Real(family, lo, hi) => {
                t.real(&name, lo, hi, &|text| wizard_accepts(family, id, text))
            }
            Field::Whole(lo, hi) => t.whole(&name, lo, Some(hi), &|text| {
                wizard_accepts(SolverFamily::SteadyIncompressibleRans, id, text)
            }),
            Field::Text(family, good, bad) => {
                t.ranges += 1;
                for text in good {
                    t.valid(&name, text, wizard_accepts(family, id, text));
                }
                for text in bad {
                    t.invalid(&name, text, wizard_accepts(family, id, text));
                }
            }
        }
    }
    // Lift against drag (1 0 0): perpendicular to within the tolerance.
    let lift = |x: f64| {
        wizard_accepts(
            SolverFamily::SteadyIncompressibleRans,
            FieldId::LiftDirection,
            &format!("{x:?} 0 1"),
        )
    };
    let p = PERPENDICULAR_TOLERANCE;
    for x in [p, -p] {
        t.valid("lift perpendicularity", &x.to_string(), lift(x));
    }
    for x in [p * 1.000_001, -p * 1.000_001] {
        t.invalid("lift perpendicularity", &x.to_string(), lift(x));
    }
    // LES lowers the Courant limit; DES shares it.
    for family in [
        SolverFamily::TransientIncompressibleLes,
        SolverFamily::TransientIncompressibleDes,
    ] {
        t.real(
            &format!("MaxCourant {family:?}"),
            Out(0.0),
            In(case_writer::les::LES_MAX_COURANT),
            &|text| wizard_accepts(family, FieldId::MaxCourant, text),
        );
    }
    t.finish("Case Setup fields");
}

// ---- Mesh settings --------------------------------------------------------------------------

#[test]
fn test_ver_09_every_mesh_setting_holds_its_range() {
    use geometry::domain::{DomainBox, RefinementBox};
    use meshing::adaptive::{AdaptiveRefinement, MAX_LEVELS};
    use meshing::ami::{AmiZone, MAX_INTERFACE_LEVEL};
    use meshing::refinement_shells::{ShellSettings, MAX_SHELLS};
    use meshing::refinement_zone::{RefinementZone, ZoneShape};
    use meshing::rotor_zone::{Rotation, RotorZone};

    let mut t = Tally::default();
    let level = u64::from(mesh::MAX_SURFACE_LEVEL);
    let as32 = |v: u64| u32::try_from(v).unwrap();
    let base = mesh::MeshSettings {
        base_cell_size: Some(1.0),
        ..Default::default()
    };

    // Every field of the settings is named here, with where its range is checked.
    let mesh::MeshSettings {
        base_cell_size: _,         // below
        base_cell_size_derived: _, // on/off
        surface_levels: _,         // below
        zones: _,                  // below
        geometry_box_levels: _,    // below
        layers: _,                 // below
        shells: _,                 // below
        feature_angle_deg: _,      // below
        stages: _,                 // on/off
        polyhedral: _,             // on/off
        rotor_zone: _,             // below
        ami_zones: _,              // below
        adaptive: _,               // below
        legacy_level_min: _,       // below
        legacy_level_max: _,       // below
        export_vtk: _,             // on/off
        tuning: _,                 // no declared range (below)
    } = base.clone();

    t.held("base cell size", Out(0.0), Open, &|v| {
        let mut s = base.clone();
        s.base_cell_size = Some(v);
        s.validate().is_ok()
    });
    let levels = |min: u64, max: u64| {
        let mut s = base.clone();
        s.surface_levels = vec![mesh::PatchLevels {
            patch: "wing".into(),
            min: as32(min),
            max: as32(max),
            derived: false,
        }];
        s.validate().is_ok()
    };
    t.held_whole("surface max level", 0, Some(level), &|v| levels(0, v));
    t.held_whole("surface min level", 0, Some(level), &|v| levels(v, level));
    t.held_whole("saved level range", 0, Some(level), &|v| {
        let mut s = base.clone();
        s.legacy_level_min = Some(0);
        s.legacy_level_max = Some(as32(v));
        s.validate().is_ok()
    });
    t.held_whole("geometry box level", 0, Some(level), &|v| {
        let mut s = base.clone();
        s.geometry_box_levels = vec![Some(as32(v))];
        s.validate().is_ok()
    });
    let zone = |level: u64, radius: f64| RefinementZone {
        level: as32(level),
        shape: ZoneShape::Sphere {
            centre: [0.0; 3],
            radius,
        },
    };
    t.held_whole("zone level", 0, Some(level), &|v| {
        let mut s = base.clone();
        s.zones = vec![zone(v, 1.0)];
        s.validate().is_ok()
    });
    t.held("zone radius", Out(0.0), Open, &|r| {
        zone(1, r).validate("zone", ([-10.0; 3], [10.0; 3])).is_ok()
    });
    t.held("feature edge angle", Out(0.0), Out(180.0), &|v| {
        mesh::check_feature_angle(v).is_ok()
    });

    let mesh::LayerSettings {
        n_surface_layers: _,
        expansion_ratio: _,
        final_layer_thickness: _,
        min_thickness: _,
        first_layer_thickness_m: _,
    } = mesh::LayerSettings::default();
    let layers = |change: &dyn Fn(&mut mesh::LayerSettings)| {
        let mut s = base.clone();
        change(&mut s.layers);
        s.validate().is_ok()
    };
    t.held_whole(
        "number of layers",
        1,
        Some(mesh::MAX_SURFACE_LAYERS.into()),
        &|v| layers(&|l| l.n_surface_layers = as32(v)),
    );
    t.held(
        "layer expansion ratio",
        In(1.0),
        In(mesh::MAX_EXPANSION_RATIO),
        &|v| layers(&|l| l.expansion_ratio = v),
    );
    t.held("final layer thickness", Out(0.0), In(1.0), &|v| {
        layers(&|l| {
            l.final_layer_thickness = v;
            l.min_thickness = 0f64.next_up();
        })
    });
    let final_thickness = mesh::LayerSettings::default().final_layer_thickness;
    t.held(
        "minimum layer thickness",
        Out(0.0),
        In(final_thickness),
        &|v| layers(&|l| l.min_thickness = v),
    );
    t.held(
        "first layer thickness",
        Out(0.0),
        In(mesh::MAX_FIRST_LAYER_THICKNESS_M),
        &|v| layers(&|l| l.first_layer_thickness_m = Some(v)),
    );

    let shells = |inner_distance: f64, growth_ratio: f64, count: u64| {
        ShellSettings {
            inner_distance,
            growth_ratio,
            count: as32(count),
        }
        .validate()
        .is_ok()
    };
    t.held("shell inner distance", Out(0.0), Open, &|v| {
        shells(v, 2.0, 2)
    });
    t.held("shell growth ratio", Out(1.0), Open, &|v| shells(1.0, v, 2));
    t.held_whole("shell count", 1, Some(MAX_SHELLS.into()), &|v| {
        shells(1.0, 2.0, v)
    });

    let adaptive = AdaptiveRefinement {
        field: "p".into(),
        lower: 0.0,
        upper: 1.0,
        refine_interval: 1,
        max_cells: 100,
        buffer_layers: 1,
        max_levels: 1,
        unrefine_below: None,
        fluxes: Vec::new(),
    };
    let adapt = |change: &dyn Fn(&mut AdaptiveRefinement)| {
        let mut a = adaptive.clone();
        change(&mut a);
        a.validate().is_ok()
    };
    t.held("adaptive lower level", Open, Out(1.0), &|v| {
        adapt(&|a| a.lower = v)
    });
    t.held("adaptive upper level", Out(0.0), Open, &|v| {
        adapt(&|a| a.upper = v)
    });
    t.held("adaptive unrefine level", Open, Open, &|v| {
        adapt(&|a| a.unrefine_below = Some(v))
    });
    t.held_whole("adaptive refine interval", 1, None, &|v| {
        adapt(&|a| a.refine_interval = as32(v))
    });
    t.held_whole("adaptive max cells", 8, None, &|v| {
        adapt(&|a| a.max_cells = v)
    });
    t.held_whole("adaptive buffer layers", 1, None, &|v| {
        adapt(&|a| a.buffer_layers = as32(v))
    });
    t.held_whole("adaptive max levels", 1, Some(MAX_LEVELS.into()), &|v| {
        adapt(&|a| a.max_levels = as32(v))
    });

    let rotor = RotorZone {
        name: "rotor".into(),
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radius: 1.0,
        extent: 1.0,
        rotation: Rotation::Rpm(100.0),
        non_rotating_patches: Vec::new(),
    };
    let turn = |change: &dyn Fn(&mut RotorZone)| {
        let mut z = rotor.clone();
        change(&mut z);
        z.validate().is_ok()
    };
    t.held("rotor radius", Out(0.0), Open, &|v| turn(&|z| z.radius = v));
    t.held("rotor extent", Out(0.0), Open, &|v| turn(&|z| z.extent = v));
    t.held("rotor rate", Open, Open, &|v| {
        turn(&|z| z.rotation = Rotation::Rpm(v))
    });
    t.held("rotor origin", Open, Open, &|v| turn(&|z| z.origin[0] = v));
    t.held_whole(
        "AMI interface level",
        1,
        Some(MAX_INTERFACE_LEVEL.into()),
        &|v| {
            AmiZone {
                zone: rotor.clone(),
                interface_level: as32(v),
            }
            .validate()
            .is_ok()
        },
    );

    let domain = |up: f64, down: f64| DomainBox {
        upstream_chords: up as _,
        downstream_chords: down as _,
        ..Default::default()
    };
    t.held("domain upstream chords", In(0.0), Open, &|v| {
        domain(v, 1.0).upstream_problem().is_none()
    });
    t.held("domain downstream chords", In(0.0), Open, &|v| {
        domain(1.0, v).downstream_problem().is_none()
    });
    let refinement_box = |centre: f32, half: f32| {
        RefinementBox {
            center: [centre; 3],
            half_extents: [half; 3],
        }
        .problem(1)
        .is_none()
    };
    // The box is held in single precision.
    for (text, half, ok) in [
        ("smallest", 0f32.next_up(), true),
        ("large", 1e30, true),
        ("zero", 0.0, false),
        ("negative", -0f32.next_up(), false),
        ("NaN", f32::NAN, false),
        ("inf", f32::INFINITY, false),
    ] {
        if ok {
            t.valid("box half-size", text, refinement_box(0.0, half));
        } else {
            t.invalid("box half-size", text, refinement_box(0.0, half));
        }
    }
    for centre in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        t.invalid(
            "box centre",
            &centre.to_string(),
            refinement_box(centre, 1.0),
        );
    }
    // The snapping and layer tuning counts are whole numbers with no declared range.
    let mesh::SnappyTuning {
        n_smooth_patch: _,
        n_solve_iter: _,
        n_relax_iter: _,
        n_feature_snap_iter: _,
        layer_feature_angle_deg: _,
        layer_relax_iter: _,
        relaxed_quality: _,
    } = mesh::SnappyTuning::default();
    t.finish("mesh settings");
}

// ---- Run settings ---------------------------------------------------------------------------

#[test]
fn test_ver_09_every_run_setting_holds_its_range() {
    use app::screens::run_queue::{parse_cases_at_once, parse_refine_percent, MAX_CASES_AT_ONCE};
    use run_control::live_parameters::{validate, LiveParameter};
    use run_control::sweep::{parse_sweep_file, MAX_CORES_PER_CASE};

    let mut t = Tally::default();
    t.whole("cases at once", 1, Some(MAX_CASES_AT_ONCE as u64), &|v| {
        parse_cases_at_once(v).is_some()
    });
    t.real("cells to refine (%)", Out(0.0), In(100.0), &|v| {
        parse_refine_percent(v).is_some()
    });
    for parameter in [
        LiveParameter::EndTime,
        LiveParameter::DeltaT,
        LiveParameter::WriteInterval,
    ] {
        t.real(&format!("live {parameter:?}"), Out(0.0), Open, &|v| {
            validate(parameter, v, "runTime").is_ok()
        });
    }
    t.whole("live write interval in steps", 1, None, &|v| {
        validate(LiveParameter::WriteInterval, v, "timeStep").is_ok()
    });

    // The sweep file (headless runs): its limits, typed as TOML.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("b")).unwrap();
    let sweep = |concurrency: &str, extra: &str| {
        let file = dir.path().join("sweep.toml");
        let text = format!(
            "project = \"P.orion.json\"\nbase_case = \"b\"\nconcurrency = {concurrency}\n\
             {extra}\n[[combinations]]\nend_time = 1\n"
        );
        std::fs::write(&file, text).unwrap();
        parse_sweep_file(&file).is_ok()
    };
    let toml = |v: &str| match v {
        "NaN" => "nan".to_string(),
        "infinity" => "inf".to_string(),
        other => other.to_string(),
    };
    t.whole("sweep concurrency", 1, None, &|v| sweep(v, ""));
    t.whole(
        "sweep cores_per_case",
        1,
        Some(MAX_CORES_PER_CASE as u64),
        &|v| sweep("1", &format!("cores_per_case = {v}")),
    );
    t.real(
        "sweep memory_cap_gb",
        In(run::MIN_MEMORY_CAP_GB),
        In(run::MAX_MEMORY_CAP_GB),
        &|v| sweep("1", &format!("memory_cap_gb = {}", toml(v))),
    );
    // A time limit under a nanosecond rounds to no time at all, and is refused.
    for (v, ok) in [("1e-9", true), ("1e9", true), ("0", false), ("-1", false)]
        .into_iter()
        .chain([("nan", false), ("inf", false)])
    {
        let accepted = sweep("1", &format!("case_timeout_minutes = {v}"));
        if ok {
            t.valid("sweep case_timeout_minutes", v, accepted);
        } else {
            t.invalid("sweep case_timeout_minutes", v, accepted);
        }
    }
    t.finish("run settings");
}

// ---- Study settings -------------------------------------------------------------------------

#[test]
fn test_ver_09_every_study_setting_holds_its_range() {
    use run_control::rotor_sweep::{RotorSweep, SweepKind, MAX_CASES as MAX_ROTOR_CASES};
    use study::envelope::{cases, Envelope, GustPoint, LiftModel};
    use study::parameters::{check_one, Parameter, ParameterKind};
    use study::sampling::{design, Distribution, Variable, MAX_SAMPLES};

    let mut t = Tally::default();
    t.real(
        "mesh convergence tolerance (%)",
        Out(0.0),
        In(100.0),
        &|v| {
            v.parse::<f64>()
                .is_ok_and(|v| numerical_trust::verdict::validate_tolerance(v).is_ok())
        },
    );

    for kind in ParameterKind::ALL {
        let (lo, hi) = kind.limits();
        let parameter = |min: f64, max: f64| Parameter {
            name: "x".into(),
            kind,
            value: min,
            min,
            max,
            expression: None,
            hinge: None,
        };
        let name = format!("{kind:?}");
        // Each end of a parameter's range must stay inside the kind's limits and below the
        // other end.
        t.held(&format!("{name} lowest"), In(lo), Out(hi), &|v| {
            check_one(&parameter(v, hi)).is_ok()
        });
        t.held(&format!("{name} highest"), Out(lo), In(hi), &|v| {
            check_one(&parameter(lo, v)).is_ok()
        });
        t.held(&format!("{name} value"), In(lo), In(hi), &|v| {
            parameter(lo, hi).value_problem(v).is_none()
        });
    }

    let envelope = Envelope {
        v_a_mps: 50.0,
        v_c_mps: 60.0,
        v_d_mps: 80.0,
        n_max: 2.5,
        n_min: -1.0,
        gust: vec![GustPoint {
            name: "C".into(),
            eas_mps: 60.0,
            delta_n: 0.8,
        }],
        altitudes_m: vec![0.0],
        lift: Some(LiftModel {
            wing_loading_pa: 500.0,
            cl_alpha_per_deg: 0.1,
            alpha_zero_lift_deg: 0.0,
        }),
    };
    let with = |change: &dyn Fn(&mut Envelope)| {
        let mut e = envelope.clone();
        change(&mut e);
        cases(&e).is_ok()
    };
    t.held("V_A", Out(0.0), In(80.0), &|v| with(&|e| e.v_a_mps = v));
    t.held("V_C", Out(0.0), In(80.0), &|v| with(&|e| e.v_c_mps = v));
    t.held("V_D", In(60.0), Open, &|v| with(&|e| e.v_d_mps = v));
    t.held("n max", Out(1.0), Open, &|v| with(&|e| e.n_max = v));
    t.held("n min", Open, Out(0.0), &|v| with(&|e| e.n_min = v));
    t.held("gust speed", Out(0.0), Open, &|v| {
        with(&|e| e.gust[0].eas_mps = v)
    });
    t.held("gust delta n", Out(0.0), Open, &|v| {
        with(&|e| e.gust[0].delta_n = v)
    });
    t.held("wing loading", Out(0.0), Open, &|v| {
        with(&|e| e.lift.as_mut().unwrap().wing_loading_pa = v)
    });
    t.held("lift-curve slope", Out(0.0), Open, &|v| {
        with(&|e| e.lift.as_mut().unwrap().cl_alpha_per_deg = v)
    });
    t.held("zero-lift angle", Open, Open, &|v| {
        with(&|e| e.lift.as_mut().unwrap().alpha_zero_lift_deg = v)
    });
    t.held(
        "envelope altitude",
        In(case_writer::atmosphere::MIN_ALTITUDE_M),
        In(case_writer::atmosphere::MAX_ALTITUDE_M),
        &|v| with(&|e| e.altitudes_m = vec![v]),
    );

    let normal =
        |mean: f64, std_dev: f64| Distribution::Normal { mean, std_dev }.problem().is_none();
    t.held("normal mean", Open, Open, &|v| normal(v, 1.0));
    t.held("standard deviation", Out(0.0), Open, &|v| normal(0.0, v));
    let uniform = |min: f64, max: f64| Distribution::Uniform { min, max }.problem().is_none();
    t.held("uniform lowest", Open, Out(1.0), &|v| uniform(v, 1.0));
    t.held("uniform highest", Out(0.0), Open, &|v| uniform(0.0, v));
    let variables = [Variable {
        parameter: "x".into(),
        distribution: Distribution::Uniform { min: 0.0, max: 1.0 },
    }];
    t.held_whole("design samples", 2, Some(MAX_SAMPLES as u64), &|n| {
        design(&variables, n as usize, 1).is_ok()
    });

    let rotor = |kind, values: Vec<f64>, radius_m: f64, fixed: f64| {
        RotorSweep {
            kind,
            values,
            radius_m,
            fixed,
        }
        .plan()
        .is_ok()
    };
    for kind in [
        SweepKind::TipSpeedRatio,
        SweepKind::AdvanceRatio,
        SweepKind::RotationRate,
    ] {
        t.held(&format!("{kind:?} value"), Out(0.0), Open, &|v| {
            rotor(kind, vec![v], 1.0, 10.0)
        });
        t.held(&format!("{kind:?} radius"), Out(0.0), Open, &|v| {
            rotor(kind, vec![1.0], v, 10.0)
        });
    }
    for kind in [SweepKind::TipSpeedRatio, SweepKind::AdvanceRatio] {
        t.held(&format!("{kind:?} fixed value"), Out(0.0), Open, &|v| {
            rotor(kind, vec![1.0], 1.0, v)
        });
    }
    t.held_whole(
        "rotor sweep values",
        1,
        Some(MAX_ROTOR_CASES as u64),
        &|n| {
            let values = (1..=n).map(|v| v as f64).collect();
            rotor(SweepKind::RotationRate, values, 1.0, 0.0)
        },
    );
    t.finish("study settings");
}
