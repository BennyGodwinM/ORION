//! ADV-11: a nozzle template with the nozzle pressure ratio and the ambient conditions as inputs,
//! and the thrust from the exit plane checked against the isentropic (quasi-1D) calculation.
//!
//! The case is a 2D planar converging-diverging nozzle, half of it (the axis is a symmetry
//! plane), inviscid, `rhoCentralFoam`: a total-pressure and total-temperature inlet, straight
//! converging and diverging walls (slip), and an extrapolated supersonic exit. Thrust per metre
//! of span and half-nozzle is `F = integral over the exit (rho u^2 + p - pa) dA`; the isentropic
//! value is `mdot ue + (pe - pa) Ae` with the exit Mach number from the area ratio.

use crate::transonic_airfoil::{internal_scalars, internal_vectors};
use case_writer::compressible_bc::{InletKind, OutletKind};
use case_writer::gas_properties::{Energy, GasModel, TransportLaw, RR};
use std::path::Path;

/// The nozzle case (SI units). Heights are half-heights (from the axis).
#[derive(Clone, Debug, PartialEq)]
pub struct NozzleSpec {
    /// Total pressure over ambient pressure.
    pub pressure_ratio: f64,
    pub ambient_pressure_pa: f64,
    /// Total temperature at the inlet, K (the ambient temperature seeds the field).
    pub total_temperature_k: f64,
    pub ambient_temperature_k: f64,
    pub inlet_half_height_m: f64,
    pub throat_half_height_m: f64,
    /// Exit over throat area ratio.
    pub area_ratio: f64,
    /// Convergent length along x, m.
    pub convergent_m: f64,
    /// Divergent half-angle, degrees.
    pub divergent_half_angle_deg: f64,
    /// Cells across the throat height (and the inlet and exit).
    pub throat_cells: u32,
    /// Run length in exit-flow transit times of the whole nozzle.
    pub transits: f64,
    pub max_courant: f64,
    /// Length of the free jet beyond the exit, in exit half-heights (0: no plume, the exit is
    /// the outlet).
    pub plume_length_exit_heights: f64,
    /// Half-height of the ambient region around the jet, in exit half-heights.
    pub plume_height_exit_heights: f64,
}

impl Default for NozzleSpec {
    /// An area ratio 2 nozzle at its design pressure ratio, so it is perfectly expanded.
    fn default() -> Self {
        let mut s = NozzleSpec {
            pressure_ratio: 10.65,
            ambient_pressure_pa: 101_325.0,
            total_temperature_k: 300.0,
            ambient_temperature_k: 300.0,
            inlet_half_height_m: 0.06,
            throat_half_height_m: 0.02,
            area_ratio: 2.0,
            convergent_m: 0.08,
            divergent_half_angle_deg: 8.0,
            throat_cells: 30,
            transits: 12.0,
            max_courant: 0.2,
            plume_length_exit_heights: 0.0,
            plume_height_exit_heights: 4.0,
        };
        s.pressure_ratio = s.design_pressure_ratio();
        s
    }
}

/// The inviscid gas: gamma exactly 1.4.
pub fn gas() -> GasModel {
    let m = case_writer::gas_properties::AIR_MOL_WEIGHT;
    GasModel::perfect_gas(
        // not-ui-text: gas model name saved with the case
        "inviscid air, gamma 1.4",
        m,
        3.5 * RR / m,
        TransportLaw::Constant {
            mu_pa_s: 0.0,
            prandtl: 1.0,
        },
    )
}

const GAMMA: f64 = 1.4;

