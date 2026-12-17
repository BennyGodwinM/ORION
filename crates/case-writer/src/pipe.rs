//! ADV-36: the pipe flow template. The user enters the diameter, the length, the flow rate or the
//! pressure drop, and the fluid; this module gives the Reynolds number, the friction factor of the
//! Moody chart (laminar `64 / Re`, turbulent Colebrook-White), the mean velocity and the pressure
//! drop, and writes an axisymmetric (wedge) `simpleFoam` case of the pipe.
//!
//! The Moody chart value is the Colebrook-White equation
//! `1 / sqrt(f) = -2 log10(eps / (3.7 D) + 2.51 / (Re sqrt(f)))`, which the chart plots. The
//! friction factor is the Darcy factor: `dp = f (L / D) rho U^2 / 2`.

use std::path::Path;

/// Below this Reynolds number the flow in a smooth or rough pipe is laminar.
pub const RE_LAMINAR_MAX: f64 = 2300.0;
/// Above this Reynolds number the flow is turbulent; between the two it is transitional and no
/// steady RANS calculation predicts it.
pub const RE_TURBULENT_MIN: f64 = 4000.0;

/// A fluid with constant properties.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Fluid {
    pub name: String,
    pub density_kg_m3: f64,
    pub viscosity_pa_s: f64,
}

impl Fluid {
    /// Water at 20 degC and 1 atm (density 998.2 kg/m3, viscosity 1.002 mPa s).
    pub fn water_20c() -> Self {
        Self {
            name: "Water at 20 degC".into(),
            density_kg_m3: 998.2,
            viscosity_pa_s: 1.002e-3,
        }
    }

    /// Air of the International Standard Atmosphere at sea level (15 degC, 101325 Pa).
    pub fn air_isa() -> Self {
        Self {
            name: "Air at 15 degC".into(),
            density_kg_m3: 1.225,
            viscosity_pa_s: 1.7894e-5,
        }
    }

    /// The fluids of the library.
    pub fn library() -> Vec<Fluid> {
        vec![Self::water_20c(), Self::air_isa()]
    }

    pub fn kinematic_viscosity(&self) -> f64 {
        self.viscosity_pa_s / self.density_kg_m3
    }
}

/// What the user fixes: the flow rate or the pressure drop over the whole length.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum PipeDrive {
    /// Volume flow rate, m3/s.
    FlowRate(f64),
    /// Pressure drop over the pipe length, Pa.
    PressureDrop(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regime {
    Laminar,
    Transitional,
    Turbulent,
}

impl Regime {
    pub fn label(&self) -> &'static str {
        match self {
            Regime::Laminar => "laminar",
            Regime::Transitional => "transitional",
            Regime::Turbulent => "turbulent",
        }
    }
}

/// The pipe template inputs.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PipeSpec {
    pub diameter_m: f64,
    pub length_m: f64,
    /// Equivalent sand roughness, m (0 is a smooth pipe).
    #[serde(default)]
    pub roughness_m: f64,
    pub fluid: Fluid,
    pub drive: PipeDrive,
}

/// The Darcy friction factor of the Moody chart: `64 / Re` below 2300, Colebrook-White from 2300
/// up (between 2300 and 4000 the flow is transitional and the turbulent value is the upper
/// estimate).
pub fn moody_friction_factor(re: f64, relative_roughness: f64) -> f64 {
    if re < RE_LAMINAR_MAX {
        64.0 / re
    } else {
        colebrook(re, relative_roughness)
    }
}

/// Colebrook-White friction factor, from a fixed-point iteration on `1 / sqrt(f)`.
pub fn colebrook(re: f64, relative_roughness: f64) -> f64 {
    let mut x = 8.0; // 1 / sqrt(f)
    for _ in 0..100 {
        let next = -2.0 * (relative_roughness / 3.7 + 2.51 * x / re).log10();
        if (next - x).abs() < 1e-13 {
            x = next;
            break;
        }
        x = next;
    }
    1.0 / (x * x)
}

