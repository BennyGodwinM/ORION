//! PHY-08 / PHY-06: a compressible, transient `rhoCentralFoam` case of the Mach 3 forward-facing
//! step (the OpenFOAM `forwardStep` tutorial geometry, in metres and scaled by the step height).
//!
//! The user's inputs are the ones PHY-08 lists for compressible and hypersonic cases (the flux
//! scheme, the thermophysical model, the gas properties and the shock-capturing limiter) and the
//! ones PHY-06 lists for transient cases (the end time, a fixed time step or an adjustable one
//! with a Courant limit, the write interval and the time scheme). `write_forward_step_case`
//! writes them unchanged into `constant/thermophysicalProperties`, `system/fvSchemes` and
//! `system/controlDict`.
//!
//! The geometry: a channel 15 step heights long and 5 high, the step 3 step heights from the
//! inlet. Patches: `inlet`, `outlet`, `top` and `bottom` (symmetry planes), `obstacle` (the step:
//! a slip wall when the gas is inviscid, a no-slip adiabatic wall when it has a viscosity) and
//! `defaultFaces` (the empty front and back of the 2D case).

use std::path::Path;

/// PHY-06: the share of the user's Courant limit written as OpenFOAM's `maxCo`.
/// `rhoCentralFoam` (`setDeltaT.H` before `centralCourantNo.H`) sets each time step from the
/// Courant number of the step before, so a step's own Courant number runs over `maxCo` whenever
/// the wave speeds grow: up to 6.8 percent over on the Mach 3 forward step with `maxCo` 0.2
/// (OpenFOAM v2406, 1830 steps). Writing 90 percent of the limit keeps every step below it.
pub const COURANT_MARGIN: f64 = 0.9;

/// PHY-06: the share of the user's Courant limit written as `maxCo` by the wizard's PIMPLE
/// families (`pimpleFoam`, `rhoPimpleFoam`). Their step is set from the Courant number of the
/// step before, and the flow's start-up (a uniform field accelerating round the step) raises the
/// Courant number past `maxCo` over the first steps: pitzDaily at `maxCo` 1 peaks at 1.04
/// (pimpleFoam) and 1.12 (rhoPimpleFoam) on OpenFOAM v2406. 80 percent of the limit keeps every step below it.
pub const PIMPLE_COURANT_MARGIN: f64 = 0.8;

/// PHY-06: the further share of `PIMPLE_COURANT_MARGIN` kept for a second-order time scheme
/// (backward, Crank-Nicolson) on `rhoPimpleFoam`: the start-up pressure wave of the uniform start
/// is not damped as Euler damps it, so a step's Courant number jumps to 2.2 times `maxCo` (1.78
/// at `maxCo` 0.8 with backward on pitzDaily, v2406). Half of the share held it to 0.82.
pub const SECOND_ORDER_COMPRESSIBLE_SHARE: f64 = 0.5;

/// PHY-06: the share of the user's first time step written as `deltaT` when the step is adjustable.
/// The first step of a uniform start moves the fluid from rest to a pressure-projected field whose
/// peak velocity (round the step's corner) is 3.5 to 4.5 times the one the solver sees before the
/// step; `deltaT` is scaled by the Courant number only from that unprojected field, so the first
/// step alone ran at 1.04 (pimpleFoam) with `maxCo` 0.8. A fifth of the step keeps it below the
/// limit; the solver then grows the step by up to 20 percent per step to the Courant target.
pub const START_STEP_FRACTION: f64 = 0.2;

/// The `maxCo` the wizard writes for the user's Courant limit on a PIMPLE family
/// (`PIMPLE_COURANT_MARGIN` of it), rounded to 6 significant digits. A second-order time scheme
/// on a compressible family only gets half of that (`SECOND_ORDER_COMPRESSIBLE_SHARE`).
pub fn written_pimple_max_courant(
    limit: f64,
    compressible: bool,
    second_order_time_scheme: bool,
) -> f64 {
    let share = if compressible && second_order_time_scheme {
        PIMPLE_COURANT_MARGIN * SECOND_ORDER_COMPRESSIBLE_SHARE
    } else {
        PIMPLE_COURANT_MARGIN
    };
    let v = limit * share;
    format!("{v:.6e}").parse().unwrap_or(v)
}

/// PHY-06: the share of the user's Courant limit written as `maxCo` by the reacting family
/// (`reactingFoam`). Heat release at the flame expands the gas and speeds it up from one step
/// to the next, so the Courant number overshoots `maxCo` by about 40 percent while the flame
/// lights (1.12 at `maxCo` 0.8 on pitzDaily, v2406); half of the limit keeps every step below it.
pub const REACTING_COURANT_MARGIN: f64 = 0.5;