/// The supersonic Mach number whose isentropic area ratio `A/A*` is `ar`.
pub fn supersonic_mach(ar: f64) -> f64 {
    let area = |m: f64| {
        (1.0 / m)
            * ((2.0 / (GAMMA + 1.0)) * (1.0 + 0.5 * (GAMMA - 1.0) * m * m))
                .powf((GAMMA + 1.0) / (2.0 * (GAMMA - 1.0)))
    };
    let (mut lo, mut hi) = (1.0, 20.0);
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if area(mid) < ar {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Isentropic result: exit Mach number, exit static pressure, exit speed, mass flow per metre of
/// half-nozzle span and thrust per metre of half-nozzle span.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Isentropic {
    pub exit_mach: f64,
    pub exit_pressure_pa: f64,
    pub exit_speed_m_s: f64,
    pub mass_flow_kg_s_m: f64,
    pub thrust_n_m: f64,
}

impl NozzleSpec {
    pub fn exit_half_height_m(&self) -> f64 {
        self.throat_half_height_m * self.area_ratio
    }

    /// Length of the rounded throat of the divergent wall, m: the wall leaves the throat
    /// level and its slope grows linearly to the divergent angle (a sharp throat corner cuts the
    /// discharge by about 4 percent).
    pub fn throat_blend_m(&self) -> f64 {
        0.5 * self.convergent_m
    }

    pub fn divergent_m(&self) -> f64 {
        (self.exit_half_height_m() - self.throat_half_height_m)
            / self.divergent_half_angle_deg.to_radians().tan()
            + 0.5 * self.throat_blend_m()
    }

    /// Wall half-height at `x`, m: a cosine blend from the inlet to a horizontal tangent at the
    /// throat, then the parabolic blend and the straight divergent wall.
    pub fn wall_height_m(&self, x: f64) -> f64 {
        let (hi, ht) = (self.inlet_half_height_m, self.throat_half_height_m);
        let xt = self.convergent_m;
        if x <= xt {
            return ht + (hi - ht) * 0.5 * (1.0 + (std::f64::consts::PI * x / xt).cos());
        }
        let s = x - xt;
        let (t, lb) = (
            self.divergent_half_angle_deg.to_radians().tan(),
            self.throat_blend_m(),
        );
        if s <= lb {
            ht + t * s * s / (2.0 * lb)
        } else {
            ht + t * (s - 0.5 * lb)
        }
    }

    pub fn total_pressure_pa(&self) -> f64 {
        self.pressure_ratio * self.ambient_pressure_pa
    }

    /// The pressure ratio at which the exit pressure equals the ambient pressure.
    pub fn design_pressure_ratio(&self) -> f64 {
        let m = supersonic_mach(self.area_ratio);
        (1.0 + 0.5 * (GAMMA - 1.0) * m * m).powf(GAMMA / (GAMMA - 1.0))
    }

    pub fn isentropic(&self) -> Isentropic {
        let m = supersonic_mach(self.area_ratio);
        let (p0, t0) = (self.total_pressure_pa(), self.total_temperature_k);
        let g = gas();
        let r = g.gas_constant();
        let te = t0 / (1.0 + 0.5 * (GAMMA - 1.0) * m * m);
        let pe = p0 * (te / t0).powf(GAMMA / (GAMMA - 1.0));
        let ue = m * (GAMMA * r * te).sqrt();
        let a_star = self.throat_half_height_m;
        let mdot = p0 * a_star / t0.sqrt()
            * (GAMMA / r).sqrt()
            * (2.0 / (GAMMA + 1.0)).powf((GAMMA + 1.0) / (2.0 * (GAMMA - 1.0)));
        let ae = self.exit_half_height_m();
        Isentropic {
            exit_mach: m,
            exit_pressure_pa: pe,
            exit_speed_m_s: ue,
            mass_flow_kg_s_m: mdot,
            thrust_n_m: mdot * ue + (pe - self.ambient_pressure_pa) * ae,
        }
    }

    /// Length of the free jet, m (0 without a plume).
    pub fn plume_length_m(&self) -> f64 {
        self.plume_length_exit_heights.max(0.0) * self.exit_half_height_m()
    }

    /// Half-height of the ambient region around the jet, m.
    pub fn plume_half_height_m(&self) -> f64 {
        self.plume_height_exit_heights * self.exit_half_height_m()
    }

    pub fn has_plume(&self) -> bool {
        self.plume_length_exit_heights > 0.0
    }

    pub fn end_time_s(&self) -> f64 {
        self.transits * (self.convergent_m + self.divergent_m() + self.plume_length_m())
            / self.isentropic().exit_speed_m_s
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if ![
            self.ambient_pressure_pa,
            self.total_temperature_k,
            self.ambient_temperature_k,
            self.inlet_half_height_m,
            self.throat_half_height_m,
            self.convergent_m,
            self.transits,
        ]
        .into_iter()
        .all(pos)
        {
            out.push(
                ui_text::tr!("meshing.nozzle_thrust.pressures_temperatures_lengths_and_the").into(),
            );
        }
        if !(self.area_ratio > 1.05 && self.area_ratio < 10.0) {
            out.push(ui_text::tr!("meshing.nozzle_thrust.the_exit_to_throat_area_ratio").into());
        }
        if self.inlet_half_height_m <= self.throat_half_height_m {
            out.push(ui_text::tr!("meshing.nozzle_thrust.the_inlet_must_be_taller_than").into());
        }
        if !(self.divergent_half_angle_deg > 2.0 && self.divergent_half_angle_deg < 20.0) {
            out.push(ui_text::tr!("meshing.nozzle_thrust.the_divergent_half_angle_must_be").into());
        }
        // The flow must be supersonic at the exit: the pressure ratio must exceed the one at which
        // a normal shock sits at the exit plane.
        let m = supersonic_mach(self.area_ratio.max(1.06));
        let p_shock_ratio = {
            let m2 = m * m;
            let pe_over_p0 = (1.0 + 0.5 * (GAMMA - 1.0) * m2).powf(-GAMMA / (GAMMA - 1.0));
            let behind = 1.0 + 2.0 * GAMMA / (GAMMA + 1.0) * (m2 - 1.0);
            1.0 / (pe_over_p0 * behind)
        };
        if self.pressure_ratio < p_shock_ratio {
            out.push(ui_text::tr!(
                "meshing.nozzle_thrust.a_pressure_ratio_of_puts_a",
                pressure_ratio = format!("{:.2}", self.pressure_ratio),
                p_shock_ratio = format!("{:.2}", p_shock_ratio)
            ));
        }
        if self.plume_length_exit_heights < 0.0
            || (self.has_plume()
                && !(self.plume_length_exit_heights >= 2.0
                    && self.plume_length_exit_heights <= 40.0
                    && self.plume_height_exit_heights >= 2.0
                    && self.plume_height_exit_heights <= 20.0))
        {
            out.push(ui_text::tr!("meshing.nozzle_thrust.the_plume_must_be_2_to").into());
        }
        if !(self.max_courant > 0.0 && self.max_courant <= 0.5) {
            out.push(ui_text::tr!("meshing.nozzle_thrust.the_courant_limit_must_be_above").into());
        }
        if self.throat_cells < 10 {
            out.push(ui_text::tr!("meshing.nozzle_thrust.use_at_least_10_cells_across").into());
        }
        out
    }

    /// Cells along the convergent and the divergent block.
    fn block_cells(&self) -> (u32, u32) {
        let dy = self.throat_half_height_m / f64::from(self.throat_cells);
        (
            (self.convergent_m / (2.0 * dy)).round() as u32,
            (self.divergent_m() / (2.0 * dy)).round() as u32,
        )
    }

    /// Cells in the exit plane (the same as across the throat: the blocks share their faces) and
    /// the exit face height, m.
    fn exit_cells(&self) -> (u32, f64) {
        let n = self.throat_cells;
        (n, self.exit_half_height_m() / f64::from(n))
    }
}

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

fn write(dir: &Path, rel: &str, class: &str, body: &str) -> Result<(), String> {
    let path = dir.join(rel);
    let object = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ui_text::tr!(
                "meshing.nozzle_thrust.could_not_create_the_folder_for",
                rel = rel,
                kind = e.kind()
            )
        })?;
    }
    std::fs::write(&path, format!("{}{body}", header(class, &object))).map_err(|e| {
        ui_text::tr!(
            "meshing.nozzle_thrust.could_not_write_choose_a_folder",
            rel = rel,
            kind = e.kind()
        )
    })
}

