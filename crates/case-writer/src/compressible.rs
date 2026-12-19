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

/// The universal gas constant, J/(kmol K) (OpenFOAM's value).
pub const UNIVERSAL_GAS_CONSTANT: f64 = 8314.47;

/// The central flux scheme of `rhoCentralFoam` (`fluxScheme` in `system/fvSchemes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluxScheme {
    Kurganov,
    Tadmor,
}

impl FluxScheme {
    pub const ALL: [FluxScheme; 2] = [FluxScheme::Kurganov, FluxScheme::Tadmor];

    /// The keyword OpenFOAM reads.
    pub fn keyword(self) -> &'static str {
        match self {
            FluxScheme::Kurganov => "Kurganov",
            FluxScheme::Tadmor => "Tadmor",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FluxScheme::Kurganov => "Kurganov-Tadmor-Noelle (Kurganov, less dissipative)",
            FluxScheme::Tadmor => "Kurganov-Tadmor (Tadmor, more robust)",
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
            Limiter::VanLeer => "van Leer",
            Limiter::VanAlbada => "van Albada",
            Limiter::Minmod => "Minmod (most dissipative)",
        }
    }
}

/// The viscosity model of the gas (the `transport` entry of `thermoType`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Viscosity {
    /// `transport const`: a constant dynamic viscosity, Pa s. Zero makes the gas inviscid.
    Constant { mu_pa_s: f64 },
    /// `transport sutherland`: mu = As sqrt(T) / (1 + Ts / T).
    Sutherland { as_coefficient: f64, ts_k: f64 },
}

impl Viscosity {
    pub fn transport_keyword(self) -> &'static str {
        match self {
            Viscosity::Constant { .. } => "const",
            Viscosity::Sutherland { .. } => "sutherland",
        }
    }

    /// The dynamic viscosity at `t_k`, Pa s.
    pub fn mu_at(self, t_k: f64) -> f64 {
        match self {
            Viscosity::Constant { mu_pa_s } => mu_pa_s,
            Viscosity::Sutherland {
                as_coefficient,
                ts_k,
            } => as_coefficient * t_k.sqrt() / (1.0 + ts_k / t_k),
        }
    }

    /// `true` when the gas has no viscosity (an Euler case: the step is a slip wall).
    pub fn is_inviscid(self) -> bool {
        matches!(self, Viscosity::Constant { mu_pa_s } if mu_pa_s == 0.0)
    }
}

/// The gas: a perfect gas with a constant specific heat (`hePsiThermo`, `pureMixture`,
/// `hConst`, `perfectGas`, `sensibleInternalEnergy`; `rhoCentralFoam` solves for internal
/// energy).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GasProperties {
    /// Molar mass, kg/kmol.
    pub mol_weight: f64,
    /// Specific heat at constant pressure, J/(kg K).
    pub cp: f64,
    /// Heat of formation, J/kg.
    pub hf: f64,
    pub viscosity: Viscosity,
    /// Prandtl number.
    pub prandtl: f64,
}

impl GasProperties {
    /// Dry air: 28.9596 kg/kmol, cp 1004.5 J/(kg K), Sutherland's law (As 1.458e-6, Ts
    /// 110.4 K), Pr 0.72.
    pub fn air() -> Self {
        Self {
            mol_weight: 28.9596,
            cp: 1004.5,
            hf: 0.0,
            viscosity: Viscosity::Sutherland {
                as_coefficient: 1.458e-6,
                ts_k: 110.4,
            },
            prandtl: 0.72,
        }
    }

    /// The specific gas constant, J/(kg K).
    pub fn gas_constant(&self) -> f64 {
        UNIVERSAL_GAS_CONSTANT / self.mol_weight
    }

    /// The ratio of specific heats, cp / (cp - R).
    pub fn gamma(&self) -> f64 {
        self.cp / (self.cp - self.gas_constant())
    }

    /// The speed of sound at `t_k`, m/s.
    pub fn speed_of_sound(&self, t_k: f64) -> f64 {
        (self.gamma() * self.gas_constant() * t_k).sqrt()
    }
}

/// The time derivative scheme (`ddtSchemes default`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeScheme {
    Euler,
    Backward,
}

impl TimeScheme {
    pub const ALL: [TimeScheme; 2] = [TimeScheme::Euler, TimeScheme::Backward];