/// The `maxCo` the wizard writes for the user's Courant limit on the reacting family.
pub fn written_reacting_max_courant(limit: f64) -> f64 {
    let v = limit * REACTING_COURANT_MARGIN;
    format!("{v:.6e}").parse().unwrap_or(v)
}

/// The universal gas constant, J/(kmol K) (OpenFOAM's value).
pub const UNIVERSAL_GAS_CONSTANT: f64 = crate::gas_properties::RR;

/// The central flux scheme of `rhoCentralFoam` (`fluxScheme` in `system/fvSchemes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluxScheme {
    Kurganov,
    Tadmor,
}

impl FluxScheme {
    pub const ALL: [FluxScheme; 2] = [FluxScheme::Kurganov, FluxScheme::Tadmor];

    /// The keyword OpenFOAM reads.
    // not-ui-text-block: OpenFOAM keyword
    pub fn keyword(self) -> &'static str {
        match self {
            FluxScheme::Kurganov => "Kurganov",
            FluxScheme::Tadmor => "Tadmor",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FluxScheme::Kurganov => {
                ui_text::tr!("case_writer.compressible.kurganov_tadmor_noelle_kurganov_less")
            }
            FluxScheme::Tadmor => {
                ui_text::tr!("case_writer.compressible.kurganov_tadmor_tadmor_more_robust")
            }
        }
    }
}

/// The shock-capturing limiter of the reconstruction of rho, U and T.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limiter {
    VanLeer,
    VanAlbada,
    Minmod,
}

impl Limiter {
    pub const ALL: [Limiter; 3] = [Limiter::VanLeer, Limiter::VanAlbada, Limiter::Minmod];

    /// The scalar limiter's keyword (`reconstruct(rho)`, `reconstruct(T)`).
    // not-ui-text-block: OpenFOAM keyword
    pub fn scalar_keyword(self) -> &'static str {
        match self {
            Limiter::VanLeer => "vanLeer",
            Limiter::VanAlbada => "vanAlbada",
            Limiter::Minmod => "Minmod",
        }
    }

    /// The vector limiter's keyword (`reconstruct(U)`).
    pub fn vector_keyword(self) -> &'static str {
        match self {
            Limiter::VanLeer => "vanLeerV",
            Limiter::VanAlbada => "vanAlbadaV",
            Limiter::Minmod => "MinmodV",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Limiter::VanLeer => ui_text::tr!("case_writer.compressible.van_leer"),
            Limiter::VanAlbada => ui_text::tr!("case_writer.compressible.van_albada"),
            Limiter::Minmod => ui_text::tr!("case_writer.compressible.minmod_most_dissipative"),
        }
    }
}

pub use crate::compressible_bc::OutletKind;
pub use crate::gas_properties::{Energy, GasModel, TransportLaw};

/// The time derivative scheme (`ddtSchemes default`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeScheme {
    Euler,
    Backward,
}

impl TimeScheme {
    pub const ALL: [TimeScheme; 2] = [TimeScheme::Euler, TimeScheme::Backward];

    // not-ui-text-block: OpenFOAM keyword
    pub fn keyword(self) -> &'static str {
        match self {
            TimeScheme::Euler => "Euler",
            TimeScheme::Backward => "backward",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TimeScheme::Euler => ui_text::tr!("case_writer.compressible.euler_first_order_bounded"),
            TimeScheme::Backward => ui_text::tr!("case_writer.compressible.backward_second_order"),
        }
    }
}

/// PHY-06: the transient controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeControls {
    /// End time, s.
    pub end_time_s: f64,
    /// `true`: `adjustTimeStep yes` with `maxCo` = `max_courant`; `false`: the fixed
    /// `delta_t_s`.
    pub adjustable: bool,
    /// The Courant limit of an adjustable time step.
    pub max_courant: f64,
    /// The fixed time step, s (with an adjustable time step it is unused: ORION starts from a
    /// first step that meets the Courant limit in the freestream).
    pub delta_t_s: f64,
    /// Write interval, s of simulated time.
    pub write_interval_s: f64,
    pub scheme: TimeScheme,
}