/// Writes the case into `dir`; nothing is written on invalid input. Run `blockMesh`,
/// `rhoCentralFoam` and `postProcess -func writeCellCentres -latestTime` afterwards.
pub fn write_nozzle(dir: &Path, spec: &NozzleSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let (hi, ht, he) = (
        spec.inlet_half_height_m,
        spec.throat_half_height_m,
        spec.exit_half_height_m(),
    );
    let (xt, xe) = (spec.convergent_m, spec.convergent_m + spec.divergent_m());
    let w = 1e-3;
    let dy = ht / f64::from(spec.throat_cells);
    let (n_exit, _) = spec.exit_cells();
    let (nconv, ndiv) = spec.block_cells();
    let ny1 = spec.throat_cells;
    let isen = spec.isentropic();
    let p_start = spec.ambient_pressure_pa;
    let t_start = spec.ambient_temperature_k;
    let end = spec.end_time_s();
    let dt0 = 0.1 * spec.max_courant * dy / (isen.exit_speed_m_s + 400.0);
    let wall = |from: f64, to: f64| -> String {
        (1..40)
            .map(|k| {
                let x = from + (to - from) * f64::from(k) / 40.0;
                let y = spec.wall_height_m(x);
                (x, y)
            })
            .map(|(x, y)| format!("({x:.6} {y:.6} @)"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let (w_conv, w_div) = (wall(0.0, xt), wall(xt, xe));
    let edges = format!(
        "edges\n(\n    polyLine 3 2 ({c0})\n    polyLine 7 6 ({c1})\n    polyLine 2 9 ({d0})\n    polyLine 6 11 ({d1})\n);\n",
        c0 = w_conv.replace('@', "0"),
        c1 = w_conv.replace('@', &format!("{w}")),
        d0 = w_div.replace('@', "0"),
        d1 = w_div.replace('@', &format!("{w}")),
    );
    // Both blocks have `throat_cells` cells across: the inlet and exit cells are taller than the
    // throat's by the height ratio. With a plume two more blocks follow the exit: the jet itself
    // (the exit height) and the ambient air above it, up to a far boundary.
    let plume = spec.has_plume();
    let (vertices_extra, blocks_extra, boundary) = if plume {
        let (xp, hp) = (xe + spec.plume_length_m(), spec.plume_half_height_m());
        let dx = 2.0 * he / f64::from(n_exit);
        let n_plume = (spec.plume_length_m() / dx).round().max(4.0) as u32;
        let n_outer = (((hp - he) / (he / f64::from(n_exit))) / 2.0)
            .round()
            .max(4.0) as u32;
        (
            format!(
                "    ({xp} 0 0) ({xp} {he} 0) ({xp} 0 {w}) ({xp} {he} {w})\n    ({xe} {hp} 0) ({xp} {hp} 0) ({xe} {hp} {w}) ({xp} {hp} {w})\n"
            ),
            format!(
                // not-ui-text: OpenFOAM dictionary text
                "    hex (8 12 13 9 10 14 15 11) ({n_plume} {n_exit} 1) simpleGrading (1 1 1)\n    hex (9 13 17 16 11 15 19 18) ({n_plume} {n_outer} 1) simpleGrading (1 4 1)\n"
            ),
            "    top { type patch; faces ((16 18 19 17)); }\n    end { type patch; faces ((12 13 15 14) (13 17 19 15)); }\n    wall { type wall; faces ((3 7 6 2) (2 6 11 9) (9 11 18 16)); }\n    axis { type symmetryPlane; faces ((0 1 5 4) (1 8 10 5) (8 12 14 10)); }\n    frontAndBack { type empty; faces ((0 3 2 1) (4 5 6 7) (1 2 9 8) (5 10 11 6) (8 9 13 12) (10 14 15 11) (9 16 17 13) (11 15 19 18)); }\n"
                .to_string(),
        )
    } else {
        (
            String::new(),
            String::new(),
            "    outlet { type patch; faces ((8 9 11 10)); }\n    wall { type wall; faces ((3 7 6 2) (2 6 11 9)); }\n    axis { type symmetryPlane; faces ((0 1 5 4) (1 8 10 5)); }\n    frontAndBack { type empty; faces ((0 3 2 1) (4 5 6 7) (1 2 9 8) (5 10 11 6)); }\n"
                .to_string(),
        )
    };
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n    (0 0 0) ({xt} 0 0) ({xt} {ht} 0) (0 {hi} 0)\n    (0 0 {w}) ({xt} 0 {w}) ({xt} {ht} {w}) (0 {hi} {w})\n    ({xe} 0 0) ({xe} {he} 0) ({xe} 0 {w}) ({xe} {he} {w})\n{vertices_extra});\n\
             {edges}blocks\n(\n    hex (0 1 2 3 4 5 6 7) ({nconv} {ny1} 1) simpleGrading (1 1 1)\n    hex (1 8 9 2 5 10 11 6) ({ndiv} {n_exit} 1) simpleGrading (1 1 1)\n{blocks_extra});\n\
             boundary\n(\n    inlet {{ type patch; faces ((0 4 7 3)); }}\n{boundary});\n"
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
    let inlet = InletKind::SubsonicTotal {
        total_pressure_pa: spec.total_pressure_pa(),
        total_temperature_k: spec.total_temperature_k,
        static_pressure_pa: p_start,
        static_temperature_k: t_start,
        gamma: GAMMA,
    }
    .entries();
    // Without a plume the exit is a supersonic outlet; with one, the far boundaries are
    // non-reflecting at the ambient state (the jet leaves through `end`, the entrained air comes
    // and goes through `top`).
    let outlet = if plume {
        OutletKind::NonReflecting {
            far_field_pressure_pa: p_start,
            far_field_velocity_m_s: [0.0; 3],
            far_field_temperature_k: t_start,
            relaxation_length_m: spec.plume_length_m(),
            gamma: GAMMA,
        }
    } else {
        OutletKind::Supersonic
    }
    .entries(t_start);
    let sides = "    frontAndBack { type empty; }\n";
    let field = |name: &str,
                 class: &str,
                 dims: &str,
                 internal: &str,
                 inlet: &str,
                 outlet: &str,
                 wall: &str| {
        let outlets = if plume {
            // not-ui-text: OpenFOAM dictionary text
            format!("    top {{ {outlet} }}\n    end {{ {outlet} }}\n")
        } else {
            // not-ui-text: OpenFOAM dictionary text
            format!("    outlet {{ {outlet} }}\n")
        };
        one(write(
            dir,
            &format!("0/{name}"),
            class,
            &format!(
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    inlet {{ {inlet} }}\n{outlets}    wall {{ {wall} }}\n    axis {{ type symmetryPlane; }}\n{sides}}}\n"
            ),
        ))
    };
    field(
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        "(0 0 0)",
        &inlet.u,
        &outlet.u,
        "type slip;",
    )?;
    field(
        "p",
        "volScalarField",
        "[1 -1 -2 0 0 0 0]",
        &format!("{p_start}"),
        &inlet.p,
        &outlet.p,
        "type zeroGradient;",
    )?;
    field(
        "T",
        "volScalarField",
        "[0 0 0 1 0 0 0]",
        &format!("{t_start}"),
        &inlet.t,
        &outlet.t,
        "type zeroGradient;",
    )?;
    Ok(())
}