    pub fn keyword(self) -> &'static str {
        match self {
            TimeScheme::Euler => "Euler",
            TimeScheme::Backward => "backward",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TimeScheme::Euler => "Euler (first order, bounded)",
            TimeScheme::Backward => "backward (second order)",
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
#[derive(Clone, Copy, Debug, PartialEq)]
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
    pub gas: GasProperties,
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
            gas: GasProperties::air(),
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

    /// What is wrong with the inputs, each naming the problem and the fix. Empty when the case
    /// can be written.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let positive = |value: f64, what: &str, out: &mut Vec<String>| {
            if !(value.is_finite() && value > 0.0) {
                out.push(format!(
                    "{what} must be a number above 0. Enter a positive value."
                ));
            }
        };
        positive(self.step_height_m, "The step height", &mut out);
        if !(4..=200).contains(&self.cells_per_step_height) {
            out.push(
                "Cells per step height must be from 4 to 200. Enter a whole number in that range."
                    .into(),
            );
        }
        positive(self.mach, "The Mach number", &mut out);
        positive(self.pressure_pa, "The freestream pressure", &mut out);
        positive(self.temperature_k, "The freestream temperature", &mut out);
        positive(self.gas.mol_weight, "The molar mass", &mut out);
        positive(self.gas.cp, "The specific heat cp", &mut out);
        positive(self.gas.prandtl, "The Prandtl number", &mut out);
        if !self.gas.hf.is_finite() {
            out.push(
                "The heat of formation must be a number. Enter 0 for a non-reacting gas.".into(),
            );
        }
        if self.gas.mol_weight > 0.0 && self.gas.cp > 0.0 && self.gas.cp <= self.gas.gas_constant()
        {
            out.push(format!(
                "The specific heat cp ({} J/(kg K)) must be above the gas constant R = {:.1} \
                 J/(kg K) of a gas of molar mass {} kg/kmol. Check cp and the molar mass.",
                self.gas.cp,
                self.gas.gas_constant(),
                self.gas.mol_weight
            ));
        }
        match self.gas.viscosity {
            Viscosity::Constant { mu_pa_s } => {
                if !(mu_pa_s.is_finite() && mu_pa_s >= 0.0) {
                    out.push(
                        "The viscosity must be 0 or more. Enter 0 for an inviscid gas.".into(),
                    );
                }
            }
            Viscosity::Sutherland {
                as_coefficient,
                ts_k,
            } => {
                positive(as_coefficient, "Sutherland's coefficient As", &mut out);
                positive(ts_k, "Sutherland's temperature Ts", &mut out);
            }
        }
        let t = self.time;
        positive(t.end_time_s, "The end time", &mut out);
        positive(t.write_interval_s, "The write interval", &mut out);
        if t.end_time_s > 0.0 && t.write_interval_s > t.end_time_s {
            out.push(
                "The write interval is longer than the end time, so no result would be written. \
                 Enter a write interval up to the end time."
                    .into(),
            );
        }
        if t.adjustable {
            if !(t.max_courant.is_finite() && t.max_courant > 0.0 && t.max_courant <= 1.0) {
                out.push(
                    "The Courant limit must be above 0 and at most 1 (rhoCentralFoam is stable to \
                     about 0.5). Enter a limit such as 0.2."
                        .into(),
                );
            }
        } else {
            positive(t.delta_t_s, "The time step", &mut out);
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
        gamma: spec.gas.gamma(),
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
            format!(
                "Could not create the folder for {rel} ({}). Check that the case folder can be written.",
                e.kind()
            )
        })?;
    }
    std::fs::write(&path, format!("{}{body}", header(class, &object))).map_err(|e| {
        format!(
            "Could not write {rel} ({}). Check that the case folder can be written.",
            e.kind()
        )
    })
}

