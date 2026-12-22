//! ADV-10: a two-ramp external compression inlet solved inviscid by `rhoCentralFoam`, and its
//! check against the published oblique shock relations (NACA Report 1135, Ames Research Staff,
//! "Equations, tables and charts for compressible flow", 1953).
//!
//! The case is 2D: a flat lead-in, a first ramp that turns the flow by `delta1`, a second ramp
//! that turns it by `delta2` more, and an outlet just beyond the second ramp's end. The first
//! oblique shock starts at the lead-in's end, the second at the first ramp's end. The inlet's
//! face is the plane at the second ramp's end between the ramp's surface and a height below the
//! second shock (the cowl lip sits there in a shock-on-lip design); `post_processing::
//! inlet_analysis` reads the recovery, distortion and mass flow ratio at that plane.
//!
//! Theory: the total pressure recovery of the two shocks is the product of the two oblique-shock
//! recoveries, `p02/p01 = [(g+1) Mn^2 / ((g-1) Mn^2 + 2)]^(g/(g-1)) [(g+1) / (2 g Mn^2 -
//! (g-1))]^(1/(g-1))` with `Mn = M sin(beta)`, each shock found from the theta-beta-Mach
//! relation. The ideal inlet's terminal normal shock (a duct is not meshed) is shown beside it.

use crate::case_io::{latest_time, read_field, write};
use crate::transonic_airfoil::{internal_scalars, internal_vectors};
use crate::wedge_shock::{gas, oblique_shock_angle_deg};
use case_writer::gas_properties::Energy;
use post_processing::inlet_analysis::{
    analyse_plane, CellData, FreeStream, Gas, InletResult, PlaneSpec,
};
use std::path::Path;

const GAMMA: f64 = 1.4;
/// Thickness of the 2D slab, m.
const DEPTH: f64 = 1e-3;

/// The inlet case (SI units).
#[derive(Clone, Debug, PartialEq)]
pub struct RampSpec {
    pub mach: f64,
    /// Turn at the first and at the second ramp, degrees.
    pub delta1_deg: f64,
    pub delta2_deg: f64,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    /// Lengths along x, m.
    pub lead_in_m: f64,
    pub ramp1_m: f64,
    pub ramp2_m: f64,
    /// Distance from the second ramp's end to the outlet, m.
    pub run_out_m: f64,
    pub height_m: f64,
    /// Cell size, m (uniform).
    pub cell_m: f64,
    pub flow_throughs: f64,
    pub max_courant: f64,
}

impl Default for RampSpec {
    fn default() -> Self {
        RampSpec {
            mach: 3.0,
            delta1_deg: 10.0,
            delta2_deg: 14.0,
            pressure_pa: 101_325.0,
            temperature_k: 300.0,
            lead_in_m: 0.02,
            ramp1_m: 0.08,
            ramp2_m: 0.03,
            run_out_m: 0.01,
            height_m: 0.08,
            cell_m: 4e-4,
            flow_throughs: 6.0,
            max_courant: 0.2,
        }
    }
}

/// Total pressure ratio across an oblique shock of angle `beta_deg` at Mach `m`.
pub fn oblique_p0_ratio(m: f64, beta_deg: f64, g: f64) -> f64 {
    let mn2 = (m * beta_deg.to_radians().sin()).powi(2);
    ((g + 1.0) * mn2 / ((g - 1.0) * mn2 + 2.0)).powf(g / (g - 1.0))
        * ((g + 1.0) / (2.0 * g * mn2 - (g - 1.0))).powf(1.0 / (g - 1.0))
}

/// Mach number behind an oblique shock of angle `beta_deg` that turns the flow by `theta_deg`.
pub fn mach_behind(m: f64, beta_deg: f64, theta_deg: f64, g: f64) -> f64 {
    let mn2 = (m * beta_deg.to_radians().sin()).powi(2);
    let mn_after = (((g - 1.0) * mn2 + 2.0) / (2.0 * g * mn2 - (g - 1.0))).sqrt();
    mn_after / (beta_deg - theta_deg).to_radians().sin()
}