/// The result at the exit plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NozzleResult {
    pub thrust_n_m: f64,
    pub mass_flow_kg_s_m: f64,
    pub exit_pressure_pa: f64,
}

/// Thrust and mass flow at the exit plane, from the cells next to the outlet (the outlet is
/// extrapolated, so its face values are those cells' values) in time folder `time`: `blockMesh`
/// numbers the convergent block's cells first, then the divergent block's with x fastest, so the
/// last cell of every row of the divergent block touches the outlet.
pub fn exit_result(dir: &Path, time: &str, spec: &NozzleSpec) -> Result<NozzleResult, String> {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(time).join(f)).map_err(|e| {
            ui_text::tr!(
                "meshing.nozzle_thrust.could_not_read_run_rhocentralfoam_in",
                time = time,
                f = f,
                kind = e.kind()
            )
        })
    };
    let rho = internal_scalars(&read("rho")?)?;
    let p = internal_scalars(&read("p")?)?;
    let u = internal_vectors(&read("U")?)?;
    let (nconv, ndiv) = spec.block_cells();
    let (n, dy) = spec.exit_cells();
    let first = (nconv * n) as usize;
    let total = first + (ndiv * n) as usize;
    if rho.len() != total || p.len() != total || u.len() != total {
        return Err(ui_text::tr!(
            "meshing.nozzle_thrust.the_result_has_cells_not_the",
            p = p.len(),
            total = total
        ));
    }
    let mut thrust = 0.0;
    let mut mdot = 0.0;
    let mut p_sum = 0.0;
    for j in 0..n as usize {
        let c = first + j * ndiv as usize + (ndiv as usize - 1);
        thrust += (rho[c] * u[c][0] * u[c][0] + p[c] - spec.ambient_pressure_pa) * dy;
        mdot += rho[c] * u[c][0] * dy;
        p_sum += p[c];
    }
    Ok(NozzleResult {
        thrust_n_m: thrust,
        mass_flow_kg_s_m: mdot,
        exit_pressure_pa: p_sum / f64::from(n),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_11_isentropic_numbers_match_the_tables() {
        let s = NozzleSpec::default();
        let i = s.isentropic();
        // A/A* = 2: M 2.197, p/p0 0.0936 (NACA 1135 tables).
        assert!((i.exit_mach - 2.197).abs() < 0.002, "{}", i.exit_mach);
        assert!((s.design_pressure_ratio() - 10.69).abs() < 0.05);
        assert!((i.exit_pressure_pa / s.total_pressure_pa() - 0.0936).abs() < 0.0005);
        // Perfectly expanded: the thrust is the momentum flux alone.
        assert!(
            (i.thrust_n_m - i.mass_flow_kg_s_m * i.exit_speed_m_s).abs() / i.thrust_n_m < 1e-3,
            "{}",
            i.thrust_n_m
        );
    }

    #[test]
    fn adv_11_a_plume_adds_the_jet_and_the_ambient_air_and_moves_the_outlet() {
        let dir = std::env::temp_dir().join(format!("orion-adv11-plume-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = NozzleSpec {
            plume_length_exit_heights: 8.0,
            ..NozzleSpec::default()
        };
        assert!(spec.problems().is_empty());
        write_nozzle(&dir, &spec).unwrap();
        let bm = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        // Four blocks (convergent, divergent, jet, ambient) and the far boundaries.
        assert_eq!(bm.matches("hex (").count(), 4);
        assert!(bm.contains("top { type patch;") && bm.contains("end { type patch;"));
        assert!(!bm.contains("outlet"));
        // The far boundaries are non-reflecting at the ambient state.
        let p = std::fs::read_to_string(dir.join("0/p")).unwrap();
        assert!(
            p.contains("top { type waveTransmissive") && p.contains("end { type waveTransmissive")
        );
        assert!(!p.contains("outlet"));
        // The run is longer: the jet has to cross the plume.
        assert!(spec.end_time_s() > NozzleSpec::default().end_time_s());
        // The nozzle without a plume is unchanged.
        let plain =
            std::env::temp_dir().join(format!("orion-adv11-noplume-{}", std::process::id()));
        std::fs::remove_dir_all(&plain).ok();
        write_nozzle(&plain, &NozzleSpec::default()).unwrap();
        let bm = std::fs::read_to_string(plain.join("system/blockMeshDict")).unwrap();
        assert_eq!(bm.matches("hex (").count(), 2);
        assert!(bm.contains("outlet { type patch;"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&plain).ok();
        // A plume that is too short is refused with the fix.
        let short = NozzleSpec {
            plume_length_exit_heights: 1.0,
            ..NozzleSpec::default()
        };
        assert!(short.problems()[0].contains("2 to 40 exit heights"));
    }

    #[test]
    fn adv_11_a_low_pressure_ratio_names_the_fix() {
        let s = NozzleSpec {
            pressure_ratio: 1.5,
            ..NozzleSpec::default()
        };
        let p = s.problems();
        assert!(
            p[0].contains("shock inside this nozzle") && p[0].contains("Raise the pressure ratio")
        );
    }

    #[test]
    fn adv_11_case_files_are_written_with_a_total_pressure_inlet() {
        let dir = std::env::temp_dir().join(format!("orion-adv11-unit-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_nozzle(&dir, &NozzleSpec::default()).unwrap();
        let p = std::fs::read_to_string(dir.join("0/p")).unwrap();
        assert!(p.contains("type totalPressure; p0 uniform"));
        let bm = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(bm.contains("symmetryPlane"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_11_exit_integral_reads_the_cells_at_the_outlet() {
        let dir = std::env::temp_dir().join(format!("orion-adv11-read-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let s = NozzleSpec::default();
        let (n, dy) = s.exit_cells();
        let (nc, nd) = s.block_cells();
        let total = ((nc + nd) * n) as usize;
        let scalar = |v: f64| {
            let body: String = (0..total).map(|_| format!("{v}\n")).collect();
            format!("internalField   nonuniform List<scalar> \n{total}\n(\n{body})\n;\n")
        };
        let vecs: String = (0..total).map(|_| "(500 0 0)\n".to_string()).collect();
        std::fs::create_dir_all(dir.join("1")).unwrap();
        std::fs::write(dir.join("1/rho"), scalar(1.0)).unwrap();
        std::fs::write(dir.join("1/p"), scalar(s.ambient_pressure_pa)).unwrap();
        std::fs::write(
            dir.join("1/U"),
            format!("internalField   nonuniform List<vector> \n{total}\n(\n{vecs})\n;\n"),
        )
        .unwrap();
        let r = exit_result(&dir, "1", &s).unwrap();
        let area = dy * f64::from(n);
        assert!((r.thrust_n_m - 500.0 * 500.0 * area).abs() < 1e-6 * r.thrust_n_m);
        assert!((r.mass_flow_kg_s_m - 500.0 * area).abs() < 1e-9);
        assert!(exit_result(&dir, "2", &s)
            .unwrap_err()
            .contains("Could not read"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