/// `constant/thermophysicalProperties` with the user's gas.
pub fn thermophysical_properties(gas: &GasProperties) -> String {
    let transport = match gas.viscosity {
        Viscosity::Constant { mu_pa_s } => {
            format!("        mu              {mu_pa_s:e};\n        Pr              {};\n", gas.prandtl)
        }
        Viscosity::Sutherland {
            as_coefficient,
            ts_k,
        } => format!(
            "        As              {as_coefficient:e};\n        Ts              {ts_k};\n        Pr              {};\n",
            gas.prandtl
        ),
    };
    format!(
        "thermoType\n{{\n    type            hePsiThermo;\n    mixture         pureMixture;\n    transport       {};\n    thermo          hConst;\n    equationOfState perfectGas;\n    specie          specie;\n    energy          sensibleInternalEnergy;\n}}\n\nmixture\n{{\n    specie\n    {{\n        molWeight       {};\n    }}\n    thermodynamics\n    {{\n        Cp              {};\n        Hf              {};\n    }}\n    transport\n    {{\n{transport}    }}\n}}\n",
        gas.viscosity.transport_keyword(),
        gas.mol_weight,
        gas.cp,
        gas.hf
    )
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
    let wall = if spec.gas.viscosity.is_inviscid() {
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
    let sides = "    bottom { type symmetryPlane; }\n    top { type symmetryPlane; }\n    defaultFaces { type empty; }\n";
    let step_u = if spec.gas.viscosity.is_inviscid() {
        "slip;"
    } else {
        "noSlip;"
    };
    foam_file(
        dir,
        "0/U",
        "volVectorField",
        &format!(
            "dimensions      [0 1 -1 0 0 0 0];\ninternalField   uniform ({u:e} 0 0);\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform ({u:e} 0 0); }}\n    outlet {{ type inletOutlet; inletValue uniform ({u:e} 0 0); value uniform ({u:e} 0 0); }}\n    obstacle {{ type {step_u} }}\n{sides}}}\n"
        ),
    )?;
    foam_file(
        dir,
        "0/p",
        "volScalarField",
        &format!(
            "dimensions      [1 -1 -2 0 0 0 0];\ninternalField   uniform {p:e};\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform {p:e}; }}\n    outlet {{ type zeroGradient; }}\n    obstacle {{ type zeroGradient; }}\n{sides}}}\n"
        ),
    )?;
    foam_file(
        dir,
        "0/T",
        "volScalarField",
        &format!(
            "dimensions      [0 0 0 1 0 0 0];\ninternalField   uniform {t};\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform {t}; }}\n    outlet {{ type inletOutlet; inletValue uniform {t}; value uniform {t}; }}\n    obstacle {{ type zeroGradient; }}\n{sides}}}\n"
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
    /// R = 8314.47 / 28.9596 = 287.11, gamma = 1004.5 / 717.39 = 1.4002).
    #[test]
    fn test_phy_08_freestream_from_the_gas_properties() {
        let spec = ForwardStepSpec::default();
        let r = 8314.47 / 28.9596;
        let gamma = 1004.5 / (1004.5 - r);
        assert!((spec.gas.gamma() - gamma).abs() < 1e-12);
        assert!((spec.gas.gamma() - 1.4).abs() < 1e-3);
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
            gas: GasProperties {
                mol_weight: 39.948,
                cp: 520.3,
                hf: 0.0,
                viscosity: Viscosity::Constant { mu_pa_s: 2.2e-5 },
                prandtl: 0.66,
            },
            flux: FluxScheme::Tadmor,
            limiter: Limiter::Minmod,
            ..ForwardStepSpec::default()
        };
        spec.time.scheme = TimeScheme::Backward;
        write_forward_step_case(&dir, &spec).unwrap();
        let read = |rel: &str| std::fs::read_to_string(dir.join(rel)).unwrap();
        let thermo = read("constant/thermophysicalProperties");
        for needle in [
            "molWeight       39.948;",
            "Cp              520.3;",
            "mu              2.2e-5;",
            "Pr              0.66;",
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
        let thermo = thermophysical_properties(&GasProperties::air());
        assert!(thermo.contains("transport       sutherland;"));
        assert!(thermo.contains("As              1.458e-6;"));
        assert!(thermo.contains("Ts              110.4;"));
        let mut spec = ForwardStepSpec::default();
        spec.gas.viscosity = Viscosity::Constant { mu_pa_s: 0.0 };
        assert!(block_mesh_dict(&spec)
            .contains("type patch;\n        faces\n        (\n            (1 3 11 9)"));
        // Sutherland at 273.15 K gives 1.716e-5 Pa s, the textbook value.
        let mu = GasProperties::air().viscosity.mu_at(273.15);
        assert!((mu - 1.716e-5).abs() < 0.005e-5, "{mu}");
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
        spec.gas.cp = 200.0;
        spec.time.max_courant = 2.0;
        spec.time.write_interval_s = spec.time.end_time_s * 2.0;
        let problems = spec.problems();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].contains("must be above the gas constant"));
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