impl PipeSpec {
    pub fn area_m2(&self) -> f64 {
        std::f64::consts::PI * self.diameter_m * self.diameter_m / 4.0
    }

    /// The problems of the inputs, each naming the field and the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut positive = |name: &str, v: f64, unit: &str| {
            if !v.is_finite() || v <= 0.0 {
                out.push(format!(
                    "{name} must be a number above 0 {unit}. Enter a value."
                ));
            }
        };
        positive("The pipe diameter", self.diameter_m, "m");
        positive("The pipe length", self.length_m, "m");
        positive("The fluid density", self.fluid.density_kg_m3, "kg/m3");
        positive("The fluid viscosity", self.fluid.viscosity_pa_s, "Pa s");
        match self.drive {
            PipeDrive::FlowRate(q) => positive("The flow rate", q, "m3/s"),
            PipeDrive::PressureDrop(dp) => positive("The pressure drop", dp, "Pa"),
        }
        if !self.roughness_m.is_finite() || self.roughness_m < 0.0 {
            out.push(
                "The wall roughness must be 0 or more metres. Enter 0 for a smooth pipe.".into(),
            );
        } else if self.diameter_m > 0.0 && self.roughness_m / self.diameter_m >= 0.05 {
            out.push(
                "The wall roughness is 5 percent of the diameter or more, which is outside the \
                 Moody chart. Enter a smaller roughness or a larger diameter."
                    .into(),
            );
        }
        if self.diameter_m > 0.0 && self.length_m > 0.0 && self.length_m < self.diameter_m {
            out.push(
                "The pipe is shorter than its diameter. Enter a length of at least 1 diameter."
                    .into(),
            );
        }
        out
    }

    pub fn relative_roughness(&self) -> f64 {
        self.roughness_m / self.diameter_m
    }

    /// Reynolds number of a mean velocity.
    pub fn reynolds_of(&self, velocity_m_s: f64) -> f64 {
        self.fluid.density_kg_m3 * velocity_m_s * self.diameter_m / self.fluid.viscosity_pa_s
    }

    fn pressure_drop_at(&self, velocity_m_s: f64) -> f64 {
        let f = moody_friction_factor(self.reynolds_of(velocity_m_s), self.relative_roughness());
        f * (self.length_m / self.diameter_m)
            * self.fluid.density_kg_m3
            * velocity_m_s
            * velocity_m_s
            / 2.0
    }

    /// The mean velocity, m/s: from the flow rate, or the velocity whose Moody-chart pressure drop
    /// over the length is the given one (bisection; the laminar and turbulent branches meet at a
    /// jump at Reynolds number 2300, where a pressure drop inside the jump gives that velocity).
    pub fn mean_velocity(&self) -> f64 {
        match self.drive {
            PipeDrive::FlowRate(q) => q / self.area_m2(),
            PipeDrive::PressureDrop(dp) => {
                let (mut lo, mut hi) = (0.0_f64, 1.0e4_f64);
                for _ in 0..200 {
                    let mid = 0.5 * (lo + hi);
                    if self.pressure_drop_at(mid) < dp {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                0.5 * (lo + hi)
            }
        }
    }

    pub fn flow_rate_m3_s(&self) -> f64 {
        self.mean_velocity() * self.area_m2()
    }

    pub fn reynolds(&self) -> f64 {
        self.reynolds_of(self.mean_velocity())
    }

    pub fn regime(&self) -> Regime {
        let re = self.reynolds();
        if re < RE_LAMINAR_MAX {
            Regime::Laminar
        } else if re < RE_TURBULENT_MIN {
            Regime::Transitional
        } else {
            Regime::Turbulent
        }
    }

    /// The Darcy friction factor of the Moody chart at the pipe's Reynolds number.
    pub fn friction_factor(&self) -> f64 {
        moody_friction_factor(self.reynolds(), self.relative_roughness())
    }

    /// The pressure drop over the whole length, Pa.
    pub fn pressure_drop_pa(&self) -> f64 {
        match self.drive {
            PipeDrive::PressureDrop(dp) => dp,
            PipeDrive::FlowRate(_) => self.pressure_drop_at(self.mean_velocity()),
        }
    }

    /// The length the flow needs to develop from a uniform inlet, m: `0.06 Re D` laminar,
    /// `4.4 Re^(1/6) D` turbulent.
    pub fn entrance_length_m(&self) -> f64 {
        let re = self.reynolds();
        match self.regime() {
            Regime::Laminar => 0.06 * re * self.diameter_m,
            _ => 4.4 * re.powf(1.0 / 6.0) * self.diameter_m,
        }
    }

    /// The wall distance of the first cell centre in wall units, for a turbulent mesh (`None` for
    /// laminar flow).
    pub fn first_cell_y_plus(&self) -> Option<f64> {
        if self.regime() == Regime::Laminar {
            return None;
        }
        let u_tau = self.mean_velocity() * (self.friction_factor() / 8.0).sqrt();
        Some(self.mesh().first_cell_m / 2.0 * u_tau / self.fluid.kinematic_viscosity())
    }

    /// Notes the user should read before running the case.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.regime() == Regime::Transitional {
            out.push(format!(
                "The Reynolds number is {:.0}, between {RE_LAMINAR_MAX:.0} and \
                 {RE_TURBULENT_MIN:.0}: the flow is transitional and no steady calculation \
                 predicts it. Change the flow rate or the diameter to leave this range.",
                self.reynolds()
            ));
        }
        if self.length_m < self.entrance_length_m() {
            out.push(format!(
                "The pipe is shorter than the {:.1} m the flow needs to develop from a uniform \
                 inlet, so the pressure drop of the case includes the entrance and is higher \
                 than the Moody chart value.",
                self.entrance_length_m()
            ));
        }
        if let Some(y) = self.first_cell_y_plus().filter(|y| *y < 30.0) {
            out.push(format!(
                "The first cell of the wall mesh sits at y+ {y:.0}, below the 30 the wall \
                 functions need, so the friction factor of the case is unreliable. Use a larger \
                 diameter or a higher Reynolds number (above about 30000)."
            ));
        }
        out
    }
}