/// The ramp system's theory.
#[derive(Clone, Debug, PartialEq)]
pub struct RampTheory {
    /// Shock angles to the free stream direction (the second one to the first ramp's flow
    /// direction, then turned to the free stream's), degrees.
    pub beta1_deg: f64,
    pub beta2_deg: f64,
    pub beta2_abs_deg: f64,
    pub mach2: f64,
    pub mach3: f64,
    pub recovery1: f64,
    pub recovery2: f64,
    /// `p02 / p01` over both shocks.
    pub recovery: f64,
    /// The same with a terminal normal shock at `mach3`.
    pub recovery_with_normal_shock: f64,
    /// Static pressure, density and temperature behind the second shock over the free stream's.
    pub pressure_ratio: f64,
    pub density_ratio: f64,
}

impl RampSpec {
    pub fn speed_m_s(&self) -> f64 {
        self.mach * gas().speed_of_sound(self.temperature_k)
    }

    pub fn end_time_s(&self) -> f64 {
        self.flow_throughs * self.x_end_m() / self.speed_m_s()
    }

    /// Height of the first ramp's end, and of the second's, m.
    pub fn rises_m(&self) -> (f64, f64) {
        let r1 = self.ramp1_m * self.delta1_deg.to_radians().tan();
        let r2 = r1 + self.ramp2_m * (self.delta1_deg + self.delta2_deg).to_radians().tan();
        (r1, r2)
    }

    /// The x of the ramp corners and the second ramp's end.
    pub fn corner_x_m(&self) -> (f64, f64, f64) {
        let c1 = self.lead_in_m;
        let c2 = c1 + self.ramp1_m;
        (c1, c2, c2 + self.ramp2_m)
    }

    pub fn x_end_m(&self) -> f64 {
        self.corner_x_m().2 + self.run_out_m
    }

    /// Oblique shock theory for the two ramps (`None` when a turn is beyond the detachment angle).
    pub fn theory(&self) -> Option<RampTheory> {
        let g = GAMMA;
        let b1 = oblique_shock_angle_deg(self.mach, self.delta1_deg, g)?;
        let m2 = mach_behind(self.mach, b1, self.delta1_deg, g);
        let b2 = oblique_shock_angle_deg(m2, self.delta2_deg, g)?;
        let m3 = mach_behind(m2, b2, self.delta2_deg, g);
        let (r1, r2) = (
            oblique_p0_ratio(self.mach, b1, g),
            oblique_p0_ratio(m2, b2, g),
        );
        let normal = |m: f64| -> f64 {
            ((g + 1.0) * m * m / ((g - 1.0) * m * m + 2.0)).powf(g / (g - 1.0))
                * ((g + 1.0) / (2.0 * g * m * m - (g - 1.0))).powf(1.0 / (g - 1.0))
        };
        let p_ratio =
            |m: f64, b: f64| 1.0 + 2.0 * g / (g + 1.0) * ((m * b.to_radians().sin()).powi(2) - 1.0);
        let rho_ratio = |m: f64, b: f64| {
            let mn2 = (m * b.to_radians().sin()).powi(2);
            (g + 1.0) * mn2 / ((g - 1.0) * mn2 + 2.0)
        };
        let (p1, p2) = (p_ratio(self.mach, b1), p_ratio(m2, b2));
        let (d1, d2) = (rho_ratio(self.mach, b1), rho_ratio(m2, b2));
        Some(RampTheory {
            beta1_deg: b1,
            beta2_deg: b2,
            beta2_abs_deg: b2 + self.delta1_deg,
            mach2: m2,
            mach3: m3,
            recovery1: r1,
            recovery2: r2,
            recovery: r1 * r2,
            recovery_with_normal_shock: if m3 > 1.0 {
                r1 * r2 * normal(m3)
            } else {
                r1 * r2
            },
            pressure_ratio: p1 * p2,
            density_ratio: d1 * d2,
        })
    }

