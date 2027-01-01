//! ADV-10: the supersonic inlet analysis tool. At a plane the user sets, in a solved compressible
//! case, it reports the total pressure recovery, the distortion and the mass flow ratio.
//!
//! The plane is one of the mesh's layers of cells across an axis (the nearest to the position
//! given), cut to the part of the layer between two coordinates on a second axis: the inlet's
//! face, from a ramp surface to the cowl lip. Each cell gives a face area `V / w` (`w` the layer's
//! width) and the state of its centre. The total pressure of a cell is the isentropic one,
//! `p0 = p (1 + (g - 1) M^2 / 2)^(g / (g - 1))`, from its static pressure, temperature and speed.
//!
//! * Recovery is `p0` averaged over the plane (weighted by the mass flow through each cell; the
//!   area-weighted value is given too) over the free stream's total pressure.
//! * Distortion is the peak-to-peak spread of the total pressure, `(p0 max - p0 min) / p0 mean`
//!   (mass-weighted mean), over the plane.
//! * The mass flow ratio is the mass flow through the plane over the free stream's through the
//!   capture area the user gives.
//!
//! Cells whose speed is below the `normal speed` threshold (reverse flow) are counted and left
//! out of the mass weights.

/// A perfect gas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gas {
    pub gamma: f64,
    /// Specific gas constant, J/(kg K).
    pub r: f64,
}

impl Gas {
    pub const AIR: Gas = Gas {
        gamma: 1.4,
        r: 287.05,
    };

    pub fn mach(&self, speed: f64, t: f64) -> f64 {
        speed / (self.gamma * self.r * t).sqrt()
    }

    /// Total pressure from the static pressure and Mach number.
    pub fn total_pressure(&self, p: f64, mach: f64) -> f64 {
        p * (1.0 + 0.5 * (self.gamma - 1.0) * mach * mach).powf(self.gamma / (self.gamma - 1.0))
    }
}

/// The free stream the recovery and the mass flow ratio refer to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreeStream {
    pub p_pa: f64,
    pub t_k: f64,
    pub speed_m_s: f64,
}

/// The plane: a layer of cells across `axis` nearest to `position`, cut to `lo..=hi` along
/// `cut_axis`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneSpec {
    /// 0, 1 or 2 for x, y or z.
    pub axis: usize,
    pub position: f64,
    pub cut_axis: usize,
    pub lo: f64,
    pub hi: f64,
    /// Capture area for the mass flow ratio, m2 (`None`: no ratio).
    pub capture_area_m2: Option<f64>,
}

/// The cell data of a solved case.
pub struct CellData<'a> {
    pub centres: &'a [[f64; 3]],
    pub volumes: &'a [f64],
    pub u: &'a [[f64; 3]],
    pub p: &'a [f64],
    pub t: &'a [f64],
}

/// What the tool reports.
#[derive(Clone, Debug, PartialEq)]
pub struct InletResult {
    /// The layer's coordinate, m.
    pub plane_position: f64,
    pub cells: usize,
    pub area_m2: f64,
    /// Mass-weighted `p0 / p0 free stream`.
    pub recovery: f64,
    pub recovery_area_weighted: f64,
    /// `(p0 max - p0 min) / p0 mean`.
    pub distortion: f64,
    pub mass_flow_kg_s: f64,
    pub mass_flow_ratio: Option<f64>,
    pub mean_mach: f64,
    /// Cells with flow against the plane's normal, left out of the weights.
    pub reverse_cells: usize,
}

