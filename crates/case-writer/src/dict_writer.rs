//! Writes the OpenFOAM dict files a steady incompressible RANS (`simpleFoam`) run needs that
//! `crates/meshing` doesn't already write. `system/controlDict` and the mesh dicts already exist
//! from Epic REIorbV's `meshing::case_writer` — this crate never rewrites `controlDict`
//! wholesale; it only adds missing top-level entries and function objects to it.
//! TOR-03-2PuprqL / TOR-03-IKDRVS2.
//!
//! **Target versions — both, from one case.** ORION drives OpenFOAM v2406 (ESI) and
//! OpenFOAM 11 (Foundation); their incompressible-RANS inputs differ only in file names and a
//! few keywords, so the written case carries both sets and either version runs it unedited:
//!
//! | Purpose | v2406 (ESI) | OpenFOAM 11 (Foundation) |
//! |---|---|---|
//! | viscosity `nu` | `constant/transportProperties` (`transportModel Newtonian;`) | `constant/physicalProperties` (`viscosityModel constant;`) |
//! | RANS model | `constant/turbulenceProperties` (`RAS { RASModel …; }`) | `constant/momentumTransport` (`RAS { model …; }`) |
//! | pressure-velocity loop | `fvSolution` `SIMPLE {}` | `fvSolution` `PIMPLE {}` (`incompressibleFluid` module) |
//! | solver selection | `controlDict` `application simpleFoam;` | `controlDict` `solver incompressibleFluid;` |
//!
//! Each version ignores the other's files/entries. Everything else (`fvSchemes`, the `0/` field
//! files, wall functions, `wallDist`) is spelled identically in both.
//!
//! **Inflow turbulence (documented formulas, all from validated wizard inputs — no defaults):**
//! with inlet speed `U`, intensity `I` (fraction), length scale `L`, and `C_mu = 0.09`:
//! `k = 1.5 (U I)^2`, `epsilon = C_mu^0.75 k^1.5 / L`, `omega = k^0.5 / (C_mu^0.25 L)`.
//! The inflow direction is `wizard_state::flow_direction(α, β)` — +x (the meshing domain's
//! chord axis) at zero angle of attack and sideslip (PHY-16).
//!
//! The dict text follows documented OpenFOAM syntax; confirming a real `simpleFoam` run on it is
//! the project's nightly WSL2 validation gate (CLAUDE.md "Verification & Quality Gates"), not a
//! fast unit test.

use crate::units::LengthUnit;
use crate::wizard_state::{
    flow_direction, BoundaryField, ErrorLocation, FieldCondition, FieldError, ForceReferences,
    PatchAssignment, PatchRole, PhysicalInputs, SolverSettings, TimeScheme, TurbulenceModel,
    WallTreatment, WizardState,
};
use std::path::Path;

/// The standard k-epsilon model constant used to derive the inflow epsilon/omega from `k` and
/// the turbulence length scale.
pub const C_MU: f64 = 0.09;

/// Inflow turbulence values derived from the wizard's inputs (see the module doc for formulas).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InflowTurbulence {
    /// m^2/s^2
    pub k: f64,
    /// m^2/s^3
    pub epsilon: f64,
    /// 1/s
    pub omega: f64,
}

pub fn inflow_turbulence(inputs: &PhysicalInputs) -> InflowTurbulence {
    let intensity = inputs.turbulence_intensity_percent / 100.0;
    let k = 1.5 * (inputs.inlet_velocity_mps * intensity).powi(2);
    let l = inputs.turbulence_length_scale_m;
    InflowTurbulence {
        k,
        epsilon: C_MU.powf(0.75) * k.powf(1.5) / l,
        omega: k.sqrt() / (C_MU.powf(0.25) * l),
    }
}

/// REL-12: how often a steady run writes its results, and how many written times are kept.
///
/// A killed or crashed run restarts from its newest written time, so it loses at most
/// `write_interval` iterations. The interval is a twentieth of the run (so a restart point is
/// never far behind), between 1 and 100 iterations, lowered to the nearest whole divisor of
/// the run: OpenFOAM writes only on multiples of the interval and does not write the final
/// iteration otherwise (v2406, endTime 61 and writeInterval 20 leaves times 20, 40 and 60 on
/// disk), so the final results would be lost. `purge_write` keeps only that many newest
/// written times (OpenFOAM never purges the initial `0` time), so the results on disk stay
/// bounded however long the run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestartWritePolicy {
    pub write_interval: u64,
    pub purge_write: u32,
}

impl RestartWritePolicy {
    /// The most iterations a restart may lose.
    pub const MAX_WRITE_INTERVAL: u64 = 100;
    /// Written times kept on disk.
    pub const KEPT_TIMES: u32 = 5;

    pub fn for_iterations(iterations: u64) -> Self {
        let target = (iterations / 20).clamp(1, Self::MAX_WRITE_INTERVAL);
        let write_interval = (1..=target)
            .rev()
            .find(|d| iterations.is_multiple_of(*d))
            .unwrap_or(1);
        Self {
            write_interval,
            purge_write: Self::KEPT_TIMES,
        }
    }

    /// The newest time on disk when a run is killed at iteration `killed_at` (the times
    /// written so far are the multiples of the interval).
    pub fn latest_written(&self, killed_at: u64) -> u64 {
        killed_at - killed_at % self.write_interval
    }
}

/// Validates first (never writes a partial case) and, on success, writes every file a
/// `simpleFoam` run needs with no manual edit required (TOR-03-2PuprqL). Requires the
/// `system/controlDict` the meshing step writes. `unit` is the project's length unit — the
/// unit the moment centre and reference lengths were entered in (TOR-03-vR41Xtr,
/// TOR-03-M4puXO2); they are written in metres.
/// FAA-05: the same project gives byte-identical case files.
pub fn write_case(
    case_dir: &Path,
    state: &WizardState,
    unit: Option<LengthUnit>,
) -> Result<(), Vec<FieldError>> {
    let mut errors = state.all_errors(unit);
    // Its errors, if any, are already in `errors`.
    let inputs = state.physical_inputs().ok();
    let settings = state.solver_settings().ok();
    let control_dict_path = case_dir.join("system/controlDict");
    if !control_dict_path.is_file() {
        errors.push(FieldError {
            location: ErrorLocation::CaseDirectory,
            message: ui_text::tr!("case_writer.dict_writer.the_case_has_no_system_controldict")
                .to_string(),
        });
    }
    let (Some(inputs), Some(settings)) = (inputs, settings) else {
        return Err(errors);
    };
    if !errors.is_empty() {
        return Err(errors);
    }

    let files = files_text(state, &inputs, &settings);
    for dir in ["system", "constant", "0"] {
        std::fs::create_dir_all(case_dir.join(dir)).map_err(|e| io_error(dir, e))?;
    }
    for (relative, text) in &files {
        // PHY-22: a raw edit the user saved replaces the generated text.
        let text = state.raw_overrides.get(*relative).unwrap_or(text);
        std::fs::write(case_dir.join(relative), text).map_err(|e| io_error(relative, e))?;
    }

    let control_dict = std::fs::read_to_string(&control_dict_path)
        .map_err(|e| io_error("system/controlDict", e))?;
    // PHY-10: the family's solver in each version. An application or module the user named
    // themselves (not one ORION writes) is kept.
    let family = state.family();
    let control_dict =
        set_orion_solver_entry(control_dict, "application", family.v2406_application());
    let control_dict = set_orion_solver_entry(control_dict, "solver", family.of11_module());
    // RUN-08: the solver re-reads controlDict mid-run, so end time, write interval and time
    // step can be changed while it runs.
    let control_dict = set_top_level_entry(control_dict, "runTimeModifiable", "true");
    let control_dict = match state.transient_settings() {
        // PHY-10: a transient run ends at the user's time, writes at their interval of
        // simulated time and keeps every write (the history is the result).
        Ok(Some(t)) => {
            let control_dict =
                set_top_level_entry(control_dict, "endTime", &t.end_time_s.to_string());
            // PHY-06: an adjustable run starts at a fraction of the user's step (see
            // `START_STEP_FRACTION`); the solver grows it to the Courant target.
            let first_step = if t.adjust_time_step {
                format!(
                    "{:.6e}",
                    t.time_step_s * crate::compressible::START_STEP_FRACTION
                )
                .parse()
                .unwrap_or(t.time_step_s)
            } else {
                t.time_step_s
            };
            let control_dict = set_top_level_entry(control_dict, "deltaT", &first_step.to_string());
            let control_dict = set_top_level_entry(
                control_dict,
                "adjustTimeStep",
                if t.adjust_time_step { "yes" } else { "no" },
            );
            // PHY-06: the user's limit is a ceiling; write a share of it (see
            // `PIMPLE_COURANT_MARGIN`) so no step's Courant number runs over it.
            let control_dict = set_top_level_entry(
                control_dict,
                "maxCo",
                &if state.family().is_density_based() {
                    crate::compressible::written_max_courant(t.max_courant)
                } else if state.family().is_reacting() {
                    crate::compressible::written_reacting_max_courant(t.max_courant)
                } else {
                    crate::compressible::written_pimple_max_courant(
                        t.max_courant,
                        family.is_compressible(),
                        state.controls.time_scheme != TimeScheme::Euler,
                    )
                }
                .to_string(),
            );
            // interFoam also limits the Courant number at the interface, and the step.
            let control_dict = if state.family().is_vof() {
                let control_dict = set_top_level_entry(
                    control_dict,
                    "maxAlphaCo",
                    &crate::compressible::written_pimple_max_courant(t.max_courant, false, false)
                        .to_string(),
                );
                set_top_level_entry(control_dict, "maxDeltaT", "1")
            } else {
                control_dict
            };
            let control_dict = set_top_level_entry(
                control_dict,
                "writeControl",
                if t.adjust_time_step {
                    "adjustableRunTime"
                } else {
                    "runTime"
                },
            );
            let control_dict = set_top_level_entry(
                control_dict,
                "writeInterval",
                &t.write_interval_s.to_string(),
            );
            set_top_level_entry(control_dict, "purgeWrite", "0")
        }
        // Unreachable: `all_errors` above already returned these.
        Err(errors) => return Err(errors),
        Ok(None) => {
            // PHY-07: the user's iteration count is the steady run's end time (deltaT 1).
            let control_dict =
                set_top_level_entry(control_dict, "endTime", &settings.iterations.to_string());
            let control_dict = set_top_level_entry(control_dict, "deltaT", "1");
            let control_dict = if has_top_level_entry(&control_dict, "adjustTimeStep") {
                set_top_level_entry(control_dict, "adjustTimeStep", "no")
            } else {
                control_dict
            };
            // REL-12: results are written often enough that a restart loses at most one write
            // interval, and only the newest few are kept so the disk does not grow with the run.
            let policy = RestartWritePolicy::for_iterations(settings.iterations);
            let control_dict = set_top_level_entry(control_dict, "writeControl", "timeStep");
            let control_dict = set_top_level_entry(
                control_dict,
                "writeInterval",
                &policy.write_interval.to_string(),
            );
            set_top_level_entry(control_dict, "purgeWrite", &policy.purge_write.to_string())
        }
    };
    std::fs::write(&control_dict_path, &control_dict)
        .map_err(|e| io_error("system/controlDict", e))?;

    // TOR-03-U7VCOFp: force and moment monitoring is the user's choice. Off: no forces or
    // forceCoeffs function object — including any an earlier Solve wrote — so nothing is
    // integrated with values the user never chose. On (validated above via `all_errors`): a
    // `forces` object per Wall patch (TOR-05-vVxfHwY's source) and `forceCoeffs1`
    // (TOR-04-PAzJ5Rl's), both rewritten on every Solve so they always carry the current values.
    let wall_patches = wall_patch_names(state);
    match state.force_references(unit) {
        Ok(Some(mut refs)) => {
            // PHY-10: a compressible case's `p` is absolute and its density follows from the
            // freestream state: the coefficients use that density, and a blank reference
            // pressure means the freestream pressure (so the forces are those of the gauge
            // pressure, as in an incompressible case).
            if let Ok(Some(thermo)) = state.thermo_inputs() {
                refs.rho_inf = thermo.density();
                if state.reference_pressure_text.trim().is_empty() {
                    refs.p_ref_pa = thermo.pressure_pa;
                }
            }
            crate::forces_function_object::write_forces_function_objects(
                case_dir,
                &wall_patches,
                &refs,
            )
            .map_err(|e| io_error("system/controlDict", e))?;
            let config = force_coeffs_config(wall_patches, &inputs, &refs);
            append_force_coeffs_function_object(case_dir, &config)
                .map_err(|e| io_error("system/controlDict", e))?;
            raise_control_dict_write_precision(&control_dict_path)
                .map_err(|e| io_error("system/controlDict", e))?;
        }
        Ok(None) => remove_force_function_objects(&control_dict_path, state)
            .map_err(|e| io_error("system/controlDict", e))?,
        // Unreachable: `all_errors` above already returned these.
        Err(errors) => return Err(errors),
    }

    // PHY-21: the probes, residuals, field-averaging and surface-sampling objects the user
    // picked, rewritten on every Solve (validated above via `all_errors`).
    let objects = state.function_objects_config(unit)?;
    crate::function_objects::write_function_objects(case_dir, &objects)
        .map_err(|e| io_error("system/controlDict", e))?;

    Ok(())
}

/// PHY-22: the files `write_case` writes from the wizard alone (every file but `controlDict`,
/// which it edits in place), as `(case-relative path, generated text)` — what the raw-editor
/// preview shows. Raw edits (`WizardState::raw_overrides`) are not applied here. `Err` with the
/// wizard's errors when it does not validate yet.
pub fn generated_files(
    state: &WizardState,
    unit: Option<LengthUnit>,
) -> Result<Vec<(&'static str, String)>, Vec<FieldError>> {
    let errors = state.all_errors(unit);
    if !errors.is_empty() {
        return Err(errors);
    }
    let (Ok(inputs), Ok(settings)) = (state.physical_inputs(), state.solver_settings()) else {
        return Err(state.all_errors(unit));
    };
    Ok(files_text(state, &inputs, &settings))
}

/// PHY-13: the paths of the files Case Setup would write for `state`, or `None` while the case
/// does not validate yet.
pub fn case_file_names(state: &WizardState, unit: Option<LengthUnit>) -> Option<Vec<String>> {
    generated_files(state, unit).ok().map(|files| {
        files
            .into_iter()
            .map(|(path, _)| path.to_string())
            .collect()
    })
}

fn files_text(
    state: &WizardState,
    inputs: &PhysicalInputs,
    settings: &SolverSettings,
) -> Vec<(&'static str, String)> {
    let model = state.schemes.turbulence_model;
    let turbulence = inflow_turbulence(inputs);
    // Validated by the caller; `None` for an incompressible family.
    let thermo = state.thermo_inputs().ok().flatten();
    if state.family().is_vof() {
        return vof_files_text(state, inputs, settings);
    }
    if state.family().is_reacting() {
        return reacting_files_text(state, inputs, settings);
    }
    if state.family().is_laminar() {
        return laminar_files_text(state, inputs, settings);
    }

    let mut files: Vec<(&str, String)> = vec![
        ("system/fvSchemes", fv_schemes_text(state)),
        (
            "system/fvSolution",
            fv_solution_text(model, settings, state),
        ),
    ];
    match thermo {
        None => {
            files.push((
                "constant/transportProperties",
                transport_properties_text(inputs),
            ));
            files.push((
                "constant/physicalProperties",
                physical_properties_text(inputs),
            ));
        }
        // PHY-10: v2406 reads the gas from thermophysicalProperties, OpenFOAM 11 from
        // physicalProperties; the text is the same.
        Some(thermo) => {
            let text = |object| {
                if state.family().is_buoyant() {
                    buoyant_thermophysical_properties_text(object, inputs, &thermo)
                } else {
                    thermophysical_properties_text(object, inputs, &thermo)
                }
            };
            files.push((
                "constant/thermophysicalProperties",
                text("thermophysicalProperties"),
            ));
            files.push(("constant/physicalProperties", text("physicalProperties")));
        }
    }
    if let (Some(thermo), Ok(Some(buoyancy))) = (thermo, state.buoyancy_inputs()) {
        files.push(("constant/g", gravity_text(buoyancy.gravity_m_s2)));
        files.push(("constant/pRef", p_ref_text(thermo.pressure_pa)));
        files.push(("0/p_rgh", p_rgh_field_text(state, thermo.pressure_pa)));
    }
    if state.family().is_les() {
        // PHY-03: the SGS model replaces the RANS model; `nut` is the sub-grid viscosity and `k`
        // exists only for the one-equation models.
        files.extend([
            (
                "constant/turbulenceProperties",
                crate::les::les_dictionary(&state.les, "LESModel").replacen(
                    "simulationType",
                    &les_header("turbulenceProperties"),
                    1,
                ),
            ),
            (
                "constant/momentumTransport",
                crate::les::les_dictionary(&state.les, "model").replacen(
                    "simulationType",
                    &les_header("momentumTransport"),
                    1,
                ),
            ),
            ("0/U", velocity_field_text(state, inputs, settings)),
            ("0/p", pressure_field_text(state)),
            ("0/nut", nut_field_text(state, model)),
        ]);
        if state.les.sgs_model.needs_k() {
            files.push(("0/k", turbulence_field_text(state, "k", turbulence.k)));
        }
        return files;
    }
    // PHY-04: a DES case writes the RANS model's DES variant as an LES-type model; its fields
    // (`nut`, `k`/`omega` or `nuTilda`) are the RANS model's own.
    let (properties, transport) = if state.family().is_des() {
        let base = model.name();
        let variant = state.des.variant;
        (
            crate::les::des_dictionary(base, variant, "LESModel").replacen(
                "simulationType",
                &les_header("turbulenceProperties"),
                1,
            ),
            crate::les::des_dictionary(base, variant, "model").replacen(
                "simulationType",
                &les_header("momentumTransport"),
                1,
            ),
        )
    } else {
        (
            turbulence_properties_text(model),
            momentum_transport_text(model),
        )
    };
    files.extend([
        ("constant/turbulenceProperties", properties),
        ("constant/momentumTransport", transport),
        ("0/U", velocity_field_text(state, inputs, settings)),
        ("0/p", pressure_field_text(state)),
        ("0/nut", nut_field_text(state, model)),
    ]);
    if let Some(thermo) = thermo {
        files.push(("0/T", temperature_field_text(state, thermo.temperature_k)));
        files.push(("0/alphat", alphat_field_text(state)));
    }
    match model {
        TurbulenceModel::KEpsilon => {
            files.push(("0/k", turbulence_field_text(state, "k", turbulence.k)));
            files.push((
                "0/epsilon",
                turbulence_field_text(state, "epsilon", turbulence.epsilon),
            ));
        }
        TurbulenceModel::KOmegaSst => {
            files.push(("0/k", turbulence_field_text(state, "k", turbulence.k)));
            files.push((
                "0/omega",
                turbulence_field_text(state, "omega", turbulence.omega),
            ));
        }
        // PHY-05: Spalart-Allmaras transports nuTilda only.
        TurbulenceModel::SpalartAllmaras => files.push((
            "0/nuTilda",
            nu_tilda_field_text(state, inputs.kinematic_viscosity_m2ps),
        )),
    }

    files
}

/// PHY-10: the files of a laminar incompressible family (`icoFoam`): the same fluid, fields
/// and schemes as the RANS families, with no turbulence model, `nut` or turbulence fields.
/// OpenFOAM 11's `incompressibleFluid` module reads `momentumTransport` (`laminar`) where
/// v2406's `icoFoam` reads none; both are written.
fn laminar_files_text(
    state: &WizardState,
    inputs: &PhysicalInputs,
    settings: &SolverSettings,
) -> Vec<(&'static str, String)> {
    let thermo = state.thermo_inputs().ok().flatten();
    let mut files = vec![
        ("system/fvSchemes", fv_schemes_text(state)),
        (
            "system/fvSolution",
            fv_solution_text(state.schemes.turbulence_model, settings, state),
        ),
    ];
    match thermo {
        None => {
            files.push((
                "constant/transportProperties",
                transport_properties_text(inputs),
            ));
            files.push((
                "constant/physicalProperties",
                physical_properties_text(inputs),
            ));
        }
        // `rhoCentralFoam`: a perfect gas (internal energy), as the compressible RANS families.
        Some(thermo) => {
            let text = |object| thermophysical_properties_text(object, inputs, &thermo);
            files.push((
                "constant/thermophysicalProperties",
                text("thermophysicalProperties"),
            ));
            files.push(("constant/physicalProperties", text("physicalProperties")));
        }
    }
    files.extend([
        (
            "constant/momentumTransport",
            laminar_transport_text("momentumTransport"),
        ),
        (
            "constant/turbulenceProperties",
            laminar_transport_text("turbulenceProperties"),
        ),
        ("0/U", velocity_field_text(state, inputs, settings)),
        ("0/p", pressure_field_text(state)),
    ]);
    if let Some(thermo) = thermo {
        files.push(("0/T", temperature_field_text(state, thermo.temperature_k)));
    }
    files
}

/// The `FoamFile` header an LES model dictionary starts with: `les_dictionary` begins at
/// `simulationType`, which this puts after the header.
fn les_header(object: &str) -> String {
    format!("{}simulationType", foam_file_header("dictionary", object))
}

fn laminar_transport_text(object: &str) -> String {
    format!(
        "{header}simulationType laminar;\n",
        header = foam_file_header("dictionary", object),
    )
}

/// The Wall-role patches — the patches the force function objects integrate over.
fn wall_patch_names(state: &WizardState) -> Vec<String> {
    state
        .patch_roles
        .iter()
        .filter(|p| p.constraint_type().is_none() && p.role == Some(PatchRole::Wall))
        .map(|p| p.patch_name.clone())
        .collect()
}

/// TOR-03-U7VCOFp: removes the force function objects ORION writes — `forceCoeffs1` and
/// `<patch>_forces` (`forces_entry_name`) for every patch of this case, whatever its role now —
/// from the case's `controlDict` (monitoring switched off), and restores the `writePrecision`
/// they raised. Issue #97: any other `*_forces` entry ORION wrote — tracked by name in its
/// block (`forces_function_object::is_orion_forces_entry`, every form the app has written)
/// — is removed too, so an entry for a patch that has since left the mesh does not linger. A
/// function object the user wrote themselves (e.g. `myprobe_forces`), or copied under a new
/// name, is left alone, as is every other entry.
fn remove_force_function_objects(
    control_dict_path: &Path,
    state: &WizardState,
) -> std::io::Result<()> {
    let mut text = std::fs::read_to_string(control_dict_path)?;
    let ours: Vec<String> = state
        .patch_roles
        .iter()
        .map(|p| crate::forces_function_object::forces_entry_name(&p.patch_name))
        .chain([FORCE_COEFFS_ENTRY.to_string()])
        .collect();
    let written_by_us = |text: &str, name: &str| {
        crate::functions_block::functions_entry_body(text, name)
            .is_some_and(|b| crate::forces_function_object::is_orion_forces_entry(name, b))
    };
    for name in crate::functions_block::functions_entry_names(&text) {
        if ours.contains(&name) || written_by_us(&text, &name) {
            text = crate::functions_block::remove_functions_entry(&text, &name);
        }
    }
    let text = restore_write_precision(&text);
    std::fs::write(control_dict_path, text)
}

/// TOR-05-V23A6L9: the force output must carry `FORCE_OUTPUT_PRECISION` significant digits.
/// v2406 honours the per-object `writePrecision` the force function objects carry; OpenFOAM 11
/// does not (its `writeFile` uses `IOstream::defaultPrecision()`, set only by the `controlDict`
/// top-level `writePrecision`), so the top-level value is raised too. **Trade-off:** that also
/// writes the field files at 12 digits instead of 6 (larger time directories) while monitoring
/// is on. The previous value is recorded on the line (`PRECISION_MARKER`) and restored when
/// monitoring is switched off (`restore_write_precision`). An existing value of 12 or more is
/// left as it is.
fn raise_control_dict_write_precision(control_dict_path: &Path) -> std::io::Result<()> {
    let text = std::fs::read_to_string(control_dict_path)?;
    let wanted = crate::forces_function_object::FORCE_OUTPUT_PRECISION;
    let new_text = set_top_level_minimum(&text, "writePrecision", wanted);
    std::fs::write(control_dict_path, new_text)
}

/// Marks a `writePrecision` line ORION raised for the force output; `(was: V)` records the
/// value to restore (`escape_was`), or `(was: unset)` when there was none.
const PRECISION_MARKER: &str = "// ORION: raised for force output (was: ";

/// `PRECISION_MARKER` as lines raised before the rename to ORION (StokesFOAM) carry it: still
/// the app's, so they are kept as raised and restored like any other.
const LEGACY_PRECISION_MARKER: &str = "// StokesFOAM: raised for force output (was: ";

/// Where a precision marker (either name) starts in `line`, and its length.
fn find_precision_marker(line: &str) -> Option<(usize, usize)> {
    [PRECISION_MARKER, LEGACY_PRECISION_MARKER]
        .iter()
        .find_map(|m| line.find(m).map(|at| (at, m.len())))
}

/// Calls `f` with each top-level (outside any `{}` block) line of `text` whose first word is
/// `key`, and copies every other line; `f` returns the replacement (empty to drop the line).
fn map_top_level_entry(text: &str, key: &str, mut f: impl FnMut(&str) -> String) -> (String, bool) {
    let mut depth = 0i32;
    let mut out = String::with_capacity(text.len() + 64);
    let mut found = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let is_key = depth == 0
            && trimmed
                .strip_prefix(key)
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace()));
        if is_key {
            found = true;
            out.push_str(&f(line));
        } else {
            out.push_str(line);
        }
        for c in line.chars() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
        }
    }
    (out, found)
}

/// Splits a top-level `key value; trailing` line (no newline) into its value and whatever
/// follows the `;` — a trailing `// …` or `/* …` comment the user wrote, kept verbatim.
fn split_top_level_line<'a>(line: &'a str, key: &str) -> (&'a str, &'a str) {
    let body = line.trim_start()[key.len()..].trim_end_matches(['\n', '\r']);
    // PR #127 review: a `;` (or comment opener) inside a quoted string — `#calc "6; 7"` — is
    // part of the value, not its end.
    match find_unquoted(body, ";") {
        Some(semi) => (body[..semi].trim(), body[semi + 1..].trim()),
        None => {
            let comment = [find_unquoted(body, "//"), find_unquoted(body, "/*")]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or(body.len());
            (body[..comment].trim(), body[comment..].trim())
        }
    }
}

/// The byte offset of the first `pattern` in `text` that is not inside a `"…"` string
/// (OpenFOAM strings escape a quote as `\"`).
fn find_unquoted(text: &str, pattern: &str) -> Option<usize> {
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if in_quotes {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_quotes = false,
                _ => {}
            }
        } else if c == '"' {
            in_quotes = true;
        } else if text[i..].starts_with(pattern) {
            return Some(i);
        }
    }
    None
}