    /// The heights of the two shocks above the lead-in's line at x, m.
    pub fn shock_heights_at(&self, x: f64, th: &RampTheory) -> (f64, f64) {
        let (c1, c2, _) = self.corner_x_m();
        let (rise1, _) = self.rises_m();
        let s1 = (x - c1) * th.beta1_deg.to_radians().tan();
        let s2 = rise1 + (x - c2) * th.beta2_abs_deg.to_radians().tan();
        (s1, s2)
    }

    /// The inlet's face: the plane at the second ramp's end, the cut from the ramp's surface to
    /// 80 percent of the way to the second shock, and the free stream's capture height that
    /// theory sends through it (m, per unit of depth the slab has).
    pub fn face(&self) -> Option<InletFace> {
        let th = self.theory()?;
        let (_, _, xp) = self.corner_x_m();
        let (_, wall) = self.rises_m();
        let (s1, s2) = self.shock_heights_at(xp, &th);
        if s2 >= s1 {
            return None;
        }
        let hi = wall + 0.8 * (s2 - wall);
        // Mass flow through the vertical segment behind the shocks: rho3 u3 (hi - wall), with
        // the speed along the last ramp's direction and its x component.
        let a_inf = gas().speed_of_sound(self.temperature_k);
        let c3 = a_inf * (1.0 / th.density_ratio * th.pressure_ratio).sqrt();
        let u3 = th.mach3 * c3;
        let turn = (self.delta1_deg + self.delta2_deg).to_radians();
        let mdot_per_depth = th.density_ratio * (u3 * turn.cos()) * (hi - wall);
        let capture_height = mdot_per_depth / self.speed_m_s();
        Some(InletFace {
            x_m: xp,
            y_lo_m: wall,
            y_hi_m: hi,
            capture_height_m: capture_height,
            shock1_height_m: s1,
            shock2_height_m: s2,
        })
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if !(self.mach.is_finite() && self.mach > 1.2) {
            out.push(
                "The Mach number must be above 1.2. Enter a supersonic value such as 3.".into(),
            );
            return out;
        }
        if ![
            self.pressure_pa,
            self.temperature_k,
            self.lead_in_m,
            self.ramp1_m,
            self.ramp2_m,
            self.run_out_m,
            self.height_m,
            self.cell_m,
            self.flow_throughs,
            self.max_courant,
        ]
        .into_iter()
        .all(pos)
        {
            out.push("Lengths, pressure, temperature and run settings must be positive. Enter SI values.".into());
            return out;
        }
        if self.delta1_deg <= 0.0 || self.delta2_deg <= 0.0 {
            out.push("Both ramp turns must be above 0 degrees. Enter 10 and 14.".into());
            return out;
        }
        match self.theory() {
            None => out.push(
                "A ramp turn is beyond the detachment angle for its Mach number: the shock would stand off the ramp. Lower the turns or raise the Mach number."
                    .into(),
            ),
            Some(t) if t.mach3 <= 1.0 => out.push(
                "The flow is subsonic behind the second shock. Lower the turns or raise the Mach number."
                    .into(),
            ),
            Some(_) => {
                if self.face().is_none() {
                    out.push("The two shocks meet before the second ramp ends, so the inlet face has mixed flow. Shorten the second ramp.".into());
                }
                let (_, rise) = self.rises_m();
                if rise + 0.5 * self.height_m >= self.height_m {
                    out.push("The domain is too low for the ramps. Raise the height.".into());
                }
            }
        }
        if self.cell_m * 60.0 > self.ramp2_m {
            out.push("The cells are too large for the second ramp (fewer than 60 per its length). Lower the cell size.".into());
        }
        out
    }
}

/// The inlet face the report reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InletFace {
    pub x_m: f64,
    pub y_lo_m: f64,
    pub y_hi_m: f64,
    /// The free-stream height that theory sends through the face.
    pub capture_height_m: f64,
    pub shock1_height_m: f64,
    pub shock2_height_m: f64,
}