/// Analyses the plane. Errors name the fix.
pub fn analyse_plane(
    cells: &CellData,
    plane: &PlaneSpec,
    free: &FreeStream,
    gas: &Gas,
) -> Result<InletResult, String> {
    let n = cells.centres.len();
    if [
        cells.volumes.len(),
        cells.u.len(),
        cells.p.len(),
        cells.t.len(),
    ]
    .iter()
    .any(|&m| m != n)
        || n == 0
    {
        return Err(ui_text::tr!(
            "post_processing.inlet_analysis.the_solved_fields_differ_in_size"
        )
        .into());
    }
    if plane.axis > 2 || plane.cut_axis > 2 || plane.axis == plane.cut_axis {
        return Err(ui_text::tr!("post_processing.inlet_analysis.the_plane_s_axis_and_the").into());
    }
    if plane.lo >= plane.hi {
        return Err(ui_text::tr!("post_processing.inlet_analysis.the_plane_s_cut_range_is").into());
    }
    // The layers: the distinct centre coordinates along the axis.
    let a = plane.axis;
    let mut coords: Vec<f64> = cells.centres.iter().map(|c| c[a]).collect();
    coords.sort_by(f64::total_cmp);
    coords.dedup_by(|x, y| (*x - *y).abs() < 1e-9 * (1.0 + y.abs()));
    let layer = coords
        .iter()
        .copied()
        .min_by(|x, y| {
            (x - plane.position)
                .abs()
                .total_cmp(&(y - plane.position).abs())
        })
        .ok_or(ui_text::tr!(
            "post_processing.inlet_analysis.the_case_has_no_cells"
        ))?;
    let k = coords.iter().position(|&c| c == layer).unwrap_or(0);
    // The layer's width: half the distance to each neighbour layer (one side at the ends).
    let width = match (k.checked_sub(1).map(|i| coords[i]), coords.get(k + 1)) {
        (Some(lo), Some(&hi)) => 0.5 * (hi - lo),
        (Some(lo), None) => layer - lo,
        (None, Some(&hi)) => hi - layer,
        (None, None) => {
            return Err(
                ui_text::tr!("post_processing.inlet_analysis.the_case_has_a_single_layer").into(),
            )
        }
    };
    let p0_free = gas.total_pressure(free.p_pa, gas.mach(free.speed_m_s, free.t_k));
    let rho_free = free.p_pa / (gas.r * free.t_k);
    let (mut area, mut mdot, mut p0_m, mut p0_a, mut mach_m) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut p0_min, mut p0_max) = (f64::MAX, f64::MIN);
    let (mut count, mut reverse) = (0usize, 0usize);
    for i in 0..n {
        let c = cells.centres[i];
        if (c[a] - layer).abs() > 1e-9 * (1.0 + layer.abs())
            || c[plane.cut_axis] < plane.lo
            || c[plane.cut_axis] > plane.hi
        {
            continue;
        }
        let da = cells.volumes[i] / width;
        let u = cells.u[i];
        let speed = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
        let mach = gas.mach(speed, cells.t[i]);
        let p0 = gas.total_pressure(cells.p[i], mach);
        let rho = cells.p[i] / (gas.r * cells.t[i]);
        let un = u[a];
        count += 1;
        area += da;
        p0_a += p0 * da;
        p0_min = p0_min.min(p0);
        p0_max = p0_max.max(p0);
        if un <= 0.0 {
            reverse += 1;
            continue;
        }
        let dm = rho * un * da;
        mdot += dm;
        p0_m += p0 * dm;
        mach_m += mach * dm;
    }
    if count == 0 || mdot <= 0.0 {
        return Err(
            ui_text::tr!("post_processing.inlet_analysis.the_plane_has_no_cells_with").into(),
        );
    }
    let p0_mean = p0_m / mdot;
    Ok(InletResult {
        plane_position: layer,
        cells: count,
        area_m2: area,
        recovery: p0_mean / p0_free,
        recovery_area_weighted: p0_a / area / p0_free,
        distortion: (p0_max - p0_min) / p0_mean,
        mass_flow_kg_s: mdot,
        mass_flow_ratio: plane
            .capture_area_m2
            .map(|ac| mdot / (rho_free * free.speed_m_s * ac)),
        mean_mach: mach_m / mdot,
        reverse_cells: reverse,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn free() -> FreeStream {
        FreeStream {
            p_pa: 101_325.0,
            t_k: 300.0,
            speed_m_s: 2.0 * (1.4f64 * 287.05 * 300.0).sqrt(),
        }
    }

    /// A 2D layer of `ny` cells of height `dy` and width `dx` (depth 1) in a uniform stream whose
    /// state is the free stream's (so the recovery is 1).
    fn uniform_layers(ny: usize, dy: f64, dx: f64) -> (Vec<[f64; 3]>, Vec<f64>) {
        let mut c = Vec::new();
        for ix in 0..5 {
            for iy in 0..ny {
                c.push([(ix as f64 + 0.5) * dx, (iy as f64 + 0.5) * dy, 0.0]);
            }
        }
        let v = vec![dx * dy; c.len()];
        (c, v)
    }

    #[test]
    fn adv_10_free_stream_state_recovers_one_with_no_distortion() {
        let f = free();
        let (c, v) = uniform_layers(10, 0.01, 0.02);
        let n = c.len();
        let u = vec![[f.speed_m_s, 0.0, 0.0]; n];
        let p = vec![f.p_pa; n];
        let t = vec![f.t_k; n];
        let r = analyse_plane(
            &CellData {
                centres: &c,
                volumes: &v,
                u: &u,
                p: &p,
                t: &t,
            },
            &PlaneSpec {
                axis: 0,
                position: 0.05,
                cut_axis: 1,
                lo: 0.0,
                hi: 0.1,
                capture_area_m2: Some(0.1 * 1.0),
            },
            &f,
            &Gas::AIR,
        )
        .unwrap();
        assert!((r.recovery - 1.0).abs() < 1e-12);
        assert!((r.recovery_area_weighted - 1.0).abs() < 1e-12);
        assert!(r.distortion.abs() < 1e-12);
        assert_eq!(r.cells, 10);
        assert!((r.area_m2 - 0.1).abs() < 1e-12, "{}", r.area_m2);
        // The whole plane is the capture area: the mass flow ratio is 1.
        assert!((r.mass_flow_ratio.unwrap() - 1.0).abs() < 1e-12);
        assert!((r.mean_mach - 2.0).abs() < 1e-12);
        // Half the plane: half the mass flow.
        let half = analyse_plane(
            &CellData {
                centres: &c,
                volumes: &v,
                u: &u,
                p: &p,
                t: &t,
            },
            &PlaneSpec {
                hi: 0.05,
                ..PlaneSpec {
                    axis: 0,
                    position: 0.05,
                    cut_axis: 1,
                    lo: 0.0,
                    hi: 0.1,
                    capture_area_m2: Some(0.1),
                }
            },
            &f,
            &Gas::AIR,
        )
        .unwrap();
        assert!((half.mass_flow_ratio.unwrap() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn adv_10_a_normal_shock_loses_the_known_total_pressure() {
        // Mach 2 through a normal shock: p02/p01 = 0.7209 (NACA 1135 table). Build the state
        // behind it from the Rankine-Hugoniot relations and read it back.
        let f = free();
        let g = 1.4;
        let m1 = 2.0;
        let p2 = f.p_pa * (1.0 + 2.0 * g / (g + 1.0) * (m1 * m1 - 1.0));
        let m2 = (((g - 1.0) * m1 * m1 + 2.0) / (2.0 * g * m1 * m1 - (g - 1.0))).sqrt();
        // Temperature ratio = (p2/p1) / (rho2/rho1).
        let rho_ratio = (g + 1.0) * m1 * m1 / ((g - 1.0) * m1 * m1 + 2.0);
        let t2 = f.t_k * (p2 / f.p_pa) / rho_ratio;
        let speed = m2 * (g * 287.05 * t2).sqrt();
        let (c, v) = uniform_layers(4, 0.01, 0.02);
        let n = c.len();
        let r = analyse_plane(
            &CellData {
                centres: &c,
                volumes: &v,
                u: &vec![[speed, 0.0, 0.0]; n],
                p: &vec![p2; n],
                t: &vec![t2; n],
            },
            &PlaneSpec {
                axis: 0,
                position: 0.03,
                cut_axis: 1,
                lo: 0.0,
                hi: 1.0,
                capture_area_m2: None,
            },
            &f,
            &Gas::AIR,
        )
        .unwrap();
        assert!((r.recovery - 0.7209).abs() < 5e-4, "{}", r.recovery);
        assert!(r.mass_flow_ratio.is_none());
        assert!((r.mean_mach - m2).abs() < 1e-9);
    }

    #[test]
    fn adv_10_distortion_is_the_total_pressure_spread() {
        let f = free();
        let (c, v) = uniform_layers(2, 0.01, 0.02);
        let n = c.len();
        let mut p = vec![f.p_pa; n];
        for (i, cell) in c.iter().enumerate() {
            if cell[1] > 0.01 {
                p[i] *= 0.9;
            }
        }
        let r = analyse_plane(
            &CellData {
                centres: &c,
                volumes: &v,
                u: &vec![[f.speed_m_s, 0.0, 0.0]; n],
                p: &p,
                t: &vec![f.t_k; n],
            },
            &PlaneSpec {
                axis: 0,
                position: 0.05,
                cut_axis: 1,
                lo: 0.0,
                hi: 1.0,
                capture_area_m2: None,
            },
            &f,
            &Gas::AIR,
        )
        .unwrap();
        // Two equal-mass halves, one at 0.9 of the other: mean 0.95, spread 0.1 / 0.95.
        assert!((r.distortion - 0.1 / 0.95).abs() < 0.01, "{}", r.distortion);
        assert!((r.recovery - 0.95).abs() < 0.01);
    }

    #[test]
    fn adv_10_bad_planes_name_the_fix() {
        let f = free();
        let (c, v) = uniform_layers(2, 0.01, 0.02);
        let n = c.len();
        let data = CellData {
            centres: &c,
            volumes: &v,
            u: &vec![[f.speed_m_s, 0.0, 0.0]; n],
            p: &vec![f.p_pa; n],
            t: &vec![f.t_k; n],
        };
        let base = PlaneSpec {
            axis: 0,
            position: 0.05,
            cut_axis: 1,
            lo: 0.0,
            hi: 1.0,
            capture_area_m2: None,
        };
        let e = analyse_plane(
            &data,
            &PlaneSpec {
                cut_axis: 0,
                ..base
            },
            &f,
            &Gas::AIR,
        )
        .unwrap_err();
        assert!(e.contains("two different"));
        let e = analyse_plane(
            &data,
            &PlaneSpec {
                lo: 2.0,
                hi: 3.0,
                ..base
            },
            &f,
            &Gas::AIR,
        )
        .unwrap_err();
        assert!(e.contains("no cells with flow"));
        let e = analyse_plane(
            &data,
            &PlaneSpec {
                lo: 1.0,
                hi: 0.5,
                ..base
            },
            &f,
            &Gas::AIR,
        )
        .unwrap_err();
        assert!(e.contains("cut range is empty"));
    }
}