/// `text` with every `"…"` string removed — what is left is what OpenFOAM reads as syntax.
fn unquoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('"') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        // Skip to the closing quote (honouring `\"`); an unclosed string swallows the rest.
        let mut escaped = false;
        let close = after.char_indices().find_map(|(i, c)| {
            if escaped {
                escaped = false;
                None
            } else if c == '\\' {
                escaped = true;
                None
            } else if c == '"' {
                Some(i)
            } else {
                None
            }
        });
        match close {
            Some(i) => rest = &after[i + 1..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// `parts` that are not empty, joined by one space.
fn join_nonempty(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `comment` opens a `/* …` block comment it does not close on the same line.
fn opens_block_comment(comment: &str) -> bool {
    match (comment.rfind("/*"), comment.rfind("*/")) {
        (Some(open), Some(close)) => open > close,
        (Some(_), None) => true,
        _ => false,
    }
}

/// The recorded previous value, made safe inside the marker's `( … )`: `%` and `)` are
/// percent-encoded (`unescape_was` reverses it).
fn escape_was(value: &str) -> String {
    value.replace('%', "%25").replace(')', "%29")
}

fn unescape_was(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let code = rest.get(at + 1..at + 3);
        match code {
            Some("25") => out.push('%'),
            Some("29") => out.push(')'),
            _ => {
                out.push('%');
                rest = &rest[at + 1..];
                continue;
            }
        }
        rest = &rest[at + 3..];
    }
    out.push_str(rest);
    out
}

/// Issue #97: whether a recorded previous `writePrecision` value may be written back — an
/// integer, a `$macro` that is a single word (issue #108: `$prec`, `$:sub.prec`, `${prec}`),
/// or a `#directive` (e.g. `#calc "6 + 2"`) that cannot end the entry early or open a comment:
/// no newline, no `;`, `{`, `}`, `//` or `/*` outside its quoted strings, and balanced quotes.
/// Anything else — a corrupted record, or a value that was not valid to begin with — is never
/// restored.
fn restorable_value(value: &str) -> bool {
    if value.parse::<u32>().is_ok() {
        return true;
    }
    // Issue #108: a `$macro` is a single word (`$prec`, `$:sub.prec`, or `${prec}`); a `$` value
    // with whitespace is a corrupted record, never written back.
    if let Some(name) = value.strip_prefix('$') {
        let name = name
            .strip_prefix('{')
            .and_then(|n| n.strip_suffix('}'))
            .unwrap_or(name);
        return !name.is_empty()
            && !name.contains(char::is_whitespace)
            && !name.contains([';', '{', '}', '"'])
            && !name.contains("//")
            && !name.contains("/*");
    }
    // A `#directive` takes arguments (`#calc "$prec + 2"`), so it may hold spaces — and, inside
    // its quoted strings, a `;` (PR #127 review). Outside them it must not end the entry or
    // open a comment or a dictionary.
    let syntax = unquoted(value);
    value.starts_with('#')
        && value.len() > 1
        && !value.contains(['\n', '\r'])
        && !syntax.contains([';', '{', '}'])
        && !syntax.contains("//")
        && !syntax.contains("/*")
        && value.matches('"').count().is_multiple_of(2)
}

/// The raised line: `minimum` with the marker recording `was`, and the user's trailing comment
/// kept. A comment that opens a multi-line `/* …` goes before the marker, so the marker sits
/// inside it and the comment's later lines stay commented (issue #97).
fn raised_line(key: &str, minimum: u32, was: &str, trailing: &str) -> String {
    let marker = format!("{PRECISION_MARKER}{was})");
    let tail = if opens_block_comment(trailing) {
        join_nonempty(&[trailing, &marker])
    } else {
        join_nonempty(&[&marker, trailing])
    };
    format!("{key:<16}{minimum}; {tail}\n")
}

/// `key value;` at top level set to at least `minimum`: an existing smaller integer, or a value
/// that is not an integer (a `$macro`, `#calc …`), is replaced in place and a missing one
/// appended — each recording the previous value with `PRECISION_MARKER` (`unset` when there was
/// none); a line already raised (marked) or already at least `minimum` is kept. A trailing
/// comment on the replaced line is kept (issue #97).
fn set_top_level_minimum(text: &str, key: &str, minimum: u32) -> String {
    let (mut out, found) = map_top_level_entry(text, key, |line| {
        if find_precision_marker(line).is_some() {
            return line.to_string();
        }
        let (value, trailing) = split_top_level_line(line, key);
        match value.parse::<u32>() {
            Ok(current) if current >= minimum => line.to_string(),
            // Issue #108: what follows the `;` is more entries (`writeFormat ascii; // …`), not
            // just a comment — moved, as they are, to their own line, so the marker's `//`
            // never comments them out.
            _ if !trailing.is_empty()
                && !trailing.starts_with("//")
                && !trailing.starts_with("/*") =>
            {
                raised_line(key, minimum, &escape_was(value), "") + trailing + "\n"
            }
            _ => raised_line(key, minimum, &escape_was(value), trailing),
        }
    });
    if !found {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&raised_line(key, minimum, "unset", ""));
    }
    out
}

/// Undoes `set_top_level_minimum` for `writePrecision` (issue #97). A marked line that still
/// holds the value ORION wrote (`FORCE_OUTPUT_PRECISION`) goes back to the value it
/// records when that is restorable (`restorable_value`), or is dropped when it was unset.
/// Otherwise (the user has edited the value since, or the record is corrupted) the line's
/// current value is kept and only the marker is removed, so nothing invalid is written and it is
/// never restored later. The user's comments, before or after the marker, are kept either way.
/// Unmarked lines are the user's and are kept.
fn restore_write_precision(text: &str) -> String {
    let key = "writePrecision";
    let ours = crate::forces_function_object::FORCE_OUTPUT_PRECISION;
    map_top_level_entry(text, key, |line| {
        let Some((at, marker_len)) = find_precision_marker(line) else {
            return line.to_string();
        };
        let after = line[at + marker_len..].trim_end_matches(['\n', '\r']);
        let (was, trailing_after) = match after.find(')') {
            Some(close) => (after[..close].trim(), after[close + 1..].trim()),
            None => (after.trim(), ""),
        };
        let (current, trailing_before) = split_top_level_line(&line[..at], key);
        let trailing = join_nonempty(&[trailing_before, trailing_after]);
        let was = unescape_was(was);
        let restored = if current.parse::<u32>() != Ok(ours) {
            current.to_string()
        } else if was == "unset" {
            return if trailing.is_empty() {
                String::new()
            } else {
                format!("{trailing}\n")
            };
        } else if restorable_value(&was) {
            was
        } else {
            current.to_string()
        };
        format!(
            "{}\n",
            join_nonempty(&[&format!("{key:<16}{restored};"), &trailing])
        )
    })
    .0
}

/// The name of the force-coefficient function object.
pub const FORCE_COEFFS_ENTRY: &str = "forceCoeffs1";

/// TOR-04-PAzJ5Rl / TOR-03-M4puXO2 / TOR-03-PgMEjaV: the `forceCoeffs1` configuration — every
/// Wall-role patch, `magUInf` = the inlet speed, and the user's references in SI: `lRef` (m),
/// `Aref` (m²), the unit drag and lift directions, the pitch axis derived as lift × drag, the
/// freestream density, and the moment centre (m).
pub fn force_coeffs_config(
    patches: Vec<String>,
    inputs: &PhysicalInputs,
    refs: &ForceReferences,
) -> ForceCoeffsConfig {
    ForceCoeffsConfig {
        patches,
        lift_dir: refs.lift_dir,
        drag_dir: refs.drag_dir,
        pitch_axis: refs.pitch_axis,
        mag_u_inf: inputs.inlet_velocity_mps,
        rho_inf: refs.rho_inf,
        l_ref: refs.l_ref_m,
        a_ref: refs.a_ref_m2,
        cof_r: refs.moment_centre_m,
        p_ref: refs.p_ref_pa,
    }
}

fn io_error(relative: &str, e: std::io::Error) -> Vec<FieldError> {
    vec![FieldError {
        location: ErrorLocation::CaseDirectory,
        message: ui_text::tr!(
            "case_writer.dict_writer.could_not_write_check_that_the",
            relative = relative,
            e = e
        ),
    }]
}

/// Sets the top-level (unindented) `key value;` line, replacing its value, or appends one.
pub(crate) fn set_top_level_entry(text: String, key: &str, value: &str) -> String {
    let is_entry = |line: &str| {
        line.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with([' ', '\t']))
    };
    if !text.lines().any(is_entry) {
        return ensure_top_level_entry(text, key, value);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for line in text.split_inclusive('\n') {
        if is_entry(line) {
            let newline = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            out.push_str(&format!("{key:<15} {value};{newline}"));
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Whether `text` has a top-level line starting with `key`.
fn has_top_level_entry(text: &str, key: &str) -> bool {
    text.lines().any(|line| {
        line.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace()))
    })
}

/// PHY-10: sets `application` / `solver` to the family's, unless the user named one ORION does
/// not write (a solver of their own), which is kept.
fn set_orion_solver_entry(text: String, key: &str, value: &str) -> String {
    let ours = |v: &str| {
        crate::wizard_state::SolverFamily::ALL
            .iter()
            .any(|f| f.v2406_application() == v || f.of11_module() == v)
    };
    let current = text.lines().find_map(|line| {
        let rest = line.strip_prefix(key)?;
        rest.starts_with(|c: char| c.is_whitespace())
            .then(|| rest.trim().trim_end_matches(';').trim().to_string())
    });
    match current {
        Some(v) if !ours(&v) => text,
        _ => set_top_level_entry(text, key, value),
    }
}

/// Appends `key value;` unless `text` already has a top-level line starting with `key`.
fn ensure_top_level_entry(mut text: String, key: &str, value: &str) -> String {
    let present = text.lines().any(|line| {
        line.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace()))
    });
    if !present {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&format!("{key:<15} {value};\n"));
    }
    text
}

fn foam_file_header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

/// The user's divergence scheme, written as `bounded <scheme>` (steady-state convection);
/// a leading `bounded` the user typed is not doubled.
fn bounded(div_scheme: &str) -> String {
    let scheme = div_scheme.trim();
    let scheme = scheme.strip_prefix("bounded ").unwrap_or(scheme).trim();
    // not-ui-text: OpenFOAM scheme text
    format!("bounded {scheme}")
}

/// PHY-03: the momentum convection scheme of an LES case whose chosen scheme is first-order
/// upwind: central differencing, which does not damp the resolved eddies.
// not-ui-text: OpenFOAM scheme text
pub const LES_CONVECTION_SCHEME: &str = "Gauss linear";

/// PHY-04: the same for a DES case: `LUST` (a blend of linear and linear-upwind), which keeps the
/// boundary layer's RANS region stable where pure central differencing would oscillate.
// not-ui-text: OpenFOAM scheme text
pub const DES_CONVECTION_SCHEME: &str = "Gauss LUST grad(U)";

fn fv_schemes_text(state: &WizardState) -> String {
    let family = state.family();
    if family.is_density_based() {
        return density_based_fv_schemes_text(state);
    }
    if family.is_vof() {
        return vof_fv_schemes_text(state);
    }
    if family.is_reacting() {
        return reacting_fv_schemes_text(state);
    }
    // PHY-10: steady convection is written `bounded`; a transient family's is the scheme as
    // typed (less any `bounded`), marched with first-order implicit Euler.
    let div = if family.is_transient() {
        let scheme = state.schemes.div_scheme.trim();
        let scheme = scheme.strip_prefix("bounded ").unwrap_or(scheme).trim();
        // PHY-03: first-order upwind would damp the resolved eddies away; an LES case written
        // with it uses central differences instead (a scheme the user chose is kept).
        if family.is_scale_resolving() && scheme.starts_with("Gauss upwind") {
            if family.is_des() {
                DES_CONVECTION_SCHEME.to_string()
            } else {
                LES_CONVECTION_SCHEME.to_string()
            }
        } else {
            scheme.to_string()
        }
    } else {
        bounded(&state.schemes.div_scheme)
    };
    let ddt = if family.is_transient() {
        state.controls.time_scheme.foam()
    } else {
        "steadyState"
    };
    // A central momentum scheme is unbounded for a transported scalar: its `k` uses a limited one.
    let scalar_div = if family.is_scale_resolving()
        && (div == LES_CONVECTION_SCHEME || div == DES_CONVECTION_SCHEME)
    {
        // not-ui-text: OpenFOAM scheme text
        "Gauss limitedLinear 1".to_string()
    } else {
        div.clone()
    };
    let turbulence_div: String = state
        .transported_turbulence_fields()
        .iter()
        .map(|f| format!("    div(phi,{f}) {scalar_div};\n"))
        .collect();
    // PHY-10: a compressible family also convects the internal energy and kinetic energy, and
    // its pressure equation has a convective (transonic) part, kept first-order upwind as in
    // OpenFOAM's own compressible tutorials.
    let (energy_div, viscous) = if family.is_compressible() {
        let upwind = if family.is_transient() {
            // not-ui-text: OpenFOAM scheme text
            "Gauss upwind"
        } else {
            // not-ui-text: OpenFOAM scheme text
            "bounded Gauss upwind"
        };
        (
            format!(
                "    div(phi,e) {div};\n    div(phi,h) {div};\n    div(phi,K) {div};\n    div(phi,Ekp) {div};\n    \
                 div(phid,p) Gauss upwind;\n    div(phiv,p) Gauss upwind;\n    \
                 div((phi|interpolate(rho)),p) {upwind};\n"
            ),
            "div(((rho*nuEff)*dev2(T(grad(U)))))",
        )
    } else {
        (String::new(), "div((nuEff*dev2(T(grad(U)))))")
    };
    format!(
        "{header}ddtSchemes\n{{\n    default {ddt};\n}}\n\n\
         gradSchemes\n{{\n    default {grad};\n}}\n\n\
         divSchemes\n{{\n    default none;\n    div(phi,U) {div};\n{turbulence_div}{energy_div}    {viscous} Gauss linear;\n{writep}}}\n\n\
         laplacianSchemes\n{{\n    default {laplacian};\n}}\n\n\
         interpolationSchemes\n{{\n    default linear;\n}}\n\n\
         snGradSchemes\n{{\n    default {sn_grad};\n}}\n\n\
         wallDist\n{{\n    method meshWave;\n}}\n",
        header = foam_file_header("dictionary", "fvSchemes"),
        writep = if state.initial_condition
            != crate::initial_conditions::InitialCondition::PotentialFlow
        {
            ""
        } else {
            crate::initial_conditions::WRITEP_DIV_SCHEME
        },
        grad = state.schemes.grad_scheme.trim(),
        laplacian = state.schemes.laplacian_scheme.trim(),
        sn_grad = sn_grad_scheme(&state.schemes.laplacian_scheme),
    )
}

/// PHY-10: the files of the free-surface family (`interFoam`): water and air (fixed, documented
/// properties at 20 C), an `alpha.water` field that is 1 at an inlet and 0 elsewhere (water
/// flowing into a domain full of air), `p_rgh` and the gravity vector. v2406 reads
/// `transportProperties`; OpenFOAM 11's `incompressibleVoF` reads `physicalProperties` and one
/// `physicalProperties.<phase>` per phase.
fn vof_files_text(
    state: &WizardState,
    inputs: &PhysicalInputs,
    settings: &SolverSettings,
) -> Vec<(&'static str, String)> {
    use crate::wizard_state::{
        VOF_AIR_NU, VOF_AIR_RHO, VOF_SURFACE_TENSION, VOF_WATER_NU, VOF_WATER_RHO,
    };
    let gravity = state
        .buoyancy_inputs()
        .ok()
        .flatten()
        .map_or([0.0, -9.81, 0.0], |b| b.gravity_m_s2);
    let phase = |object: &str, nu: f64, rho: f64| {
        format!(
            "{}viscosityModel constant;\n\nnu [0 2 -1 0 0 0 0] {nu};\nrho [1 -3 0 0 0 0 0] {rho};\n",
            foam_file_header("dictionary", object)
        )
    };
    let transport = format!(
        "{}phases (water air);\n\nwater\n{{\n    transportModel Newtonian;\n    nu {VOF_WATER_NU};\n    rho {VOF_WATER_RHO};\n}}\n\nair\n{{\n    transportModel Newtonian;\n    nu {VOF_AIR_NU};\n    rho {VOF_AIR_RHO};\n}}\n\nsigma {VOF_SURFACE_TENSION};\n",
        foam_file_header("dictionary", "transportProperties"),
    );
    let physical = format!(
        "{}phases (water air);\n\nsigma {VOF_SURFACE_TENSION};\n",
        foam_file_header("dictionary", "physicalProperties"),
    );
    // alpha.water: water in at an inlet, free outflow of either phase, no flux through a wall.
    let alpha = field_file(
        "volScalarField",
        "alpha.water",
        "[0 0 0 0 0 0 0]",
        "0",
        patch_boundary_entries(state, |role| {
            match role {
            PatchRole::Inlet => "        type fixedValue;\n        value uniform 1;\n".to_string(),
            PatchRole::Outlet | PatchRole::Freestream => {
                "        type inletOutlet;\n        inletValue uniform 0;\n        value uniform 0;\n"
                    .to_string()
            }
            PatchRole::Wall => "        type zeroGradient;\n".to_string(),
        }
        }),
    );
    // p_rgh: a fixed total pressure of 0 at an outlet, the flux balancing the weight elsewhere.
    let p_rgh = field_file(
        "volScalarField",
        "p_rgh",
        "[1 -1 -2 0 0 0 0]",
        "0",
        patch_boundary_entries(state, |role| match role {
            PatchRole::Outlet | PatchRole::Freestream => {
                "        type fixedValue;\n        value uniform 0;\n".to_string()
            }
            PatchRole::Inlet | PatchRole::Wall => {
                "        type fixedFluxPressure;\n        value uniform 0;\n".to_string()
            }
        }),
    );
    let _ = inputs;
    vec![
        ("system/fvSchemes", fv_schemes_text(state)),
        (
            "system/fvSolution",
            fv_solution_text(state.schemes.turbulence_model, settings, state),
        ),
        ("constant/transportProperties", transport),
        ("constant/physicalProperties", physical),
        (
            "constant/physicalProperties.water",
            phase("physicalProperties.water", VOF_WATER_NU, VOF_WATER_RHO),
        ),
        (
            "constant/physicalProperties.air",
            phase("physicalProperties.air", VOF_AIR_NU, VOF_AIR_RHO),
        ),
        ("constant/g", gravity_text(gravity)),
        (
            "constant/momentumTransport",
            laminar_transport_text("momentumTransport"),
        ),
        (
            "constant/turbulenceProperties",
            laminar_transport_text("turbulenceProperties"),
        ),
        ("0/U", velocity_field_text(state, inputs, settings)),
        ("0/p_rgh", p_rgh),
        ("0/alpha.water", alpha),
    ]
}

/// PHY-10: the files of the reacting family (`reactingFoam`): premixed methane and air flowing
/// in at the inlets into a domain of hot nitrogen at the ignition temperature, one-step
/// methane chemistry, laminar (finite-rate) combustion, a perfect-gas mixture with JANAF
/// thermodynamics and Sutherland transport, and one mass-fraction field per species (the inert
/// nitrogen is the remainder). v2406 reads `thermophysicalProperties`, OpenFOAM 11's
/// `multicomponentFluid` reads `physicalProperties`; the text is the same.
fn reacting_files_text(
    state: &WizardState,
    inputs: &PhysicalInputs,
    settings: &SolverSettings,
) -> Vec<(&'static str, String)> {
    use crate::reacting_chemistry::{REACTIONS_BODY, SPECIES, THERMO_BODY};
    // ADV-34: the user's own mechanism replaces the built-in one-step chemistry.
    let imported = state.imported_chemistry.as_ref();
    let species: Vec<String> = match imported {
        Some(c) => c.species.clone(),
        None => SPECIES.iter().map(|s| s.to_string()).collect(),
    };
    let fuel_name = imported.map_or("CH4", |c| c.fuel.as_str()).to_string();
    let oxidiser_name = crate::chemistry_import::OXIDISER;
    let inert_name = crate::chemistry_import::INERT;
    let thermo = state
        .thermo_inputs()
        .ok()
        .flatten()
        .expect("a reacting family is compressible and validated by the caller");
    let mix = state
        .reacting_inputs()
        .ok()
        .flatten()
        .expect("validated by the caller");
    let properties = |object: &str| {
        format!(
            "{header}thermoType\n{{\n    type            hePsiThermo;\n    mixture         reactingMixture;\n    \
             transport       sutherland;\n    thermo          janaf;\n    energy          sensibleEnthalpy;\n    \
             equationOfState perfectGas;\n    specie          specie;\n}}\n\n\
             inertSpecie         {inert};\n\nchemistryReader     foamChemistryReader;\n\n\
             foamChemistryFile   \"<constant>/reactions\";\n\n\
             foamChemistryThermoFile \"<constant>/thermo.compressibleGas\";\n",
            header = foam_file_header("dictionary", object),
            inert = inert_name
        )
    };
    let chemistry = format!(
        "{}chemistryType\n{{\n    solver          EulerImplicit;\n}}\n\nchemistry           on;\n\n\
         initialChemicalTimeStep 1e-07;\n\nEulerImplicitCoeffs\n{{\n    cTauChem        1;\n    \
         equilibriumRateLimiter off;\n}}\n\nodeCoeffs\n{{\n    solver          Rosenbrock34;\n    \
         absTol          1e-12;\n    relTol          0.01;\n}}\n",
        foam_file_header("dictionary", "chemistryProperties")
    );
    let combustion = format!(
        "{}combustionModel  laminar;\n\nactive           true;\n\nlaminarCoeffs\n{{\n}}\n",
        foam_file_header("dictionary", "combustionProperties")
    );
    let mut files = vec![
        ("system/fvSchemes", fv_schemes_text(state)),
        ("system/fvSolution", reacting_fv_solution_text(state)),
        (
            "constant/thermophysicalProperties",
            properties("thermophysicalProperties"),
        ),
        (
            "constant/physicalProperties",
            properties("physicalProperties"),
        ),
        (
            "constant/reactions",
            format!(
                "{}{}",
                foam_file_header("dictionary", "reactions"),
                imported.map_or(REACTIONS_BODY, |c| c.reactions.as_str())
            ),
        ),
        (
            "constant/thermo.compressibleGas",
            format!(
                "{}{}",
                foam_file_header("dictionary", "thermo.compressibleGas"),
                imported.map_or(THERMO_BODY, |c| c.thermo.as_str())
            ),
        ),
        ("constant/chemistryProperties", chemistry),
        ("constant/combustionProperties", combustion),
        (
            "constant/momentumTransport",
            laminar_transport_text("momentumTransport"),
        ),
        (
            "constant/turbulenceProperties",
            laminar_transport_text("turbulenceProperties"),
        ),
        ("0/U", velocity_field_text(state, inputs, settings)),
        ("0/p", pressure_field_text(state)),
        (
            "0/T",
            temperature_field_with_internal(
                state,
                thermo.temperature_k,
                mix.ignition_temperature_k,
            ),
        ),
    ];
    // Mass fractions of the inflow: the fuel as asked, the rest air (oxygen and nitrogen).
    let o2 = crate::wizard_state::AIR_OXYGEN_MASS_FRACTION * (1.0 - mix.fuel_mass_fraction);
    let inflow = |specie: &str| {
        if specie == fuel_name {
            mix.fuel_mass_fraction
        } else if specie == oxidiser_name {
            o2
        } else if specie == inert_name {
            1.0 - mix.fuel_mass_fraction - o2
        } else {
            0.0
        }
    };
    // The domain starts as hot nitrogen: the chemistry lights the mixture as it flows in.
    let initial = |specie: &str| if specie == inert_name { 1.0 } else { 0.0 };
    for specie in &species {
        let (value, start) = (inflow(specie), initial(specie));
        let boundary = patch_boundary_entries(state, |role| {
            match role {
            PatchRole::Inlet => format!("        type fixedValue;\n        value uniform {value};\n"),
            PatchRole::Outlet | PatchRole::Freestream => format!(
                "        type inletOutlet;\n        inletValue uniform {start};\n        value uniform {start};\n"
            ),
            PatchRole::Wall => "        type zeroGradient;\n".to_string(),
        }
        });
        files.push((
            specie_file_name(specie),
            field_file(
                "volScalarField",
                specie,
                "[0 0 0 0 0 0 0]",
                &start.to_string(),
                boundary,
            ),
        ));
    }
    files
}

/// The path of a species' mass-fraction file (`0/<specie>`). The names of an imported
/// mechanism are not known at compile time, so each distinct name is kept once for the life of
/// the program (a mechanism has tens of species at most).
fn specie_file_name(specie: &str) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static NAMES: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut names = NAMES.get_or_init(Default::default).lock().unwrap();
    names
        .entry(specie.to_string())
        .or_insert_with(|| Box::leak(format!("0/{specie}").into_boxed_str()))
}

/// `fvSchemes` of `reactingFoam` as OpenFOAM's counterFlowFlame2D tutorial: the user's
/// convection scheme for the momentum, `limitedLinear` for the species, enthalpy and pressure,
/// and Euler in time whatever the user's time scheme: with the stiff chemistry a second-order
/// scheme drove the temperature below the JANAF range (200 K) and the step to 1e-10 s on
/// pitzDaily (v2406, backward).
fn reacting_fv_schemes_text(state: &WizardState) -> String {
    let div = state.schemes.div_scheme.trim();
    let div = div.strip_prefix("bounded ").unwrap_or(div).trim();
    format!(
        "{header}ddtSchemes\n{{\n    default Euler;\n}}\n\n\
         gradSchemes\n{{\n    default {grad};\n}}\n\n\
         divSchemes\n{{\n    default none;\n    div(phi,U) {div};\n    div(phi,Yi_h) Gauss limitedLinear 1;\n    \
         div(phi,K) Gauss limitedLinear 1;\n    div(phid,p) Gauss limitedLinear 1;\n    \
         div(((rho*nuEff)*dev2(T(grad(U))))) Gauss linear;\n}}\n\n\
         laplacianSchemes\n{{\n    default {laplacian};\n}}\n\n\
         interpolationSchemes\n{{\n    default linear;\n}}\n\n\
         snGradSchemes\n{{\n    default {sn_grad};\n}}\n",
        header = foam_file_header("dictionary", "fvSchemes"),
        grad = state.schemes.grad_scheme.trim(),
        laplacian = state.schemes.laplacian_scheme.trim(),
        sn_grad = sn_grad_scheme(&state.schemes.laplacian_scheme),
    )
}

/// `fvSolution` of `reactingFoam` as OpenFOAM's counterFlowFlame2D tutorial: PIMPLE with two
/// pressure correctors and no momentum predictor, one solver for every species (`Yi`).
fn reacting_fv_solution_text(state: &WizardState) -> String {
    let marker =
        crate::initial_conditions::marker(state.initial_condition, state.map_source.as_deref());
    let marker = if marker.is_empty() {
        String::new()
    } else {
        format!("\n{marker}")
    };
    format!(
        "{header}solvers\n{{\n    \"rho.*\"\n    {{\n        solver diagonal;\n    }}\n\n    \
         p\n    {{\n        solver PCG;\n        preconditioner DIC;\n        tolerance 1e-6;\n        relTol 0.1;\n    }}\n\n    \
         pFinal\n    {{\n        $p;\n        tolerance 1e-6;\n        relTol 0;\n    }}\n\n    \
         \"(U|h|k|epsilon)\"\n    {{\n        solver PBiCGStab;\n        preconditioner DILU;\n        tolerance 1e-6;\n        relTol 0.1;\n    }}\n\n    \
         \"(U|h|k|epsilon)Final\"\n    {{\n        $U;\n        relTol 0;\n    }}\n\n    \
         Yi\n    {{\n        $hFinal;\n    }}\n}}\n\n\
         PIMPLE\n{{\n    momentumPredictor no;\n    nOuterCorrectors 1;\n    nCorrectors 2;\n    nNonOrthogonalCorrectors 0;\n}}\n\n\
         relaxationFactors\n{{\n    equations\n    {{\n        \".*\" 1;\n    }}\n}}\n{marker}",
        header = foam_file_header("dictionary", "fvSolution"),
    )
}