/// Writes the case into `dir`. Run `blockMesh` and `rhoCentralFoam`.
pub fn write_ramp_inlet(dir: &Path, spec: &RampSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let (c1, c2, c3) = spec.corner_x_m();
    let xe = spec.x_end_m();
    let (rise1, rise2) = spec.rises_m();
    let rise_e = rise2 + spec.run_out_m * (spec.delta1_deg + spec.delta2_deg).to_radians().tan();
    let h = spec.height_m;
    let w = DEPTH;
    let n = |len: f64| ((len / spec.cell_m).round() as u32).max(2);
    let (na, nb, nc, nd, ny) = (
        n(spec.lead_in_m),
        n(spec.ramp1_m),
        n(spec.ramp2_m),
        n(spec.run_out_m),
        n(h),
    );
    let u = spec.speed_m_s();
    let (p, t) = (spec.pressure_pa, spec.temperature_k);
    let end = spec.end_time_s();
    let dt0 = 0.1 * spec.max_courant * spec.cell_m / (u + gas().speed_of_sound(t));
    // Vertices: bottom polyline then top, front plane then back plane.
    let bottom = [
        (0.0, 0.0),
        (c1, 0.0),
        (c2, rise1),
        (c3, rise2),
        (xe, rise_e),
    ];
    let mut verts = String::new();
    for z in [0.0, w] {
        for (x, y) in bottom {
            verts.push_str(&format!("    ({x} {y} {z})\n"));
        }
        for (x, _) in bottom {
            verts.push_str(&format!("    ({x} {h} {z})\n"));
        }
    }
    // Index: front bottom 0..5, front top 5..10, back bottom 10..15, back top 15..20.
    let nums = [na, nb, nc, nd];
    let mut blocks = String::new();
    for (i, nx) in nums.iter().enumerate() {
        blocks.push_str(&format!(
            "    hex ({} {} {} {} {} {} {} {}) ({nx} {ny} 1) simpleGrading (1 1 1)\n",
            i,
            i + 1,
            i + 6,
            i + 5,
            i + 10,
            i + 11,
            i + 16,
            i + 15
        ));
    }
    let mut top = String::new();
    let mut wall = String::new();
    let mut empty = String::new();
    for i in 0..4 {
        top.push_str(&format!("({} {} {} {})", i + 5, i + 15, i + 16, i + 6));
        wall.push_str(&format!("({} {} {} {})", i, i + 1, i + 11, i + 10));
        empty.push_str(&format!("({} {} {} {})", i, i + 5, i + 6, i + 1));
        empty.push_str(&format!("({} {} {} {})", i + 10, i + 11, i + 16, i + 15));
    }
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n{verts});\nblocks\n(\n{blocks});\nedges ();\nboundary\n(\n    inlet {{ type patch; faces ((0 10 15 5)); }}\n    top {{ type patch; faces ({top}); }}\n    outlet {{ type patch; faces ((4 9 19 14)); }}\n    wall {{ type wall; faces ({wall}); }}\n    frontAndBack {{ type empty; faces ({empty}); }}\n);\n"
        ),
    ))?;
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     rhoCentralFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {end:e};\ndeltaT          {dt0:e};\nwriteControl    adjustableRunTime;\nwriteInterval   {end:e};\nadjustTimeStep  yes;\nmaxCo           {co};\nmaxDeltaT       1;\npurgeWrite      2;\nwriteFormat     ascii;\nwritePrecision  10;\ntimeFormat      general;\ntimePrecision   10;\nrunTimeModifiable false;\n",
            co = spec.max_courant
        ),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        "fluxScheme      Kurganov;\nddtSchemes { default Euler; }\ngradSchemes { default Gauss linear; }\ndivSchemes { default none; div(tauMC) Gauss linear; }\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes\n{\n    default         linear;\n    reconstruct(rho) vanLeer;\n    reconstruct(U)  vanLeerV;\n    reconstruct(T)  vanLeer;\n}\nsnGradSchemes { default corrected; }\n",
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    \"(rho|rhoU|rhoE)\" { solver diagonal; }\n    U { solver smoothSolver; smoother GaussSeidel; nSweeps 2; tolerance 1e-9; relTol 0.01; }\n    \"(e|h)\" { solver smoothSolver; smoother GaussSeidel; nSweeps 2; tolerance 1e-10; relTol 0.01; }\n}\n",
    ))?;
    one(write(
        dir,
        "constant/thermophysicalProperties",
        "dictionary",
        &gas()
            .thermophysical_body(Energy::SensibleInternalEnergy)
            .map_err(|e| vec![e])?,
    ))?;
    for name in ["momentumTransport", "turbulenceProperties"] {
        one(write(
            dir,
            &format!("constant/{name}"),
            "dictionary",
            "simulationType laminar;\n",
        ))?;
    }
    let sides = "    frontAndBack { type empty; }\n";
    let fixed = |v: &str| format!("{{ type fixedValue; value uniform {v}; }}");
    let field = |name: &str, class: &str, dims: &str, internal: &str, wall: &str| {
        one(write(
            dir,
            &format!("0/{name}"),
            class,
            &format!(
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    inlet {inlet}\n    top {inlet}\n    outlet {{ type zeroGradient; }}\n    wall {wall}\n{sides}}}\n",
                inlet = fixed(internal)
            ),
        ))
    };
    field(
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        &format!("({u} 0 0)"),
        "{ type slip; }",
    )?;
    field(
        "p",
        "volScalarField",
        "[1 -1 -2 0 0 0 0]",
        &format!("{p}"),
        "{ type zeroGradient; }",
    )?;
    field(
        "T",
        "volScalarField",
        "[0 0 0 1 0 0 0]",
        &format!("{t}"),
        "{ type zeroGradient; }",
    )?;
    Ok(())
}