/// The forward-facing step case.
#[derive(Clone, Debug, PartialEq)]
pub struct ForwardStepSpec {
    /// Step height, m. The channel is 15 step heights long and 5 high.
    pub step_height_m: f64,
    /// Cells across one step height (16 in the OpenFOAM tutorial).
    pub cells_per_step_height: usize,
    /// Freestream Mach number.
    pub mach: f64,
    /// Freestream static pressure, Pa.
    pub pressure_pa: f64,
    /// Freestream static temperature, K.
    pub temperature_k: f64,
    /// The gas (ADV-03's model; `rhoCentralFoam` solves for internal energy, so the
    /// polynomial law, which OpenFOAM builds only with enthalpy, is refused).
    pub gas: GasModel,
    /// ADV-09: the outlet condition. `Supersonic` (all extrapolated) for a supersonic
    /// freestream; `NonReflecting` for a subsonic one (see `non_reflecting_outlet`).
    pub outlet: OutletKind,
    pub flux: FluxScheme,
    pub limiter: Limiter,
    pub time: TimeControls,
}

impl Default for ForwardStepSpec {
    /// Mach 3 air at 1 bar and 300 K over a 0.2 m step, adjustable time step with Co 0.2 (the
    /// tutorial's limit), for two flow-through times.
    fn default() -> Self {
        let mut spec = Self {
            step_height_m: 0.2,
            cells_per_step_height: 16,
            mach: 3.0,
            pressure_pa: 100_000.0,
            temperature_k: 300.0,
            gas: GasModel::air_sutherland(),
            outlet: OutletKind::Supersonic,
            flux: FluxScheme::Kurganov,
            limiter: Limiter::VanLeer,
            time: TimeControls {
                end_time_s: 0.0,
                adjustable: true,
                max_courant: 0.2,
                delta_t_s: 1e-7,
                write_interval_s: 0.0,
                scheme: TimeScheme::Euler,
            },
        };
        spec.time.end_time_s = spec.default_end_time_s();
        spec.time.write_interval_s = spec.time.end_time_s / 10.0;
        spec
    }
}

impl ForwardStepSpec {
    /// The channel length, m.
    pub fn length_m(&self) -> f64 {
        15.0 * self.step_height_m
    }

    /// The freestream speed, m/s.
    pub fn velocity_m_s(&self) -> f64 {
        self.mach * self.gas.speed_of_sound(self.temperature_k)
    }

    /// The freestream density from the perfect gas law, kg/m3.
    pub fn density_kg_m3(&self) -> f64 {
        self.pressure_pa / (self.gas.gas_constant() * self.temperature_k)
    }

    /// Two flow-through times of the channel, s.
    pub fn default_end_time_s(&self) -> f64 {
        2.0 * self.length_m() / self.velocity_m_s()
    }

    /// The edge of one (square) cell, m.
    pub fn cell_size_m(&self) -> f64 {
        self.step_height_m / self.cells_per_step_height as f64
    }

    /// Cells in the mesh: 3 blocks of the tutorial (step 3h x 1h, above-step 3h x 4h,
    /// downstream 12h x 4h).
    pub fn cell_count(&self) -> usize {
        let n = self.cells_per_step_height;
        3 * n * n + 3 * n * 4 * n + 12 * n * 4 * n
    }

    /// The first time step: a Courant number of half the written `maxCo` for the freestream wave speed
    /// |U| + a, so that the adjustable time step starts below the limit.
    pub fn first_time_step_s(&self) -> f64 {
        if !self.time.adjustable {
            return self.time.delta_t_s;
        }
        let speed = self.velocity_m_s() + self.gas.speed_of_sound(self.temperature_k);
        0.5 * written_max_courant(self.time.max_courant) * self.cell_size_m() / speed
    }

    /// The Courant number of the fixed time step in the freestream (|U| + a).
    pub fn freestream_courant(&self) -> f64 {
        let speed = self.velocity_m_s() + self.gas.speed_of_sound(self.temperature_k);
        self.first_time_step_s() * speed / self.cell_size_m()
    }

    /// ADV-09: a non-reflecting outlet relaxing over one channel length towards the freestream
    /// pressure and temperature, and towards the velocity continuity gives at the outlet: the
    /// outlet is 4 step heights high and the inlet 5, so 5/4 of the freestream speed.
    pub fn non_reflecting_outlet(&self) -> OutletKind {
        OutletKind::NonReflecting {
            far_field_pressure_pa: self.pressure_pa,
            far_field_velocity_m_s: [1.25 * self.velocity_m_s(), 0.0, 0.0],
            far_field_temperature_k: self.temperature_k,
            relaxation_length_m: self.length_m(),
            gamma: self.gas.gamma(self.temperature_k),
        }
    }