/// `fvSchemes` of `interFoam` as OpenFOAM's damBreak tutorial: the user's convection scheme
/// for the momentum, `vanLeer` for the phase fraction.
fn vof_fv_schemes_text(state: &WizardState) -> String {
    let div = state.schemes.div_scheme.trim();
    let div = div.strip_prefix("bounded ").unwrap_or(div).trim();
    format!(
        "{header}ddtSchemes\n{{\n    default {ddt};\n}}\n\n\
         gradSchemes\n{{\n    default {grad};\n}}\n\n\
         divSchemes\n{{\n    default none;\n    div(rhoPhi,U) {div};\n    div(phi,alpha) Gauss vanLeer;\n    \
         div(phirb,alpha) Gauss linear;\n    div(((rho*nuEff)*dev2(T(grad(U))))) Gauss linear;\n}}\n\n\
         laplacianSchemes\n{{\n    default {laplacian};\n}}\n\n\
         interpolationSchemes\n{{\n    default linear;\n}}\n\n\
         snGradSchemes\n{{\n    default {sn_grad};\n}}\n",
        header = foam_file_header("dictionary", "fvSchemes"),
        // interFoam supports Euler and Crank-Nicolson only ("Only Euler and CrankNicolson ddt
        // schemes are supported" on v2406): a backward choice is written as Euler.
        ddt = match state.controls.time_scheme {
            TimeScheme::Backward => TimeScheme::Euler.foam(),
            scheme => scheme.foam(),
        },
        grad = state.schemes.grad_scheme.trim(),
        laplacian = state.schemes.laplacian_scheme.trim(),
        sn_grad = sn_grad_scheme(&state.schemes.laplacian_scheme),
    )
}

/// `fvSolution` of `interFoam` as OpenFOAM's damBreak tutorial: MULES for the phase fraction,
/// PIMPLE with three pressure correctors and no momentum predictor.
fn vof_fv_solution_text(state: &WizardState) -> String {
    let marker =
        crate::initial_conditions::marker(state.initial_condition, state.map_source.as_deref());
    let marker = if marker.is_empty() {
        String::new()
    } else {
        format!("\n{marker}")
    };
    format!(
        "{header}solvers\n{{\n    \"alpha.water.*\"\n    {{\n        nAlphaCorr 2;\n        nAlphaSubCycles 1;\n        \
         cAlpha 1;\n        MULESCorr yes;\n        nLimiterIter 5;\n        solver smoothSolver;\n        \
         smoother symGaussSeidel;\n        tolerance 1e-8;\n        relTol 0;\n    }}\n\n    \
         \"pcorr.*\"\n    {{\n        solver PCG;\n        preconditioner DIC;\n        tolerance 1e-5;\n        relTol 0;\n    }}\n\n    \
         p_rgh\n    {{\n        solver PCG;\n        preconditioner DIC;\n        tolerance 1e-7;\n        relTol 0.05;\n    }}\n\n    \
         p_rghFinal\n    {{\n        $p_rgh;\n        relTol 0;\n    }}\n\n    \
         U\n    {{\n        solver smoothSolver;\n        smoother symGaussSeidel;\n        tolerance 1e-6;\n        relTol 0;\n    }}\n}}\n\n\
         PIMPLE\n{{\n    momentumPredictor no;\n    nOuterCorrectors 1;\n    nCorrectors 3;\n    nNonOrthogonalCorrectors 0;\n}}\n\n\
         relaxationFactors\n{{\n    equations\n    {{\n        \".*\" 1;\n    }}\n}}\n{marker}",
        header = foam_file_header("dictionary", "fvSolution"),
    )
}

/// PHY-10: `fvSchemes` of `rhoCentralFoam`: the Kurganov flux scheme, Euler in time and a
/// van Leer reconstruction of `rho`, `U` and `T`, as the forwardStep tutorial; the user's
/// gradient and Laplacian schemes are kept (the convection one has no meaning here: the flux
/// scheme and its reconstruction are the convection).
fn density_based_fv_schemes_text(state: &WizardState) -> String {
    format!(
        "{header}fluxScheme Kurganov;\n\n\
         ddtSchemes\n{{\n    default {ddt};\n}}\n\n\
         gradSchemes\n{{\n    default {grad};\n}}\n\n\
         divSchemes\n{{\n    default none;\n    div(tauMC) Gauss linear;\n}}\n\n\
         laplacianSchemes\n{{\n    default {laplacian};\n}}\n\n\
         interpolationSchemes\n{{\n    default linear;\n    reconstruct(rho) vanLeer;\n    \
         reconstruct(U) vanLeerV;\n    reconstruct(T) vanLeer;\n}}\n\n\
         snGradSchemes\n{{\n    default {sn_grad};\n}}\n",
        header = foam_file_header("dictionary", "fvSchemes"),
        // The density, momentum and energy are advanced explicitly, first order: a second-order
        // scheme there crashes the solver ("Negative initial temperature" within a few steps
        // on v2406), so the user's time scheme is not used.
        ddt = TimeScheme::Euler.foam(),
        grad = state.schemes.grad_scheme.trim(),
        laplacian = state.schemes.laplacian_scheme.trim(),
        sn_grad = sn_grad_scheme(&state.schemes.laplacian_scheme),
    )
}

/// PHY-10: `fvSolution` of `rhoCentralFoam`: the conserved fields are updated explicitly
/// (`diagonal`), `U` and the energy `e` solved implicitly with Gauss-Seidel as the forwardStep
/// tutorial; one outer corrector.
fn density_based_fv_solution_text(state: &WizardState) -> String {
    let marker =
        crate::initial_conditions::marker(state.initial_condition, state.map_source.as_deref());
    let marker = if marker.is_empty() {
        String::new()
    } else {
        format!("\n{marker}")
    };
    format!(
        "{header}solvers\n{{\n    \"(rho|rhoU|rhoE)\"\n    {{\n        solver diagonal;\n    }}\n\n    \
         U\n    {{\n        solver smoothSolver;\n        smoother GaussSeidel;\n        nSweeps 2;\n        \
         tolerance 1e-09;\n        relTol 0;\n    }}\n\n    \
         e\n    {{\n        $U;\n        tolerance 1e-10;\n        relTol 0;\n    }}\n}}\n\n\
         PIMPLE\n{{\n    nOuterCorrectors 1;\n}}\n{marker}",
        header = foam_file_header("dictionary", "fvSolution"),
    )
}

/// PHY-18: the surface-normal gradient scheme that matches the Laplacian's non-orthogonal
/// correction (`Gauss linear limited corrected 0.5` → `limited corrected 0.5`), so the two
/// agree; `corrected` for a Laplacian that is not `Gauss linear <correction>`.
fn sn_grad_scheme(laplacian: &str) -> String {
    let words: Vec<&str> = laplacian.split_whitespace().collect();
    match words.as_slice() {
        // not-ui-text: OpenFOAM scheme text
        ["Gauss", "linear", rest @ ..] if !rest.is_empty() => rest.join(" "),
        _ => "corrected".to_string(),
    }
}

/// `fvSolution`'s `residualControl` criteria, which OpenFOAM applies to each field's *Initial*
/// residual, as defaulted in the Case Setup wizard (`wizard_state`'s `residual_*_text`). `run_control::residual` reads them back from the case's fvSolution to judge "Converged", so the GUI
/// and the solver agree on when a run with the default targets has converged.
pub const RESIDUAL_CONTROL_P: f64 = 1e-4;
/// See `RESIDUAL_CONTROL_P`: `U` (every solved component).
pub const RESIDUAL_CONTROL_U: f64 = 1e-5;
/// See `RESIDUAL_CONTROL_P`: `k` and its dissipation field (`epsilon`/`omega`).
pub const RESIDUAL_CONTROL_TURBULENCE: f64 = 1e-5;

/// PHY-07: the residual targets and relaxation factors are the user's values, written exactly as
/// entered (Rust's shortest round-trip form of the parsed number), and SIMPLEC adds
/// `consistent yes;` to the pressure-velocity loop.
/// PHY-17: a potential-flow start adds what `potentialFoam` reads (the `Phi` solver and the
/// `potentialFlow` dictionary); a potential-flow or mapped start adds the marker the run reads.
fn fv_solution_text(
    model: TurbulenceModel,
    settings: &SolverSettings,
    state: &WizardState,
) -> String {
    let potential_flow =
        state.initial_condition == crate::initial_conditions::InitialCondition::PotentialFlow;
    let family = state.family();
    if family.is_density_based() {
        return density_based_fv_solution_text(state);
    }
    if family.is_vof() {
        return vof_fv_solution_text(state);
    }
    if family.is_reacting() {
        return reacting_fv_solution_text(state);
    }
    if family.is_transient() || family.is_compressible() {
        return family_fv_solution_text(model, settings, state);
    }
    let fields = model.transported_fields();
    // The same pressure-velocity controls under both names: v2406's simpleFoam reads `SIMPLE`,
    // OpenFOAM 11's incompressibleFluid module reads `PIMPLE`. `pRefCell`/`pRefValue` are read
    // only when no patch fixes the pressure level.
    let consistent = if settings.simplec {
        "    consistent yes;\n"
    } else {
        ""
    };
    let (rp, ru, rt) = (
        settings.residual_p,
        settings.residual_u,
        settings.residual_turbulence,
    );
    let turbulence_residuals: String = fields
        .iter()
        .map(|f| format!("        {f} {rt:e};\n"))
        .collect();
    let loop_controls = format!(
        "{{\n    nNonOrthogonalCorrectors 0;\n{consistent}    pRefCell 0;\n    pRefValue 0;\n    residualControl\n    {{\n        p {rp:e};\n        U {ru:e};\n{turbulence_residuals}    }}\n}}\n"
    );
    let (xp, xu, xt) = (
        settings.relaxation_p,
        settings.relaxation_u,
        settings.relaxation_turbulence,
    );
    format!(
        "{header}solvers\n{{\n{solvers}{phi}}}\n\n\
         SIMPLE\n{loop_controls}\n\
         PIMPLE\n{loop_controls}\n\
         relaxationFactors\n{{\n    fields\n    {{\n        p {xp};\n    }}\n    equations\n    {{\n        U {xu};\n{turbulence_relaxation}    }}\n}}\n{potential}",
        header = foam_file_header("dictionary", "fvSolution"),
        potential = {
            let marker = crate::initial_conditions::marker(
                state.initial_condition,
                state.map_source.as_deref(),
            );
            if potential_flow {
                format!("\n{marker}{}", crate::initial_conditions::potential_flow_dict())
            } else if marker.is_empty() {
                String::new()
            } else {
                format!("\n{marker}")
            }
        },
        solvers = state.linear_solvers.solvers_text(fields),
        phi = if potential_flow {
            crate::initial_conditions::PHI_SOLVER
        } else {
            ""
        },
        turbulence_relaxation = fields
            .iter()
            .map(|f| format!("        {f} {xt};\n"))
            .collect::<String>(),
    )
}

/// PHY-10: `fvSolution` for the transient and compressible families.
///
/// - Transient (`pimpleFoam`, `rhoPimpleFoam`; OpenFOAM 11 reads the same `PIMPLE`): one outer
///   corrector and two pressure correctors per step (PISO-like, as OpenFOAM's tutorials), a
///   `...Final` solver with no relative tolerance for each field's last solve, and no
///   under-relaxation.
/// - Steady compressible (`rhoSimpleFoam` reads `SIMPLE`, OpenFOAM 11's `fluid` reads
///   `PIMPLE`): the user's residual targets (the turbulence one also for the energy `e`) and
///   relaxation factors (the turbulence one also for `e`), with the pressure kept between 0.1
///   and 2 times its starting range while the run settles.
fn family_fv_solution_text(
    model: TurbulenceModel,
    settings: &SolverSettings,
    state: &WizardState,
) -> String {
    let family = state.family();
    let mut fields: Vec<&str> = state.transported_turbulence_fields().to_vec();
    let _ = model;
    if family.is_buoyant() {
        // buoyantPimpleFoam solves the enthalpy and `p_rgh`.
        fields.push("h");
        fields.push("p_rgh");
    } else if family.is_compressible() {
        fields.push("e");
    }
    let mut solvers = state.linear_solvers.solvers_text(
        &fields
            .iter()
            .copied()
            .filter(|f| *f != "p_rgh")
            .collect::<Vec<_>>(),
    );
    if family.is_buoyant() {
        // `p_rgh` is solved like `p`.
        solvers.push_str("    p_rgh\n    {\n        $p;\n    }\n");
    }
    if family.is_compressible() {
        solvers.push_str("    \"rho.*\"\n    {\n        solver diagonal;\n    }\n");
    }
    if family.is_transient() {
        for f in std::iter::once("p")
            .chain(std::iter::once("U"))
            .chain(fields.iter().copied())
        {
            solvers.push_str(&format!(
                "    {f}Final\n    {{\n        ${f};\n        relTol 0;\n    }}\n"
            ));
        }
    }
    let freestream_pressure = || {
        state
            .thermo_inputs()
            .ok()
            .flatten()
            .map_or(101_325.0, |t| t.pressure_pa)
    };
    // PHY-14: absolute limits (0.1 and 2 times the freestream pressure). `pMinFactor`/`pMaxFactor`
    // take their reference from the pressure's boundary values and the solver refuses them when
    // no patch fixes the pressure (every pressure condition the wizard offers must run).
    let p_limits = if family.is_compressible() {
        format!(
            "    pMin {};\n    pMax {};\n",
            0.1 * freestream_pressure(),
            2.0 * freestream_pressure()
        )
    } else {
        String::new()
    };
    let p_ref = if family.is_buoyant() {
        // The reference level of `p_rgh` when no patch fixes it.
        format!(
            "    momentumPredictor yes;\n    pRefCell 0;\n    pRefValue {};\n",
            freestream_pressure()
        )
    } else if family.is_compressible() {
        // PHY-14: read only when no patch fixes the absolute pressure (every pressure condition
        // the wizard offers must run), at the freestream pressure.
        format!(
            "    pRefCell 0;\n    pRefValue {};\n",
            freestream_pressure()
        )
    } else {
        "    pRefCell 0;\n    pRefValue 0;\n".to_string()
    };
    let marker =
        crate::initial_conditions::marker(state.initial_condition, state.map_source.as_deref());
    let marker = if marker.is_empty() {
        String::new()
    } else {
        format!("\n{marker}")
    };
    let header = foam_file_header("dictionary", "fvSolution");
    if family.is_transient() {
        let pimple = format!(
            "{{\n    nOuterCorrectors 1;\n    nCorrectors 2;\n    nNonOrthogonalCorrectors 0;\n{p_ref}{p_limits}}}\n"
        );
        // `icoFoam` reads its pressure-velocity loop as `PISO`.
        let piso = if family.is_laminar() {
            // not-ui-text: OpenFOAM dictionary
            format!("PISO\n{pimple}\n")
        } else {
            String::new()
        };
        return format!(
            "{header}solvers\n{{\n{solvers}}}\n\n{piso}PIMPLE\n{pimple}\n\
             relaxationFactors\n{{\n    equations\n    {{\n        \".*\" 1;\n    }}\n}}\n{marker}"
        );
    }
    let (rp, ru, rt) = (
        settings.residual_p,
        settings.residual_u,
        settings.residual_turbulence,
    );
    let other_residuals: String = fields
        .iter()
        .map(|f| format!("        {f} {rt:e};\n"))
        .collect();
    let consistent = if settings.simplec {
        "    consistent yes;\n"
    } else {
        ""
    };
    let loop_controls = format!(
        "{{\n    nNonOrthogonalCorrectors 0;\n{consistent}{p_ref}{p_limits}    residualControl\n    {{\n        p {rp:e};\n        U {ru:e};\n{other_residuals}    }}\n}}\n"
    );
    let (xp, xu, xt) = (
        settings.relaxation_p,
        settings.relaxation_u,
        settings.relaxation_turbulence,
    );
    let other_relaxation: String = fields
        .iter()
        .map(|f| format!("        {f} {xt};\n"))
        .collect();
    format!(
        "{header}solvers\n{{\n{solvers}}}\n\n\
         SIMPLE\n{loop_controls}\n\
         PIMPLE\n{loop_controls}\n\
         relaxationFactors\n{{\n    fields\n    {{\n        p {xp};\n        rho 1;\n    }}\n    equations\n    {{\n        U {xu};\n{other_relaxation}    }}\n}}\n{marker}"
    )
}

/// OpenFOAM v2406.
fn transport_properties_text(inputs: &PhysicalInputs) -> String {
    format!(
        "{header}transportModel Newtonian;\n\nnu [0 2 -1 0 0 0 0] {nu};\n",
        header = foam_file_header("dictionary", "transportProperties"),
        nu = inputs.kinematic_viscosity_m2ps,
    )
}

/// OpenFOAM 11.
fn physical_properties_text(inputs: &PhysicalInputs) -> String {
    format!(
        "{header}viscosityModel constant;\n\nnu [0 2 -1 0 0 0 0] {nu};\n",
        header = foam_file_header("dictionary", "physicalProperties"),
        nu = inputs.kinematic_viscosity_m2ps,
    )
}

/// OpenFOAM v2406.
fn turbulence_properties_text(model: TurbulenceModel) -> String {
    format!(
        "{header}simulationType RAS;\n\nRAS\n{{\n    RASModel {model};\n    turbulence on;\n    printCoeffs on;\n}}\n",
        header = foam_file_header("dictionary", "turbulenceProperties"),
        model = model.name(),
    )
}

/// OpenFOAM 11.
fn momentum_transport_text(model: TurbulenceModel) -> String {
    format!(
        "{header}simulationType RAS;\n\nRAS\n{{\n    model {model};\n    turbulence on;\n    printCoeffs on;\n}}\n",
        header = foam_file_header("dictionary", "momentumTransport"),
        model = model.name(),
    )
}

/// One `boundaryField` entry per mesh patch: a constraint patch (`empty`, `symmetry`, …) always
/// gets its own type; every other patch gets `entry(role)`. Only called after `write_case`'s
/// `all_errors` check, which guarantees every non-constraint patch has a role.
fn patch_boundary_entries(state: &WizardState, entry: impl Fn(PatchRole) -> String) -> String {
    patch_boundary_entries_by(state, |_, role| entry(role))
}

/// As `patch_boundary_entries`, with the whole assignment (PHY-14: its chosen condition types).
fn patch_boundary_entries_by(
    state: &WizardState,
    entry: impl Fn(&PatchAssignment, PatchRole) -> String,
) -> String {
    let mut text = String::new();
    for assignment in &state.patch_roles {
        let body = boundary_entry_body(assignment, &entry);
        text.push_str(&format!(
            "    {}\n    {{\n{}    }}\n",
            assignment.patch_name, body
        ));
    }
    text
}

fn boundary_entry_body(
    assignment: &PatchAssignment,
    entry: &impl Fn(&PatchAssignment, PatchRole) -> String,
) -> String {
    match (assignment.constraint_type(), assignment.role) {
        (Some(constraint), _) => format!("        type {constraint};\n"),
        (None, Some(role)) => entry(assignment, role),
        (None, None) => unreachable!("write_case validates every non-constraint patch's role"),
    }
}

fn field_file(class: &str, object: &str, dims: &str, internal: &str, boundary: String) -> String {
    format!(
        "{header}dimensions {dims};\n\ninternalField uniform {internal};\n\nboundaryField\n{{\n{boundary}}}\n",
        header = foam_file_header(class, object),
    )
}

/// PHY-16: the freestream velocity vector `|U| · flow_direction(α, β)`, m/s.
pub fn inflow_velocity(inputs: &PhysicalInputs, settings: &SolverSettings) -> [f64; 3] {
    let d = flow_direction(settings.angle_of_attack_deg, settings.sideslip_deg);
    d.map(|c| inputs.inlet_velocity_mps * c)
}

/// An OpenFOAM vector; a component that is zero to rounding (|c| < 1e-12 |U|) is written 0 so
/// a zero angle gives exactly the axis-aligned `(U 0 0)`.
pub fn foam_vector(v: [f64; 3]) -> String {
    let scale = v.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
    let c = |x: f64| if x.abs() < 1e-12 * scale { 0.0 } else { x };
    format!("({} {} {})", c(v[0]), c(v[1]), c(v[2]))
}

fn velocity_field_text(
    state: &WizardState,
    inputs: &PhysicalInputs,
    settings: &SolverSettings,
) -> String {
    let u = foam_vector(inflow_velocity(inputs, settings));
    // PHY-14: the patch's chosen velocity type, else its role's default.
    let boundary = patch_boundary_entries_by(state, |assignment, role| {
        let condition = assignment
            .chosen_condition(BoundaryField::Velocity)
            .unwrap_or_else(|| BoundaryField::Velocity.role_default(role));
        // PHY-03: an LES inlet can add random fluctuations to its mean inflow.
        if condition == FieldCondition::FixedValue
            && role == PatchRole::Inlet
            && state.family().is_scale_resolving()
            && state.les.inflow == crate::les::InflowGeneration::RandomFluctuations
        {
            return crate::les::turbulent_inlet_entry(
                &u,
                inputs.inlet_velocity_mps,
                inputs.turbulence_intensity_percent,
            );
        }
        velocity_entry(condition, &u)
    });
    field_file("volVectorField", "U", "[0 1 -1 0 0 0 0]", &u, boundary)
}

/// PHY-14: one velocity entry body; `u` is the inflow vector.
fn velocity_entry(condition: FieldCondition, u: &str) -> String {
    let keyword = condition.keyword();
    match condition {
        FieldCondition::FixedValue => format!("        type {keyword};\n        value uniform {u};\n"),
        FieldCondition::FreestreamVelocity => format!(
            "        type {keyword};\n        freestreamValue uniform {u};\n        value uniform {u};\n"
        ),
        FieldCondition::PressureInletOutletVelocity => {
            format!("        type {keyword};\n        value uniform {u};\n")
        }
        // ADV-16: the ground moves with the freestream.
        FieldCondition::MovingGround => format!("        type fixedValue;\n        value uniform {u};\n"),
        // Validation keeps pressure-only types off U; the rest need no value.
        _ => format!("        type {keyword};\n"),
    }
}

/// PHY-14: one pressure entry body; `p` is the freestream value (0 kinematic gauge pressure
/// for an incompressible family, the absolute pressure for a compressible one).
fn pressure_entry(condition: FieldCondition, p: &str) -> String {
    let keyword = condition.keyword();
    match condition {
        FieldCondition::FixedValue => format!("        type {keyword};\n        value uniform {p};\n"),
        FieldCondition::FreestreamPressure => format!(
            "        type {keyword};\n        freestreamValue uniform {p};\n        value uniform {p};\n"
        ),
        FieldCondition::TotalPressure => {
            format!("        type {keyword};\n        p0 uniform {p};\n        value uniform {p};\n")
        }
        _ => format!("        type {keyword};\n"),
    }
}

fn pressure_field_text(state: &WizardState) -> String {
    // PHY-10: a compressible family's p is the absolute static pressure, Pa, at the freestream
    // value; an incompressible family's is the kinematic gauge pressure, 0 at the freestream.
    let (dims, value) = match state.thermo_inputs() {
        Ok(Some(thermo)) => ("[1 -1 -2 0 0 0 0]", thermo.pressure_pa.to_string()),
        _ => ("[0 2 -2 0 0 0 0]", "0".to_string()),
    };
    // buoyantPimpleFoam: `p` is derived from `p_rgh` and the density, so it is `calculated`.
    if state.family().is_buoyant() {
        let boundary = patch_boundary_entries(state, |_| {
            format!("        type calculated;\n        value uniform {value};\n")
        });
        return field_file("volScalarField", "p", dims, &value, boundary);
    }
    let boundary = patch_boundary_entries_by(state, |assignment, role| {
        let condition = assignment
            .chosen_condition(BoundaryField::Pressure)
            .unwrap_or_else(|| BoundaryField::Pressure.role_default(role));
        pressure_entry(condition, &value)
    });
    field_file("volScalarField", "p", dims, &value, boundary)
}

/// The text of `constant/g`.
fn gravity_text(g: [f64; 3]) -> String {
    format!(
        "{header}dimensions [0 1 -2 0 0 0 0];\nvalue {};\n",
        foam_vector(g),
        header = foam_file_header("uniformDimensionedVectorField", "g"),
    )
}

/// OpenFOAM 11 reads the reference pressure of the hydrostatic split from `constant/pRef`.
fn p_ref_text(p: f64) -> String {
    format!(
        "{header}dimensions [1 -1 -2 0 0 0 0];\nvalue {p};\n",
        header = foam_file_header("uniformDimensionedScalarField", "pRef"),
    )
}

/// `p_rgh`, the pressure less the hydrostatic part, Pa: the wizard's pressure types for `p`
/// map as zero-gradient types to `fixedFluxPressure` (the flux balances the weight at a wall
/// or inlet) and fixed types to `prghPressure` (the pressure of the outside fluid).
fn p_rgh_field_text(state: &WizardState, p: f64) -> String {
    let boundary = patch_boundary_entries_by(state, |assignment, role| {
        let condition = assignment
            .chosen_condition(BoundaryField::Pressure)
            .unwrap_or_else(|| BoundaryField::Pressure.role_default(role));
        match condition {
            FieldCondition::FixedValue | FieldCondition::FreestreamPressure => format!(
                "        type prghPressure;\n        p uniform {p};\n        value uniform {p};\n"
            ),
            _ => format!("        type fixedFluxPressure;\n        value uniform {p};\n"),
        }
    });
    field_file(
        "volScalarField",
        "p_rgh",
        "[1 -1 -2 0 0 0 0]",
        &p.to_string(),
        boundary,
    )
}

/// buoyantPimpleFoam: air as a perfect gas of constant properties, solved for its enthalpy
/// (`heRhoThermo`, as OpenFOAM's hotRoom tutorial), with the reference pressure of the
/// hydrostatic split.
fn buoyant_thermophysical_properties_text(
    object: &str,
    inputs: &PhysicalInputs,
    thermo: &crate::wizard_state::ThermoInputs,
) -> String {
    let text = thermophysical_properties_text(object, inputs, thermo)
        .replace("sensibleInternalEnergy", "sensibleEnthalpy")
        .replace("hePsiThermo", "heRhoThermo");
    format!("{text}\npRef {};\n", thermo.pressure_pa)
}

/// PHY-10: the static temperature, K: fixed at the freestream value on inlets, `inletOutlet`
/// on outlets and freestream patches, adiabatic (`zeroGradient`) walls.
fn temperature_field_text(state: &WizardState, t: f64) -> String {
    temperature_field_with_internal(state, t, t)
}

/// As `temperature_field_text`, with the gas inside the domain at `internal` K at the start
/// (a reacting case's ignition temperature) while the inflow stays at `t`.
fn temperature_field_with_internal(state: &WizardState, t: f64, internal: f64) -> String {
    // A buoyant family's walls are held at the user's wall temperature, if they gave one.
    let wall_temperature = state
        .buoyancy_inputs()
        .ok()
        .flatten()
        .and_then(|b| b.wall_temperature_k);
    // ADV-05: a compressible family's chosen wall thermal condition.
    let wall_thermal = state.wall_thermal_inputs().ok().flatten();
    let boundary = patch_boundary_entries(state, |role| {
        match role {
        PatchRole::Inlet => format!("        type fixedValue;\n        value uniform {t};\n"),
        PatchRole::Outlet | PatchRole::Freestream => format!(
            "        type inletOutlet;\n        inletValue uniform {t};\n        value uniform {t};\n"
        ),
        PatchRole::Wall => match (wall_thermal, wall_temperature) {
            (Some(thermal), _) => thermal.temperature_entry(t),
            (None, Some(w)) => format!("        type fixedValue;\n        value uniform {w};\n"),
            (None, None) => "        type zeroGradient;\n".to_string(),
        },
    }
    });
    field_file(
        "volScalarField",
        "T",
        "[0 0 0 1 0 0 0]",
        &internal.to_string(),
        boundary,
    )
}