/// Owned cell data of a solved case.
pub struct SolvedCells {
    pub centres: Vec<[f64; 3]>,
    pub volumes: Vec<f64>,
    pub u: Vec<[f64; 3]>,
    pub p: Vec<f64>,
    pub t: Vec<f64>,
}

impl SolvedCells {
    pub fn as_data(&self) -> CellData<'_> {
        CellData {
            centres: &self.centres,
            volumes: &self.volumes,
            u: &self.u,
            p: &self.p,
            t: &self.t,
        }
    }
}

/// Reads the cell centres (`C`), volumes (`V`), velocity, pressure and temperature of a solved
/// compressible case, after `postProcess -func writeCellCentres -func writeCellVolumes
/// -latestTime`.
pub fn read_cells(dir: &Path, time: &str) -> Result<SolvedCells, String> {
    Ok(SolvedCells {
        centres: internal_vectors(&read_field(dir, time, "C")?)?,
        volumes: internal_scalars(&read_field(dir, time, "V")?)?,
        u: internal_vectors(&read_field(dir, time, "U")?)?,
        p: internal_scalars(&read_field(dir, time, "p")?)?,
        t: internal_scalars(&read_field(dir, time, "T")?)?,
    })
}

/// The newest solved time of a case folder.
pub fn solved_time(dir: &Path) -> Result<String, String> {
    latest_time(dir)
}

/// The solved case against theory.
#[derive(Clone, Debug, PartialEq)]
pub struct RampResult {
    pub measured: InletResult,
    pub theory: RampTheory,
    pub face: InletFace,
}

impl RampResult {
    /// Recovery error against the two-shock theory, percent.
    pub fn recovery_error_percent(&self) -> f64 {
        100.0 * (self.measured.recovery / self.theory.recovery - 1.0)
    }
}

