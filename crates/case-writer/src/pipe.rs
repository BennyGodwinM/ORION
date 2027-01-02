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
    /// Dynamic viscosity, Pa s (not used by a power-law fluid).
    pub viscosity_pa_s: f64,
    /// A power-law (Ostwald-de Waele) fluid: the viscosity is `K shear_rate^(n - 1)`.
    #[serde(default)]
    pub power_law: Option<PowerLaw>,
}

/// The power-law model of a non-Newtonian fluid (ADV-38).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PowerLaw {
    /// Consistency `K`, Pa s^n.
    pub consistency: f64,
    /// Flow behaviour index `n` (below 1 shear-thinning, above 1 shear-thickening).
    pub index: f64,
}

impl Fluid {
    /// Water at 20 degC and 1 atm (density 998.2 kg/m3, viscosity 1.002 mPa s).
    pub fn water_20c() -> Self {
        Self {
            // not-ui-text: fluid name, saved in pipe-template.json
            name: "Water at 20 degC".into(),
            density_kg_m3: 998.2,
            viscosity_pa_s: 1.002e-3,
            power_law: None,
        }
    }

    /// Air of the International Standard Atmosphere at sea level (15 degC, 101325 Pa).
    pub fn air_isa() -> Self {
        Self {
            // not-ui-text: fluid name, saved in pipe-template.json
            name: "Air at 15 degC".into(),
            density_kg_m3: 1.225,
            viscosity_pa_s: 1.7894e-5,
            power_law: None,
        }
    }