/// PHY-10: the turbulent thermal diffusivity: the compressible wall function on walls,
/// calculated elsewhere.
fn alphat_field_text(state: &WizardState) -> String {
    let boundary = patch_boundary_entries(state, |role| match role {
        PatchRole::Wall => {
            "        type compressible::alphatWallFunction;\n        value uniform 0;\n".to_string()
        }
        PatchRole::Inlet | PatchRole::Outlet | PatchRole::Freestream => {
            "        type calculated;\n        value uniform 0;\n".to_string()
        }
    });
    field_file(
        "volScalarField",
        "alphat",
        "[1 -1 -1 0 0 0 0]",
        "0",
        boundary,
    )
}

/// PHY-10: air as a perfect gas with constant properties. The dynamic viscosity is the
/// wizard's kinematic viscosity times the freestream density, so the Reynolds number is the
/// one the user set up.
fn thermophysical_properties_text(
    object: &str,
    inputs: &PhysicalInputs,
    thermo: &crate::wizard_state::ThermoInputs,
) -> String {
    use crate::gas_properties::{Energy, GasModel, TransportLaw};
    use crate::wizard_state::{AIR_CP, AIR_MOLAR_MASS, AIR_PRANDTL};
    let mu = inputs.kinematic_viscosity_m2ps * thermo.density();
    // ADV-03: the same gas model and text as every other compressible writer.
    let gas = GasModel::perfect_gas(
        // not-ui-text: gas model name, written with the case
        "air (constant properties)",
        AIR_MOLAR_MASS,
        AIR_CP,
        TransportLaw::Constant {
            mu_pa_s: mu,
            prandtl: AIR_PRANDTL,
        },
    );
    let body = gas
        .thermophysical_body(Energy::SensibleInternalEnergy)
        .unwrap_or_else(|problem| format!("// ORION: not writable: {problem}\n"));
    format!("{}{body}", foam_file_header("dictionary", object))
}

/// `k`, `epsilon`, or `omega`: fixed at the inflow value on inlets, `inletOutlet` on outlets and
/// freestream patches, the model's wall function on walls.
fn turbulence_field_text(state: &WizardState, field: &str, value: f64) -> String {
    // PHY-05: resolving the wall, k is (almost) zero there; omega keeps its wall function,
    // which gives the viscous-sublayer value when the first cell is at y+ of about 1.
    let resolve = state.wall_treatment == WallTreatment::ResolveWall;
    let (dims, wall_function) = match field {
        "k" => ("[0 2 -2 0 0 0 0]", "kqRWallFunction"),
        "epsilon" => ("[0 2 -3 0 0 0 0]", "epsilonWallFunction"),
        "omega" => ("[0 0 -1 0 0 0 0]", "omegaWallFunction"),
        other => unreachable!("not a turbulence field: {other}"),
    };
    let boundary = patch_boundary_entries(state, |role| {
        match role {
        PatchRole::Inlet => format!("        type fixedValue;\n        value uniform {value};\n"),
        PatchRole::Outlet | PatchRole::Freestream => format!(
            "        type inletOutlet;\n        inletValue uniform {value};\n        value uniform {value};\n"
        ),
        PatchRole::Wall if resolve && field == "k" => {
            format!("        type fixedValue;\n        value uniform {LOW_RE_WALL_K:e};\n")
        }
        PatchRole::Wall => {
            format!("        type {wall_function};\n        value uniform {value};\n")
        }
    }
    });
    field_file("volScalarField", field, dims, &value.to_string(), boundary)
}

/// PHY-05: k on a resolved wall — effectively zero (OpenFOAM's own low-Re tutorials use a
/// small positive value so the model's k-based terms stay defined).
pub const LOW_RE_WALL_K: f64 = 1e-10;

/// PHY-05: Spalart-Allmaras' `nuTilda` — 3ν at the inflow (the usual fully turbulent
/// freestream value), `inletOutlet` on outlets and freestream patches, 0 on walls.
pub const NU_TILDA_FREESTREAM_RATIO: f64 = 3.0;

fn nu_tilda_field_text(state: &WizardState, nu: f64) -> String {
    let value = NU_TILDA_FREESTREAM_RATIO * nu;
    let boundary = patch_boundary_entries(state, |role| {
        match role {
        PatchRole::Inlet => format!("        type fixedValue;\n        value uniform {value};\n"),
        PatchRole::Outlet | PatchRole::Freestream => format!(
            "        type inletOutlet;\n        inletValue uniform {value};\n        value uniform {value};\n"
        ),
        PatchRole::Wall => "        type fixedValue;\n        value uniform 0;\n".to_string(),
    }
    });
    field_file(
        "volScalarField",
        "nuTilda",
        "[0 2 -1 0 0 0 0]",
        &value.to_string(),
        boundary,
    )
}

fn nut_field_text(state: &WizardState, model: TurbulenceModel) -> String {
    // PHY-05: Spalart-Allmaras has no k, so its walls use Spalding's law (valid at any y+).
    // PHY-05: resolving the wall, nut uses the low-Re wall condition (nut 0 at the wall).
    let wall = match (state.wall_treatment, model) {
        // PHY-03: Spalding's law holds at any y+, so an LES wall needs no choice.
        _ if state.family().is_les() => "nutUSpaldingWallFunction",
        (WallTreatment::ResolveWall, _) => "nutLowReWallFunction",
        (WallTreatment::WallFunctions, TurbulenceModel::SpalartAllmaras) => {
            "nutUSpaldingWallFunction"
        }
        (WallTreatment::WallFunctions, TurbulenceModel::KEpsilon | TurbulenceModel::KOmegaSst) => {
            "nutkWallFunction"
        }
    };
    let boundary = patch_boundary_entries(state, |role| match role {
        PatchRole::Wall => format!("        type {wall};\n        value uniform 0;\n"),
        PatchRole::Inlet | PatchRole::Outlet | PatchRole::Freestream => {
            "        type calculated;\n        value uniform 0;\n".to_string()
        }
    });
    field_file("volScalarField", "nut", "[0 2 -1 0 0 0 0]", "0", boundary)
}

/// RUN-05: how a parallel run splits the mesh. Scotch needs no input and is the default; Simple
/// and Hierarchical cut the domain into a grid of `n = (nx ny nz)` blocks whose product is the
/// core count (`decomposition_factors`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DecompositionMethod {
    #[default]
    Scotch,
    Simple,
    Hierarchical,
}

impl DecompositionMethod {
    pub const ALL: [DecompositionMethod; 3] = [
        DecompositionMethod::Scotch,
        DecompositionMethod::Simple,
        DecompositionMethod::Hierarchical,
    ];

    /// The OpenFOAM keyword (`method <keyword>;`).
    pub fn keyword(self) -> &'static str {
        match self {
            DecompositionMethod::Scotch => "scotch",
            DecompositionMethod::Simple => "simple",
            DecompositionMethod::Hierarchical => "hierarchical",
        }
    }

    /// The name shown in the run settings.
    pub fn label(self) -> &'static str {
        match self {
            DecompositionMethod::Scotch => ui_text::tr!("case_writer.dict_writer.scotch_automatic"),
            DecompositionMethod::Simple => ui_text::tr!("case_writer.dict_writer.simple_grid"),
            DecompositionMethod::Hierarchical => {
                ui_text::tr!("case_writer.dict_writer.hierarchical_grid_x_then_y_then")
            }
        }
    }

    pub fn from_keyword(keyword: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.keyword() == keyword)
    }
}

/// RUN-05: splits `num_cores` into three block counts `[nx, ny, nz]` (`nx >= ny >= nz`) whose
/// product is exactly `num_cores`, as even as the prime factors allow, so each block is close to
/// a cube. 4 → `[2, 2, 1]`, 8 → `[2, 2, 2]`, 7 → `[7, 1, 1]`.
pub fn decomposition_factors(num_cores: u32) -> [u32; 3] {
    let mut n = num_cores.max(1);
    let mut primes = Vec::new();
    let mut p = 2;
    while p * p <= n {
        while n.is_multiple_of(p) {
            primes.push(p);
            n /= p;
        }
        p += 1;
    }
    if n > 1 {
        primes.push(n);
    }
    let mut out = [1u32; 3];
    for prime in primes.into_iter().rev() {
        let smallest = (0..3).min_by_key(|&i| out[i]).unwrap_or(0);
        out[smallest] *= prime;
    }
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}

/// TOR-02-beIdTso / TOR-04-RGQuJRC: the core count every parallel run decomposes against —
/// shared by parallel meshing (`meshing::runner`) and a parallel solve (`run_control::session`),
/// so the two always decompose the same case the same way.
pub fn decompose_par_dict_text(num_cores: u32) -> String {
    decompose_par_dict_text_with(num_cores, DecompositionMethod::Scotch)
}

/// RUN-05: `decompose_par_dict_text` for any method; Simple and Hierarchical get their
/// `<method>Coeffs { n (nx ny nz); }` block.
pub fn decompose_par_dict_text_with(num_cores: u32, method: DecompositionMethod) -> String {
    let coeffs = match method {
        DecompositionMethod::Scotch => String::new(),
        DecompositionMethod::Simple | DecompositionMethod::Hierarchical => {
            let [x, y, z] = decomposition_factors(num_cores);
            let order = if method == DecompositionMethod::Hierarchical {
                "    order   xyz;\n"
            } else {
                ""
            };
            format!(
                "\n{keyword}Coeffs\n{{\n    n       ({x} {y} {z});\n{order}}}\n",
                keyword = method.keyword()
            )
        }
    };
    format!(
        "{header}numberOfSubdomains {num_cores};\n\nmethod          {keyword};\n{coeffs}",
        header = foam_file_header("dictionary", "decomposeParDict"),
        keyword = method.keyword(),
    )
}

/// RUN-05: the method named in the case's `system/decomposeParDict`, if it has one the
/// application knows. The case file is where the user's choice is kept, so a hand edit (or the
/// PHY-22 raw editor) is respected too.
pub fn read_decomposition_method(case_dir: &Path) -> Option<DecompositionMethod> {
    let text = std::fs::read_to_string(case_dir.join("system/decomposeParDict")).ok()?;
    text.lines().find_map(|line| {
        let line = line.trim();
        let rest = line.strip_prefix("method")?;
        if !rest.starts_with(char::is_whitespace) {
            return None;
        }
        DecompositionMethod::from_keyword(rest.trim().trim_end_matches(';').trim())
    })
}

/// Writes `system/decomposeParDict` for `num_cores`, keeping the method the case already names
/// (RUN-05), else Scotch.
pub fn write_decompose_par_dict(case_dir: &Path, num_cores: u32) -> std::io::Result<()> {
    let method = read_decomposition_method(case_dir).unwrap_or_default();
    write_decompose_par_dict_with(case_dir, num_cores, method)
}

/// RUN-05: writes `system/decomposeParDict` with the chosen method.
pub fn write_decompose_par_dict_with(
    case_dir: &Path,
    num_cores: u32,
    method: DecompositionMethod,
) -> std::io::Result<()> {
    std::fs::create_dir_all(case_dir.join("system"))?;
    std::fs::write(
        case_dir.join("system/decomposeParDict"),
        decompose_par_dict_text_with(num_cores, method),
    )
}

/// TOR-04-PAzJ5Rl: the `forceCoeffs` function object's configuration — the handful of inputs
/// `forceCoeffs` needs beyond the patch list itself. Not validated against a real `simpleFoam`
/// run in this session (mirrors this crate's own disclaimer at the top of the file); the
/// project's nightly/weekly validation gate confirms the real solver accepts it.
#[derive(Clone, Debug, PartialEq)]
pub struct ForceCoeffsConfig {
    pub patches: Vec<String>,
    pub lift_dir: [f64; 3],
    pub drag_dir: [f64; 3],
    pub pitch_axis: [f64; 3],
    pub mag_u_inf: f64,
    pub rho_inf: f64,
    pub l_ref: f64,
    pub a_ref: f64,
    pub cof_r: [f64; 3],
    /// PRJ-09: the project's reference pressure (`pRef`), Pa.
    pub p_ref: f64,
}