/// Analyses a solved case at its inlet face.
pub fn case_report(dir: &Path, time: &str, spec: &RampSpec) -> Result<RampResult, String> {
    let theory = spec
        .theory()
        .ok_or("The case's ramp turns have no oblique shock solution. Check the case's inputs.")?;
    let face = spec
        .face()
        .ok_or("The case's shocks meet before the second ramp's end. Check the case's inputs.")?;
    let cells = read_cells(dir, time)?;
    let measured = analyse_plane(
        &cells.as_data(),
        &PlaneSpec {
            axis: 0,
            position: face.x_m,
            cut_axis: 1,
            lo: face.y_lo_m,
            hi: face.y_hi_m,
            capture_area_m2: Some(face.capture_height_m * DEPTH),
        },
        &FreeStream {
            p_pa: spec.pressure_pa,
            t_k: spec.temperature_k,
            speed_m_s: spec.speed_m_s(),
        },
        &Gas::AIR,
    )?;
    Ok(RampResult {
        measured,
        theory,
        face,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_10_normal_shock_recovery_matches_the_table() {
        // Normal shock p02/p01: M = 1.25: 0.9871; 1.5: 0.9298; 2: 0.7209; 3: 0.3283 (NACA 1135).
        let r = |m: f64| oblique_p0_ratio(m, 90.0, 1.4);
        assert!((r(1.25) - 0.9871).abs() < 5e-4, "{}", r(1.25));
        assert!((r(1.5) - 0.9298).abs() < 5e-4, "{}", r(1.5));
        assert!((r(2.0) - 0.7209).abs() < 5e-4, "{}", r(2.0));
        assert!((r(3.0) - 0.3283).abs() < 5e-4, "{}", r(3.0));
        // Behind a normal shock at M = 2 the Mach number is 0.5774.
        assert!((mach_behind(2.0, 90.0, 0.0, 1.4) - 0.5774).abs() < 1e-3);
    }

    #[test]
    fn adv_10_single_wedge_matches_the_published_example() {
        // M = 2, 10 degree turn: beta = 39.31 degrees, M2 = 1.640 (NACA 1135 charts and tables);
        // the shock's normal Mach number is 2 sin(beta) = 1.268, where the normal shock table
        // gives p02/p01 between 0.9871 (1.25) and 0.9794 (1.30), about 0.9843.
        let b = oblique_shock_angle_deg(2.0, 10.0, 1.4).unwrap();
        assert!((b - 39.31).abs() < 0.02, "{b}");
        assert!((oblique_p0_ratio(2.0, b, 1.4) - 0.9843).abs() < 5e-4);
        assert!((mach_behind(2.0, b, 10.0, 1.4) - 1.640).abs() < 2e-3);
    }

    #[test]
    fn adv_10_two_ramp_theory_is_consistent() {
        let s = RampSpec::default();
        let t = s.theory().unwrap();
        assert!(t.mach2 < s.mach && t.mach3 < t.mach2 && t.mach3 > 1.0);
        assert!((t.recovery - t.recovery1 * t.recovery2).abs() < 1e-15);
        // Two weak shocks lose less than one normal shock, and the terminal shock costs more.
        assert!(t.recovery > 0.85 && t.recovery < 0.95, "{}", t.recovery);
        assert!(t.recovery_with_normal_shock < t.recovery);
        assert!(t.recovery_with_normal_shock > oblique_p0_ratio(s.mach, 90.0, 1.4));
        let f = s.face().unwrap();
        assert!(f.shock2_height_m < f.shock1_height_m);
        assert!(f.y_hi_m > f.y_lo_m && f.y_hi_m < f.shock2_height_m);
        // The capture height is a few millimetres at these sizes, below the face's own height
        // (the flow slows and thickens behind the shocks).
        assert!(f.capture_height_m > 0.0 && f.capture_height_m < f.y_hi_m);
    }

    #[test]
    fn adv_10_invalid_inputs_name_the_fix() {
        assert!(RampSpec::default().problems().is_empty());
        let s = RampSpec {
            delta1_deg: 40.0,
            ..RampSpec::default()
        };
        assert!(s.problems()[0].contains("detachment"));
        let s = RampSpec {
            mach: 1.0,
            ..RampSpec::default()
        };
        assert!(s.problems()[0].contains("above 1.2"));
        let s = RampSpec {
            ramp2_m: 0.2,
            ..RampSpec::default()
        };
        assert!(s.problems().iter().any(|p| p.contains("shocks meet")));
    }

    #[test]
    fn adv_10_case_files_are_written() {
        let dir = std::env::temp_dir().join(format!("orion-adv10-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_ramp_inlet(&dir, &RampSpec::default()).unwrap();
        let m = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert_eq!(m.matches("hex (").count(), 4);
        for f in ["0/U", "0/p", "0/T", "constant/thermophysicalProperties"] {
            assert!(dir.join(f).exists(), "{f}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