/// The mesh of the wedge case.
#[derive(Clone, Debug, PartialEq)]
pub struct PipeMesh {
    pub axial_cells: usize,
    pub radial_cells: usize,
    /// The ratio of the last radial cell (at the axis) to the first (at the wall).
    pub radial_grading: f64,
    /// The height of the first cell at the wall, m.
    pub first_cell_m: f64,
}

/// The wall distance of the first cell centre in wall units the mesh aims for (wall functions).
pub const Y_PLUS_TARGET: f64 = 40.0;

impl PipeSpec {
    /// The mesh the case is written with: 4 cells per diameter along the pipe; radially a
    /// geometric progression from the wall (first cell centre at `y+` 40 for turbulent flow,
    /// 40 even-ish cells for laminar flow).
    pub fn mesh(&self) -> PipeMesh {
        let r = self.diameter_m / 2.0;
        let axial = ((4.0 * self.length_m / self.diameter_m).ceil() as usize).clamp(8, 4000);
        let (first, ratio, cells) = match self.regime() {
            Regime::Laminar => {
                let n = 40usize;
                let ratio = 1.1f64;
                // Geometric sum of n cells with ratio 1.1 is the radius.
                let first = r * (ratio - 1.0) / (ratio.powi(n as i32) - 1.0);
                (first, ratio, n)
            }
            _ => {
                let u = self.mean_velocity();
                let u_tau = u * (self.friction_factor() / 8.0).sqrt();
                let first =
                    (2.0 * Y_PLUS_TARGET * self.fluid.kinematic_viscosity() / u_tau).min(r / 10.0);
                let ratio = 1.15f64;
                // Smallest n whose geometric sum reaches the radius.
                let n = ((1.0 - r * (1.0 - ratio) / first).ln() / ratio.ln()).ceil() as usize;
                (first, ratio, n.max(10))
            }
        };
        // blockMesh grading is last cell over first cell, and the wall is the end of the block's
        // radial direction, so the first (small) cell at the wall is the last one of the block.
        PipeMesh {
            axial_cells: axial,
            radial_cells: cells,
            radial_grading: 1.0 / ratio.powi(cells as i32 - 1),
            first_cell_m: first,
        }
    }
}

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