    /// What is wrong with the inputs, each naming the problem and the fix. Empty when the case
    /// can be written.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let positive = |value: f64, what: &str, out: &mut Vec<String>| {
            if !(value.is_finite() && value > 0.0) {
                out.push(ui_text::tr!(
                    "case_writer.compressible.must_be_a_number_above_0",
                    what = what
                ));
            }
        };
        positive(
            self.step_height_m,
            ui_text::tr!("case_writer.compressible.the_step_height"),
            &mut out,
        );
        if !(4..=200).contains(&self.cells_per_step_height) {
            out.push(ui_text::tr!("case_writer.compressible.cells_per_step_height_must_be").into());
        }
        positive(
            self.mach,
            ui_text::tr!("case_writer.compressible.the_mach_number"),
            &mut out,
        );
        positive(
            self.pressure_pa,
            ui_text::tr!("case_writer.compressible.the_freestream_pressure"),
            &mut out,
        );
        positive(
            self.temperature_k,
            ui_text::tr!("case_writer.compressible.the_freestream_temperature"),
            &mut out,
        );
        if let Err(problem) = self.gas.thermophysical_body(Energy::SensibleInternalEnergy) {
            if matches!(self.gas.transport, TransportLaw::Polynomial { .. })
                && self.gas.validate().is_ok()
            {
                out.push(
                    ui_text::tr!(
                        "case_writer.compressible.rhocentralfoam_solves_for_internal_energy"
                    )
                    .into(),
                );
            } else {
                out.push(problem);
            }
        }
        out.extend(self.outlet.problems());
        if matches!(self.outlet, OutletKind::Supersonic) && self.mach > 0.0 && self.mach < 1.0 {
            out.push(ui_text::tr!(
                "case_writer.compressible.a_supersonic_outlet_extrapolates",
                mach = self.mach
            ));
        }
        let t = self.time;
        positive(
            t.end_time_s,
            ui_text::tr!("case_writer.compressible.the_end_time"),
            &mut out,
        );
        positive(
            t.write_interval_s,
            ui_text::tr!("case_writer.compressible.the_write_interval"),
            &mut out,
        );
        if t.end_time_s > 0.0 && t.write_interval_s > t.end_time_s {
            out.push(
                ui_text::tr!("case_writer.compressible.the_write_interval_is_longer_than").into(),
            );
        }
        if t.adjustable {
            if !(t.max_courant.is_finite() && t.max_courant > 0.0 && t.max_courant <= 1.0) {
                out.push(
                    ui_text::tr!("case_writer.compressible.the_courant_limit_must_be_above").into(),
                );
            }
        } else {
            positive(
                t.delta_t_s,
                ui_text::tr!("case_writer.compressible.the_time_step"),
                &mut out,
            );
        }
        out
    }
}

/// What the written case predicts.
#[derive(Clone, Debug, PartialEq)]
pub struct ForwardStepSummary {
    pub velocity_m_s: f64,
    pub density_kg_m3: f64,
    pub gamma: f64,
    pub cells: usize,
    pub first_time_step_s: f64,
    pub end_time_s: f64,
}

/// Writes the case into `case_dir`. Run `blockMesh` and `rhoCentralFoam` there afterwards.
pub fn write_forward_step_case(
    case_dir: &Path,
    spec: &ForwardStepSpec,
) -> Result<ForwardStepSummary, Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    write_files(case_dir, spec).map_err(|e| vec![e])?;
    Ok(ForwardStepSummary {
        velocity_m_s: spec.velocity_m_s(),
        density_kg_m3: spec.density_kg_m3(),
        gamma: spec.gas.gamma(spec.temperature_k),
        cells: spec.cell_count(),
        first_time_step_s: spec.first_time_step_s(),
        end_time_s: spec.time.end_time_s,
    })
}

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

fn foam_file(dir: &Path, rel: &str, class: &str, body: &str) -> Result<(), String> {
    let path = dir.join(rel);
    let object = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ui_text::tr!(
                "case_writer.compressible.could_not_create_the_folder_for",
                rel = rel,
                kind = e.kind()
            )
        })?;
    }
    std::fs::write(&path, format!("{}{body}", header(class, &object))).map_err(|e| {
        ui_text::tr!(
            "case_writer.compressible.could_not_write_check_that_the",
            rel = rel,
            kind = e.kind()
        )
    })
}

/// `constant/thermophysicalProperties` with the user's gas (internal energy, as
/// `rhoCentralFoam` needs). The gas must pass `ForwardStepSpec::problems`.
pub fn thermophysical_properties(gas: &GasModel) -> String {
    gas.thermophysical_body(Energy::SensibleInternalEnergy)
        .unwrap_or_else(|problem| format!("// ORION: not writable: {problem}\n"))
}