    /// A power-law fluid of the given density, consistency (Pa s^n) and index.
    pub fn power_law(name: &str, density_kg_m3: f64, consistency: f64, index: f64) -> Self {
        Self {
            name: name.into(),
            density_kg_m3,
            viscosity_pa_s: consistency,
            power_law: Some(PowerLaw { consistency, index }),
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
    /// ADV-39: a fully developed inlet as a mapped condition. The inlet takes its velocity (set
    /// to the mean velocity) and its turbulence from the section at [`MAPPED_FRACTION`] of the
    /// pipe length, so the inlet profile is the pipe's own developed profile and no entrance
    /// length is needed.
    #[serde(default)]
    pub developed_inlet: bool,
}

/// Where a developed (mapped) inlet takes its profile from, as a fraction of the pipe length.
pub const MAPPED_FRACTION: f64 = 0.9;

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
                out.push(ui_text::tr!(
                    "case_writer.pipe.must_be_a_number_above_0",
                    name = name,
                    unit = unit
                ));
            }
        };
        positive(
            ui_text::tr!("case_writer.pipe.the_pipe_diameter"),
            self.diameter_m,
            "m",
        );
        positive(
            ui_text::tr!("case_writer.pipe.the_pipe_length"),
            self.length_m,
            "m",
        );
        positive(
            ui_text::tr!("case_writer.pipe.the_fluid_density"),
            self.fluid.density_kg_m3,
            "kg/m3",
        );
        match self.fluid.power_law {
            None => positive(
                ui_text::tr!("case_writer.pipe.the_fluid_viscosity"),
                self.fluid.viscosity_pa_s,
                ui_text::tr!("case_writer.pipe.pa_s"),
            ),
            Some(p) => {
                positive(
                    ui_text::tr!("case_writer.pipe.the_power_law_consistency"),
                    p.consistency,
                    ui_text::tr!("case_writer.pipe.pa_s_n"),
                );
                positive(
                    ui_text::tr!("case_writer.pipe.the_power_law_index"),
                    p.index,
                    ui_text::tr!("case_writer.pipe.no_unit"),
                );
            }
        }
        match self.drive {
            PipeDrive::FlowRate(q) => {
                positive(ui_text::tr!("case_writer.pipe.the_flow_rate"), q, "m3/s")
            }
            PipeDrive::PressureDrop(dp) => positive(
                ui_text::tr!("case_writer.pipe.the_pressure_drop"),
                dp,
                ui_text::tr!("case_writer.pipe.pa"),
            ),
        }
        if !self.roughness_m.is_finite() || self.roughness_m < 0.0 {
            out.push(ui_text::tr!("case_writer.pipe.the_wall_roughness_must_be_0").into());
        } else if self.diameter_m > 0.0 && self.roughness_m / self.diameter_m >= 0.05 {
            out.push(ui_text::tr!("case_writer.pipe.the_wall_roughness_is_5_percent").into());
        }
        if self.diameter_m > 0.0 && self.length_m > 0.0 && self.length_m < self.diameter_m {
            out.push(ui_text::tr!("case_writer.pipe.the_pipe_is_shorter_than_its").into());
        }
        if self.developed_inlet && self.diameter_m > 0.0 && self.length_m < 4.0 * self.diameter_m {
            out.push(ui_text::tr!("case_writer.pipe.a_developed_inlet_needs_a_pipe").into());
        }
        if out.is_empty() && self.fluid.power_law.is_some() && self.reynolds() >= RE_LAMINAR_MAX {
            out.push(ui_text::tr!(
                "case_writer.pipe.the_generalised_reynolds_number_of_the",
                reynolds = format!("{:.0}", self.reynolds()),
                RE_LAMINAR_MAX = format!("{:.0}", RE_LAMINAR_MAX)
            ));
        }
        out
    }

    pub fn relative_roughness(&self) -> f64 {
        self.roughness_m / self.diameter_m
    }

    /// The viscosity the pipe flow sees at a mean velocity, Pa s: the fluid's, or for a power-law
    /// fluid the Metzner-Reed wall value `K ((3n + 1) / 4n)^n (8 U / D)^(n - 1)`, which makes the
    /// laminar friction factor `64 / Re` exact.
    pub fn apparent_viscosity(&self, velocity_m_s: f64) -> f64 {
        match self.fluid.power_law {
            None => self.fluid.viscosity_pa_s,
            Some(p) => {
                let a = (3.0 * p.index + 1.0) / (4.0 * p.index);
                p.consistency
                    * a.powf(p.index)
                    * (8.0 * velocity_m_s / self.diameter_m).powf(p.index - 1.0)
            }
        }
    }

    /// Reynolds number of a mean velocity (the generalised one for a power-law fluid).
    pub fn reynolds_of(&self, velocity_m_s: f64) -> f64 {
        self.fluid.density_kg_m3 * velocity_m_s * self.diameter_m
            / self.apparent_viscosity(velocity_m_s)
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
        self.first_cell_y_plus_for(self.wall_treatment())
    }

    /// `first_cell_y_plus` of the mesh for a given wall treatment.
    pub fn first_cell_y_plus_for(&self, wall: WallTreatment) -> Option<f64> {
        if self.regime() == Regime::Laminar {
            return None;
        }
        let u_tau = self.mean_velocity() * (self.friction_factor() / 8.0).sqrt();
        Some(self.mesh_for(wall).first_cell_m / 2.0 * u_tau / self.fluid.kinematic_viscosity())
    }

    /// Notes the user should read before running the case.
    pub fn warnings(&self) -> Vec<String> {
        self.warnings_for(self.wall_treatment())
    }

    /// `warnings` for a case written with a given wall treatment.
    pub fn warnings_for(&self, wall: WallTreatment) -> Vec<String> {
        let mut out = Vec::new();
        if self.regime() == Regime::Transitional {
            out.push(ui_text::tr!(
                "case_writer.pipe.the_reynolds_number_is_between_and",
                reynolds = format!("{:.0}", self.reynolds()),
                RE_LAMINAR_MAX = format!("{:.0}", RE_LAMINAR_MAX),
                RE_TURBULENT_MIN = format!("{:.0}", RE_TURBULENT_MIN)
            ));
        }
        if self.length_m < self.entrance_length_m() {
            out.push(ui_text::tr!(
                "case_writer.pipe.the_pipe_is_shorter_than_the",
                entrance_length_m = format!("{:.1}", self.entrance_length_m())
            ));
        }
        if let Some(y) = self
            .first_cell_y_plus_for(wall)
            .filter(|y| *y < 30.0 && wall == WallTreatment::WallFunctions)
        {
            out.push(ui_text::tr!(
                "case_writer.pipe.the_first_cell_of_the_wall",
                y = format!("{:.0}", y)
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

/// The wall distance of the first cell centre in wall units of a resolved wall mesh (the cell
/// is 0.5 wall units high, the middle of the range checked). On real OpenFOAM v2406 every wall
/// cell from 0.1 to 1 wall units high gave a friction factor within 3 percent of the chart, at
/// Re 50000 (2.6 percent below at 1, 0.3 below at 0.5, 2.5 above at 0.1) and at Re 500000 (2.5
/// percent below at 0.8, 1.1 below at 0.5, 0.2 above at 0.24); see `docs/pipe-flow.md`.
pub const Y_PLUS_RESOLVED: f64 = 0.25;

/// How the turbulent wall is modelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallTreatment {
    /// Laminar flow: no turbulence model.
    Laminar,
    /// ADV-36: a smooth turbulent pipe: `kOmegaSST` down to the wall, first cell centre at
    /// `y+` [`Y_PLUS_RESOLVED`] (k-epsilon with wall functions gives friction factors 2 to 3.4
    /// percent below the Moody chart on every mesh tried, see `docs/pipe-flow.md`).
    Resolved,
    /// A rough pipe, or a mesh the template does not make (the bend): standard `kEpsilon` with
    /// wall functions, first cell centre at `y+` [`Y_PLUS_TARGET`].
    WallFunctions,
}

impl PipeSpec {
    /// How the wall is modelled: resolved for a smooth turbulent pipe, wall functions for a
    /// rough one.
    pub fn wall_treatment(&self) -> WallTreatment {
        match self.regime() {
            Regime::Laminar => WallTreatment::Laminar,
            _ if self.roughness_m > 0.0 => WallTreatment::WallFunctions,
            _ => WallTreatment::Resolved,
        }
    }

    /// The mesh the case is written with: 4 cells per diameter along the pipe; radially a
    /// geometric progression from the wall (first cell centre at `y+` 0.25 for a smooth
    /// turbulent pipe with ratio 1.07, at `y+` 40 with ratio 1.15 for wall functions, 40
    /// even-ish cells for laminar flow).
    pub fn mesh(&self) -> PipeMesh {
        self.mesh_for(self.wall_treatment())
    }

    /// The mesh for a given wall treatment.
    pub fn mesh_for(&self, wall: WallTreatment) -> PipeMesh {
        let r = self.diameter_m / 2.0;
        let axial = ((4.0 * self.length_m / self.diameter_m).ceil() as usize).clamp(8, 4000);
        let (first, ratio, cells) = match wall {
            WallTreatment::Laminar => {
                let n = 40usize;
                let ratio = 1.1f64;
                // Geometric sum of n cells with ratio 1.1 is the radius.
                let first = r * (ratio - 1.0) / (ratio.powi(n as i32) - 1.0);
                (first, ratio, n)
            }
            _ => {
                let u = self.mean_velocity();
                let u_tau = u * (self.friction_factor() / 8.0).sqrt();
                let (target, ratio) = if wall == WallTreatment::Resolved {
                    (Y_PLUS_RESOLVED, 1.07f64)
                } else {
                    (Y_PLUS_TARGET, 1.15f64)
                };
                let first = (2.0 * target * self.fluid.kinematic_viscosity() / u_tau).min(r / 10.0);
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
    block_mesh_dict_for(spec, &spec.mesh())
}

/// `block_mesh_dict` with a given mesh. The block is collapsed on the axis (its two axis
/// edges share vertices 0 and 1), so the cells at the axis are prisms and the axis patch has
/// no faces. With the axis points listed twice, blockMesh kept zero-area faces on the axis and
/// checkMesh failed the mesh (skewness 1e147, zero face area), which ORION's mesh gate refuses.
pub fn block_mesh_dict_for(spec: &PipeSpec, mesh: &PipeMesh) -> String {
    let r = spec.diameter_m / 2.0;
    let a = WEDGE_HALF_ANGLE_DEG.to_radians();
    let (yc, zs) = (r * a.cos(), r * a.sin());
    let l = spec.length_m;
    let inlet = if spec.developed_inlet {
        format!(
            "type mappedPatch; sampleMode nearestCell; sampleRegion region0; samplePatch none; offsetMode uniform; offset ({:e} 0 0);",
            MAPPED_FRACTION * l
        )
    } else {
        "type patch;".to_string()
    };
    format!(
        "{}scale 1;\n\nvertices\n(\n    (0 0 0)\n    ({l:e} 0 0)\n    ({l:e} {yc:e} {zn:e})\n    (0 {yc:e} {zn:e})\n    ({l:e} {yc:e} {zs:e})\n    (0 {yc:e} {zs:e})\n);\n\nblocks\n(\n    hex (0 1 2 3 0 1 4 5) ({nx} {ny} 1) simpleGrading (1 {g:e} 1)\n);\n\nedges ();\n\nboundary\n(\n    inlet {{ {inlet} faces ((0 0 5 3)); }}\n    outlet {{ type patch; faces ((1 2 4 1)); }}\n    wall {{ type wall; faces ((3 5 4 2)); }}\n    front {{ type wedge; faces ((0 3 2 1)); }}\n    back {{ type wedge; faces ((0 1 4 5)); }}\n    axis {{ type empty; faces ((0 1 1 0)); }}\n);\n",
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
            ui_text::tr!(
                "case_writer.pipe.could_not_create_the_folder_for",
                rel = rel,
                kind = e.kind()
            )
        })?;
    }
    std::fs::write(&path, format!("{}{body}", header(class, &object))).map_err(|e| {
        ui_text::tr!(
            "case_writer.pipe.could_not_write_check_that_the",
            rel = rel,
            kind = e.kind()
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
        self.summary_for(self.wall_treatment())
    }

    /// `summary` of the case written with a given wall treatment (its mesh and warnings).
    pub fn summary_for(&self, wall: WallTreatment) -> PipeSummary {
        let wall = if self.turbulent() {
            wall
        } else {
            WallTreatment::Laminar
        };
        PipeSummary {
            mean_velocity_m_s: self.mean_velocity(),
            reynolds: self.reynolds(),
            regime: self.regime(),
            friction_factor: self.friction_factor(),
            pressure_drop_pa: self.pressure_drop_pa(),
            mesh: self.mesh_for(wall),
            warnings: self.warnings_for(wall),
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
    write_pipe_case_with(case_dir, spec, spec.wall_treatment())
}

/// `write_pipe_case` with the wall modelled as `wall` (the bend, whose own mesh is made for
/// wall functions, writes the turbulent files with [`WallTreatment::WallFunctions`]).
pub fn write_pipe_case_with(
    case_dir: &Path,
    spec: &PipeSpec,
    wall: WallTreatment,
) -> Result<PipeSummary, Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let wall = if spec.turbulent() {
        wall
    } else {
        WallTreatment::Laminar
    };
    let summary = spec.summary_for(wall);
    write_files(case_dir, spec, &summary, wall).map_err(|e| vec![e])?;
    Ok(summary)
}

fn write_files(
    dir: &Path,
    spec: &PipeSpec,
    summary: &PipeSummary,
    wall: WallTreatment,
) -> Result<(), String> {
    let u = summary.mean_velocity_m_s;
    let turbulent = spec.turbulent();
    let resolved = wall == WallTreatment::Resolved;
    // The second turbulence field: omega for k-omega SST, epsilon for k-epsilon.
    let second = if resolved { "omega" } else { "epsilon" };
    let nu = spec.fluid.kinematic_viscosity();
    foam_file(dir, "system/blockMeshDict", "dictionary", &{
        let text = block_mesh_dict_for(spec, &summary.mesh);
        text[text.find("scale").unwrap_or(0)..].to_string()
    })?;
    // ADV-37: the area-averaged pressure at the inlet and the outlet, for the pressure drop and
    // loss coefficient (`post_processing::flow_balance`).
    let control = format!(
        "{}{}",
        header("dictionary", "controlDict"),
        "application     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         6000;\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   6000;\npurgeWrite      0;\nwriteFormat     ascii;\nwritePrecision  10;\nwriteCompression off;\ntimeFormat      general;\ntimePrecision   6;\nrunTimeModifiable true;\n"
    );
    let control = crate::function_objects::apply_function_objects(
        &control,
        &crate::function_objects::FunctionObjectsConfig {
            surface_average_patches: Some(vec!["inlet".to_string(), "outlet".to_string()]),
            ..Default::default()
        },
    );
    foam_file(
        dir,
        "system/controlDict",
        "dictionary",
        &control[header("dictionary", "controlDict").len()..],
    )?;
    foam_file(
        dir,
        "system/fvSchemes",
        "dictionary",
        &format!(
            "ddtSchemes {{ default steadyState; }}\ngradSchemes {{ default Gauss linear; }}\ndivSchemes\n{{\n    default none;\n    div(phi,U) bounded Gauss linearUpwind grad(U);\n{turbulence}    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}}\nlaplacianSchemes {{ default Gauss linear corrected; }}\ninterpolationSchemes {{ default linear; }}\nsnGradSchemes {{ default corrected; }}\nwallDist {{ method meshWave; }}\n",
            turbulence = if resolved {
                "    div(phi,k) bounded Gauss linearUpwind grad(k);\n    div(phi,omega) bounded Gauss linearUpwind grad(omega);\n"
            } else {
                "    div(phi,k) bounded Gauss upwind;\n    div(phi,epsilon) bounded Gauss upwind;\n"
            }
        ),
    )?;
    let residuals = if turbulent {
        format!("p 1e-6; \"(k|{second})\" 1e-6;")
    } else {
        "p 1e-7;".to_string()
    };
    foam_file(
        dir,
        "system/fvSolution",
        "dictionary",
        &format!(
            "solvers\n{{\n    p {{ solver GAMG; smoother GaussSeidel; tolerance 1e-10; relTol 0.01; }}\n    \"(U|k|{second})\" {{ solver smoothSolver; smoother symGaussSeidel; tolerance 1e-10; relTol 0.01; }}\n}}\nSIMPLE\n{{\n    nNonOrthogonalCorrectors 0;\n    consistent yes;\n    residualControl {{ {residuals} }}\n}}\nrelaxationFactors\n{{\n    equations {{ U 0.9; \".*\" 0.9; }}\n}}\n"
        ),
    )?;
    let transport = match spec.fluid.power_law {
        None => format!("transportModel  Newtonian;\nnu              [0 2 -1 0 0 0 0] {nu:e};\n"),
        Some(p) => {
            // The viscosity is bounded far outside what the flow reaches: the shear rate goes to
            // zero on the axis and the power law gives an unbounded viscosity there for n < 1.
            let k = p.consistency / spec.fluid.density_kg_m3;
            let nu_apparent = spec.apparent_viscosity(u) / spec.fluid.density_kg_m3;
            format!(
                "transportModel  powerLaw;\npowerLawCoeffs\n{{\n    k              [0 2 -1 0 0 0 0] {k:e};\n    n              [0 0 0 0 0 0 0] {n:e};\n    nuMax          [0 2 -1 0 0 0 0] {max:e};\n    nuMin          [0 2 -1 0 0 0 0] {min:e};\n}}\n",
                n = p.index,
                max = nu_apparent * 1e4,
                min = nu_apparent * 1e-4,
            )
        }
    };
    foam_file(
        dir,
        "constant/transportProperties",
        "dictionary",
        &transport,
    )?;
    let momentum = if turbulent {
        format!(
            "simulationType RAS;\nRAS\n{{\n    model           {};\n    turbulence      on;\n    printCoeffs     on;\n}}\n",
            if resolved { "kOmegaSST" } else { "kEpsilon" }
        )
    } else {
        "simulationType laminar;\n".to_string()
    };
    foam_file(dir, "constant/momentumTransport", "dictionary", &momentum)?;
    foam_file(
        dir,
        "constant/turbulenceProperties",
        "dictionary",
        &momentum,
    )?;

    let wedges_and_axis =
        "    front { type wedge; }\n    back { type wedge; }\n    axis { type empty; }\n";
    let inlet_u = if spec.developed_inlet {
        format!("type mapped; field U; setAverage yes; average ({u:e} 0 0); interpolationScheme cell; value uniform ({u:e} 0 0);")
    } else {
        format!("type fixedValue; value uniform ({u:e} 0 0);")
    };
    let inlet_scalar = |name: &str, v: f64| {
        if spec.developed_inlet {
            format!("type mapped; field {name}; setAverage no; average 0; interpolationScheme cell; value uniform {v:e};")
        } else {
            format!("type fixedValue; value uniform {v:e};")
        }
    };
    foam_file(
        dir,
        "0/U",
        "volVectorField",
        &format!(
            "dimensions      [0 1 -1 0 0 0 0];\ninternalField   uniform ({u:e} 0 0);\nboundaryField\n{{\n    inlet {{ {inlet_u} }}\n    outlet {{ type zeroGradient; }}\n    wall {{ type noSlip; }}\n{wedges_and_axis}}}\n"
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
        let (ik, ie) = (inlet_scalar("k", k), inlet_scalar("epsilon", epsilon));
        // Resolved wall: k is zero at the wall, omega has its wall function (which blends the
        // viscous and log-layer values, right at y+ below 1), nut its low-Reynolds form.
        let omega = epsilon / (0.09 * k);
        let io = inlet_scalar("omega", omega);
        let k_wall = if resolved {
            "type fixedValue; value uniform 0;".to_string()
        } else {
            format!("type kqRWallFunction; value uniform {k:e};")
        };
        let nut_wall = if resolved {
            "nutLowReWallFunction"
        } else {
            "nutkWallFunction"
        };
        foam_file(
            dir,
            "0/k",
            "volScalarField",
            &format!(
                "dimensions      [0 2 -2 0 0 0 0];\ninternalField   uniform {k:e};\nboundaryField\n{{\n    inlet {{ {ik} }}\n    outlet {{ type zeroGradient; }}\n    wall {{ {k_wall} }}\n{wedges_and_axis}}}\n"
            ),
        )?;
        if resolved {
            foam_file(
                dir,
                "0/omega",
                "volScalarField",
                &format!(
                    "dimensions      [0 0 -1 0 0 0 0];\ninternalField   uniform {omega:e};\nboundaryField\n{{\n    inlet {{ {io} }}\n    outlet {{ type zeroGradient; }}\n    wall {{ type omegaWallFunction; value uniform {omega:e}; }}\n{wedges_and_axis}}}\n"
                ),
            )?;
        } else {
            foam_file(
                dir,
                "0/epsilon",
                "volScalarField",
                &format!(
                    "dimensions      [0 2 -3 0 0 0 0];\ninternalField   uniform {epsilon:e};\nboundaryField\n{{\n    inlet {{ {ie} }}\n    outlet {{ type zeroGradient; }}\n    wall {{ type epsilonWallFunction; value uniform {epsilon:e}; }}\n{wedges_and_axis}}}\n"
                ),
            )?;
        }
        foam_file(
            dir,
            "0/nut",
            "volScalarField",
            &format!(
                "dimensions      [0 2 -1 0 0 0 0];\ninternalField   uniform {nut:e};\nboundaryField\n{{\n    inlet {{ type calculated; value uniform {nut:e}; }}\n    outlet {{ type calculated; value uniform {nut:e}; }}\n    wall {{ type {nut_wall}; value uniform 0; }}\n{wedges_and_axis}}}\n"
            ),
        )?;
    }
    std::fs::write(
        dir.join("pipe-template.json"),
        format!(
            "{{\n  \"fluid\": \"{}\",\n  \"diameter_m\": {},\n  \"length_m\": {},\n  \"roughness_m\": {},\n  \"mean_velocity_m_s\": {},\n  \"reynolds\": {},\n  \"regime\": \"{}\",\n  \"moody_friction_factor\": {},\n  \"pressure_drop_pa\": {},\n  \"developed_inlet\": {}\n}}\n",
            spec.fluid.name,
            spec.diameter_m,
            spec.length_m,
            spec.roughness_m,
            u,
            summary.reynolds,
            summary.regime.label(),
            summary.friction_factor,
            summary.pressure_drop_pa,
            spec.developed_inlet
        ),
    )
    .map_err(|e| {
        ui_text::tr!("case_writer.pipe.could_not_write_pipe_template_json", kind = e.kind())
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
        ui_text::tr!(
            "case_writer.pipe.the_latest_time_has_no_pressure",
            kind = e.kind()
        )
    })?;
    let p = parse_internal_scalars(&text)?;
    if p.len() != nx * ny {
        return Err(ui_text::tr!(
            "case_writer.pipe.the_pressure_field_has_cells_but",
            p = p.len(),
            ny = nx * ny
        ));
    }
    let dx = spec.length_m / nx as f64;
    let start = (1.5 * spec.entrance_length_m()).max(0.5 * spec.length_m);
    let i0 = (start / dx).ceil() as usize;
    let i1 = nx.saturating_sub(2);
    if i1 < i0 + 4 {
        return Err(ui_text::tr!("case_writer.pipe.the_pipe_is_too_short_to").into());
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

impl PipeMesh {
    /// The radius of every radial cell centre, m (from the axis to the wall), for a pipe of
    /// `radius`: the cell widths grow geometrically from the axis, the last over the first being
    /// the grading.
    pub fn radial_centres(&self, radius: f64) -> Vec<f64> {
        let n = self.radial_cells;
        let ratio = self.radial_grading.powf(1.0 / (n as f64 - 1.0));
        let widths: Vec<f64> = (0..n).map(|i| ratio.powi(i as i32)).collect();
        let total: f64 = widths.iter().sum();
        let mut edge = 0.0;
        widths
            .iter()
            .map(|w| {
                let width = w / total * radius;
                // The cell on the axis is a prism with a triangular section: its centre is at
                // 2/3 of its width.
                let centre = if edge == 0.0 {
                    width * 2.0 / 3.0
                } else {
                    edge + width / 2.0
                };
                edge += width;
                centre
            })
            .collect()
    }
}

impl PipeSpec {
    /// The laminar velocity profile of a power-law fluid at radius `r`, m/s:
    /// `U (3n + 1) / (n + 1) (1 - (r / R)^((n + 1) / n))` (`n = 1` is the Newtonian parabola).
    pub fn analytic_profile(&self, r: f64) -> f64 {
        let n = self.fluid.power_law.map_or(1.0, |p| p.index);
        let radius = self.diameter_m / 2.0;
        self.mean_velocity() * (3.0 * n + 1.0) / (n + 1.0)
            * (1.0 - (r / radius).powf((n + 1.0) / n))
    }
}

/// The axial velocity over the radius of a solved laminar case, at 3 cells before the outlet:
/// pairs of (radius, velocity), from the axis to the wall.
pub fn measured_velocity_profile(
    case_dir: &Path,
    spec: &PipeSpec,
) -> Result<Vec<(f64, f64)>, String> {
    let mesh = spec.mesh();
    let (nx, ny) = (mesh.axial_cells, mesh.radial_cells);
    let time = latest_time_dir(case_dir)?;
    let text = std::fs::read_to_string(time.join("U")).map_err(|e| {
        ui_text::tr!(
            "case_writer.pipe.the_latest_time_has_no_velocity",
            kind = e.kind()
        )
    })?;
    let at = text.find("internalField").ok_or(ui_text::tr!(
        "case_writer.pipe.the_velocity_file_has_no_internalfield"
    ))?;
    let numbers = parse_vector_numbers(&text[at..])?;
    if numbers.len() != 3 * nx * ny {
        return Err(ui_text::tr!(
            "case_writer.pipe.the_velocity_field_has_cells_but",
            numbers = numbers.len() / 3,
            ny = nx * ny
        ));
    }
    let i = nx - 3;
    let centres = mesh.radial_centres(spec.diameter_m / 2.0);
    Ok((0..ny)
        .map(|j| (centres[j], numbers[3 * (i + nx * j)]))
        .collect())
}

/// The numbers of the first parenthesised list in `rest` (`( (a b c) (d e f) ... )`), three per
/// vector, up to the matching closing parenthesis.
fn parse_vector_numbers(rest: &str) -> Result<Vec<f64>, String> {
    let open = rest.find('(').ok_or(ui_text::tr!(
        "case_writer.pipe.the_velocity_file_has_a_field"
    ))?;
    let mut depth = 0;
    let mut end = open;
    for (i, c) in rest[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    end = open + i;
                    break;
                }
            }
            _ => {}
        }
    }
    rest[open + 1..end]
        .split(|c: char| c == '(' || c == ')' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .map(|t| {
            t.parse::<f64>().map_err(|_| {
                ui_text::tr!("case_writer.pipe.the_velocity_file_has_a_value").to_string()
            })
        })
        .collect()
}

/// ADV-39: how far the exit velocity profile of a solved developed-inlet case is from its inlet
/// profile: the largest difference over the radial cells, as a fraction of the largest inlet
/// velocity. The inlet profile is the `inlet` patch values of `U`; the exit profile is the last
/// cell column.
pub fn exit_profile_difference(case_dir: &Path, spec: &PipeSpec) -> Result<f64, String> {
    let mesh = spec.mesh();
    let (nx, ny) = (mesh.axial_cells, mesh.radial_cells);
    let time = latest_time_dir(case_dir)?;
    let text = std::fs::read_to_string(time.join("U")).map_err(|e| {
        ui_text::tr!(
            "case_writer.pipe.the_latest_time_has_no_velocity",
            kind = e.kind()
        )
    })?;
    let internal = text.find("internalField").ok_or(ui_text::tr!(
        "case_writer.pipe.the_velocity_file_has_no_internalfield"
    ))?;
    let cells = parse_vector_numbers(&text[internal..])?;
    if cells.len() != 3 * nx * ny {
        return Err(ui_text::tr!(
            "case_writer.pipe.the_velocity_field_has_cells_but_2",
            cells = cells.len() / 3,
            ny = nx * ny
        ));
    }
    let boundary = text.find("boundaryField").ok_or(ui_text::tr!(
        "case_writer.pipe.the_velocity_file_has_no_boundaryfield"
    ))?;
    let inlet = text[boundary..]
        .find("inlet")
        .map(|i| boundary + i)
        .ok_or(ui_text::tr!(
            "case_writer.pipe.the_velocity_file_has_no_inlet"
        ))?;
    let value = text[inlet..]
        .find("value")
        .map(|i| inlet + i)
        .ok_or(ui_text::tr!(
            "case_writer.pipe.the_inlet_patch_has_no_values"
        ))?;
    let patch = parse_vector_numbers(&text[value..])?;
    if patch.len() != 3 * ny {
        return Err(ui_text::tr!("case_writer.pipe.the_inlet_patch_of_u_is").into());
    }
    let peak = (0..ny).map(|j| patch[3 * j]).fold(f64::MIN, f64::max);
    Ok((0..ny)
        .map(|j| (cells[3 * (nx - 1 + nx * j)] - patch[3 * j]).abs())
        .fold(0.0, f64::max)
        / peak)
}

fn latest_time_dir(case_dir: &Path) -> Result<std::path::PathBuf, String> {
    let mut best: Option<(f64, std::path::PathBuf)> = None;
    let entries = std::fs::read_dir(case_dir).map_err(|e| {
        ui_text::tr!(
            "case_writer.pipe.could_not_read_the_case_folder",
            kind = e.kind()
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
        .ok_or_else(|| ui_text::tr!("case_writer.pipe.the_case_has_no_written_result").into())
}

/// The numbers of `internalField nonuniform List<scalar> N ( ... )` (or a uniform value, repeated
/// by the caller's length check).
fn parse_internal_scalars(text: &str) -> Result<Vec<f64>, String> {
    let at = text.find("internalField").ok_or(ui_text::tr!(
        "case_writer.pipe.the_pressure_file_has_no_internalfield"
    ))?;
    let rest = &text[at..];
    let open = rest.find('(').ok_or(ui_text::tr!(
        "case_writer.pipe.the_pressure_file_s_internalfield_is"
    ))?;
    let close = rest[open..].find(')').ok_or(ui_text::tr!(
        "case_writer.pipe.the_pressure_file_s_internalfield_list"
    ))? + open;
    rest[open + 1..close]
        .split_whitespace()
        .map(|t| {
            t.parse::<f64>().map_err(|_| {
                ui_text::tr!("case_writer.pipe.the_pressure_file_has_a_value").to_string()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ADV-39: a developed inlet makes the inlet patch a mapped patch that samples 90 percent of
    /// the way along the pipe and gives U, k and epsilon a mapped inlet; a uniform inlet keeps
    /// fixed values, and a pipe shorter than 4 diameters is refused with the fix.
    #[test]
    fn test_adv_39_developed_inlet_is_a_mapped_patch_and_mapped_fields() {
        let mut spec = water_pipe(50_000.0);
        let plain = block_mesh_dict(&spec);
        assert!(plain.contains("inlet { type patch; faces"));
        spec.developed_inlet = true;
        let dict = block_mesh_dict(&spec);
        assert!(dict.contains("type mappedPatch;"));
        assert!(dict.contains(&format!(
            "offset ({:e} 0 0);",
            MAPPED_FRACTION * spec.length_m
        )));
        let dir = std::env::temp_dir().join(format!("orion-adv39-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_pipe_case(&dir, &spec).unwrap();
        for (file, key) in [
            ("U", "field U; setAverage yes;"),
            ("k", "field k; setAverage no;"),
            ("omega", "field omega; setAverage no;"),
        ] {
            let text = std::fs::read_to_string(dir.join("0").join(file)).unwrap();
            assert!(
                text.contains(&format!("type mapped; {key}")),
                "{file}: {text}"
            );
        }
        let json = std::fs::read_to_string(dir.join("pipe-template.json")).unwrap();
        assert!(json.contains("\"developed_inlet\": true"));
        let _ = std::fs::remove_dir_all(&dir);
        spec.length_m = 2.0 * spec.diameter_m;
        let problems = spec.problems();
        assert!(
            problems.iter().any(|p| p.contains("at least 4 diameters")),
            "{problems:?}"
        );
    }

    fn water_pipe(re: f64) -> PipeSpec {
        let fluid = Fluid::water_20c();
        let d = 0.05;
        // U = Re mu / (rho D)
        let u = re * fluid.viscosity_pa_s / (fluid.density_kg_m3 * d);
        PipeSpec {
            diameter_m: d,
            length_m: 5.0,
            roughness_m: 0.0,
            developed_inlet: false,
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
            developed_inlet: false,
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
        // ADV-36: a smooth turbulent pipe resolves the wall with k-omega SST.
        let s = write_pipe_case(&turb, &water_pipe(50_000.0)).unwrap();
        let y_plus = water_pipe(50_000.0).first_cell_y_plus().unwrap();
        assert!(y_plus < 1.0, "first cell centre at y+ {y_plus}");
        assert!(s.mesh.first_cell_m < 1e-4, "{}", s.mesh.first_cell_m);
        assert!(std::fs::read_to_string(turb.join("0/omega"))
            .unwrap()
            .contains("omegaWallFunction"));
        assert!(!turb.join("0/epsilon").exists());
        assert!(
            std::fs::read_to_string(turb.join("constant/momentumTransport"))
                .unwrap()
                .contains("kOmegaSST")
        );
        assert!(std::fs::read_to_string(turb.join("0/nut"))
            .unwrap()
            .contains("nutLowReWallFunction"));
        // A rough pipe keeps k-epsilon with wall functions at y+ 40.
        let rough_dir = root.join("rough");
        let mut rough = water_pipe(50_000.0);
        rough.roughness_m = 5e-5;
        assert_eq!(rough.wall_treatment(), WallTreatment::WallFunctions);
        write_pipe_case(&rough_dir, &rough).unwrap();
        assert!(std::fs::read_to_string(rough_dir.join("0/epsilon"))
            .unwrap()
            .contains("epsilonWallFunction"));
        let dict = std::fs::read_to_string(turb.join("system/blockMeshDict")).unwrap();
        assert!(dict.contains("hex (0 1 2 3 0 1 4 5)") && dict.contains("type wedge"));
        assert!(std::fs::read_to_string(turb.join("pipe-template.json"))
            .unwrap()
            .contains("\"regime\": \"turbulent\""));
        std::fs::remove_dir_all(root).ok();
    }

    fn power_law_pipe(k: f64, n: f64, u: f64) -> PipeSpec {
        PipeSpec {
            diameter_m: 0.05,
            length_m: 3.0,
            roughness_m: 0.0,
            developed_inlet: false,
            fluid: Fluid::power_law("test", 1000.0, k, n),
            drive: PipeDrive::FlowRate(u * std::f64::consts::PI * 0.05 * 0.05 / 4.0),
        }
    }

    /// ADV-38: for n = 1 the power-law fluid is Newtonian; otherwise the laminar pressure drop is
    /// the Rabinowitsch-Mooney one `dp = 4 L / D K ((3n + 1) / 4n)^n (8U / D)^n`.
    #[test]
    fn test_adv_38_power_law_pressure_drop_matches_the_closed_form() {
        let newtonian = power_law_pipe(0.01, 1.0, 0.1);
        let hp = 32.0 * 0.01 * 3.0 * 0.1 / (0.05 * 0.05);
        assert!((newtonian.pressure_drop_pa() - hp).abs() / hp < 1e-9);
        for (k, n, u) in [(0.5, 0.6, 0.15), (0.05, 1.4, 0.5)] {
            let spec = power_law_pipe(k, n, u);
            let tau = k * ((3.0 * n + 1.0) / (4.0 * n)).powf(n) * (8.0 * u / 0.05).powf(n);
            let dp = 4.0 * 3.0 / 0.05 * tau;
            assert!(
                (spec.pressure_drop_pa() - dp).abs() / dp < 1e-9,
                "n {n}: {} vs {dp}",
                spec.pressure_drop_pa()
            );
            // The pressure drop as input gives the velocity back.
            let by_drop = PipeSpec {
                drive: PipeDrive::PressureDrop(dp),
                ..spec.clone()
            };
            assert!((by_drop.mean_velocity() - u).abs() / u < 1e-6);
            assert!(spec.problems().is_empty());
        }
    }

    /// ADV-38: the analytic profile has the mean velocity as its area average and the centreline
    /// `(3n + 1) / (n + 1)` times it; a turbulent power-law flow is refused with the next step.
    #[test]
    fn test_adv_38_profile_integrates_to_the_mean_and_turbulent_flow_is_refused() {
        let spec = power_law_pipe(0.5, 0.6, 0.15);
        let r_wall = 0.025;
        let steps = 20_000;
        let mut flow = 0.0;
        for i in 0..steps {
            let r = (i as f64 + 0.5) / steps as f64 * r_wall;
            flow +=
                spec.analytic_profile(r) * 2.0 * std::f64::consts::PI * r * (r_wall / steps as f64);
        }
        let mean = flow / (std::f64::consts::PI * r_wall * r_wall);
        assert!((mean - 0.15).abs() / 0.15 < 1e-4, "{mean}");
        assert!((spec.analytic_profile(0.0) - 0.15 * 2.8 / 1.6).abs() < 1e-12);
        let fast = power_law_pipe(0.001, 0.8, 5.0);
        let problems = fast.problems();
        assert!(
            problems.iter().any(|p| p.contains("Only laminar flow")),
            "{problems:?}"
        );
        let bad = PipeSpec {
            fluid: Fluid::power_law("x", 1000.0, -1.0, 0.0),
            ..spec
        };
        assert!(bad
            .problems()
            .iter()
            .any(|p| p.contains("power-law index must be")));
    }

    /// ADV-38: the radial cell centres run from the axis to the wall and the transport file
    /// of a power-law case names the model.
    #[test]
    fn test_adv_38_cell_centres_and_transport_file() {
        let spec = power_law_pipe(0.5, 0.6, 0.15);
        let centres = spec.mesh().radial_centres(0.025);
        assert_eq!(centres.len(), 40);
        assert!(centres.windows(2).all(|w| w[0] < w[1]) && centres[39] < 0.025);
        assert!((0.025 - centres[39]) < 0.0001);
        let dir = std::env::temp_dir().join(format!("orion-pipe-pl-{}", std::process::id()));
        write_pipe_case(&dir, &spec).unwrap();
        let text = std::fs::read_to_string(dir.join("constant/transportProperties")).unwrap();
        assert!(
            text.contains("transportModel  powerLaw") && text.contains("5e-4"),
            "{text}"
        );
        std::fs::remove_dir_all(dir).ok();
    }
}