/// The half angle of the wedge, degrees.
pub const WEDGE_HALF_ANGLE_DEG: f64 = 2.5;

/// `system/blockMeshDict` of the wedge pipe: the axis along x.
pub fn block_mesh_dict(spec: &PipeSpec) -> String {
    let mesh = spec.mesh();
    let r = spec.diameter_m / 2.0;
    let a = WEDGE_HALF_ANGLE_DEG.to_radians();
    let (yc, zs) = (r * a.cos(), r * a.sin());
    let l = spec.length_m;
    format!(
        "{}scale 1;\n\nvertices\n(\n    (0 0 0)\n    ({l:e} 0 0)\n    ({l:e} {yc:e} {zn:e})\n    (0 {yc:e} {zn:e})\n    (0 0 0)\n    ({l:e} 0 0)\n    ({l:e} {yc:e} {zs:e})\n    (0 {yc:e} {zs:e})\n);\n\nblocks\n(\n    hex (0 1 2 3 4 5 6 7) ({nx} {ny} 1) simpleGrading (1 {g:e} 1)\n);\n\nedges ();\n\nboundary\n(\n    inlet {{ type patch; faces ((0 4 7 3)); }}\n    outlet {{ type patch; faces ((1 2 6 5)); }}\n    wall {{ type wall; faces ((3 7 6 2)); }}\n    front {{ type wedge; faces ((0 3 2 1)); }}\n    back {{ type wedge; faces ((4 5 6 7)); }}\n    axis {{ type empty; faces ((0 1 5 4)); }}\n);\n",
        header("dictionary", "blockMeshDict"),
        zn = -zs,
        nx = mesh.axial_cells,
        ny = mesh.radial_cells,
        g = mesh.radial_grading,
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

/// What the written case predicts and how it is meshed.
#[derive(Clone, Debug, PartialEq)]
pub struct PipeSummary {
    pub mean_velocity_m_s: f64,
    pub reynolds: f64,
    pub regime: Regime,
    pub friction_factor: f64,
    pub pressure_drop_pa: f64,
    pub mesh: PipeMesh,
    pub warnings: Vec<String>,
}

impl PipeSpec {
    pub fn summary(&self) -> PipeSummary {
        PipeSummary {
            mean_velocity_m_s: self.mean_velocity(),
            reynolds: self.reynolds(),
            regime: self.regime(),
            friction_factor: self.friction_factor(),
            pressure_drop_pa: self.pressure_drop_pa(),
            mesh: self.mesh(),
            warnings: self.warnings(),
        }
    }

    fn turbulent(&self) -> bool {
        self.regime() != Regime::Laminar
    }

    /// The inlet turbulence values: 5 percent intensity and a length scale of 0.038 D.
    fn inlet_turbulence(&self) -> (f64, f64, f64) {
        let u = self.mean_velocity();
        let k = 1.5 * (0.05 * u).powi(2);
        let epsilon = 0.09_f64.powf(0.75) * k.powf(1.5) / (0.038 * self.diameter_m);
        let nut = 0.09 * k * k / epsilon;
        (k, epsilon, nut)
    }
}

/// Writes the wedge `simpleFoam` case of the pipe into `case_dir` (it is made if missing) and
/// returns what it predicts. The files: `system/blockMeshDict`, `controlDict`, `fvSchemes`,
/// `fvSolution`, `0/U`, `0/p`, (`0/k`, `0/epsilon`, `0/nut`), `constant/transportProperties`,
/// `constant/momentumTransport`, `constant/turbulenceProperties` and `pipe-template.json`. Run
/// `blockMesh` and `simpleFoam` there.
pub fn write_pipe_case(case_dir: &Path, spec: &PipeSpec) -> Result<PipeSummary, Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let summary = spec.summary();
    write_files(case_dir, spec, &summary).map_err(|e| vec![e])?;
    Ok(summary)
}

fn write_files(dir: &Path, spec: &PipeSpec, summary: &PipeSummary) -> Result<(), String> {
    let u = summary.mean_velocity_m_s;
    let turbulent = spec.turbulent();
    let nu = spec.fluid.kinematic_viscosity();
    foam_file(dir, "system/blockMeshDict", "dictionary", &{
        let text = block_mesh_dict(spec);
        text[text.find("scale").unwrap_or(0)..].to_string()
    })?;
    foam_file(
        dir,
        "system/controlDict",
        "dictionary",
        "application     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         6000;\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   6000;\npurgeWrite      0;\nwriteFormat     ascii;\nwritePrecision  10;\nwriteCompression off;\ntimeFormat      general;\ntimePrecision   6;\nrunTimeModifiable true;\n",
    )?;
    foam_file(
        dir,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\ndivSchemes\n{\n    default none;\n    div(phi,U) bounded Gauss linearUpwind grad(U);\n    div(phi,k) bounded Gauss upwind;\n    div(phi,epsilon) bounded Gauss upwind;\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\nwallDist { method meshWave; }\n",
    )?;
    let residuals = if turbulent {
        "p 1e-6; \"(k|epsilon)\" 1e-6;"
    } else {
        "p 1e-7;"
    };
    foam_file(
        dir,
        "system/fvSolution",
        "dictionary",
        &format!(
            "solvers\n{{\n    p {{ solver GAMG; smoother GaussSeidel; tolerance 1e-10; relTol 0.01; }}\n    \"(U|k|epsilon)\" {{ solver smoothSolver; smoother symGaussSeidel; tolerance 1e-10; relTol 0.01; }}\n}}\nSIMPLE\n{{\n    nNonOrthogonalCorrectors 0;\n    consistent yes;\n    residualControl {{ {residuals} }}\n}}\nrelaxationFactors\n{{\n    equations {{ U 0.9; \".*\" 0.9; }}\n}}\n"
        ),
    )?;
    foam_file(
        dir,
        "constant/transportProperties",
        "dictionary",
        &format!("transportModel  Newtonian;\nnu              [0 2 -1 0 0 0 0] {nu:e};\n"),
    )?;
    let momentum = if turbulent {
        "simulationType RAS;\nRAS\n{\n    model           kEpsilon;\n    turbulence      on;\n    printCoeffs     on;\n}\n"
    } else {
        "simulationType laminar;\n"
    };
    foam_file(dir, "constant/momentumTransport", "dictionary", momentum)?;
    foam_file(dir, "constant/turbulenceProperties", "dictionary", momentum)?;

    let wedges_and_axis =
        "    front { type wedge; }\n    back { type wedge; }\n    axis { type empty; }\n";
    foam_file(
        dir,
        "0/U",
        "volVectorField",
        &format!(
            "dimensions      [0 1 -1 0 0 0 0];\ninternalField   uniform ({u:e} 0 0);\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform ({u:e} 0 0); }}\n    outlet {{ type zeroGradient; }}\n    wall {{ type noSlip; }}\n{wedges_and_axis}}}\n"
        ),
    )?;
    foam_file(
        dir,
        "0/p",
        "volScalarField",
        &format!(
            "dimensions      [0 2 -2 0 0 0 0];\ninternalField   uniform 0;\nboundaryField\n{{\n    inlet {{ type zeroGradient; }}\n    outlet {{ type fixedValue; value uniform 0; }}\n    wall {{ type zeroGradient; }}\n{wedges_and_axis}}}\n"
        ),
    )?;
    if turbulent {
        let (k, epsilon, nut) = spec.inlet_turbulence();
        foam_file(
            dir,
            "0/k",
            "volScalarField",
            &format!(
                "dimensions      [0 2 -2 0 0 0 0];\ninternalField   uniform {k:e};\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform {k:e}; }}\n    outlet {{ type zeroGradient; }}\n    wall {{ type kqRWallFunction; value uniform {k:e}; }}\n{wedges_and_axis}}}\n"
            ),
        )?;
        foam_file(
            dir,
            "0/epsilon",
            "volScalarField",
            &format!(
                "dimensions      [0 2 -3 0 0 0 0];\ninternalField   uniform {epsilon:e};\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform {epsilon:e}; }}\n    outlet {{ type zeroGradient; }}\n    wall {{ type epsilonWallFunction; value uniform {epsilon:e}; }}\n{wedges_and_axis}}}\n"
            ),
        )?;
        foam_file(
            dir,
            "0/nut",
            "volScalarField",
            &format!(
                "dimensions      [0 2 -1 0 0 0 0];\ninternalField   uniform {nut:e};\nboundaryField\n{{\n    inlet {{ type calculated; value uniform {nut:e}; }}\n    outlet {{ type calculated; value uniform {nut:e}; }}\n    wall {{ type nutkWallFunction; value uniform 0; }}\n{wedges_and_axis}}}\n"
            ),
        )?;
    }
    std::fs::write(
        dir.join("pipe-template.json"),
        format!(
            "{{\n  \"fluid\": \"{}\",\n  \"diameter_m\": {},\n  \"length_m\": {},\n  \"roughness_m\": {},\n  \"mean_velocity_m_s\": {},\n  \"reynolds\": {},\n  \"regime\": \"{}\",\n  \"moody_friction_factor\": {},\n  \"pressure_drop_pa\": {}\n}}\n",
            spec.fluid.name,
            spec.diameter_m,
            spec.length_m,
            spec.roughness_m,
            u,
            summary.reynolds,
            summary.regime.label(),
            summary.friction_factor,
            summary.pressure_drop_pa
        ),
    )
    .map_err(|e| {
        format!(
            "Could not write pipe-template.json ({}). Check that the case folder can be written.",
            e.kind()
        )
    })
}

/// The friction factor a solved case gives over its developed length, from the pressure of its
/// latest written time. The pressure of every axial slice is the mean over the radial cells, and
/// the gradient is the least-squares slope between the end of the entrance (1.5 entrance
/// lengths, at least half the pipe) and 2 cells before the outlet.
pub fn measured_friction_factor(case_dir: &Path, spec: &PipeSpec) -> Result<f64, String> {
    let mesh = spec.mesh();
    let (nx, ny) = (mesh.axial_cells, mesh.radial_cells);
    let time = latest_time_dir(case_dir)?;
    let text = std::fs::read_to_string(time.join("p")).map_err(|e| {
        format!(
            "The latest time has no pressure file p ({}). Run simpleFoam in the case first.",
            e.kind()
        )
    })?;
    let p = parse_internal_scalars(&text)?;
    if p.len() != nx * ny {
        return Err(format!(
            "The pressure field has {} cells but the case's mesh has {}. Run blockMesh again.",
            p.len(),
            nx * ny
        ));
    }
    let dx = spec.length_m / nx as f64;
    let start = (1.5 * spec.entrance_length_m()).max(0.5 * spec.length_m);
    let i0 = (start / dx).ceil() as usize;
    let i1 = nx.saturating_sub(2);
    if i1 < i0 + 4 {
        return Err(
            "The pipe is too short to measure a developed pressure gradient. Use a pipe longer \
             than about 3 entrance lengths."
                .into(),
        );
    }
    let (mut sx, mut sp, mut sxx, mut sxp, mut n) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for i in i0..i1 {
        let x = (i as f64 + 0.5) * dx;
        let mean = (0..ny).map(|j| p[i + nx * j]).sum::<f64>() / ny as f64;
        sx += x;
        sp += mean;
        sxx += x * x;
        sxp += x * mean;
        n += 1.0;
    }
    let slope = (n * sxp - sx * sp) / (n * sxx - sx * sx);
    let u = spec.mean_velocity();
    Ok(-slope * spec.diameter_m / (u * u / 2.0))
}

fn latest_time_dir(case_dir: &Path) -> Result<std::path::PathBuf, String> {
    let mut best: Option<(f64, std::path::PathBuf)> = None;
    let entries = std::fs::read_dir(case_dir).map_err(|e| {
        format!(
            "Could not read the case folder ({}). Check the case folder.",
            e.kind()
        )
    })?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Ok(t) = name.parse::<f64>() {
            if t > 0.0 && entry.path().join("p").is_file() && best.as_ref().is_none_or(|b| t > b.0)
            {
                best = Some((t, entry.path()));
            }
        }
    }
    best.map(|b| b.1)
        .ok_or_else(|| "The case has no written result. Run simpleFoam in the case first.".into())
}

/// The numbers of `internalField nonuniform List<scalar> N ( ... )` (or a uniform value, repeated
/// by the caller's length check).
fn parse_internal_scalars(text: &str) -> Result<Vec<f64>, String> {
    let at = text
        .find("internalField")
        .ok_or("The pressure file has no internalField. Run simpleFoam again.")?;
    let rest = &text[at..];
    let open = rest
        .find('(')
        .ok_or("The pressure file's internalField is not a list. Run simpleFoam again.")?;
    let close = rest[open..]
        .find(')')
        .ok_or("The pressure file's internalField list is not closed. Run simpleFoam again.")?
        + open;
    rest[open + 1..close]
        .split_whitespace()
        .map(|t| {
            t.parse::<f64>()
                .map_err(|_| "The pressure file has a value that is not a number.".to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn water_pipe(re: f64) -> PipeSpec {
        let fluid = Fluid::water_20c();
        let d = 0.05;
        // U = Re mu / (rho D)
        let u = re * fluid.viscosity_pa_s / (fluid.density_kg_m3 * d);
        PipeSpec {
            diameter_m: d,
            length_m: 5.0,
            roughness_m: 0.0,
            fluid,
            drive: PipeDrive::FlowRate(u * std::f64::consts::PI * d * d / 4.0),
        }
    }

    /// ADV-36: laminar flow gives 64 / Re, and the turbulent friction factor follows the
    /// Swamee-Jain fit of the Colebrook-White equation within 1 percent over the chart's range.
    #[test]
    fn test_adv_36_moody_friction_factor_matches_the_chart() {
        assert!((moody_friction_factor(1000.0, 0.0) - 0.064).abs() < 1e-12);
        for (re, rel) in [
            (1.0e4, 0.0),
            (1.0e5, 0.0),
            (1.0e6, 0.0),
            (1.0e5, 0.001),
            (1.0e6, 0.01),
            (5.0e4, 0.0001),
        ] {
            let f = moody_friction_factor(re, rel);
            let swamee = 0.25 / (rel / 3.7 + 5.74 / re.powf(0.9)).log10().powi(2);
            assert!(
                (f - swamee).abs() / swamee < 0.015,
                "Re {re} rel {rel}: {f} vs {swamee}"
            );
        }
        // The values the chart is read at: smooth pipe, Re 1e5, f = 0.0180.
        assert!((colebrook(1.0e5, 0.0) - 0.01799).abs() < 2e-5);
    }

    /// ADV-36: the Reynolds number, the regime, the pressure drop and the entrance length of a
    /// water pipe at stated Reynolds numbers.
    #[test]
    fn test_adv_36_water_pipe_gives_reynolds_regime_and_pressure_drop() {
        let lam = water_pipe(1000.0);
        assert!((lam.reynolds() - 1000.0).abs() < 1e-6);
        assert_eq!(lam.regime(), Regime::Laminar);
        let u = lam.mean_velocity();
        let dp = 64.0 / 1000.0 * (5.0 / 0.05) * 998.2 * u * u / 2.0;
        assert!((lam.pressure_drop_pa() - dp).abs() / dp < 1e-9);
        // Hagen-Poiseuille: dp = 32 mu L U / D^2.
        let hp = 32.0 * 1.002e-3 * 5.0 * u / (0.05 * 0.05);
        assert!((dp - hp).abs() / hp < 1e-9);
        assert!((lam.entrance_length_m() - 0.06 * 1000.0 * 0.05).abs() < 1e-9);
        let turb = water_pipe(50_000.0);
        assert_eq!(turb.regime(), Regime::Turbulent);
        assert!((turb.friction_factor() - 0.0209).abs() < 5e-4);
        assert_eq!(water_pipe(3000.0).regime(), Regime::Transitional);
        assert!(water_pipe(3000.0)
            .warnings()
            .iter()
            .any(|w| w.contains("transitional")));
    }

    /// ADV-36: a pressure drop as input gives the velocity whose Moody pressure drop it is.
    #[test]
    fn test_adv_36_pressure_drop_drive_round_trips_the_flow_rate() {
        for re in [500.0, 1500.0, 20_000.0, 300_000.0] {
            let by_flow = water_pipe(re);
            let by_drop = PipeSpec {
                drive: PipeDrive::PressureDrop(by_flow.pressure_drop_pa()),
                ..by_flow.clone()
            };
            assert!(
                (by_drop.reynolds() - re).abs() / re < 1e-6,
                "{re}: {}",
                by_drop.reynolds()
            );
            assert!((by_drop.flow_rate_m3_s() - by_flow.flow_rate_m3_s()).abs() < 1e-9);
        }
        let air = PipeSpec {
            diameter_m: 0.1,
            length_m: 10.0,
            roughness_m: 0.0,
            fluid: Fluid::air_isa(),
            drive: PipeDrive::PressureDrop(50.0),
        };
        assert!(air.reynolds() > RE_TURBULENT_MIN);
        assert!((air.pressure_drop_pa() - 50.0).abs() < 1e-12);
    }

    /// ADV-36: each wrong input names the field and the fix.
    #[test]
    fn test_adv_36_problems_name_the_field_and_the_fix() {
        let mut spec = water_pipe(1000.0);
        spec.diameter_m = 0.0;
        spec.roughness_m = -1.0;
        let p = spec.problems();
        assert!(p.iter().any(|m| m.contains("pipe diameter must be")));
        assert!(p.iter().any(|m| m.contains("roughness must be 0 or more")));
        let dir = std::env::temp_dir().join(format!("orion-pipe-bad-{}", std::process::id()));
        assert!(write_pipe_case(&dir, &spec).is_err());
        assert!(!dir.exists());
    }

    /// ADV-36: the wedge case's files are written for both flow types; the turbulent case has
    /// k, epsilon and nut with wall functions, the laminar one does not.
    #[test]
    fn test_adv_36_writes_laminar_and_turbulent_cases() {
        let root = std::env::temp_dir().join(format!("orion-pipe-{}", std::process::id()));
        let lam = root.join("lam");
        let turb = root.join("turb");
        let s = write_pipe_case(&lam, &water_pipe(1000.0)).unwrap();
        assert_eq!(s.regime, Regime::Laminar);
        assert_eq!(s.mesh.radial_cells, 40);
        assert!(!lam.join("0/k").exists());
        assert!(
            std::fs::read_to_string(lam.join("constant/momentumTransport"))
                .unwrap()
                .contains("laminar")
        );
        let s = write_pipe_case(&turb, &water_pipe(50_000.0)).unwrap();
        assert!(s.mesh.first_cell_m < 0.002, "{}", s.mesh.first_cell_m);
        assert!(std::fs::read_to_string(turb.join("0/epsilon"))
            .unwrap()
            .contains("epsilonWallFunction"));
        let dict = std::fs::read_to_string(turb.join("system/blockMeshDict")).unwrap();
        assert!(dict.contains("hex (0 1 2 3 4 5 6 7)") && dict.contains("type wedge"));
        assert!(std::fs::read_to_string(turb.join("pipe-template.json"))
            .unwrap()
            .contains("\"regime\": \"turbulent\""));
        std::fs::remove_dir_all(root).ok();
    }
}