/// `system/fvSchemes` with the flux scheme, the limiters and the time scheme.
pub fn fv_schemes(spec: &ForwardStepSpec) -> String {
    format!(
        "fluxScheme      {};\n\nddtSchemes\n{{\n    default         {};\n}}\n\ngradSchemes\n{{\n    default         Gauss linear;\n}}\n\ndivSchemes\n{{\n    default         none;\n    div(tauMC)      Gauss linear;\n}}\n\nlaplacianSchemes\n{{\n    default         Gauss linear corrected;\n}}\n\ninterpolationSchemes\n{{\n    default         linear;\n    reconstruct(rho) {};\n    reconstruct(U)  {};\n    reconstruct(T)  {};\n}}\n\nsnGradSchemes\n{{\n    default         corrected;\n}}\n",
        spec.flux.keyword(),
        spec.time.scheme.keyword(),
        spec.limiter.scalar_keyword(),
        spec.limiter.vector_keyword(),
        spec.limiter.scalar_keyword(),
    )
}

/// The `maxCo` written for the user's Courant limit (`COURANT_MARGIN` of it), rounded to 6
/// significant digits.
pub fn written_max_courant(limit: f64) -> f64 {
    let v = limit * COURANT_MARGIN;
    format!("{v:.6e}").parse().unwrap_or(v)
}

/// `system/controlDict` with the transient controls.
pub fn control_dict(spec: &ForwardStepSpec) -> String {
    let t = spec.time;
    let stepping = if t.adjustable {
        format!(
            "writeControl    adjustableRunTime;\nadjustTimeStep  yes;\n// ORION: Courant limit {}; maxCo is {} percent of it so that no step runs over the limit\nmaxCo           {};\nmaxDeltaT       {:e};\n",
            t.max_courant,
            COURANT_MARGIN * 100.0,
            written_max_courant(t.max_courant),
            t.write_interval_s
        )
    } else {
        "writeControl    runTime;\nadjustTimeStep  no;\n".to_string()
    };
    format!(
        "application     rhoCentralFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {:e};\ndeltaT          {:e};\n{stepping}writeInterval   {:e};\npurgeWrite      0;\nwriteFormat     ascii;\nwritePrecision  8;\nwriteCompression off;\ntimeFormat      general;\ntimePrecision   8;\nrunTimeModifiable true;\n",
        t.end_time_s,
        spec.first_time_step_s(),
        t.write_interval_s
    )
}

/// `system/blockMeshDict`: the tutorial's three blocks, scaled to the step height.
pub fn block_mesh_dict(spec: &ForwardStepSpec) -> String {
    let n = spec.cells_per_step_height;
    let wall = if spec.gas.is_inviscid() {
        "patch"
    } else {
        "wall"
    };
    // The tutorial's coordinates are for a step of 0.2: `scale` makes the step `step_height_m`.
    format!(
        "scale   {};\n\nvertices\n(\n    (0 0 -0.05)\n    (0.6 0 -0.05)\n    (0 0.2 -0.05)\n    (0.6 0.2 -0.05)\n    (3 0.2 -0.05)\n    (0 1 -0.05)\n    (0.6 1 -0.05)\n    (3 1 -0.05)\n    (0 0 0.05)\n    (0.6 0 0.05)\n    (0 0.2 0.05)\n    (0.6 0.2 0.05)\n    (3 0.2 0.05)\n    (0 1 0.05)\n    (0.6 1 0.05)\n    (3 1 0.05)\n);\n\nblocks\n(\n    hex (0 1 3 2 8 9 11 10) ({} {} 1) simpleGrading (1 1 1)\n    hex (2 3 6 5 10 11 14 13) ({} {} 1) simpleGrading (1 1 1)\n    hex (3 4 7 6 11 12 15 14) ({} {} 1) simpleGrading (1 1 1)\n);\n\nedges\n(\n);\n\nboundary\n(\n    inlet\n    {{\n        type patch;\n        faces\n        (\n            (0 8 10 2)\n            (2 10 13 5)\n        );\n    }}\n    outlet\n    {{\n        type patch;\n        faces\n        (\n            (4 7 15 12)\n        );\n    }}\n    bottom\n    {{\n        type symmetryPlane;\n        faces\n        (\n            (0 1 9 8)\n        );\n    }}\n    top\n    {{\n        type symmetryPlane;\n        faces\n        (\n            (5 13 14 6)\n            (6 14 15 7)\n        );\n    }}\n    obstacle\n    {{\n        type {wall};\n        faces\n        (\n            (1 3 11 9)\n            (3 4 12 11)\n        );\n    }}\n);\n\nmergePatchPairs\n(\n);\n",
        spec.step_height_m / 0.2,
        3 * n,
        n,
        3 * n,
        4 * n,
        12 * n,
        4 * n,
    )
}