/// Appends a `forceCoeffs` function object into the `system/controlDict` that
/// `meshing::case_writer` already wrote (this crate never rewrites that file wholesale — see the
/// module doc), enabling live Cl/Cd/Cm output during a solve (TOR-04-PAzJ5Rl). If a top-level
/// `functions {}` block already exists in the file (e.g. written by another epic's own function
/// object), `forceCoeffs1` is inserted inside it rather than appending a second, sibling
/// `functions {}` block — OpenFOAM would not merge two of those, only read one. Returns `Err`
/// with no file changed when any patch name is not a valid OpenFOAM word.
/// (PHY-20: writes the user's reference area, length, moment centre and freestream values.)
pub fn append_force_coeffs_function_object(
    case_dir: &Path,
    config: &ForceCoeffsConfig,
) -> std::io::Result<()> {
    for patch in &config.patches {
        if !crate::functions_block::is_valid_openfoam_word(patch) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                ui_text::tr!(
                    "case_writer.dict_writer.patch_name_is_not_a_valid",
                    patch = patch
                ),
            ));
        }
    }
    let patch_list = config.patches.join(" ");
    let v = crate::forces_function_object::vector_text;
    let entry = format!(
        "    {name}\n    {{\n        {marker}\n        type            forceCoeffs;\n        libs            (\"libforces.so\");\n        patches         ({patch_list});\n        rho             rhoInf;\n        rhoInf          {rho_inf};\n        liftDir         {lift_dir};\n        dragDir         {drag_dir};\n        pitchAxis       {pitch_axis};\n        magUInf         {mag_u_inf};\n        lRef            {l_ref};\n        Aref            {a_ref};\n        CofR            {cof_r};\n        pRef            {p_ref};\n        writePrecision  {precision};\n        writeControl    timeStep;\n        writeInterval   1;\n    }}\n",
        name = FORCE_COEFFS_ENTRY,
        marker = crate::forces_function_object::DENSITY_MARKER,
        precision = crate::forces_function_object::FORCE_OUTPUT_PRECISION,
        rho_inf = config.rho_inf,
        lift_dir = v(config.lift_dir),
        drag_dir = v(config.drag_dir),
        pitch_axis = v(config.pitch_axis),
        mag_u_inf = config.mag_u_inf,
        l_ref = config.l_ref,
        a_ref = config.a_ref,
        cof_r = v(config.cof_r),
        p_ref = config.p_ref,
    );

    let control_dict_path = case_dir.join("system/controlDict");
    let existing = std::fs::read_to_string(&control_dict_path)?;
    let existing = crate::functions_block::remove_functions_entry(&existing, FORCE_COEFFS_ENTRY);
    let new_text = crate::functions_block::insert_or_append_functions_entry(existing, &entry);
    std::fs::write(&control_dict_path, new_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wizard_state::{FieldId, MeshPatch, SolverFamily};
    use std::sync::atomic::{AtomicU32, Ordering};

    fn unique_dir(label: &str) -> std::path::PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-case-writer-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    /// Every boundary patch of the test mesh: (name, polyMesh type, role).
    const MESH: [(&str, &str, Option<PatchRole>); 5] = [
        ("inlet", "patch", Some(PatchRole::Inlet)),
        ("outlet", "patch", Some(PatchRole::Outlet)),
        ("walls", "wall", Some(PatchRole::Wall)),
        ("domain", "patch", Some(PatchRole::Freestream)),
        ("frontAndBack", "empty", None),
    ];

    /// A metre project.
    const M: Option<LengthUnit> = Some(LengthUnit::Metre);

    /// A fully valid wizard in a metre project, with force and moment monitoring on.
    fn valid_state() -> WizardState {
        let mut state = WizardState {
            solver_family: Some(SolverFamily::SteadyIncompressibleRans),
            inlet_velocity_text: "20".to_string(),
            turbulence_intensity_text: "5".to_string(),
            turbulence_length_scale_text: "0.01".to_string(),
            kinematic_viscosity_text: "1.5e-5".to_string(),
            reference_length_text: "0.5".to_string(),
            reference_area_text: "0.25".to_string(),
            force_monitoring: true,
            moment_centre_text: ["0".into(), "0".into(), "0".into()],
            freestream_density_text: "1.225".to_string(),
            drag_direction_text: "(1, 0, 0)".to_string(),
            lift_direction_text: "(0, 0, 1)".to_string(),
            reference_lengths_in_project_unit: true,
            ..WizardState::default()
        };
        let patches: Vec<MeshPatch> = MESH
            .iter()
            .map(|(name, t, _)| MeshPatch {
                name: name.to_string(),
                patch_type: Some(t.to_string()),
            })
            .collect();
        state.seed_patch_roles(&patches);
        for (assignment, (_, _, role)) in state.patch_roles.iter_mut().zip(MESH) {
            assignment.role = role;
        }
        state
    }

    /// PHY-14: a patch's chosen velocity and pressure types are what 0/U and 0/p carry; the
    /// other patches keep their role's types.
    #[test]
    fn test_phy_14_chosen_condition_types_are_written_per_field() {
        let dir = meshed_case_dir("phy14-write");
        let mut state = valid_state();
        let outlet = state
            .patch_roles
            .iter_mut()
            .find(|p| p.patch_name == "outlet")
            .unwrap();
        outlet.velocity_condition = Some(FieldCondition::PressureInletOutletVelocity);
        outlet.pressure_condition = Some(FieldCondition::TotalPressure);
        let walls = state
            .patch_roles
            .iter_mut()
            .find(|p| p.patch_name == "walls")
            .unwrap();
        walls.velocity_condition = Some(FieldCondition::Slip);
        write_case(&dir, &state, M).unwrap();
        let u = read(&dir, "0/U");
        let p = read(&dir, "0/p");
        assert_eq!(
            boundary_entry(&u, "outlet").unwrap(),
            "        type pressureInletOutletVelocity;\n        value uniform (20 0 0);"
        );
        assert_eq!(
            boundary_entry(&p, "outlet").unwrap(),
            "        type totalPressure;\n        p0 uniform 0;\n        value uniform 0;"
        );
        assert_eq!(boundary_entry(&u, "walls").unwrap(), "        type slip;");
        // Unchosen: the role's default, as before.
        assert_eq!(
            boundary_entry(&p, "walls").unwrap(),
            "        type zeroGradient;"
        );
        assert!(boundary_entry(&u, "inlet")
            .unwrap()
            .starts_with("        type fixedValue;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-05: the wall thermal choice writes each type's own `0/T` condition on the walls, and
    /// a missing emissivity or surroundings temperature is refused naming the field.
    #[test]
    fn test_adv_05_wall_types_write_their_t_condition() {
        use crate::wall_thermal::WallThermalKind;
        let dir = meshed_case_dir("adv05-walls");
        let mut state = family_state(SolverFamily::SteadyCompressibleRans);
        let walls = |state: &WizardState| {
            write_case(&dir, state, M).unwrap();
            boundary_entry(&read(&dir, "0/T"), "walls").unwrap()
        };
        assert_eq!(walls(&state), "        type zeroGradient;");
        state.wall_thermal = WallThermalKind::Isothermal;
        state.wall_temperature_text = "400".into();
        assert_eq!(
            walls(&state),
            "        type fixedValue;\n        value uniform 400;"
        );
        state.wall_thermal = WallThermalKind::RadiativeEquilibrium;
        let errors = state.all_errors(M);
        assert!(
            errors.iter().any(|e| e.message.contains("Wall emissivity"))
                && errors
                    .iter()
                    .any(|e| e.message.contains("Surroundings temperature")),
            "{errors:?}"
        );
        state.wall_emissivity_text = "0.8".into();
        state.surroundings_temperature_text = "250".into();
        let radiative = walls(&state);
        for needle in [
            "type externalWallHeatFluxTemperature;",
            "mode coefficient;",
            "h uniform 0;",
            "Ta uniform 250;",
            "emissivity 0.8;",
        ] {
            assert!(
                radiative.contains(needle),
                "{needle} missing in {radiative}"
            );
        }
        // The choice is recorded and replays.
        let mut replayed = family_state(SolverFamily::SteadyCompressibleRans);
        for (field, value) in state.history_field_values() {
            if field.starts_with("Wall ") || field.starts_with("Surroundings") {
                replayed.apply_history_field(&field, &value).unwrap();
            }
        }
        assert_eq!(replayed.wall_thermal, WallThermalKind::RadiativeEquilibrium);
        assert_eq!(replayed.wall_emissivity_text, "0.8");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-16: a moving-ground wall writes `U` = the freestream velocity (read back from the
    /// written field: relative velocity between ground and freestream 0 m/s), with sideslip
    /// too; an angle of attack or a non-wall patch is refused.
    #[test]
    fn test_adv_16_moving_ground_has_zero_relative_velocity() {
        let dir = meshed_case_dir("adv16-ground");
        let mut state = valid_state();
        state.controls.sideslip_text = "5".into();
        state
            .patch_roles
            .iter_mut()
            .find(|p| p.patch_name == "walls")
            .unwrap()
            .velocity_condition = Some(FieldCondition::MovingGround);
        write_case(&dir, &state, M).unwrap();
        let u = read(&dir, "0/U");
        let entry = boundary_entry(&u, "walls").unwrap();
        assert!(entry.starts_with("        type fixedValue;"), "{entry}");
        let vector = |text: &str, after: &str| -> Vec<f64> {
            let rest = &text[text.find(after).unwrap() + after.len()..];
            rest[rest.find('(').unwrap() + 1..rest.find(')').unwrap()]
                .split_whitespace()
                .map(|c| c.parse().unwrap())
                .collect()
        };
        let ground = vector(&entry, "value uniform");
        let freestream = vector(&u, "internalField uniform");
        let relative = ground
            .iter()
            .zip(&freestream)
            .map(|(g, f)| (g - f).powi(2))
            .sum::<f64>()
            .sqrt();
        assert_eq!(relative, 0.0);
        assert!(freestream[0] > 0.0 && freestream[1] > 0.0);

        state.controls.angle_of_attack_text = "3".into();
        let errors = state.all_errors(M);
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("angle of attack of 0")),
            "{errors:?}"
        );
        state.controls.angle_of_attack_text = "0".into();
        state.patch_roles[1].velocity_condition = Some(FieldCondition::MovingGround);
        assert!(state
            .all_errors(M)
            .iter()
            .any(|e| e.message.contains("Wall patches only")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-14: the types offered for a field never include one for the other field, and a
    /// loaded project naming such a type is refused with the patch and the fix.
    #[test]
    fn test_phy_14_a_velocity_type_is_never_a_pressure_condition() {
        let family = SolverFamily::SteadyIncompressibleRans;
        let velocity = BoundaryField::Velocity.valid_conditions(family);
        let pressure = BoundaryField::Pressure.valid_conditions(family);
        for only_u in [
            FieldCondition::NoSlip,
            FieldCondition::Slip,
            FieldCondition::PressureInletOutletVelocity,
            FieldCondition::FreestreamVelocity,
        ] {
            assert!(velocity.contains(&only_u) && !pressure.contains(&only_u));
        }
        for only_p in [
            FieldCondition::TotalPressure,
            FieldCondition::FreestreamPressure,
        ] {
            assert!(pressure.contains(&only_p) && !velocity.contains(&only_p));
        }
        // Every role default is one of the offered types.
        for role in PatchRole::ALL {
            for field in BoundaryField::ALL {
                assert!(field
                    .valid_conditions(family)
                    .contains(&field.role_default(role)));
            }
        }

        let mut state = valid_state();
        state.patch_roles[1].pressure_condition = Some(FieldCondition::NoSlip);
        let errors = state.all_errors(M);
        let error = errors
            .iter()
            .find(|e| e.location == ErrorLocation::Patch("outlet".to_string()))
            .expect("the outlet's pressure type is refused");
        assert!(error.message.contains("noSlip"), "{}", error.message);
        assert!(error.message.contains("Choose one of the p types"));
        let dir = meshed_case_dir("phy14-refused");
        assert!(write_case(&dir, &state, M).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A case directory as the meshing step leaves it: `system/controlDict` present.
    /// PHY-10: `valid_state` set to `family`, with the declared defaults a new wizard of that
    /// family is prefilled with (ISA sea level for a compressible one).
    fn family_state(family: SolverFamily) -> WizardState {
        let mut state = valid_state();
        state.solver_family = Some(family);
        if family.is_compressible() {
            state.freestream_temperature_text = "288.15".into();
            state.freestream_pressure_text = "101325".into();
        }
        if family.uses_gravity() {
            state.gravity_text = crate::wizard_state::DEFAULT_GRAVITY_TEXT.into();
        }
        if family.is_reacting() {
            state.fuel_mass_fraction_text =
                crate::wizard_state::DEFAULT_FUEL_MASS_FRACTION_TEXT.into();
            state.ignition_temperature_text =
                crate::wizard_state::DEFAULT_IGNITION_TEMPERATURE_TEXT.into();
        }
        state
    }

    /// The value of a top-level `key value;` line.
    fn top_level(text: &str, key: &str) -> Option<String> {
        text.lines().find_map(|l| {
            let rest = l.strip_prefix(key)?;
            rest.starts_with(' ')
                .then(|| rest.trim().trim_end_matches(';').to_string())
        })
    }

    /// PHY-03: an LES case with the declared inputs the user must give: averaging start and a
    /// Courant target.
    fn les_state() -> WizardState {
        let mut state = family_state(SolverFamily::TransientIncompressibleLes);
        state.controls.time_scheme = TimeScheme::Backward;
        state.les.averaging_start_text = "0.2".into();
        state.controls.end_time_text = "0.5".into();
        state.controls.time_step_text = "5e-4".into();
        state.controls.write_interval_text = "0.1".into();
        state.controls.max_courant_text = "0.5".into();
        state
    }

    /// PHY-03: the case does not start without the averaging start time, and the message names
    /// the field and the fix; a Courant target above 1 is refused too.
    #[test]
    fn test_phy_03_les_needs_averaging_start_and_courant_target() {
        let dir = meshed_case_dir("phy03-refused");
        let mut state = les_state();
        state.les.averaging_start_text = "  ".into();
        let errors = state.all_errors(M);
        let error = errors
            .iter()
            .find(|e| e.location == ErrorLocation::Field(FieldId::AveragingStart))
            .expect("a blank averaging start is an error");
        assert!(error.message.contains("Averaging start time is required"));
        assert!(error.message.contains("Enter the simulated time"));
        assert!(write_case(&dir, &state, M).is_err());
        assert!(!dir.join("constant/momentumTransport").exists());

        state.les.averaging_start_text = "0.5".into();
        let errors = state.all_errors(M);
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("not before the end time")),
            "{errors:?}"
        );

        let mut state = les_state();
        state.controls.max_courant_text = "2".into();
        let errors = state.all_errors(M);
        let error = errors
            .iter()
            .find(|e| e.location == ErrorLocation::Field(FieldId::MaxCourant))
            .expect("a Courant target above 1 is an error");
        assert!(error.message.contains("at most 1"), "{}", error.message);
        state.controls.max_courant_text = "".into();
        assert!(state
            .all_errors(M)
            .iter()
            .any(|e| e.location == ErrorLocation::Field(FieldId::MaxCourant)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-03: the written LES case: SGS model and delta in `momentumTransport` (and v2406's
    /// `turbulenceProperties`), central momentum convection, a backward-ready `nut`, no RANS
    /// fields, and the averaging start in the `fieldAverage` entry.
    #[test]
    fn test_phy_03_les_case_writes_sgs_model_delta_and_averaging() {
        let dir = meshed_case_dir("phy03-wale");
        let mut state = les_state();
        state.turbulence_intensity_text.clear();
        state.turbulence_length_scale_text.clear();
        assert!(state.all_errors(M).is_empty(), "{:?}", state.all_errors(M));
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(
            top_level(&control, "application").as_deref(),
            Some("pimpleFoam")
        );
        assert_eq!(
            top_level(&control, "adjustTimeStep").as_deref(),
            Some("yes")
        );
        let max_co: f64 = top_level(&control, "maxCo").unwrap().parse().unwrap();
        assert!(max_co > 0.0 && max_co <= 0.5, "{max_co}");
        let transport = read(&dir, "constant/momentumTransport");
        assert!(transport.contains("simulationType LES;"), "{transport}");
        assert!(transport.contains("model WALE;"));
        assert!(transport.contains("delta           cubeRootVol;"));
        assert!(read(&dir, "constant/turbulenceProperties").contains("LESModel WALE;"));
        let schemes = read(&dir, "system/fvSchemes");
        assert!(schemes.contains("div(phi,U) Gauss linear;"), "{schemes}");
        assert!(!schemes.contains("div(phi,U) Gauss upwind"));
        assert!(schemes.contains("default backward;"), "{schemes}");
        assert!(dir.join("0/nut").is_file());
        for absent in ["0/k", "0/epsilon", "0/omega", "0/nuTilda"] {
            assert!(!dir.join(absent).exists(), "{absent}");
        }
        assert!(control.contains("fieldAverage"), "{control}");
        assert!(control.contains("timeStart       0.2;"), "{control}");
        assert!(control.contains("prime2Mean on;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-03: a one-equation SGS model transports `k` (a file, a solver, a scheme); inflow
    /// turbulence makes the inlet a `turbulentInlet` scaled by the intensity; vanDriest names
    /// its delta.
    #[test]
    fn test_phy_03_les_one_equation_model_and_inflow_turbulence() {
        let dir = meshed_case_dir("phy03-keqn");
        let mut state = les_state();
        state.les.sgs_model = crate::les::SgsModel::KEqn;
        state.les.delta = crate::les::LesDelta::VanDriest;
        state.les.inflow = crate::les::InflowGeneration::RandomFluctuations;
        assert!(state.all_errors(M).is_empty(), "{:?}", state.all_errors(M));
        write_case(&dir, &state, M).unwrap();
        assert!(read(&dir, "constant/momentumTransport").contains("model kEqn;"));
        assert!(read(&dir, "constant/momentumTransport").contains("delta           vanDriest;"));
        assert!(dir.join("0/k").is_file());
        let schemes = read(&dir, "system/fvSchemes");
        assert!(
            schemes.contains("div(phi,k) Gauss limitedLinear 1;"),
            "{schemes}"
        );
        assert!(read(&dir, "system/fvSolution").contains("kFinal"));
        let u = read(&dir, "0/U");
        assert!(u.contains("type            turbulentInlet;"), "{u}");
        assert!(u.contains("fluctuationScale"));
        // The k-equation and the inflow fluctuations need the turbulence inputs.
        state.turbulence_intensity_text.clear();
        assert!(state
            .all_errors(M)
            .iter()
            .any(|e| e.location == ErrorLocation::Field(FieldId::TurbulenceIntensity)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-04: a DES case on the given RANS model and variant, with the inputs an
    /// eddy-resolving case needs.
    fn des_state(model: TurbulenceModel, variant: crate::les::DesVariant) -> WizardState {
        let mut state = family_state(SolverFamily::TransientIncompressibleDes);
        state.controls.time_scheme = TimeScheme::Backward;
        state.schemes.turbulence_model = model;
        state.des.variant = variant;
        state.les.averaging_start_text = "0.2".into();
        state.controls.end_time_text = "0.5".into();
        state.controls.time_step_text = "5e-4".into();
        state.controls.write_interval_text = "0.1".into();
        state.controls.max_courant_text = "0.5".into();
        state
    }

    /// PHY-04: every base model and variant writes its LES-type model name and delta, keeps the
    /// RANS model's own fields, convects with LUST, and averages from the chosen time.
    #[test]
    fn test_phy_04_des_case_writes_the_rans_models_des_variant() {
        use crate::les::DesVariant;
        for (model, fields) in [
            (TurbulenceModel::SpalartAllmaras, vec!["0/nuTilda"]),
            (TurbulenceModel::KOmegaSst, vec!["0/k", "0/omega"]),
        ] {
            for variant in DesVariant::ALL {
                let dir = meshed_case_dir("phy04");
                let state = des_state(model, variant);
                assert!(state.all_errors(M).is_empty(), "{:?}", state.all_errors(M));
                write_case(&dir, &state, M).unwrap();
                let name = format!("{}{}", model.name(), variant.suffix());
                let transport = read(&dir, "constant/momentumTransport");
                assert!(transport.contains("simulationType LES;"), "{transport}");
                assert!(transport.contains(&format!("model {name};")), "{transport}");
                assert!(transport.contains(&format!("delta           {};", variant.delta())));
                assert!(read(&dir, "constant/turbulenceProperties")
                    .contains(&format!("LESModel {name};")));
                for field in &fields {
                    assert!(dir.join(field).is_file(), "{name}: {field}");
                }
                let schemes = read(&dir, "system/fvSchemes");
                assert!(
                    schemes.contains("div(phi,U) Gauss LUST grad(U);"),
                    "{schemes}"
                );
                assert!(read(&dir, "system/controlDict").contains("timeStart       0.2;"));
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }

    /// PHY-04: kEpsilon has no DES form, and a DES run needs the averaging start like LES; the
    /// grey-area warning shows once both lengths are typed and the cell is over a twentieth of
    /// the layer (a warning: the case still writes).
    #[test]
    fn test_phy_04_des_refuses_k_epsilon_and_warns_in_the_grey_area() {
        use crate::les::DesVariant;
        let mut state = des_state(TurbulenceModel::KEpsilon, DesVariant::Ddes);
        let errors = state.all_errors(M);
        let error = errors
            .iter()
            .find(|e| e.location == ErrorLocation::TurbulenceModel)
            .expect("kEpsilon is refused");
        assert!(error
            .message
            .contains("Choose SpalartAllmaras or kOmegaSST"));
        state.schemes.turbulence_model = TurbulenceModel::KOmegaSst;
        state.les.averaging_start_text.clear();
        assert!(state
            .all_errors(M)
            .iter()
            .any(|e| e.location == ErrorLocation::Field(FieldId::AveragingStart)));
        state.les.averaging_start_text = "0.2".into();
        // Neither typed, or only one: nothing to check.
        assert!(state.des_warnings().is_empty());
        state.des.separated_cell_size_text = "0.002".into();
        assert!(state.des_warnings().is_empty());
        state.des.shear_layer_thickness_text = "0.02".into();
        let warnings = state.des_warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("grey area"));
        assert!(state.all_errors(M).is_empty(), "a warning is not an error");
        state.des.separated_cell_size_text = "0.001".into();
        assert!(state.des_warnings().is_empty(), "1/20 exactly is fine");
        // A typed value must be a positive number.
        state.des.shear_layer_thickness_text = "-1".into();
        assert!(state
            .all_errors(M)
            .iter()
            .any(|e| e.location == ErrorLocation::Field(FieldId::ShearLayerThickness)));
    }

    /// PHY-10: a laminar transient incompressible case runs icoFoam (OpenFOAM 11:
    /// incompressibleFluid with laminar momentum transport): PISO, no turbulence model, no
    /// `nut` or turbulence fields, and no turbulence input asked for.
    #[test]
    fn test_phy_10_laminar_incompressible_case_has_no_turbulence() {
        let dir = meshed_case_dir("phy10-ico");
        let mut state = family_state(SolverFamily::TransientIncompressibleLaminar);
        // Laminar: the turbulence inputs are not asked for.
        state.turbulence_intensity_text.clear();
        state.turbulence_length_scale_text.clear();
        assert!(state.all_errors(M).is_empty(), "{:?}", state.all_errors(M));
        state.controls.end_time_text = "0.5".into();
        state.controls.time_step_text = "5e-3".into();
        state.controls.write_interval_text = "0.1".into();
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(
            top_level(&control, "application").as_deref(),
            Some("icoFoam")
        );
        assert_eq!(
            top_level(&control, "solver").as_deref(),
            Some("incompressibleFluid")
        );
        // icoFoam cannot adapt its step: every step is the user's, written on run time.
        assert_eq!(top_level(&control, "deltaT").as_deref(), Some("0.005"));
        assert_eq!(top_level(&control, "adjustTimeStep").as_deref(), Some("no"));
        assert_eq!(
            top_level(&control, "writeControl").as_deref(),
            Some("runTime")
        );
        let solution = read(&dir, "system/fvSolution");
        assert!(solution.contains("PISO\n{\n    nOuterCorrectors 1;\n    nCorrectors 2;"));
        assert!(solution.contains("pFinal"), "{solution}");
        assert!(!solution.contains("epsilon") && !solution.contains("nuTilda"));
        let schemes = read(&dir, "system/fvSchemes");
        assert!(!schemes.contains("div(phi,k)"), "{schemes}");
        for file in ["0/nut", "0/k", "0/epsilon", "0/omega", "0/nuTilda", "0/T"] {
            assert!(!dir.join(file).exists(), "{file}");
        }
        for object in ["momentumTransport", "turbulenceProperties"] {
            let text = read(&dir, &format!("constant/{object}"));
            assert!(text.contains("simulationType laminar;"), "{text}");
        }
        assert!(read(&dir, "0/U").contains("class       volVectorField"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-10: a hypersonic laminar case runs rhoCentralFoam (OpenFOAM 11: shockFluid): the
    /// Kurganov flux scheme with a van Leer reconstruction, explicit conserved fields, a perfect
    /// gas in internal energy, `T` but no `alphat`, `nut` or turbulence field.
    #[test]
    fn test_phy_10_density_based_case_is_rhocentralfoam() {
        let dir = meshed_case_dir("phy10-central");
        let mut state = family_state(SolverFamily::TransientDensityBasedLaminar);
        state.turbulence_intensity_text.clear();
        state.turbulence_length_scale_text.clear();
        state.controls.max_courant_text = "0.2".into();
        assert!(state.all_errors(M).is_empty(), "{:?}", state.all_errors(M));
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        for (key, want) in [
            ("application", "rhoCentralFoam"),
            ("solver", "shockFluid"),
            ("maxCo", "0.18"),
        ] {
            assert_eq!(top_level(&control, key).as_deref(), Some(want), "{key}");
        }
        let schemes = read(&dir, "system/fvSchemes");
        assert!(schemes.contains("fluxScheme Kurganov;"), "{schemes}");
        assert!(schemes.contains("reconstruct(U) vanLeerV;"));
        assert!(!schemes.contains("div(phi,U)"));
        let solution = read(&dir, "system/fvSolution");
        assert!(solution.contains("\"(rho|rhoU|rhoE)\""), "{solution}");
        assert!(!solution.contains("SIMPLE") && !solution.contains("pFinal"));
        let thermo = read(&dir, "constant/thermophysicalProperties");
        assert!(
            thermo.contains("energy          sensibleInternalEnergy;"),
            "{thermo}"
        );
        assert!(dir.join("0/T").is_file());
        for file in ["0/alphat", "0/nut", "0/k", "0/epsilon"] {
            assert!(!dir.join(file).exists(), "{file}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-10: a buoyant case runs buoyantPimpleFoam / fluid: `constant/g`, `p_rgh` with
    /// `fixedFluxPressure` walls and a `prghPressure` outlet, `p` calculated, the enthalpy
    /// solved (`heRhoThermo`), a fixed wall temperature when the user gives one.
    #[test]
    fn test_phy_10_buoyant_case_has_gravity_and_p_rgh() {
        let dir = meshed_case_dir("phy10-buoyant");
        let mut state = family_state(SolverFamily::TransientBuoyantRans);
        state.gravity_text = "0 0 -9.81".into();
        state.wall_temperature_text = "310".into();
        assert!(state.all_errors(M).is_empty(), "{:?}", state.all_errors(M));
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(
            top_level(&control, "application").as_deref(),
            Some("buoyantPimpleFoam")
        );
        assert_eq!(top_level(&control, "solver").as_deref(), Some("fluid"));
        assert!(read(&dir, "constant/g").contains("value (0 0 -9.81);"));
        assert!(read(&dir, "constant/pRef").contains("value 101325;"));
        let thermo = read(&dir, "constant/thermophysicalProperties");
        assert!(thermo.contains("heRhoThermo") && thermo.contains("sensibleEnthalpy"));
        assert!(thermo.contains("pRef 101325;"), "{thermo}");
        let p_rgh = read(&dir, "0/p_rgh");
        assert!(p_rgh.contains("type fixedFluxPressure;"), "{p_rgh}");
        assert!(p_rgh.contains("type prghPressure;"), "{p_rgh}");
        assert!(read(&dir, "0/p").contains("type calculated;"));
        assert!(read(&dir, "0/T").contains("type fixedValue;\n        value uniform 310;"));
        let solution = read(&dir, "system/fvSolution");
        assert!(
            solution.contains("p_rghFinal") && solution.contains("hFinal"),
            "{solution}"
        );
        assert!(solution.contains("momentumPredictor yes;"));
        assert!(read(&dir, "system/fvSchemes").contains("div(phi,h)"));
        // No gravity is refused with the fix.
        state.gravity_text = "0 0 0".into();
        let errors = state.all_errors(M);
        assert!(
            errors.iter().any(|e| e.message.contains("Gravity")),
            "{errors:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-10: a free-surface case runs interFoam / incompressibleVoF: water and air, water
    /// entering at an inlet, `p_rgh`, gravity, the interface Courant limit; no viscosity or
    /// turbulence input is asked for.
    #[test]
    fn test_phy_10_free_surface_case_is_interfoam() {
        let dir = meshed_case_dir("phy10-vof");
        let mut state = family_state(SolverFamily::TransientVofLaminar);
        state.turbulence_intensity_text.clear();
        state.turbulence_length_scale_text.clear();
        state.kinematic_viscosity_text.clear();
        assert!(state.all_errors(M).is_empty(), "{:?}", state.all_errors(M));
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        for (key, want) in [
            ("application", "interFoam"),
            ("solver", "incompressibleVoF"),
            ("maxAlphaCo", "0.8"),
        ] {
            assert_eq!(top_level(&control, key).as_deref(), Some(want), "{key}");
        }
        let transport = read(&dir, "constant/transportProperties");
        assert!(transport.contains("phases (water air);") && transport.contains("sigma 0.07;"));
        assert!(
            read(&dir, "constant/physicalProperties.water").contains("rho [1 -3 0 0 0 0 0] 1000;")
        );
        assert!(read(&dir, "constant/g").contains("value (0 -9.81 0);"));
        let alpha = read(&dir, "0/alpha.water");
        assert!(
            alpha.contains("type fixedValue;\n        value uniform 1;"),
            "{alpha}"
        );
        assert!(alpha.contains("type inletOutlet;"));
        assert!(read(&dir, "0/p_rgh").contains("type fixedFluxPressure;"));
        let solution = read(&dir, "system/fvSolution");
        assert!(solution.contains("\"alpha.water.*\"") && solution.contains("p_rghFinal"));
        assert!(read(&dir, "system/fvSchemes").contains("div(phi,alpha) Gauss vanLeer;"));
        for file in ["0/p", "0/nut", "0/k", "0/T"] {
            assert!(!dir.join(file).exists(), "{file}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-10: a reacting case runs reactingFoam / multicomponentFluid: premixed methane and
    /// air in at the inlet, hot nitrogen in the domain, one species file each, the one-step
    /// chemistry; no viscosity or turbulence input is asked for.
    #[test]
    fn test_phy_10_reacting_case_is_reactingfoam() {
        let dir = meshed_case_dir("phy10-reacting");
        let mut state = family_state(SolverFamily::TransientReactingLaminar);
        state.turbulence_intensity_text.clear();
        state.turbulence_length_scale_text.clear();
        state.kinematic_viscosity_text.clear();
        state.fuel_mass_fraction_text = "0.05".into();
        state.ignition_temperature_text = "1600".into();
        assert!(state.all_errors(M).is_empty(), "{:?}", state.all_errors(M));
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        for (key, want) in [
            ("application", "reactingFoam"),
            ("solver", "multicomponentFluid"),
        ] {
            assert_eq!(top_level(&control, key).as_deref(), Some(want), "{key}");
        }
        let thermo = read(&dir, "constant/thermophysicalProperties");
        assert!(
            thermo.contains("mixture         reactingMixture;"),
            "{thermo}"
        );
        assert_eq!(
            thermo.replace("thermophysicalProperties", "physicalProperties"),
            read(&dir, "constant/physicalProperties")
        );
        let reactions = read(&dir, "constant/reactions");
        assert!(reactions.contains("CH4 + 2O2 = CO2 + 2H2O"));
        assert!(read(&dir, "constant/thermo.compressibleGas").contains("molWeight       16.0428;"));
        assert!(read(&dir, "constant/combustionProperties").contains("combustionModel  laminar;"));
        // Fuel at 0.05, oxygen 0.233 of the air, nitrogen the rest, in a domain of hot nitrogen.
        assert!(read(&dir, "0/CH4").contains("type fixedValue;\n        value uniform 0.05;"));
        assert!(
            read(&dir, "0/O2").contains("value uniform 0.22135;"),
            "{}",
            read(&dir, "0/O2")
        );
        let n2 = read(&dir, "0/N2");
        assert!(
            n2.contains("internalField uniform 1;") && n2.contains("value uniform 0.72865"),
            "{n2}"
        );
        let t = read(&dir, "0/T");
        assert!(t.contains("internalField uniform 1600;"), "{t}");
        assert!(t.contains("value uniform 288.15;"), "{t}");
        assert!(read(&dir, "system/fvSolution").contains("Yi"));
        assert!(read(&dir, "system/fvSchemes").contains("div(phi,Yi_h)"));
        for file in ["0/nut", "0/k", "0/epsilon", "0/alpha.water"] {
            assert!(!dir.join(file).exists(), "{file}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-34: an imported mechanism replaces the built-in chemistry: its reactions and thermo
    /// files are written as given, one mass-fraction file per species, the fuel carries the
    /// fuel mass fraction and any other species starts at zero.
    #[test]
    fn test_adv_34_imported_chemistry_is_written_into_the_case() {
        let dir = meshed_case_dir("adv34-import");
        let mut state = family_state(SolverFamily::TransientReactingLaminar);
        state.turbulence_intensity_text.clear();
        state.turbulence_length_scale_text.clear();
        state.kinematic_viscosity_text.clear();
        state.fuel_mass_fraction_text = "0.028".into();
        let reactions = "species ( O2 H2 H2O OH N2 );\nreactions\n{\n    hydrogenReaction\n    {\n        type irreversibleArrheniusReaction;\n        reaction \"2H2 + O2 = 2H2O\";\n        A 1e10;\n        beta 0;\n        Ta 8000;\n    }\n}\n";
        let one = |n: &str| {
            format!("{n}\n{{\n    specie {{ molWeight 2; }}\n    thermodynamics {{ highCpCoeffs (1); lowCpCoeffs (1); }}\n}}\n")
        };
        let thermo: String = ["O2", "H2", "H2O", "OH", "N2"]
            .iter()
            .map(|n| one(n))
            .collect();
        state.imported_chemistry =
            Some(crate::chemistry_import::import_chemistry(reactions, &thermo).unwrap());
        assert_eq!(state.imported_chemistry.as_ref().unwrap().fuel, "H2");
        write_case(&dir, &state, M).unwrap();
        assert!(read(&dir, "constant/reactions").contains("hydrogenReaction"));
        assert!(!read(&dir, "constant/reactions").contains("methaneReaction"));
        assert!(read(&dir, "constant/thermo.compressibleGas").contains("molWeight 2;"));
        assert!(read(&dir, "0/H2").contains("type fixedValue;\n        value uniform 0.028;"));
        assert!(read(&dir, "0/OH").contains("value uniform 0;"));
        assert!(!dir.join("0/CH4").exists());
        assert!(read(&dir, "0/N2").contains("internalField uniform 1;"));
        // The project file keeps the mechanism.
        let json = serde_json::to_string(&state).unwrap();
        let back: WizardState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.imported_chemistry, state.imported_chemistry);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-10: the density-based and reacting families march with Euler in time whatever
    /// time scheme the user picks (a second-order scheme crashed rhoCentralFoam and made the
    /// reacting case's steps collapse to 1e-10 s on v2406).
    #[test]
    fn test_phy_10_explicit_and_reacting_families_always_write_euler() {
        for family in [
            SolverFamily::TransientDensityBasedLaminar,
            SolverFamily::TransientReactingLaminar,
            // interFoam has Euler and Crank-Nicolson only: backward is written as Euler.
            SolverFamily::TransientVofLaminar,
        ] {
            let dir = meshed_case_dir("phy10-euler");
            let mut state = family_state(family);
            state.turbulence_intensity_text.clear();
            state.turbulence_length_scale_text.clear();
            state.controls.time_scheme = TimeScheme::Backward;
            write_case(&dir, &state, M).unwrap();
            let schemes = read(&dir, "system/fvSchemes");
            assert!(schemes.contains("default Euler;"), "{family:?}: {schemes}");
            assert!(!schemes.contains("backward"), "{family:?}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// PHY-10: a transient incompressible case runs pimpleFoam / incompressibleFluid, marched
    /// with Euler to the user's end time, its time step adjusted to the Courant limit, writing
    /// every write interval of simulated time and keeping all of them; PIMPLE with final
    /// solvers, no relaxation, no steady SIMPLE loop.
    #[test]
    fn test_phy_10_transient_incompressible_case() {
        let dir = meshed_case_dir("phy10-pimple");
        let mut state = family_state(SolverFamily::TransientIncompressibleRans);
        state.controls.end_time_text = "0.5".into();
        state.controls.time_step_text = "2e-4".into();
        state.controls.max_courant_text = "0.8".into();
        state.controls.write_interval_text = "0.05".into();
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        for (key, want) in [
            ("application", "pimpleFoam"),
            ("solver", "incompressibleFluid"),
            ("endTime", "0.5"),
            ("deltaT", "0.00004"),
            ("adjustTimeStep", "yes"),
            ("maxCo", "0.64"),
            ("writeControl", "adjustableRunTime"),
            ("writeInterval", "0.05"),
            ("purgeWrite", "0"),
        ] {
            assert_eq!(top_level(&control, key).as_deref(), Some(want), "{key}");
        }
        let schemes = read(&dir, "system/fvSchemes");
        assert!(schemes.contains("default Euler;"));
        assert!(!schemes.contains("bounded"), "{schemes}");
        assert!(schemes.contains("div(phi,U) Gauss upwind;"));
        let solution = read(&dir, "system/fvSolution");
        assert!(solution.contains("PIMPLE\n{\n    nOuterCorrectors 1;\n    nCorrectors 2;"));
        assert!(!solution.contains("SIMPLE\n"), "{solution}");
        for f in ["p", "U", "k", "epsilon"] {
            assert!(
                solution.contains(&format!(
                    "    {f}Final\n    {{\n        ${f};\n        relTol 0;"
                )),
                "{f}"
            );
        }
        assert!(read(&dir, "constant/transportProperties").contains("nu [0 2 -1 0 0 0 0] "));
        assert!(!dir.join("0/T").exists());
        // Switching off the adjustable step writes fixed steps written on run time.
        state.controls.adjust_time_step = false;
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(top_level(&control, "adjustTimeStep").as_deref(), Some("no"));
        assert_eq!(
            top_level(&control, "writeControl").as_deref(),
            Some("runTime")
        );
        // Back to the steady family: simpleFoam with iteration steps again.
        state.solver_family = Some(SolverFamily::SteadyIncompressibleRans);
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(
            top_level(&control, "application").as_deref(),
            Some("simpleFoam")
        );
        assert_eq!(top_level(&control, "deltaT").as_deref(), Some("1"));
        assert_eq!(top_level(&control, "endTime").as_deref(), Some("1000"));
        assert_eq!(
            top_level(&control, "writeControl").as_deref(),
            Some("timeStep")
        );
        assert!(read(&dir, "system/fvSchemes").contains("default steadyState;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-10: a steady compressible case runs rhoSimpleFoam / fluid: air as a perfect gas whose
    /// viscosity keeps the user's kinematic viscosity at the freestream density, absolute p and
    /// T at the freestream state, alphat wall functions, energy in the residual and relaxation
    /// controls, and forces normalised by the freestream density relative to the freestream
    /// pressure.
    #[test]
    fn test_phy_10_steady_compressible_case() {
        let dir = meshed_case_dir("phy10-rhosimple");
        let state = family_state(SolverFamily::SteadyCompressibleRans);
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(
            top_level(&control, "application").as_deref(),
            Some("rhoSimpleFoam")
        );
        assert_eq!(top_level(&control, "solver").as_deref(), Some("fluid"));
        let rho = 101_325.0 / (8314.47 / crate::gas_properties::AIR_MOL_WEIGHT * 288.15);
        for object in ["thermophysicalProperties", "physicalProperties"] {
            let text = read(&dir, &format!("constant/{object}"));
            assert!(text.contains(&format!("object      {object};")));
            assert!(text.contains("type            hePsiThermo;"));
            assert!(text.contains("equationOfState perfectGas;"));
            let mu: f64 = text
                .lines()
                .find_map(|l| l.trim().strip_prefix("mu"))
                .unwrap()
                .trim()
                .trim_end_matches(';')
                .parse()
                .unwrap();
            assert!((mu / (1.5e-5 * rho) - 1.0).abs() < 1e-12, "{mu}");
        }
        let p = read(&dir, "0/p");
        assert!(p.contains("dimensions [1 -1 -2 0 0 0 0];"));
        assert_eq!(internal_value(&p), 101_325.0);
        assert_eq!(
            boundary_entry(&p, "outlet").unwrap(),
            "        type fixedValue;\n        value uniform 101325;"
        );
        let t = read(&dir, "0/T");
        assert_eq!(internal_value(&t), 288.15);
        assert_eq!(
            boundary_entry(&t, "walls").unwrap(),
            "        type zeroGradient;"
        );
        assert_eq!(
            boundary_entry(&t, "inlet").unwrap(),
            "        type fixedValue;\n        value uniform 288.15;"
        );
        assert!(boundary_entry(&read(&dir, "0/alphat"), "walls")
            .unwrap()
            .contains("compressible::alphatWallFunction"));
        assert_eq!(
            boundary_entry(&t, "frontAndBack").unwrap(),
            "        type empty;"
        );
        let schemes = read(&dir, "system/fvSchemes");
        assert!(schemes.contains("default steadyState;"));
        assert!(schemes.contains("div(phi,e) bounded Gauss upwind;"));
        assert!(schemes.contains("div(((rho*nuEff)*dev2(T(grad(U))))) Gauss linear;"));
        let solution = read(&dir, "system/fvSolution");
        assert!(solution.contains("        e 1e-5;"));
        assert!(solution.contains("        e 0.7;"));
        assert!(
            solution.contains("pMin 10132.5;") && solution.contains("pMax 202650;"),
            "{solution}"
        );
        assert!(
            solution.contains("pRefCell 0;\n    pRefValue 101325;"),
            "{solution}"
        );
        assert!(solution.contains("    e\n    {\n        solver smoothSolver;"));
        let coeffs = function_block(&control, "forceCoeffs1");
        let rho_inf: f64 = coeffs
            .lines()
            .find_map(|l| l.trim().strip_prefix("rhoInf"))
            .unwrap()
            .trim()
            .trim_end_matches(';')
            .parse()
            .unwrap();
        assert!((rho_inf / rho - 1.0).abs() < 1e-12);
        assert!(coeffs.contains("pRef            101325;"), "{coeffs}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-10: a transient compressible case runs rhoPimpleFoam / fluid, with the compressible
    /// files, PIMPLE with pressure limits and a final solver for the energy too.
    /// PHY-06: the time scheme the user picks is the `ddtSchemes default` of a transient case;
    /// a steady case ignores it.
    #[test]
    fn test_phy_06_time_scheme_is_written() {
        for (scheme, want) in [
            (TimeScheme::Euler, "default Euler;"),
            (TimeScheme::Backward, "default backward;"),
            (TimeScheme::CrankNicolson, "default CrankNicolson 0.9;"),
        ] {
            let dir = meshed_case_dir("phy06-ddt");
            let mut state = family_state(SolverFamily::TransientIncompressibleRans);
            state.controls.time_scheme = scheme;
            write_case(&dir, &state, M).unwrap();
            assert!(read(&dir, "system/fvSchemes").contains(want), "{scheme:?}");
        }
        let dir = meshed_case_dir("phy06-ddt-steady");
        let mut state = family_state(SolverFamily::SteadyIncompressibleRans);
        state.controls.time_scheme = TimeScheme::Backward;
        write_case(&dir, &state, M).unwrap();
        assert!(read(&dir, "system/fvSchemes").contains("default steadyState;"));
    }

    #[test]
    fn test_phy_10_transient_compressible_case() {
        let dir = meshed_case_dir("phy10-rhopimple");
        let state = family_state(SolverFamily::TransientCompressibleRans);
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(
            top_level(&control, "application").as_deref(),
            Some("rhoPimpleFoam")
        );
        assert_eq!(top_level(&control, "solver").as_deref(), Some("fluid"));
        assert_eq!(top_level(&control, "maxCo").as_deref(), Some("0.8"));
        let schemes = read(&dir, "system/fvSchemes");
        assert!(schemes.contains("default Euler;"));
        assert!(schemes.contains("div(phi,e) Gauss upwind;"));
        assert!(!schemes.contains("bounded"));
        let solution = read(&dir, "system/fvSolution");
        assert!(solution.contains("    eFinal\n"));
        assert!(solution.contains("solver diagonal;"));
        assert!(solution.contains("pMax 202650;"), "{solution}");
        assert!(dir.join("0/T").is_file() && dir.join("0/alphat").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-10: the new inputs are validated only for the families that use them, naming the
    /// problem and the fix; a total-pressure p is not offered for compressible p; a potential-flow
    /// start is refused for a compressible case.
    #[test]
    fn test_phy_10_family_inputs_are_validated() {
        let mut state = family_state(SolverFamily::TransientIncompressibleRans);
        state.controls.time_step_text = "2".into();
        state.controls.write_interval_text = "abc".into();
        let errors = state.all_errors(M);
        let ids: Vec<_> = errors.iter().map(|e| e.location.clone()).collect();
        assert_eq!(
            ids,
            vec![ErrorLocation::Field(FieldId::WriteInterval)],
            "{errors:?}"
        );
        state.controls.write_interval_text = "0.01".into();
        let errors = state.all_errors(M);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("longer than the end time"));
        // A steady family ignores the time controls.
        state.solver_family = Some(SolverFamily::SteadyIncompressibleRans);
        assert!(state.all_errors(M).is_empty());

        let mut state = family_state(SolverFamily::SteadyCompressibleRans);
        state.freestream_temperature_text.clear();
        state.freestream_pressure_text = "-5".into();
        let errors = state.all_errors(M);
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(errors[0]
            .message
            .starts_with("Freestream temperature is required."));
        assert!(errors[1].message.contains("must be greater than 0"));
        assert!(!BoundaryField::Pressure
            .valid_conditions(SolverFamily::SteadyCompressibleRans)
            .contains(&FieldCondition::TotalPressure));
        let mut state = family_state(SolverFamily::SteadyCompressibleRans);
        state.initial_condition = crate::initial_conditions::InitialCondition::PotentialFlow;
        let errors = state.all_errors(M);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].location, ErrorLocation::InitialConditions);
    }

    /// PHY-10: an application the user named themselves is kept when the case is rewritten;
    /// one ORION wrote follows the family.
    #[test]
    fn test_phy_10_user_application_is_kept() {
        let dir = meshed_case_dir("phy10-own-app");
        std::fs::write(
            dir.join("system/controlDict"),
            "application     myFoam;\nendTime         10;\n",
        )
        .unwrap();
        write_case(
            &dir,
            &family_state(SolverFamily::TransientIncompressibleRans),
            M,
        )
        .unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(
            top_level(&control, "application").as_deref(),
            Some("myFoam")
        );
        assert_eq!(
            top_level(&control, "solver").as_deref(),
            Some("incompressibleFluid")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn meshed_case_dir(label: &str) -> std::path::PathBuf {
        let dir = unique_dir(label);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "startFrom       latestTime;\nstopAt          endTime;\nendTime         1000;\n",
        )
        .unwrap();
        dir
    }

    fn read(dir: &Path, file: &str) -> String {
        std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    }

    /// The body of `boundaryField { <patch> { … } }` in a field file.
    fn boundary_entry(text: &str, patch: &str) -> Option<String> {
        let field = &text[text.find("boundaryField")?..];
        let start = field.find(&format!("\n    {patch}\n    {{\n"))?;
        let body = &field[start..];
        let open = body.find("{\n")? + 2;
        let close = body.find("\n    }\n")?;
        Some(body[open..close].to_string())
    }

    fn internal_value(text: &str) -> f64 {
        let line = text
            .lines()
            .find(|l| l.starts_with("internalField uniform "))
            .expect("internalField");
        line["internalField uniform ".len()..]
            .trim_end_matches(';')
            .parse()
            .expect("scalar internalField")
    }

    fn assert_close(actual: f64, expected: f64, what: &str) {
        assert!(
            ((actual - expected) / expected).abs() < 1e-9,
            "{what}: {actual} != {expected}"
        );
    }

    /// TOR-03-2PuprqL: Given a meshed case (controlDict present), When the wizard's values for a
    /// steady incompressible RANS case are written (what "Write case" does), Then the case directory
    /// has a valid controlDict, fvSchemes, fvSolution, and boundary-condition files for BOTH
    /// OpenFOAM v2406 and OpenFOAM 11, And nothing in them needs a manual edit: every field
    /// file has an entry for every mesh patch, wall functions on walls, the right dimensions
    /// and derived values; fvSolution has a solver and relaxation for p, U, and each
    /// turbulence field; fvSchemes has every div term simpleFoam evaluates. Checked for each
    /// turbulence model. (A real simpleFoam run on it is the nightly WSL2 validation gate.)
    #[test]
    fn test_tor_03_2puprql_written_case_is_complete_for_each_turbulence_model() {
        for model in TurbulenceModel::ALL {
            let dir = meshed_case_dir(model.name());
            let mut state = valid_state();
            state.schemes.turbulence_model = model;
            write_case(&dir, &state, M).expect("a fully valid state should write");

            let turbulence = model.transported_fields();
            let field_files: Vec<&str> = ["U", "p", "nut"]
                .into_iter()
                .chain(turbulence.iter().copied())
                .collect();

            // Every file exists and has balanced braces.
            let mut all_files: Vec<String> = [
                "system/controlDict",
                "system/fvSchemes",
                "system/fvSolution",
                "constant/transportProperties",
                "constant/turbulenceProperties",
                "constant/physicalProperties",
                "constant/momentumTransport",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            all_files.extend(field_files.iter().map(|f| format!("0/{f}")));
            for file in &all_files {
                let text = read(&dir, file);
                assert_eq!(
                    text.matches('{').count(),
                    text.matches('}').count(),
                    "{model:?} {file}: unbalanced braces"
                );
                assert!(!text.contains("$internalField"), "{file}");
            }

            // controlDict: original entries kept; both versions' solver selection added; a
            // forces function object for the wall patch.
            let control = read(&dir, "system/controlDict");
            assert!(control.contains("endTime         1000;"));
            assert!(control.contains("application     simpleFoam;"));
            assert!(control.contains("solver          incompressibleFluid;"));
            assert!(control.contains("walls_forces"));

            // fvSchemes: every div term simpleFoam evaluates for this model, plus wallDist.
            let schemes = read(&dir, "system/fvSchemes");
            let mut terms = vec![
                "div(phi,U) bounded Gauss upwind;".to_string(),
                "div((nuEff*dev2(T(grad(U))))) Gauss linear;".to_string(),
                "default steadyState;".to_string(),
                "method meshWave;".to_string(),
            ];
            terms.extend(
                turbulence
                    .iter()
                    .map(|f| format!("div(phi,{f}) bounded Gauss upwind;")),
            );
            for term in terms {
                assert!(schemes.contains(&term), "{model:?} fvSchemes lacks {term}");
            }

            // fvSolution: a solver (with smoother) for p, U, k, and the dissipation field;
            // relaxation for each; SIMPLE (v2406) and PIMPLE (OF11) loop controls.
            let solution = read(&dir, "system/fvSolution");
            let solvers = &solution[..solution.find("SIMPLE").unwrap()];
            for field in ["p", "U"].iter().chain(turbulence) {
                let at = solvers
                    .find(&format!("\n    {field}\n    {{\n"))
                    .unwrap_or_else(|| panic!("{model:?} fvSolution: no solver for {field}"));
                let block = &solvers[at..at + solvers[at..].find("\n    }\n").unwrap()];
                assert!(block.contains("solver "), "{field}");
                assert!(block.contains("smoother "), "{field}");
                assert!(block.contains("tolerance "), "{field}");
            }
            let relax = &solution[solution.find("relaxationFactors").unwrap()..];
            let mut entries = vec!["p 0.3;".to_string(), "U 0.7;".to_string()];
            entries.extend(turbulence.iter().map(|f| format!("{f} 0.7;")));
            for entry in &entries {
                assert!(relax.contains(entry), "{model:?} relaxation lacks {entry}");
            }
            assert!(solution.contains("\nSIMPLE\n{"));
            assert!(solution.contains("\nPIMPLE\n{"));
            assert!(solution.contains("pRefCell 0;"));

            // Viscosity and turbulence model, for both versions.
            for file in [
                "constant/transportProperties",
                "constant/physicalProperties",
            ] {
                assert!(
                    read(&dir, file).contains("nu [0 2 -1 0 0 0 0] 0.000015;"),
                    "{file}"
                );
            }
            assert!(
                read(&dir, "constant/transportProperties").contains("transportModel Newtonian;")
            );
            assert!(read(&dir, "constant/physicalProperties").contains("viscosityModel constant;"));
            assert!(read(&dir, "constant/turbulenceProperties")
                .contains(&format!("RASModel {};", model.name())));
            assert!(read(&dir, "constant/momentumTransport")
                .contains(&format!("model {};", model.name())));

            // Every field file: right dimensions, and an entry for every mesh patch.
            let expected_dims = |f: &str| match f {
                "U" => "[0 1 -1 0 0 0 0]",
                "p" => "[0 2 -2 0 0 0 0]",
                "k" => "[0 2 -2 0 0 0 0]",
                "nut" => "[0 2 -1 0 0 0 0]",
                "epsilon" => "[0 2 -3 0 0 0 0]",
                "omega" => "[0 0 -1 0 0 0 0]",
                "nuTilda" => "[0 2 -1 0 0 0 0]",
                _ => unreachable!(),
            };
            for f in field_files.iter().copied() {
                let text = read(&dir, &format!("0/{f}"));
                assert!(
                    text.contains(&format!("dimensions {};", expected_dims(f))),
                    "{model:?} 0/{f} dimensions"
                );
                for (patch, _, _) in MESH {
                    assert!(
                        boundary_entry(&text, patch).is_some(),
                        "{model:?} 0/{f} has no boundaryField entry for patch '{patch}'"
                    );
                }
                assert_eq!(
                    boundary_entry(&text, "frontAndBack").unwrap().trim(),
                    "type empty;",
                    "0/{f}"
                );
            }

            // Wall functions on the wall patch; the velocity BCs per role.
            let wall_type = |f: &str| {
                boundary_entry(&read(&dir, &format!("0/{f}")), "walls")
                    .unwrap()
                    .lines()
                    .next()
                    .unwrap()
                    .trim()
                    .to_string()
            };
            assert_eq!(wall_type("U"), "type noSlip;");
            if model == TurbulenceModel::SpalartAllmaras {
                // PHY-05: no k; nuTilda is 0 at the wall and nut follows Spalding's law.
                assert_eq!(wall_type("nut"), "type nutUSpaldingWallFunction;");
                assert_eq!(wall_type("nuTilda"), "type fixedValue;");
                assert!(!dir.join("0/k").exists(), "no k for Spalart-Allmaras");
            } else {
                assert_eq!(wall_type("k"), "type kqRWallFunction;");
                assert_eq!(wall_type("nut"), "type nutkWallFunction;");
                let diss = turbulence[1];
                assert_eq!(wall_type(diss), format!("type {diss}WallFunction;"));
            }
            let u = read(&dir, "0/U");
            assert!(boundary_entry(&u, "inlet")
                .unwrap()
                .contains("value uniform (20 0 0);"));
            assert!(boundary_entry(&u, "domain")
                .unwrap()
                .contains("type freestreamVelocity;"));
            assert!(boundary_entry(&read(&dir, "0/p"), "outlet")
                .unwrap()
                .contains("type fixedValue;"));

            // Derived inflow turbulence (U = 20 m/s, I = 5 %, L = 0.01 m, C_mu = 0.09).
            if model == TurbulenceModel::SpalartAllmaras {
                // PHY-05: nuTilda = 3 nu (nu = 1.5e-5).
                assert_close(internal_value(&read(&dir, "0/nuTilda")), 4.5e-5, "nuTilda");
                let _ = std::fs::remove_dir_all(&dir);
                continue;
            }
            let diss = turbulence[1];
            let k = 1.5 * (20.0_f64 * 0.05).powi(2);
            assert_close(internal_value(&read(&dir, "0/k")), k, "k");
            let expected_diss = match model {
                TurbulenceModel::KEpsilon => 0.09_f64.powf(0.75) * k.powf(1.5) / 0.01,
                TurbulenceModel::KOmegaSst => k.sqrt() / (0.09_f64.powf(0.25) * 0.01),
                TurbulenceModel::SpalartAllmaras => unreachable!("checked above"),
            };
            assert_close(
                internal_value(&read(&dir, &format!("0/{diss}"))),
                expected_diss,
                diss,
            );

            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// PHY-05: resolving the wall writes the low-Re wall conditions — k fixed at 1e-10, nut
    /// `nutLowReWallFunction` (omega keeps `omegaWallFunction`, nuTilda 0) — and k-epsilon,
    /// which cannot resolve the wall, is refused with the fix.
    #[test]
    fn test_phy_05_wall_treatment_resolve_the_wall() {
        let wall =
            |dir: &Path, f: &str| boundary_entry(&read(dir, &format!("0/{f}")), "walls").unwrap();
        for (model, expected) in [
            (
                TurbulenceModel::KOmegaSst,
                vec![
                    ("k", "type fixedValue;\n        value uniform 1e-10;"),
                    ("nut", "type nutLowReWallFunction;"),
                    ("omega", "type omegaWallFunction;"),
                ],
            ),
            (
                TurbulenceModel::SpalartAllmaras,
                vec![
                    ("nut", "type nutLowReWallFunction;"),
                    ("nuTilda", "type fixedValue;\n        value uniform 0;"),
                ],
            ),
        ] {
            let dir = meshed_case_dir(&format!("phy05-resolve-{}", model.name()));
            let mut state = valid_state();
            state.schemes.turbulence_model = model;
            state.wall_treatment = WallTreatment::ResolveWall;
            write_case(&dir, &state, M).unwrap();
            for (field, start) in expected {
                let entry = wall(&dir, field);
                assert!(
                    entry.trim_start().starts_with(start),
                    "{model:?} 0/{field}: {entry}"
                );
            }
            let _ = std::fs::remove_dir_all(&dir);
        }

        let mut state = valid_state();
        state.wall_treatment = WallTreatment::ResolveWall;
        let errors = state.all_errors(M);
        let error = errors
            .iter()
            .find(|e| e.location == ErrorLocation::WallTreatment)
            .expect("k-epsilon cannot resolve the wall");
        assert!(error.message.contains("Choose wall functions"));
        let dir = meshed_case_dir("phy05-resolve-ke");
        assert!(write_case(&dir, &state, M).is_err());
        let _ = std::fs::remove_dir_all(&dir);

        // Recorded and replayed through the change history.
        let mut replayed = valid_state();
        let value = state
            .history_field_values()
            .into_iter()
            .find(|(f, _)| f == crate::wizard_state::WALL_TREATMENT_FIELD)
            .unwrap()
            .1;
        assert_eq!(value, "Resolve the wall");
        assert_eq!(
            replayed.apply_history_field(crate::wizard_state::WALL_TREATMENT_FIELD, &value),
            Ok(true)
        );
        assert_eq!(replayed.wall_treatment, WallTreatment::ResolveWall);
    }

    /// PHY-05: a Spalart-Allmaras case passes the same pre-run check every run start makes
    /// (PHY-23): every field the model reads (U, p, nuTilda, nut) exists with an entry for every
    /// patch.
    #[test]
    fn test_phy_05_spalart_allmaras_case_passes_the_pre_run_check() {
        let dir = meshed_case_dir("phy05-sa");
        // The pre-run check reads the mesh's patches.
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        let mut boundary =
            String::from("FoamFile { class polyBoundaryMesh; object boundary; }\n5\n(\n");
        for (name, t, _) in MESH {
            boundary.push_str(&format!("    {name}\n    {{\n        type {t};\n        nFaces 1;\n        startFace 0;\n    }}\n"));
        }
        boundary.push_str(")\n");
        std::fs::write(dir.join("constant/polyMesh/boundary"), boundary).unwrap();
        let mut state = valid_state();
        state.schemes.turbulence_model = TurbulenceModel::SpalartAllmaras;
        write_case(&dir, &state, M).unwrap();
        let problems = crate::preflight::check_case(&dir);
        assert!(problems.is_empty(), "{problems:?}");
        // And the check does read nuTilda: without it, the case is refused.
        std::fs::remove_file(dir.join("0/nuTilda")).unwrap();
        let problems = crate::preflight::check_case(&dir);
        assert!(
            problems.iter().any(|p| p.message.contains("0/nuTilda")),
            "{problems:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Analytical check of the documented inflow-turbulence formulas (k = 1.5 (U I)^2,
    /// epsilon = C_mu^0.75 k^1.5 / L, omega = k^0.5 / (C_mu^0.25 L)), and the identity
    /// epsilon = C_mu k omega that ties them together, to 1e-9.
    #[test]
    fn test_inflow_turbulence_matches_analytical_values() {
        let t = inflow_turbulence(&PhysicalInputs {
            inlet_velocity_mps: 10.0,
            turbulence_intensity_percent: 2.0,
            turbulence_length_scale_m: 0.1,
            kinematic_viscosity_m2ps: 1e-5,
        });
        assert_close(t.k, 0.06, "k");
        assert_close(
            t.epsilon,
            0.09_f64.powf(0.75) * 0.06_f64.powf(1.5) / 0.1,
            "epsilon",
        );
        assert_close(t.epsilon, C_MU * t.k * t.omega, "epsilon = C_mu k omega");
    }

    /// PHY-22: every file Solve writes — the previewed ones and the edited controlDict, with
    /// force monitoring on and off, for each turbulence model — passes the raw editor's syntax
    /// check, so an unedited preview can always be saved.
    /// PHY-17: a potential-flow start writes what potentialFoam reads (the Phi solver inside
    /// `solvers`, the `potentialFlow` dictionary, the `div(div(phi,U))` scheme for -writep),
    /// every file still passing the syntax check; a uniform start writes none of it.
    #[test]
    fn test_phy_17_potential_flow_writes_what_potential_foam_reads() {
        use crate::initial_conditions::InitialCondition;
        let mut state = valid_state();
        let uniform = generated_files(&state, M).expect("valid");
        let text = |files: &[(&str, String)], path: &str| {
            files.iter().find(|(p, _)| *p == path).unwrap().1.clone()
        };
        assert!(!text(&uniform, "system/fvSolution").contains("Phi"));
        assert!(!text(&uniform, "system/fvSolution").contains("potentialFlow"));
        assert!(!text(&uniform, "system/fvSchemes").contains("div(div(phi,U))"));
        state.initial_condition = InitialCondition::PotentialFlow;
        let potential = generated_files(&state, M).expect("valid");
        let solution = text(&potential, "system/fvSolution");
        let solvers = &solution[..solution.find("SIMPLE").unwrap()];
        assert!(
            solvers.contains("    Phi\n    {\n        solver GAMG;"),
            "{solution}"
        );
        assert!(solution.contains("potentialFlow\n{\n    nNonOrthogonalCorrectors 3;\n}"));
        assert!(
            text(&potential, "system/fvSchemes").contains("    div(div(phi,U)) Gauss linear;\n}")
        );
        for (path, text) in &potential {
            if let Err(e) = crate::dict_syntax::check(text) {
                panic!("{path}: {e}");
            }
        }
        if let Ok(out) = std::env::var("ORION_DUMP_PHY17") {
            for (path, text) in &potential {
                let target = std::path::Path::new(&out).join(path);
                std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                std::fs::write(target, text).unwrap();
            }
        }
    }

    /// PHY-19: each linear-solver preset writes a valid fvSolution with its solvers for p, U
    /// and every turbulence field; Standard is the default.
    #[test]
    fn test_phy_19_linear_solver_presets_write_valid_fv_solution() {
        use crate::linear_solvers::LinearSolverPreset;
        assert_eq!(valid_state().linear_solvers, LinearSolverPreset::Standard);
        for preset in LinearSolverPreset::ALL {
            let mut state = valid_state();
            state.linear_solvers = preset;
            let files = generated_files(&state, M).expect("valid");
            let solution = &files
                .iter()
                .find(|(p, _)| *p == "system/fvSolution")
                .unwrap()
                .1;
            crate::dict_syntax::check(solution).expect("valid dictionary");
            assert!(solution.contains(
                &preset.solvers_text(state.schemes.turbulence_model.transported_fields())
            ));
            if let Ok(out) = std::env::var("ORION_DUMP_PHY19") {
                let target = std::path::Path::new(&out).join(preset.history_value());
                std::fs::create_dir_all(&target).unwrap();
                for (path, text) in &files {
                    if path.starts_with("system/") {
                        std::fs::write(target.join(path.trim_start_matches("system/")), text)
                            .unwrap();
                    }
                }
            }
        }
    }

    #[test]
    fn test_phy22_every_written_file_passes_the_syntax_check() {
        for model in TurbulenceModel::ALL {
            for forces in [false, true] {
                let dir = meshed_case_dir(&format!("phy22-{}-{forces}", model.name()));
                let mut state = valid_state();
                state.schemes.turbulence_model = model;
                if !forces {
                    state.force_monitoring = false;
                }
                let generated = generated_files(&state, M).expect("valid");
                write_case(&dir, &state, M).expect("valid");
                for (path, text) in &generated {
                    assert_eq!(&read(&dir, path), text, "{path} preview = written");
                }
                for path in generated
                    .iter()
                    .map(|(p, _)| *p)
                    .chain(["system/controlDict"])
                {
                    if let Err(e) = crate::dict_syntax::check(&read(&dir, path)) {
                        panic!("{path} ({}, forces {forces}): {e}", model.name());
                    }
                }
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }

    /// PHY-22: a saved raw edit replaces the generated file when the case is written; the
    /// other files stay generated.
    #[test]
    fn test_phy22_raw_edit_replaces_the_generated_file() {
        let dir = meshed_case_dir("phy22-override");
        let mut state = valid_state();
        let edited = "FoamFile\n{\n    object fvSchemes;\n}\nddtSchemes\n{\n    default steadyState;\n}\n// my edit\n";
        state
            .raw_overrides
            .insert("system/fvSchemes".to_string(), edited.to_string());
        write_case(&dir, &state, M).expect("valid");
        assert_eq!(read(&dir, "system/fvSchemes"), edited);
        assert!(read(&dir, "system/fvSolution").contains("SIMPLE"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-03-IKDRVS2: solving without changing the scheme defaults writes exactly the declared
    /// default strings.
    #[test]
    fn test_solve_without_changing_defaults_writes_declared_defaults() {
        let dir = meshed_case_dir("defaults");
        let state = valid_state();
        assert_eq!(state.schemes, Default::default());

        write_case(&dir, &state, M).expect("defaults should be valid");

        let fv_schemes = read(&dir, "system/fvSchemes");
        assert!(fv_schemes.contains(&state.schemes.div_scheme));
        assert!(fv_schemes.contains(&state.schemes.grad_scheme));
        assert!(fv_schemes.contains(&state.schemes.laplacian_scheme));
        assert!(read(&dir, "constant/turbulenceProperties")
            .contains(state.schemes.turbulence_model.name()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Validation failures — including a missing controlDict — mean nothing is written, never a
    /// partial case.
    #[test]
    fn test_write_case_rejects_invalid_state_and_writes_nothing() {
        let dir = meshed_case_dir("invalid");
        let mut state = valid_state();
        state.patch_roles[0].role = None;
        assert!(write_case(&dir, &state, M).is_err());
        assert!(!dir.join("system/fvSchemes").exists());
        assert!(!dir.join("0").exists());

        let empty = unique_dir("no-control-dict");
        let errors = write_case(&empty, &valid_state(), M).unwrap_err();
        assert_eq!(
            errors[0].message,
            "The case has no system/controlDict. Generate the mesh on the Mesh Workspace \
             first, then click Write case again."
        );
        assert!(!empty.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `name`'s block body in the written controlDict.
    fn function_block(control: &str, name: &str) -> String {
        let at = control
            .find(&format!("    {name}\n"))
            .unwrap_or_else(|| panic!("{name} missing from {control}"));
        let block = &control[at..];
        block[..block.find("\n    }\n").unwrap()].to_string()
    }

    /// TOR-04-PAzJ5Rl: the case write path itself adds `forceCoeffs1` over every Wall patch,
    /// with magUInf from the validated inlet velocity and lRef/Aref from the reference fields; a
    /// re-write with a new inlet velocity replaces it (one entry, the new value).
    #[test]
    fn test_write_case_adds_force_coeffs_from_wizard_inputs_and_rewrites_it() {
        let dir = meshed_case_dir("force-coeffs-write");
        let mut state = valid_state();
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        let block = function_block(&control, "forceCoeffs1");
        for line in [
            "type            forceCoeffs;",
            "patches         (walls);",
            "magUInf         20;",
            "lRef            0.5;",
            "Aref            0.25;",
            "liftDir         (0 0 1);",
            "dragDir         (1 0 0);",
            "pitchAxis       (0 1 0);",
            "CofR            (0 0 0);",
            "writeInterval   1;",
        ] {
            assert!(block.contains(line), "{line} missing from {block}");
        }

        state.inlet_velocity_text = "35".to_string();
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(control.matches("forceCoeffs1").count(), 1, "{control}");
        assert!(control.contains("magUInf         35;"));
        assert!(!control.contains("magUInf         20;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-03-N4s1gMg: with monitoring on, a missing reference area blocks the write (no silent
    /// default) and names the field and the project's unit.
    #[test]
    fn test_missing_reference_area_blocks_write() {
        let dir = meshed_case_dir("no-aref");
        let mut state = valid_state();
        state.reference_area_text.clear();
        let errors = write_case(&dir, &state, M).unwrap_err();
        assert!(errors.iter().any(|e| e.location
            == ErrorLocation::Field(crate::wizard_state::FieldId::ReferenceArea)
            && e.message == "Reference area is required. Enter a value in m^2."));
        assert!(!dir.join("0").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A millimetre project's wizard: moment centre (250, 0, 50) mm, lRef 1000 mm,
    /// Aref 200000 mm², density 1.225, drag (2, 0, 0), lift (0, 0, 1), U 20 m/s.
    fn mm_state() -> WizardState {
        WizardState {
            moment_centre_text: ["250".into(), "0".into(), "50".into()],
            reference_length_text: "1000".to_string(),
            reference_area_text: "200000".to_string(),
            drag_direction_text: "(2, 0, 0)".to_string(),
            force_axes_typed: true,
            ..valid_state()
        }
    }

    const MM: Option<LengthUnit> = Some(LengthUnit::Millimetre);

    /// TOR-03-U7VCOFp: with force and moment monitoring off, the written controlDict contains no
    /// forces function object and no forceCoeffs function object — including ones an earlier
    /// Solve (monitoring on) wrote — while other function objects are kept, and none of the
    /// monitoring inputs is required.
    #[test]
    fn test_tor_03_u7vcofp_monitoring_off_writes_no_forces_objects_and_removes_old_ones() {
        let dir = meshed_case_dir("monitoring-off");
        write_case(&dir, &valid_state(), M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert!(control.contains("walls_forces") && control.contains("forceCoeffs1"));
        // Another writer's function object must survive.
        std::fs::write(
            dir.join("system/controlDict"),
            crate::functions_block::insert_or_append_functions_entry(
                control,
                "    residuals1\n    {\n        type solverInfo;\n    }\n",
            ),
        )
        .unwrap();

        let off = WizardState {
            force_monitoring: false,
            moment_centre_text: Default::default(),
            freestream_density_text: String::new(),
            reference_length_text: String::new(),
            reference_area_text: String::new(),
            drag_direction_text: String::new(),
            lift_direction_text: String::new(),
            ..valid_state()
        };
        assert!(off.all_errors(M).is_empty(), "{:?}", off.all_errors(M));
        write_case(&dir, &off, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert!(!control.contains("type            forces;"), "{control}");
        assert!(
            !control.contains("type            forceCoeffs;"),
            "{control}"
        );
        assert!(!control.contains("walls_forces"), "{control}");
        assert!(!control.contains("forceCoeffs1"), "{control}");
        assert!(
            control.contains("residuals1"),
            "other function objects kept: {control}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-03-vR41Xtr: a millimetre project's moment centre (250, 0, 50) mm is written as the
    /// centre of rotation `CofR (0.25 0 0.05)` in both the "walls" forces function object and
    /// the forceCoeffs function object.
    #[test]
    fn test_tor_03_vr41xtr_mm_moment_centre_written_as_metres() {
        let dir = meshed_case_dir("cofr-mm");
        write_case(&dir, &mm_state(), MM).unwrap();
        let control = read(&dir, "system/controlDict");
        for name in ["walls_forces", "forceCoeffs1"] {
            assert!(
                function_block(&control, name).contains("CofR            (0.25 0 0.05);"),
                "{name}: {control}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-03-M4puXO2: in a millimetre project, reference length 1000 mm and area 200000 mm²
    /// are written as `lRef 1` and `Aref 0.2`, and `magUInf` is the inlet speed (20 m/s).
    #[test]
    fn test_tor_03_m4puxo2_lref_aref_si_and_maguinf_inlet_speed() {
        let dir = meshed_case_dir("lref-mm");
        write_case(&dir, &mm_state(), MM).unwrap();
        let block = function_block(&read(&dir, "system/controlDict"), "forceCoeffs1");
        for line in [
            "lRef            1;",
            "Aref            0.2;",
            "magUInf         20;",
        ] {
            assert!(block.contains(line), "{line} missing from {block}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-03-CalFuzr: a steady incompressible case's forces and forceCoeffs function objects
    /// each carry "rho rhoInf;" and the user's "rhoInf 1.225;".
    #[test]
    fn test_tor_03_calfuzr_rho_rhoinf_written() {
        let dir = meshed_case_dir("rho");
        write_case(&dir, &valid_state(), M).unwrap();
        let control = read(&dir, "system/controlDict");
        for name in ["walls_forces", "forceCoeffs1"] {
            let block = function_block(&control, name);
            assert!(block.contains("rho             rhoInf;"), "{name}: {block}");
            assert!(block.contains("rhoInf          1.225;"), "{name}: {block}");
            assert!(
                block.contains(crate::forces_function_object::DENSITY_MARKER),
                "{name}: {block}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PRJ-09: the project's reference pressure is written as `pRef` (Pa) in every forces and
    /// forceCoeffs block; blank writes 0, and a changed value is rewritten at the next Solve.
    #[test]
    fn test_prj_09_reference_pressure_written_as_pref() {
        let dir = meshed_case_dir("pref");
        let mut state = valid_state();
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        for name in ["walls_forces", "forceCoeffs1"] {
            assert!(
                function_block(&control, name).contains("pRef            0;"),
                "{name}: {control}"
            );
        }
        state.reference_pressure_text = "101325".to_string();
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        for name in ["walls_forces", "forceCoeffs1"] {
            let block = function_block(&control, name);
            assert!(block.contains("pRef            101325;"), "{name}: {block}");
            assert_eq!(block.matches("pRef").count(), 1, "{name}: {block}");
        }
        state.reference_pressure_text = "abc".to_string();
        let errors = write_case(&dir, &state, M).unwrap_err();
        assert!(errors.iter().any(|e| e.location
            == ErrorLocation::Field(FieldId::ReferencePressure)
            && e.message.contains("Enter a value in Pa")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-21: Solve writes each picked function object (probe points converted to metres) and
    /// removes it once unpicked; a bad probe point or surface sampling with no Wall patch is a
    /// named error and nothing is written.
    #[test]
    fn test_phy_21_write_case_writes_and_removes_function_objects() {
        use crate::function_objects as fo;
        let dir = meshed_case_dir("fo");
        let mut state = mm_state();
        state.function_objects = crate::wizard_state::FunctionObjectChoices {
            probes: true,
            probe_locations_text: "(250, 0, 50)".to_string(),
            residuals: true,
            field_average: true,
            surface_sampling: true,
            field_min_max: true,
            surface_averages: true,
        };
        write_case(&dir, &state, MM).unwrap();
        let control = read(&dir, "system/controlDict");
        for name in [
            fo::PROBES_ENTRY,
            fo::RESIDUALS_ENTRY,
            fo::FIELD_AVERAGE_ENTRY,
            fo::SURFACES_ENTRY,
            fo::FIELD_MIN_MAX_ENTRY,
        ] {
            assert!(function_block(&control, name).contains(fo::OWNER_MARKER));
        }
        // MON-06: one surfaceFieldValue entry per Inlet/Outlet patch, owned like the others.
        let averages: Vec<String> = crate::functions_block::functions_entry_names(&control)
            .into_iter()
            .filter(|n| n.starts_with(fo::SURFACE_AVERAGE_PREFIX))
            .collect();
        assert!(!averages.is_empty(), "{control}");
        for name in &averages {
            let block = function_block(&control, name);
            assert!(block.contains(fo::OWNER_MARKER) && block.contains("surfaceFieldValue"));
        }
        assert!(function_block(&control, fo::PROBES_ENTRY).contains("(0.25 0 0.05)"));
        assert!(function_block(&control, fo::RESIDUALS_ENTRY).contains("fields          (p U k "));
        assert!(control.contains("forceCoeffs1"), "forces kept: {control}");

        state.function_objects.probe_locations_text = "(1, 2)".to_string();
        let errors = write_case(&dir, &state, MM).unwrap_err();
        assert!(errors.iter().any(
            |e| e.location == ErrorLocation::Field(FieldId::ProbeLocations)
                && e.message.contains("is not three numbers")
        ));

        state.function_objects = Default::default();
        write_case(&dir, &state, MM).unwrap();
        let control = read(&dir, "system/controlDict");
        assert!(!control.contains(fo::OWNER_MARKER), "{control}");
        assert!(control.contains("forceCoeffs1"), "{control}");

        state.function_objects.surface_sampling = true;
        for p in &mut state.patch_roles {
            if p.role == Some(PatchRole::Wall) {
                p.role = Some(PatchRole::Outlet);
            }
        }
        state.force_monitoring = false;
        let errors = write_case(&dir, &state, MM).unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.location == ErrorLocation::FunctionObjects));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PRJ-09.1: a changed reference area changes the force coefficient at the next run. With
    /// the values written to `forceCoeffs1`, Cd = Fd / (0.5 rho U^2 Aref) computed by hand from
    /// the written `rhoInf`, `magUInf` and `Aref` halves when the area doubles, within 0.01 %.
    #[test]
    fn test_prj_09_1_reference_area_change_scales_the_coefficient() {
        let dir = meshed_case_dir("aref-change");
        let mut state = valid_state();
        let number = |block: &str, key: &str| -> f64 {
            block
                .lines()
                .find_map(|l| l.trim().strip_prefix(key))
                .and_then(|v| v.trim().trim_end_matches(';').trim().parse().ok())
                .unwrap_or_else(|| panic!("{key} missing from {block}"))
        };
        let drag_force_n = 12.5;
        let cd = |dir: &std::path::Path| {
            let block = function_block(&read(dir, "system/controlDict"), "forceCoeffs1");
            let (rho, u, a) = (
                number(&block, "rhoInf "),
                number(&block, "magUInf "),
                number(&block, "Aref "),
            );
            drag_force_n / (0.5 * rho * u * u * a)
        };
        write_case(&dir, &state, M).unwrap();
        let before = cd(&dir);
        state.reference_area_text = "0.5".to_string();
        write_case(&dir, &state, M).unwrap();
        let after = cd(&dir);
        // valid_state: rho 1.225, U 20 m/s, Aref 0.25 then 0.5 m².
        let expected = |a: f64| drag_force_n / (0.5 * 1.225 * 20.0 * 20.0 * a);
        assert!(
            ((before - expected(0.25)) / expected(0.25)).abs() < 1e-4,
            "{before}"
        );
        assert!(
            ((after - expected(0.5)) / expected(0.5)).abs() < 1e-4,
            "{after}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-03-PgMEjaV (#63): drag (2, 0, 0) and lift (0, 0, 1) are written as unit vectors
    /// `dragDir (1 0 0)`, `liftDir (0 0 1)`, with `pitchAxis (0 1 0)` = lift × drag — the axis
    /// OpenFOAM v2406 derives itself, so v2406 and OpenFOAM 11 report the same pitching moment.
    #[test]
    fn test_tor_03_pgmejav_unit_directions_and_derived_pitch() {
        let dir = meshed_case_dir("axes");
        write_case(&dir, &mm_state(), MM).unwrap();
        let block = function_block(&read(&dir, "system/controlDict"), "forceCoeffs1");
        for line in [
            "dragDir         (1 0 0);",
            "liftDir         (0 0 1);",
            "pitchAxis       (0 1 0);",
        ] {
            assert!(block.contains(line), "{line} missing from {block}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-05-V23A6L9: the force output is written to at least 12 significant digits — the
    /// per-object `writePrecision` (v2406) and the controlDict top level (OpenFOAM 11), keeping a
    /// larger existing value and replacing a smaller one.
    #[test]
    fn test_tor_05_v23a6l9_write_precision_at_least_12() {
        let dir = meshed_case_dir("precision");
        write_case(&dir, &valid_state(), M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(
            control.matches("writePrecision  12;").count(),
            3,
            "{control}"
        );
        assert!(control.contains(&format!("writePrecision  12; {PRECISION_MARKER}unset)\n")));
        // Re-writing keeps one marked line (idempotent).
        write_case(&dir, &valid_state(), M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(control.matches(PRECISION_MARKER).count(), 1, "{control}");
        // Monitoring off restores the previous (here: unset) value.
        let off = WizardState {
            force_monitoring: false,
            ..valid_state()
        };
        write_case(&dir, &off, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert!(!control.contains("writePrecision"), "{control}");

        let raised =
            set_top_level_minimum("writePrecision 6;\nfunctions\n{\n}\n", "writePrecision", 12);
        assert_eq!(
            raised,
            format!("writePrecision  12; {PRECISION_MARKER}6)\nfunctions\n{{\n}}\n")
        );
        assert_eq!(
            restore_write_precision(&raised),
            "writePrecision  6;\nfunctions\n{\n}\n"
        );
        assert_eq!(
            set_top_level_minimum("writePrecision 16;\n", "writePrecision", 12),
            "writePrecision 16;\n"
        );
        assert_eq!(
            restore_write_precision("writePrecision 16;\n"),
            "writePrecision 16;\n",
            "an unmarked (user) value is kept"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-03-U7VCOFp: switching monitoring off removes only the force function objects
    /// ORION wrote; a user's own `myprobe_forces` survives.
    #[test]
    fn test_monitoring_off_keeps_user_written_forces_object() {
        let dir = meshed_case_dir("user-forces");
        write_case(&dir, &valid_state(), M).unwrap();
        let control = read(&dir, "system/controlDict");
        std::fs::write(
            dir.join("system/controlDict"),
            crate::functions_block::insert_or_append_functions_entry(
                control,
                "    myprobe_forces\n    {\n        type forces;\n        patches (walls);\n    }\n",
            ),
        )
        .unwrap();
        let off = WizardState {
            force_monitoring: false,
            ..valid_state()
        };
        write_case(&dir, &off, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert!(control.contains("myprobe_forces"), "{control}");
        assert!(!control.contains("walls_forces"), "{control}");
        assert!(!control.contains("forceCoeffs1"), "{control}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #97: a `<patch>_forces` entry ORION wrote for a patch that has since left the
    /// mesh (so it is in no `patch_roles` row) is still removed when monitoring is switched off —
    /// it is recognised by the ORION marker comment inside its block. A user's own
    /// `<name>_forces` entry (no marker) for a patch not in the mesh is kept.
    #[test]
    fn test_issue_97_monitoring_off_removes_orphaned_patch_forces() {
        let dir = meshed_case_dir("orphan-forces");
        write_case(&dir, &valid_state(), M).unwrap();
        let refs = valid_state().force_references(M).unwrap().unwrap();
        let control = read(&dir, "system/controlDict");
        let control = crate::functions_block::insert_or_append_functions_entry(
            control,
            &crate::forces_function_object::forces_function_object_text(
                &["oldwing".to_string()],
                &refs,
            ),
        );
        let control = crate::functions_block::insert_or_append_functions_entry(
            control,
            "    gone_forces\n    {\n        type forces;\n        patches (gone);\n    }\n",
        );
        std::fs::write(dir.join("system/controlDict"), control).unwrap();
        let off = WizardState {
            force_monitoring: false,
            ..valid_state()
        };
        write_case(&dir, &off, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert!(!control.contains("oldwing_forces"), "{control}");
        assert!(!control.contains("walls_forces"), "{control}");
        assert!(
            !control.contains(crate::forces_function_object::DENSITY_MARKER),
            "{control}"
        );
        assert!(
            control.contains("gone_forces"),
            "user entry kept: {control}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #97 (review of PR #105): entries are tracked by name, in every form ORION has
    /// written — a pre-Epic-KkBQccl entry (no marker at all) and a KkBQccl entry (density
    /// marker, no owner marker) for patches no longer in the mesh are removed; a user's copy of
    /// a ORION block saved under a new name is kept.
    #[test]
    fn test_issue_97_entries_tracked_by_name_in_every_written_form() {
        let dir = meshed_case_dir("tracked-by-name");
        write_case(&dir, &valid_state(), M).unwrap();
        let control = read(&dir, "system/controlDict");
        // The block written before Epic KkBQccl, verbatim from that template.
        let pre_marker = "    oldwall_forces\n    {\n        type            forces;\n        libs            (\"libforces.so\");\n        patches         (oldwall);\n        rho             rhoInf;\n        rhoInf          1;\n        CofR            (0.1 0 -2.5e-3);\n        writeControl    writeTime;\n        writeInterval   1;\n    }\n";
        // A KkBQccl block (density marker, no owner marker).
        let refs = valid_state().force_references(M).unwrap().unwrap();
        let kkbqccl =
            crate::forces_function_object::forces_function_object_text(&["fin".to_string()], &refs)
                .lines()
                .filter(|l| !l.contains(crate::forces_function_object::OWNER_MARKER.trim()))
                .map(|l| format!("{l}\n"))
                .collect::<String>();
        // The user's renamed copy of the current ORION block for `walls`.
        let copy = crate::forces_function_object::forces_function_object_text(
            &["walls".to_string()],
            &refs,
        )
        .replacen("walls_forces\n", "mycopy_forces\n", 1);
        assert!(copy.contains("mycopy_forces\n") && copy.contains("as walls_forces"));
        let mut control = control;
        for entry in [pre_marker, &kkbqccl, &copy] {
            control = crate::functions_block::insert_or_append_functions_entry(control, entry);
        }
        std::fs::write(dir.join("system/controlDict"), control).unwrap();
        let off = WizardState {
            force_monitoring: false,
            ..valid_state()
        };
        write_case(&dir, &off, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert!(!control.contains("oldwall_forces"), "{control}");
        assert!(!control.contains("fin_forces"), "{control}");
        assert!(!control.contains("\n    walls_forces\n"), "{control}");
        assert!(
            control.contains("mycopy_forces"),
            "user's copy kept: {control}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #108: a block with an owner marker is decided by that marker alone — a user's copy
    /// of the `walls` block renamed `fin_forces` and pointed at `patches (fin)` still says it
    /// was written as `walls_forces`, so it is the user's, though the density marker and its own
    /// patch would match the KkBQccl rule; switching monitoring off keeps it.
    #[test]
    fn test_issue_108_owner_marker_decides_alone() {
        use crate::forces_function_object::{forces_function_object_text, is_orion_forces_entry};
        let refs = valid_state().force_references(M).unwrap().unwrap();
        let ours = forces_function_object_text(&["walls".to_string()], &refs);
        let copy = ours
            .replacen("    walls_forces\n", "    fin_forces\n", 1)
            .replace("patches         (walls);", "patches         (fin);");
        let body = |text: &str| text[text.find('{').unwrap()..].trim_end().to_string();
        assert!(
            copy.contains("as walls_forces") && copy.contains("(fin);"),
            "{copy}"
        );
        assert!(is_orion_forces_entry("walls_forces", &body(&ours)));
        assert!(!is_orion_forces_entry("fin_forces", &body(&copy)));

        let dir = meshed_case_dir("owner-precedence");
        write_case(&dir, &valid_state(), M).unwrap();
        let control = crate::functions_block::insert_or_append_functions_entry(
            read(&dir, "system/controlDict"),
            &copy,
        );
        std::fs::write(dir.join("system/controlDict"), control).unwrap();
        let off = WizardState {
            force_monitoring: false,
            ..valid_state()
        };
        write_case(&dir, &off, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert!(
            control.contains("\n    fin_forces\n"),
            "user's copy kept: {control}"
        );
        assert!(!control.contains("\n    walls_forces\n"), "{control}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #108: a recorded `$` value is restored only when it is a single word — a
    /// hand-corrupted `(was: $a junk)` is not written back; `$prec` and `$:sub.prec` still are.
    #[test]
    fn test_issue_108_dollar_value_restored_only_as_a_single_word() {
        for was in ["$a junk", "$a\tjunk", "$ prec", "$"] {
            let line = format!("writePrecision  12; {PRECISION_MARKER}{was})\n");
            assert_eq!(
                restore_write_precision(&line),
                "writePrecision  12;\n",
                "was = {was:?}"
            );
        }
        for was in ["$prec", "$:sub.prec", "${prec}"] {
            let line = format!("writePrecision  12; {PRECISION_MARKER}{was})\n");
            assert_eq!(
                restore_write_precision(&line),
                format!("writePrecision  {was};\n"),
                "was = {was:?}"
            );
        }
    }

    /// Issue #108: other entries after `writePrecision …;` on the same line (e.g.
    /// `writeFormat ascii;`) are moved to their own line when the value is raised — never left
    /// behind the marker's `//`, where OpenFOAM would not read them — and stay there, with the
    /// user's comment, after the restore.
    #[test]
    fn test_issue_108_entries_after_write_precision_stay_entries() {
        let original = "writePrecision 6; writeFormat ascii; // two on a line\nfunctions\n{\n}\n";
        let raised = set_top_level_minimum(original, "writePrecision", 12);
        let mut lines = raised.lines();
        assert_eq!(
            lines.next(),
            Some(format!("writePrecision  12; {PRECISION_MARKER}6)").as_str())
        );
        assert_eq!(lines.next(), Some("writeFormat ascii; // two on a line"));
        assert_eq!(set_top_level_minimum(&raised, "writePrecision", 12), raised);
        assert_eq!(
            restore_write_precision(&raised),
            "writePrecision  6;\nwriteFormat ascii; // two on a line\nfunctions\n{\n}\n"
        );
        // A lone trailing comment still stays on the line, as before.
        let commented = set_top_level_minimum("writePrecision 6; // mine\n", "writePrecision", 12);
        assert_eq!(
            commented,
            format!("writePrecision  12; {PRECISION_MARKER}6) // mine\n")
        );
    }

    /// PR #127 review: a `;` inside quotes does not end the value — `writePrecision #calc
    /// "a; b";` is raised with the whole `#calc` recorded and restored exactly, and a comment
    /// after it stays a comment.
    #[test]
    fn test_pr127_quoted_semicolon_stays_in_the_value() {
        let original = "writePrecision #calc \"6; 7\"; // pick one\nfunctions\n{\n}\n";
        let raised = set_top_level_minimum(original, "writePrecision", 12);
        assert_eq!(
            raised.lines().next(),
            Some(
                format!("writePrecision  12; {PRECISION_MARKER}#calc \"6; 7\") // pick one")
                    .as_str()
            ),
            "{raised}"
        );
        assert_eq!(
            restore_write_precision(&raised),
            "writePrecision  #calc \"6; 7\"; // pick one\nfunctions\n{\n}\n"
        );
        // A `;` outside the quotes still ends the entry.
        assert_eq!(
            split_top_level_line(
                "writePrecision #calc \"6\"; writeFormat ascii;",
                "writePrecision"
            ),
            ("#calc \"6\"", "writeFormat ascii;")
        );
    }

    /// PR #127 review: when the entries moved off the line are themselves `writePrecision 8;`,
    /// the first raise leaves that second (later, so OpenFOAM's) entry unmarked on its own line;
    /// a second raise raises and marks it too — never a third line — and the restore gives both
    /// values back on their own lines.
    #[test]
    fn test_pr127_moved_write_precision_on_a_second_raise() {
        let original = "writePrecision 6; writePrecision 8;\n";
        let once = set_top_level_minimum(original, "writePrecision", 12);
        assert_eq!(
            once,
            format!("writePrecision  12; {PRECISION_MARKER}6)\nwritePrecision 8;\n")
        );
        let twice = set_top_level_minimum(&once, "writePrecision", 12);
        assert_eq!(
            twice,
            format!(
                "writePrecision  12; {PRECISION_MARKER}6)\nwritePrecision  12; {PRECISION_MARKER}8)\n"
            )
        );
        assert_eq!(set_top_level_minimum(&twice, "writePrecision", 12), twice);
        assert_eq!(
            restore_write_precision(&twice),
            "writePrecision  6;\nwritePrecision  8;\n"
        );
    }

    /// Issue #97 (review): `is_orion_forces_entry` accepts the pre-KkBQccl template only
    /// exactly — an edited one (an extra entry, another density, another patch) is the user's.
    #[test]
    fn test_issue_97_pre_marker_template_matched_exactly() {
        use crate::forces_function_object::is_orion_forces_entry;
        let body = |patch: &str, rho: &str, extra: &str| {
            format!("{{\n    type forces;\n    libs (\"libforces.so\");\n    patches ({patch});\n    rho rhoInf;\n    rhoInf {rho};\n    CofR (0 0 0);\n{extra}    writeControl writeTime;\n    writeInterval 1;\n}}")
        };
        assert!(is_orion_forces_entry("wing_forces", &body("wing", "1", "")));
        assert!(!is_orion_forces_entry(
            "wing_forces",
            &body("tail", "1", "")
        ));
        assert!(!is_orion_forces_entry(
            "wing_forces",
            &body("wing", "1.225", "")
        ));
        assert!(!is_orion_forces_entry(
            "wing_forces",
            &body("wing", "1", "    log true;\n")
        ));
        assert!(!is_orion_forces_entry("wing_probe", &body("wing", "1", "")));
    }

    /// Issue #97 (review): a value that is not an integer — a `$macro` or `#calc` expression,
    /// even one holding `)` or `%` — is raised and recorded, and restored exactly; a trailing
    /// comment is kept.
    #[test]
    fn test_issue_97_macro_and_calc_values_round_trip() {
        for (value, comment) in [
            ("$prec", ""),
            ("#calc \"$prec + 2\"", "// two more"),
            ("#calc \"max(6, $p) % 7\"", ""),
        ] {
            let original = if comment.is_empty() {
                format!("prec 6;\nwritePrecision {value};\nfunctions\n{{\n}}\n")
            } else {
                format!("prec 6;\nwritePrecision {value}; {comment}\nfunctions\n{{\n}}\n")
            };
            let raised = set_top_level_minimum(&original, "writePrecision", 12);
            let line = raised.lines().nth(1).unwrap();
            assert!(line.starts_with("writePrecision  12; "), "{line}");
            assert!(line.ends_with(comment), "{line}");
            // The only `)` on the raised line closes the marker: the value's own are encoded.
            assert_eq!(line.matches(')').count(), 1, "{line}");
            let restored = restore_write_precision(&raised);
            let want = if comment.is_empty() {
                format!("prec 6;\nwritePrecision  {value};\nfunctions\n{{\n}}\n")
            } else {
                format!("prec 6;\nwritePrecision  {value}; {comment}\nfunctions\n{{\n}}\n")
            };
            assert_eq!(restored, want, "value = {value}");
        }
    }

    /// Issue #97 (review): a multi-line `/* …` comment opened after the value stays a comment
    /// while monitoring is on — the marker goes inside it, never before it — and the restore
    /// gives back the user's lines.
    #[test]
    fn test_issue_97_multi_line_block_comment_kept_valid() {
        let original = "writePrecision 6; /* digits for\n   the field files */\nfunctions\n{\n}\n";
        let raised = set_top_level_minimum(original, "writePrecision", 12);
        let first = raised.lines().next().unwrap();
        let open = first.find("/*").unwrap();
        let marker = first.find(PRECISION_MARKER).unwrap();
        assert!(open < marker, "{first}");
        assert!(
            first.starts_with("writePrecision  12; /* digits for"),
            "{first}"
        );
        assert!(
            raised.contains("\n   the field files */\nfunctions"),
            "{raised}"
        );
        // Idempotent, then restored.
        assert_eq!(set_top_level_minimum(&raised, "writePrecision", 12), raised);
        assert_eq!(
            restore_write_precision(&raised),
            "writePrecision  6; /* digits for\n   the field files */\nfunctions\n{\n}\n"
        );
    }

    /// Issue #97 (review): monitoring on → off → on → off through `write_case` keeps exactly one
    /// marked line while on, restores the user's value and comment each time it is switched off,
    /// and leaves no force function object behind.
    #[test]
    fn test_issue_97_on_off_on_cycle() {
        let dir = meshed_case_dir("on-off-on");
        let path = dir.join("system/controlDict");
        let user = std::fs::read_to_string(&path).unwrap() + "writePrecision 7; // mine\n";
        std::fs::write(&path, &user).unwrap();
        let off = WizardState {
            force_monitoring: false,
            ..valid_state()
        };
        for _ in 0..2 {
            write_case(&dir, &valid_state(), M).unwrap();
            let on = read(&dir, "system/controlDict");
            assert_eq!(on.matches(PRECISION_MARKER).count(), 1, "{on}");
            assert!(
                on.contains(&format!(
                    "writePrecision  12; {PRECISION_MARKER}7) // mine\n"
                )),
                "{on}"
            );
            assert_eq!(on.matches("\n    walls_forces\n").count(), 1, "{on}");
            write_case(&dir, &off, M).unwrap();
            let control = read(&dir, "system/controlDict");
            assert!(
                control.contains("writePrecision  7; // mine\n"),
                "{control}"
            );
            assert!(!control.contains("ORION"), "{control}");
            assert!(!control.contains("_forces"), "{control}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #97: the old `writePrecision` is restored only while the marked line still holds the
    /// value ORION wrote; a value the user has since edited is theirs and is kept (the
    /// marker is dropped so it is never restored later).
    #[test]
    fn test_issue_97_restore_skips_user_edited_precision() {
        let edited = format!("writePrecision  8; {PRECISION_MARKER}6)\n");
        assert_eq!(restore_write_precision(&edited), "writePrecision  8;\n");
        let edited_unset = format!("writePrecision  14; {PRECISION_MARKER}unset)\n");
        assert_eq!(
            restore_write_precision(&edited_unset),
            "writePrecision  14;\n"
        );
        // Still the value ORION wrote: restored.
        let ours = format!("writePrecision  12; {PRECISION_MARKER}6)\n");
        assert_eq!(restore_write_precision(&ours), "writePrecision  6;\n");
    }

    /// Issue #97: the recorded previous value is restored only when it is an integer; a
    /// corrupted `(was: …)` is never copied into the dictionary — the raised value is kept and
    /// the marker dropped.
    #[test]
    fn test_issue_97_corrupted_marker_is_not_restored() {
        for was in ["6; startTime 0", "abc", "-3", "6 7", "1e3"] {
            let line = format!("writePrecision  12; {PRECISION_MARKER}{was})\n");
            assert_eq!(
                restore_write_precision(&line),
                "writePrecision  12;\n",
                "was = {was:?}"
            );
        }
    }

    /// Issue #97: a trailing comment on the user's original `writePrecision` line survives the
    /// raise and the restore.
    #[test]
    fn test_issue_97_trailing_comment_kept_through_raise_and_restore() {
        let original = "writePrecision 6; // field output digits\nfunctions\n{\n}\n";
        let raised = set_top_level_minimum(original, "writePrecision", 12);
        assert!(raised.contains("// field output digits"), "{raised}");
        assert!(
            raised.contains(&format!("{PRECISION_MARKER}6)")),
            "{raised}"
        );
        assert_eq!(
            restore_write_precision(&raised),
            "writePrecision  6; // field output digits\nfunctions\n{\n}\n"
        );
        // A block comment, and a user edit with the comment still there.
        let block = "writePrecision 6; /* was six */\n";
        let raised = set_top_level_minimum(block, "writePrecision", 12);
        assert_eq!(
            restore_write_precision(&raised),
            "writePrecision  6; /* was six */\n"
        );
        let edited = raised.replacen("12;", "9;", 1);
        assert_eq!(
            restore_write_precision(&edited),
            "writePrecision  9; /* was six */\n"
        );
    }

    /// A re-Solve with a changed moment centre rewrites every force function object (before Epic
    /// KkBQccl an existing `<patch>_forces` block was skipped, keeping the stale centre).
    #[test]
    fn test_resolve_rewrites_changed_moment_centre_everywhere() {
        let dir = meshed_case_dir("resolve-centre");
        write_case(&dir, &valid_state(), M).unwrap();
        let moved = WizardState {
            moment_centre_text: ["0.25".into(), "0".into(), "0.05".into()],
            ..valid_state()
        };
        write_case(&dir, &moved, M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(control.matches("CofR            (0.25 0 0.05);").count(), 2);
        assert!(!control.contains("CofR            (0 0 0);"), "{control}");
        assert_eq!(control.matches("\n    walls_forces\n").count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writing twice adds the controlDict solver-selection entries only once.
    #[test]
    fn test_rewriting_case_does_not_duplicate_control_dict_entries() {
        let dir = meshed_case_dir("rewrite");
        write_case(&dir, &valid_state(), M).unwrap();
        write_case(&dir, &valid_state(), M).unwrap();
        let control = read(&dir, "system/controlDict");
        assert_eq!(control.matches("application ").count(), 1);
        assert_eq!(control.matches("solver ").count(), 1);
        assert_eq!(control.matches("\n    walls_forces\n").count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-beIdTso / TOR-04-RGQuJRC: the written `decomposeParDict` names exactly the given
    /// core count.
    /// The `(x, y, z)` of the `key (x y z);` line in `block`.
    fn vector_of(block: &str, key: &str) -> [f64; 3] {
        let line = block
            .lines()
            .find(|l| l.trim_start().starts_with(key))
            .unwrap_or_else(|| panic!("{key} missing from {block}"));
        let inner = &line[line.find('(').unwrap() + 1..line.find(')').unwrap()];
        let v: Vec<f64> = inner
            .split_whitespace()
            .map(|c| c.parse().unwrap())
            .collect();
        [v[0], v[1], v[2]]
    }

    fn assert_vec_close(got: [f64; 3], want: [f64; 3]) {
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-6, "got {got:?}, want {want:?}");
        }
    }

    /// PHY-26: with "Force axes follow the inflow" on, alpha 30 writes the hand-calculated wind
    /// axes into forceCoeffs (cos 30 = 0.8660254, sin 30 = 0.5): dragDir (0.866025 0 0.5),
    /// liftDir (-0.5 0 0.866025), pitchAxis (0 1 0) = lift x drag, and 0/U is along dragDir; the
    /// typed directions are ignored. With the option off the typed directions are written.
    #[test]
    fn test_phy_26_force_axes_follow_alpha_in_the_written_case() {
        let dir = meshed_case_dir("phy26");
        let mut state = valid_state();
        state.force_axes_typed = false;
        state.drag_direction_text = "(0, 1, 0)".into();
        state.lift_direction_text = "(0, 0, 1)".into();
        state.controls.angle_of_attack_text = "30".into();
        write_case(&dir, &state, M).expect("valid state writes");
        let control = read(&dir, "system/controlDict");
        let block = function_block(&control, "forceCoeffs1");
        assert_vec_close(vector_of(&block, "dragDir"), [0.866_025, 0.0, 0.5]);
        assert_vec_close(vector_of(&block, "liftDir"), [-0.5, 0.0, 0.866_025]);
        assert_vec_close(vector_of(&block, "pitchAxis"), [0.0, 1.0, 0.0]);
        assert!(!block.contains("-0 "), "no negative zero: {block}");
        let u = read(&dir, "0/U");
        let inlet = boundary_entry(&u, "inlet").expect("inlet entry");
        let at = inlet.find("uniform (").unwrap();
        let v = vector_of(&inlet[at..], "uniform");
        assert_vec_close(v, [20.0 * 0.866_025_4, 0.0, 10.0]);

        // Off: the typed directions are used exactly.
        state.force_axes_typed = true;
        state.drag_direction_text = "(1, 0, 0)".into();
        write_case(&dir, &state, M).unwrap();
        let control = read(&dir, "system/controlDict");
        let block = function_block(&control, "forceCoeffs1");
        assert_vec_close(vector_of(&block, "dragDir"), [1.0, 0.0, 0.0]);
        assert_vec_close(vector_of(&block, "liftDir"), [0.0, 0.0, 1.0]);
        assert_vec_close(vector_of(&block, "pitchAxis"), [0.0, 1.0, 0.0]);
    }

    /// PHY-26: a saved wizard state from before the option has no entry and loads with the
    /// option off (typed directions kept); a new state has it on; the toggle replays from the
    /// change history.
    #[test]
    fn test_phy_26_old_saved_state_loads_with_the_option_off() {
        assert!(WizardState::default().force_axes_follow_inflow());
        let mut json = serde_json::to_value(valid_state()).unwrap();
        json.as_object_mut().unwrap().remove("force_axes_typed");
        let old: WizardState = serde_json::from_value(json).unwrap();
        assert!(!old.force_axes_follow_inflow());
        let mut state = WizardState::default();
        assert_eq!(
            state.apply_history_field(crate::wizard_state::FORCE_AXES_FOLLOW_FIELD, "Off"),
            Ok(true)
        );
        assert!(!state.force_axes_follow_inflow());
        assert!(state.history_field_values().contains(&(
            crate::wizard_state::FORCE_AXES_FOLLOW_FIELD.to_string(),
            "Off".to_string()
        )));
    }

    /// PHY-16.1: alpha 5 and beta 2 degrees give inlet velocity components within 1e-6
    /// relative error of the hand calculation U·(cos α cos β, sin β, sin α cos β), written into
    /// 0/U for the inlet's fixedValue and the freestream patch.
    #[test]
    fn test_phy_16_angle_of_attack_and_sideslip_give_hand_calculated_components() {
        let dir = meshed_case_dir("phy16");
        let mut state = valid_state();
        state.controls.angle_of_attack_text = "5".into();
        state.controls.sideslip_text = "2".into();
        write_case(&dir, &state, M).expect("valid state writes");
        // Hand calculation, U = 20 m/s: cos 5° = 0.9961946981, sin 5° = 0.0871557427,
        // cos 2° = 0.9993908270, sin 2° = 0.0348994967.
        let hand = [
            20.0 * 0.996_194_698_1 * 0.999_390_827_0,
            20.0 * 0.034_899_496_7,
            20.0 * 0.087_155_742_7 * 0.999_390_827_0,
        ];
        let u = read(&dir, "0/U");
        let inlet = boundary_entry(&u, "inlet").expect("inlet entry");
        let start = inlet.find("uniform (").expect("vector value") + "uniform (".len();
        let end = start + inlet[start..].find(')').unwrap();
        let written: Vec<f64> = inlet[start..end]
            .split_whitespace()
            .map(|c| c.parse().unwrap())
            .collect();
        assert_eq!(written.len(), 3);
        for (w, h) in written.iter().zip(hand) {
            assert!(((w - h) / h).abs() < 1e-6, "written {w}, hand {h}");
        }
        let freestream = boundary_entry(&u, "domain").expect("freestream entry");
        assert!(freestream.contains(&inlet[start - "uniform (".len()..=end]));
        // Zero angles keep the exact axis-aligned vector.
        let mut zero = valid_state();
        zero.controls.angle_of_attack_text = "0".into();
        zero.controls.sideslip_text = "0".into();
        write_case(&dir, &zero, M).unwrap();
        assert!(read(&dir, "0/U").contains("internalField uniform (20 0 0);"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// PHY-16: the flow direction is a unit vector for any angle pair.
    #[test]
    fn test_phy_16_flow_direction_is_unit_length() {
        for (a, b) in [(0.0, 0.0), (5.0, 2.0), (-30.0, 45.0), (89.0, -89.0)] {
            let d = flow_direction(a, b);
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-12, "({a}, {b}) -> {len}");
        }
    }

    /// PHY-07.1: the residual targets and relaxation factors in fvSolution are exactly the
    /// values entered; SIMPLEC writes `consistent yes;`; the iteration count is the end time.
    #[test]
    fn test_phy_07_fv_solution_holds_exactly_the_entered_controls() {
        let dir = meshed_case_dir("phy07");
        let mut state = valid_state();
        state.controls.iterations_text = "2500".into();
        state.controls.residual_p_text = "2e-5".into();
        state.controls.residual_u_text = "3.5e-6".into();
        state.controls.residual_turbulence_text = "0.0001".into();
        state.controls.relaxation_p_text = "0.25".into();
        state.controls.relaxation_u_text = "0.8".into();
        state.controls.relaxation_turbulence_text = "0.65".into();
        state.controls.simplec = true;
        write_case(&dir, &state, M).expect("valid state writes");
        let fv = read(&dir, "system/fvSolution");
        let entry = |key: &str, value: f64| {
            fv.lines()
                .filter_map(|l| l.trim().strip_prefix(&format!("{key} ")))
                .filter_map(|v| v.trim_end_matches(';').parse::<f64>().ok())
                .any(|v| v == value)
        };
        assert!(entry("p", 2e-5), "{fv}");
        assert!(entry("U", 3.5e-6), "{fv}");
        assert!(entry("k", 1e-4), "{fv}");
        assert!(entry("epsilon", 1e-4) || entry("omega", 1e-4), "{fv}");
        assert!(entry("p", 0.25), "{fv}");
        assert!(entry("U", 0.8), "{fv}");
        assert!(entry("k", 0.65), "{fv}");
        assert_eq!(
            fv.matches("consistent yes;").count(),
            2,
            "SIMPLE and PIMPLE"
        );
        let control = read(&dir, "system/controlDict");
        assert!(control.contains("endTime         2500;"), "{control}");
        assert_eq!(
            control.lines().filter(|l| l.starts_with("endTime")).count(),
            1
        );
        assert!(control.contains("deltaT          1;"));
        assert!(control.contains("runTimeModifiable true;"), "{control}");
        // REL-12: 2500 iterations write every 100 and keep the newest 5.
        assert!(control.contains("writeControl    timeStep;"), "{control}");
        assert!(control.contains("writeInterval   100;"), "{control}");
        assert!(control.contains("purgeWrite      5;"), "{control}");
        assert_eq!(
            control
                .lines()
                .filter(|l| l.starts_with("writeInterval"))
                .count(),
            1
        );

        state.controls.simplec = false;
        write_case(&dir, &state, M).unwrap();
        assert!(!read(&dir, "system/fvSolution").contains("consistent"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// PHY-23: the case Solve writes, for each turbulence model, passes the pre-run check —
    /// and removing one patch's condition from it fails, naming that patch and field.
    #[test]
    fn test_phy_23_written_case_passes_the_pre_run_check() {
        for model in crate::wizard_state::TurbulenceModel::ALL {
            let dir = meshed_case_dir(&format!("phy23-{}", model.name()));
            let mut state = valid_state();
            state.schemes.turbulence_model = model;
            write_case(&dir, &state, M).expect("valid state writes");
            // The mesh's own patch list, as blockMesh/snappyHexMesh write it.
            let list: String = MESH
                .iter()
                .map(|(name, kind, _)| {
                    format!("    {name}\n    {{\n        type {kind};\n    }}\n")
                })
                .collect();
            std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
            std::fs::write(
                dir.join("constant/polyMesh/boundary"),
                format!(
                    "FoamFile {{ object boundary; }}\n{}\n(\n{list})\n",
                    MESH.len()
                ),
            )
            .unwrap();
            let problems = crate::preflight::check_case(&dir);
            assert_eq!(problems, [], "{model:?}");
            let p = read(&dir, "0/p");
            let start = p.find("    outlet").expect("outlet entry");
            let end = start + p[start..].find('}').unwrap() + 1;
            std::fs::write(dir.join("0/p"), format!("{}{}", &p[..start], &p[end..])).unwrap();
            let problems = crate::preflight::check_case(&dir);
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert_eq!(problems[0].patch.as_deref(), Some("outlet"));
            assert_eq!(problems[0].field.as_deref(), Some("p"));
            std::fs::remove_dir_all(&dir).ok();
        }
    }

    /// REL-12.1: a run killed at any iteration restarts from a written time at most one write
    /// interval back, and the interval is never more than 100 iterations or a twentieth of
    /// the run.
    #[test]
    fn test_rel_12_restart_loses_at_most_one_write_interval() {
        for iterations in [1, 10, 61, 200, 997, 1000, 1234, 2000, 2500, 100_000] {
            let policy = RestartWritePolicy::for_iterations(iterations);
            assert!(policy.write_interval >= 1);
            assert!(policy.write_interval <= RestartWritePolicy::MAX_WRITE_INTERVAL);
            assert!(policy.write_interval <= iterations.max(20) / 20);
            assert_eq!(policy.purge_write, 5);
            // The final iteration is always a written time.
            assert!(
                iterations.is_multiple_of(policy.write_interval),
                "{iterations}"
            );
            for killed_at in 0..=iterations.min(5000) {
                let latest = policy.latest_written(killed_at);
                assert!(latest <= killed_at);
                assert!(
                    killed_at - latest < policy.write_interval,
                    "{iterations} {killed_at}"
                );
            }
        }
        assert_eq!(RestartWritePolicy::for_iterations(1000).write_interval, 50);
        // 61 iterations: a twentieth is 3, which does not divide 61; 1 does.
        assert_eq!(RestartWritePolicy::for_iterations(61).write_interval, 1);
        // 1234 = 2 x 617: a twentieth is 61, lowered to 2.
        assert_eq!(RestartWritePolicy::for_iterations(1234).write_interval, 2);
        assert_eq!(RestartWritePolicy::for_iterations(2500).write_interval, 100);
        assert_eq!(RestartWritePolicy::for_iterations(1500).write_interval, 75);
    }

    /// PHY-07 / PHY-16: an out-of-range control blocks the write and names the field and fix.
    #[test]
    fn test_phy_07_invalid_controls_block_the_write() {
        type Breaker = fn(&mut WizardState);
        let cases: [(Breaker, FieldId, &str); 5] = [
            (
                |s| s.controls.iterations_text = "0".into(),
                FieldId::Iterations,
                "whole number",
            ),
            (
                |s| s.controls.residual_p_text = "1".into(),
                FieldId::ResidualTargetP,
                "less than 1",
            ),
            (
                |s| s.controls.relaxation_u_text = "1.2".into(),
                FieldId::RelaxationU,
                "at most 1",
            ),
            (
                |s| s.controls.angle_of_attack_text = "95".into(),
                FieldId::AngleOfAttack,
                "between",
            ),
            (
                |s| s.controls.sideslip_text = "abc".into(),
                FieldId::Sideslip,
                "must be a number",
            ),
        ];
        for (break_it, id, text) in cases {
            let dir = meshed_case_dir("phy07-invalid");
            let mut state = valid_state();
            break_it(&mut state);
            let errors = write_case(&dir, &state, M).expect_err("invalid control");
            let error = errors
                .iter()
                .find(|e| e.location == ErrorLocation::Field(id))
                .unwrap_or_else(|| panic!("{id:?} not reported: {errors:?}"));
            assert!(error.message.contains(text), "{}", error.message);
            assert!(
                error.message.contains("Enter"),
                "names the fix: {}",
                error.message
            );
            assert!(!dir.join("system/fvSolution").exists());
            std::fs::remove_dir_all(&dir).ok();
        }
    }

    /// A project file saved before PHY-07 / PHY-16 (no `controls`) loads with the values the
    /// writer used to hard-code.
    #[test]
    fn test_phy_07_old_project_files_get_the_previous_hard_coded_controls() {
        let mut changed = valid_state();
        changed.controls.iterations_text = "5".into();
        let mut json = serde_json::to_value(&changed).unwrap();
        json.as_object_mut().unwrap().remove("controls");
        let state: WizardState = serde_json::from_value(json).unwrap();
        assert_eq!(
            state.controls,
            crate::wizard_state::SolverControls::default()
        );
        let d = crate::wizard_state::SolverControls::default();
        assert_eq!(
            (
                d.iterations_text.as_str(),
                d.residual_p_text.as_str(),
                d.relaxation_p_text.as_str()
            ),
            ("1000", "1e-4", "0.3")
        );
    }

    #[test]
    fn test_run_05_factors_multiply_to_the_core_count_and_stay_even() {
        assert_eq!(decomposition_factors(1), [1, 1, 1]);
        assert_eq!(decomposition_factors(4), [2, 2, 1]);
        assert_eq!(decomposition_factors(7), [7, 1, 1]);
        assert_eq!(decomposition_factors(8), [2, 2, 2]);
        assert_eq!(decomposition_factors(12), [3, 2, 2]);
        for n in 1..=256u32 {
            let [x, y, z] = decomposition_factors(n);
            assert_eq!(x * y * z, n, "{n}");
            assert!(x >= y && y >= z, "{n}: {x} {y} {z}");
        }
    }

    #[test]
    fn test_run_05_each_method_writes_its_keyword_and_coeffs() {
        let scotch = decompose_par_dict_text_with(4, DecompositionMethod::Scotch);
        assert!(scotch.contains("method          scotch;"));
        assert!(!scotch.contains("Coeffs"));
        let simple = decompose_par_dict_text_with(4, DecompositionMethod::Simple);
        assert!(simple.contains("method          simple;"));
        assert!(simple.contains("simpleCoeffs\n{\n    n       (2 2 1);\n}"));
        let hier = decompose_par_dict_text_with(6, DecompositionMethod::Hierarchical);
        assert!(hier.contains("method          hierarchical;"));
        assert!(hier.contains("n       (3 2 1);"));
        assert!(hier.contains("order   xyz;"));
        for method in DecompositionMethod::ALL {
            let text = decompose_par_dict_text_with(8, method);
            crate::dict_syntax::check(&text).expect("valid OpenFOAM syntax");
        }
    }

    #[test]
    fn test_run_05_the_case_keeps_its_method_when_the_core_count_changes() {
        let dir = unique_dir("decompose-method");
        assert_eq!(read_decomposition_method(&dir), None);
        write_decompose_par_dict_with(&dir, 2, DecompositionMethod::Hierarchical).unwrap();
        assert_eq!(
            read_decomposition_method(&dir),
            Some(DecompositionMethod::Hierarchical)
        );
        write_decompose_par_dict(&dir, 4).unwrap();
        let text = std::fs::read_to_string(dir.join("system/decomposeParDict")).unwrap();
        assert!(text.contains("numberOfSubdomains 4;"));
        assert!(text.contains("hierarchicalCoeffs"));
        assert!(text.contains("(2 2 1)"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_write_decompose_par_dict_names_core_count() {
        let dir = unique_dir("decompose");
        write_decompose_par_dict(&dir, 4).expect("should write");
        let text = std::fs::read_to_string(dir.join("system/decomposeParDict")).unwrap();
        assert!(text.contains("numberOfSubdomains 4;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn force_coeffs_config(patches: Vec<&str>) -> ForceCoeffsConfig {
        ForceCoeffsConfig {
            patches: patches.into_iter().map(|s| s.to_string()).collect(),
            lift_dir: [0.0, 0.0, 1.0],
            drag_dir: [1.0, 0.0, 0.0],
            pitch_axis: [0.0, 1.0, 0.0],
            mag_u_inf: 50.0,
            rho_inf: 1.225,
            l_ref: 1.0,
            a_ref: 1.0,
            cof_r: [0.0, 0.0, 0.0],
            p_ref: 0.0,
        }
    }

    /// TOR-04-PAzJ5Rl: the appended function object names every configured patch and leaves the
    /// controlDict that `meshing::case_writer` wrote intact ahead of it.
    #[test]
    fn test_append_force_coeffs_function_object_names_patches() {
        let dir = unique_dir("force-coeffs");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom latestTime;\n").unwrap();

        append_force_coeffs_function_object(&dir, &force_coeffs_config(vec!["wing", "fuselage"]))
            .expect("should append");

        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(
            text.contains("startFrom latestTime;"),
            "original content kept"
        );
        assert!(text.contains("forceCoeffs1"));
        assert!(text.contains("(wing fuselage)"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A `functions {}` block another epic's own writer already created (e.g. a `forces`
    /// function object) is merged into — `forceCoeffs1` lands inside the SAME block, not a
    /// second sibling `functions {}` block OpenFOAM would never read.
    #[test]
    fn test_append_force_coeffs_merges_into_an_existing_functions_block() {
        let dir = unique_dir("force-coeffs-merge");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "startFrom latestTime;\n\nfunctions\n{\n    wing_forces\n    {\n        type forces;\n    }\n}\n",
        )
        .unwrap();

        append_force_coeffs_function_object(&dir, &force_coeffs_config(vec!["wing"]))
            .expect("should append");

        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert_eq!(
            text.matches("functions").count(),
            1,
            "exactly one functions block, not two: {text}"
        );
        assert!(text.contains("wing_forces"), "earlier entry kept");
        assert!(text.contains("forceCoeffs1"), "new entry merged in");
        // Both entries fall inside the same single pair of braces.
        let functions_at = text.find("functions").unwrap();
        let open_brace = text[functions_at..].find('{').unwrap() + functions_at;
        let wing_forces_at = text.find("wing_forces").unwrap();
        let force_coeffs_at = text.find("forceCoeffs1").unwrap();
        assert!(wing_forces_at > open_brace && force_coeffs_at > open_brace);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Whichever of the two controlDict function-object writers (`forces_function_object` from
    /// Epic QS1WSmb, `append_force_coeffs_function_object` from this epic) runs first, the other
    /// must merge into the same `functions {}` block rather than appending a second one — tested
    /// in both orders.
    #[test]
    fn test_forces_and_force_coeffs_writers_share_one_functions_block_either_order() {
        for forces_first in [true, false] {
            let dir = unique_dir(if forces_first {
                "dual-order-forces-first"
            } else {
                "dual-order-coeffs-first"
            });
            std::fs::create_dir_all(dir.join("system")).unwrap();
            std::fs::write(dir.join("system/controlDict"), "startFrom latestTime;\n").unwrap();

            let write_forces = |dir: &std::path::Path| {
                let refs = valid_state().force_references(M).unwrap().unwrap();
                crate::forces_function_object::write_forces_function_objects(
                    dir,
                    &["wing".to_string()],
                    &refs,
                )
                .expect("forces writer should succeed");
            };
            let write_force_coeffs = |dir: &std::path::Path| {
                append_force_coeffs_function_object(dir, &force_coeffs_config(vec!["wing"]))
                    .expect("forceCoeffs writer should succeed");
            };

            if forces_first {
                write_forces(&dir);
                write_force_coeffs(&dir);
            } else {
                write_force_coeffs(&dir);
                write_forces(&dir);
            }

            let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
            assert_eq!(
                text.matches("functions").count(),
                1,
                "forces_first={forces_first}: expected exactly one functions block: {text}"
            );
            assert!(text.contains("wing_forces"), "forces_first={forces_first}");
            assert!(text.contains("forceCoeffs1"), "forces_first={forces_first}");

            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// An invalid patch name is rejected before the controlDict is touched.
    #[test]
    fn test_append_force_coeffs_rejects_invalid_patch_name() {
        let dir = unique_dir("force-coeffs-invalid");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom latestTime;\n").unwrap();

        let result =
            append_force_coeffs_function_object(&dir, &force_coeffs_config(vec!["wing; rm -rf"]));
        assert!(result.is_err());
        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert_eq!(text, "startFrom latestTime;\n");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-18: snGradSchemes follows the Laplacian's correction.
    #[test]
    fn test_phy_18_sn_grad_matches_the_laplacian_correction() {
        assert_eq!(sn_grad_scheme("Gauss linear corrected"), "corrected");
        assert_eq!(
            sn_grad_scheme("Gauss linear limited corrected 0.5"),
            "limited corrected 0.5"
        );
        assert_eq!(sn_grad_scheme(" Gauss  linear uncorrected "), "uncorrected");
        assert_eq!(sn_grad_scheme("Gauss harmonic corrected"), "corrected");
    }

    /// Every file under `dir`, relative path and bytes, in path order.
    fn tree_bytes(dir: &Path) -> Vec<(String, Vec<u8>)> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    let rel = path.strip_prefix(root).unwrap();
                    let rel = rel.to_string_lossy().replace('\\', "/"); // path-ok: test key
                    out.push((rel, std::fs::read(&path).unwrap()));
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    /// FAA-05: the same project written 10 times (into 10 fresh case folders, and again into
    /// the same folder) gives byte-identical case files: nothing time-, path- or order-dependent
    /// is written.
    #[test]
    fn test_faa_05_writing_the_same_case_ten_times_gives_identical_files() {
        let state = valid_state();
        let mut first: Option<Vec<(String, Vec<u8>)>> = None;
        for i in 0..10 {
            let dir = meshed_case_dir(&format!("faa05-{i}"));
            write_case(&dir, &state, M).unwrap();
            let files = tree_bytes(&dir);
            assert!(
                files.len() >= 8,
                "{:?}",
                files.iter().map(|f| &f.0).collect::<Vec<_>>()
            );
            match &first {
                None => first = Some(files),
                Some(f) => assert_eq!(f, &files, "write {i} differs"),
            }
            write_case(&dir, &state, M).unwrap();
            assert_eq!(
                first.as_ref().unwrap(),
                &tree_bytes(&dir),
                "rewrite {i} differs"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