fn write_files(dir: &Path, spec: &ForwardStepSpec) -> Result<(), String> {
    foam_file(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &block_mesh_dict(spec),
    )?;
    foam_file(dir, "system/controlDict", "dictionary", &control_dict(spec))?;
    foam_file(dir, "system/fvSchemes", "dictionary", &fv_schemes(spec))?;
    foam_file(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    \"(rho|rhoU|rhoE)\"\n    {\n        solver          diagonal;\n    }\n    \"(U|e|h)\"\n    {\n        solver          smoothSolver;\n        smoother        GaussSeidel;\n        nSweeps         2;\n        tolerance       1e-09;\n        relTol          0.01;\n    }\n}\n",
    )?;
    let thermo = thermophysical_properties(&spec.gas);
    foam_file(
        dir,
        "constant/thermophysicalProperties",
        "dictionary",
        &thermo,
    )?;
    for name in ["momentumTransport", "turbulenceProperties"] {
        foam_file(
            dir,
            &format!("constant/{name}"),
            "dictionary",
            "simulationType laminar;\n",
        )?;
    }
    let u = spec.velocity_m_s();
    let p = spec.pressure_pa;
    let t = spec.temperature_k;
    let outlet = spec.outlet.entries(t);
    // A subsonic inlet lets one characteristic leave the domain. Fixing p, U and T traps the
    // waves the step sends upstream (OpenFOAM v2406, Mach 0.5: the inlet cells reached 45 times
    // the freestream pressure), and fixing U and T alone lets each reflected wave add mass (the
    // inlet settled at 3.3 times). Below Mach 1 the inlet holds the freestream's total
    // pressure and total temperature and takes the velocity from the flux (ADV-09).
    let inlet = if spec.mach >= 1.0 {
        crate::compressible_bc::InletKind::Supersonic {
            velocity_m_s: [u, 0.0, 0.0],
            pressure_pa: p,
            temperature_k: t,
        }
    } else {
        let gamma = spec.gas.gamma(t);
        let ratio = 1.0 + 0.5 * (gamma - 1.0) * spec.mach * spec.mach;
        crate::compressible_bc::InletKind::SubsonicTotal {
            total_pressure_pa: p * ratio.powf(gamma / (gamma - 1.0)),
            total_temperature_k: t * ratio,
            static_pressure_pa: p,
            static_temperature_k: t,
            gamma,
        }
    }
    .entries();
    let sides = "    bottom { type symmetryPlane; }\n    top { type symmetryPlane; }\n    defaultFaces { type empty; }\n";
    let step_u = if spec.gas.is_inviscid() {
        "slip;"
    } else {
        "noSlip;"
    };
    foam_file(
        dir,
        "0/U",
        "volVectorField",
        &format!(
            "dimensions      [0 1 -1 0 0 0 0];\ninternalField   uniform ({u:e} 0 0);\nboundaryField\n{{\n    inlet {{ {} }}\n    outlet {{ {} }}\n    obstacle {{ type {step_u} }}\n{sides}}}\n",
            inlet.u,
            outlet.u
        ),
    )?;
    foam_file(
        dir,
        "0/p",
        "volScalarField",
        &format!(
            "dimensions      [1 -1 -2 0 0 0 0];\ninternalField   uniform {p:e};\nboundaryField\n{{\n    inlet {{ {} }}\n    outlet {{ {} }}\n    obstacle {{ type zeroGradient; }}\n{sides}}}\n",
            inlet.p,
            outlet.p
        ),
    )?;
    foam_file(
        dir,
        "0/T",
        "volScalarField",
        &format!(
            "dimensions      [0 0 0 1 0 0 0];\ninternalField   uniform {t};\nboundaryField\n{{\n    inlet {{ {} }}\n    outlet {{ {} }}\n    obstacle {{ type zeroGradient; }}\n{sides}}}\n",
            inlet.t,
            outlet.t
        ),
    )?;
    Ok(())
}

/// The largest Courant number a solver log reports, from both forms OpenFOAM prints:
/// `Courant Number mean: A max: B` (the pressure-based solvers) and `Mean and max Courant
/// Numbers = A B` (`rhoCentralFoam`). `None` when the log has neither.
pub fn max_courant_in_log(log: &str) -> Option<f64> {
    log.lines()
        .filter_map(|line| courant_from_line(line.trim()).map(|(_, max)| max))
        .fold(None, |acc: Option<f64>, v| {
            Some(acc.map_or(v, |a| a.max(v)))
        })
}

/// The mean and maximum Courant number of one log line, in either form.
pub fn courant_from_line(line: &str) -> Option<(f64, f64)> {
    if let Some(rest) = line.strip_prefix("Courant Number mean: ") {
        let mut parts = rest.split_whitespace();
        let mean = parts.next()?.parse().ok()?;
        if parts.next() != Some("max:") {
            return None;
        }
        return Some((mean, parts.next()?.parse().ok()?));
    }
    if let Some(rest) = line.strip_prefix("Mean and max Courant Numbers = ") {
        let mut parts = rest.split_whitespace();
        let mean = parts.next()?.parse().ok()?;
        return Some((mean, parts.next()?.parse().ok()?));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-fwdstep-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// PHY-08: Mach 3 air at 300 K: gamma 1.4, a = 347 m/s, U = 1041 m/s (hand calculation:
    /// R = 8314.47 / 28.96586 = 287.05, gamma = 1005 / 717.95 = 1.3998).
    #[test]
    fn test_phy_08_freestream_from_the_gas_properties() {
        let spec = ForwardStepSpec::default();
        let r = 8314.47 / 28.965_86;
        let gamma = 1005.0 / (1005.0 - r);
        assert!((spec.gas.gamma(300.0) - gamma).abs() < 1e-12);
        assert!((spec.gas.gamma(300.0) - 1.4).abs() < 1e-3);
        let a = (gamma * r * 300.0_f64).sqrt();
        assert!((spec.velocity_m_s() - 3.0 * a).abs() < 1e-9);
        assert!((spec.density_kg_m3() - 100_000.0 / (r * 300.0)).abs() < 1e-12);
        assert_eq!(
            spec.cell_count(),
            16_128,
            "the tutorial's mesh at 16 cells per step"
        );
    }

    /// PHY-08: the written files carry exactly what the user entered: the gas properties in
    /// thermophysicalProperties, the flux scheme and the limiter in fvSchemes.
    #[test]
    fn test_phy_08_written_files_have_the_user_inputs() {
        let dir = scratch("inputs");
        let mut spec = ForwardStepSpec {
            gas: GasModel::perfect_gas(
                "argon",
                39.948,
                520.3,
                TransportLaw::Constant {
                    mu_pa_s: 2.2e-5,
                    prandtl: 0.66,
                },
            ),
            flux: FluxScheme::Tadmor,
            limiter: Limiter::Minmod,
            ..ForwardStepSpec::default()
        };
        spec.time.scheme = TimeScheme::Backward;
        write_forward_step_case(&dir, &spec).unwrap();
        let read = |rel: &str| std::fs::read_to_string(dir.join(rel)).unwrap();
        let thermo = read("constant/thermophysicalProperties");
        for needle in [
            "molWeight   39.948;",
            "Cp          520.3;",
            "mu          2.2e-5;",
            "Pr          0.66;",
            "transport       const;",
            "energy          sensibleInternalEnergy;",
        ] {
            assert!(thermo.contains(needle), "{needle} missing in\n{thermo}");
        }
        let schemes = read("system/fvSchemes");
        for needle in [
            "fluxScheme      Tadmor;",
            "default         backward;",
            "reconstruct(rho) Minmod;",
            "reconstruct(U)  MinmodV;",
            "reconstruct(T)  Minmod;",
        ] {
            assert!(schemes.contains(needle), "{needle} missing in\n{schemes}");
        }
        assert!(read("system/blockMeshDict").contains("type wall;"));
        assert!(read("0/U").contains("obstacle { type noSlip; }"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_phy_08_sutherland_and_inviscid_gas() {
        let thermo = thermophysical_properties(&GasModel::air_sutherland());
        assert!(thermo.contains("transport       sutherland;"));
        assert!(thermo.contains("As          1.458e-6;"), "{thermo}");
        assert!(thermo.contains("Ts          110.4;"));
        assert!(thermo.contains("energy          sensibleInternalEnergy;"));
        let mut spec = ForwardStepSpec::default();
        spec.gas.transport = TransportLaw::Constant {
            mu_pa_s: 0.0,
            prandtl: 0.72,
        };
        assert!(spec.problems().is_empty(), "{:?}", spec.problems());
        assert!(block_mesh_dict(&spec)
            .contains("type patch;\n        faces\n        (\n            (1 3 11 9)"));
        // Sutherland at 273.15 K gives 1.716e-5 Pa s, the textbook value.
        let mu = GasModel::air_sutherland().viscosity(273.15);
        assert!((mu - 1.716e-5).abs() < 0.005e-5, "{mu}");
    }

    /// ADV-03 follow-up: the forward step uses the same gas model as `orion gas-properties`,
    /// so the fitted Sutherland preset is accepted and the polynomial one (enthalpy only) is
    /// refused with the reason and the fix.
    #[test]
    fn test_adv_03_forward_step_takes_the_shared_gas_model() {
        let spec = ForwardStepSpec {
            gas: GasModel::air_sutherland_fitted(),
            ..ForwardStepSpec::default()
        };
        assert!(spec.problems().is_empty());
        assert!(thermophysical_properties(&spec.gas).contains("As          1.54716e-6;"));
        let spec = ForwardStepSpec {
            gas: GasModel::air_polynomial(),
            ..ForwardStepSpec::default()
        };
        let problems = spec.problems();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("internal energy") && problems[0].contains("Sutherland"));
    }

    /// ADV-09 in PHY-08: the outlet kind's entries are written on p, U and T; a supersonic
    /// outlet with a subsonic freestream is refused.
    #[test]
    fn test_adv_09_forward_step_outlet_choice() {
        let dir = scratch("outlet");
        let mut spec = ForwardStepSpec::default();
        write_forward_step_case(&dir, &spec).unwrap();
        let read = |rel: &str| std::fs::read_to_string(dir.join(rel)).unwrap();
        for field in ["0/p", "0/U", "0/T"] {
            assert!(
                read(field).contains("outlet { type zeroGradient; }"),
                "{field}"
            );
        }
        spec.mach = 0.5;
        spec.time.end_time_s = spec.default_end_time_s();
        spec.time.write_interval_s = spec.time.end_time_s / 10.0;
        let problems = spec.problems();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("non-reflecting"));
        spec.outlet = spec.non_reflecting_outlet();
        assert!(spec.problems().is_empty());
        write_forward_step_case(&dir, &spec).unwrap();
        for (field, name) in [("0/p", "p"), ("0/U", "U"), ("0/T", "T")] {
            let text = read(field);
            assert!(
                text.contains(&format!("type waveTransmissive; field {name};"))
                    && text.contains("lInf 3;"),
                "{text}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-06: an adjustable time step writes `adjustTimeStep yes` with the user's maxCo and
    /// (90 percent of it, `COURANT_MARGIN`) and starts at half that in the freestream; a fixed one writes the user's step.
    #[test]
    fn test_phy_06_transient_controls_are_written() {
        let mut spec = ForwardStepSpec::default();
        spec.time.max_courant = 0.3;
        let dict = control_dict(&spec);
        assert!(dict.contains("adjustTimeStep  yes;"));
        assert!(dict.contains("maxCo           0.27;"), "{dict}");
        assert!(dict.contains("// ORION: Courant limit 0.3;"));
        assert!(dict.contains("writeControl    adjustableRunTime;"));
        assert!((spec.freestream_courant() - 0.135).abs() < 1e-12);
        spec.time.adjustable = false;
        spec.time.delta_t_s = 2.5e-7;
        let dict = control_dict(&spec);
        assert!(dict.contains("adjustTimeStep  no;"));
        assert!(dict.contains("deltaT          2.5e-7;"));
        assert!(!dict.contains("maxCo"));
    }

    /// Each problem names the fix; a case with problems is not written.
    #[test]
    fn test_phy_08_bad_inputs_are_refused() {
        let mut spec = ForwardStepSpec::default();
        spec.gas.heat_capacity = crate::gas_properties::HeatCapacity::Constant(200.0);
        spec.time.max_courant = 2.0;
        spec.time.write_interval_s = spec.time.end_time_s * 2.0;
        let problems = spec.problems();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(
            problems[0].contains("is not above the gas constant"),
            "{problems:?}"
        );
        let dir = scratch("bad");
        assert!(write_forward_step_case(&dir, &spec).is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn test_phy_06_courant_lines_in_both_forms() {
        let log = "Mean and max Courant Numbers = 0.0123 0.198\nCourant Number mean: 0.1 max: 0.25\nMean and max Courant Numbers = 0.02 0.2\n";
        assert_eq!(max_courant_in_log(log), Some(0.25));
        assert_eq!(
            courant_from_line("Mean and max Courant Numbers = 0.5 0.7"),
            Some((0.5, 0.7))
        );
        assert_eq!(max_courant_in_log("Time = 1\n"), None);
    }
}
