//! ADV-20: the wake of a model wind turbine as an actuator disk, against wind-tunnel
//! measurements. The reference is Schottler, Bartl and Mühle's open data set "Wind tunnel
//! experiments on wind turbine wakes in yaw" (Zenodo 10.5281/zenodo.1193656, CC BY-NC 4.0; NTNU
//! and ForWind): a three-bladed model turbine of 0.894 m diameter in the NTNU closed-return wind
//! tunnel (test section 2.71 m wide, about 1.82 m high, 13 percent blockage), tip speed ratio 6,
//! measured thrust coefficient 0.87, no turbulence grid (free-stream turbulence 0.23 percent) at
//! 10 m/s. The mean streamwise velocity was recorded with a two-component laser Doppler
//! anemometer on a 90 mm grid (17 by 21 points, y +-720 mm, z +-900 mm about the hub) 6 rotor
//! diameters behind the rotor.
//!
//! The case is `actuator_disk` in a wedge: an actuation disk of the rotor's radius and the measured
//! `Ct`, inside an outer slip wall whose radius gives the tunnel's blockage (the tunnel's area as
//! a circle), `kOmegaSST` at the tunnel's free-stream turbulence. The comparison is at 6 diameters
//! because the data's no-grid set has no 5 diameter plane (the spec asks for 5).
//!
//! The metric, fixed before the first run: the area mean of the streamwise velocity over the
//! rotor disk (`r < D/2`) at 6 diameters. The measured value is the plain mean of the 69 grid
//! points with `r < 447 mm`, which sample the disk uniformly in area. The deficit is `1 - u/U`
//! with `U = 10 m/s`, the tunnel speed the data set names.

use crate::actuator_disk::DiskSpec;
use crate::case_io::read_field;
use crate::transonic_airfoil::internal_vectors;
use std::path::Path;

pub const ROTOR_DIAMETER_M: f64 = 0.894;
pub const TUNNEL_SPEED_M_S: f64 = 10.0;
pub const MEASURED_CT: f64 = 0.87;
pub const FREE_STREAM_TURBULENCE: f64 = 0.0023;
pub const TUNNEL_BLOCKAGE: f64 = 0.13;
/// The plane compared, in rotor diameters behind the rotor.
pub const WAKE_DISTANCE_DIAMETERS: f64 = 6.0;
/// Acceptance: the deficit within 15 percent of the measured one (ADV-20.1).
pub const TOLERANCE_PERCENT: f64 = 15.0;

/// Measured streamwise velocity over the tunnel speed, azimuthal means of the LDA points in
/// bands of 90 mm about each radius: `(radius mm, u / U, points)`. The point at the hub is 0.6005.
pub const MEASURED_PROFILE: [(f64, f64, u32); 9] = [
    (0.0, 0.6005, 1),
    (90.0, 0.6111, 8),
    (180.0, 0.6293, 12),
    (270.0, 0.6663, 16),
    (360.0, 0.7285, 32),
    (450.0, 0.8146, 28),
    (540.0, 0.8945, 40),
    (630.0, 0.9672, 40),
    (720.0, 1.0181, 48),
];

/// The measured area mean of `u / U` over the rotor disk (`r < 447 mm`, 69 points).
pub const MEASURED_DISK_MEAN: f64 = 0.681345;

/// The tunnel case: the NTNU rotor's disk in a wedge whose outer radius gives 13 percent blockage,
/// with the tunnel's 1.79 m of flow upstream of the rotor and more than the 9.4 m behind it.
pub fn tunnel_spec() -> DiskSpec {
    let radius = 0.5 * ROTOR_DIAMETER_M;
    DiskSpec {
        radius_m: radius,
        u_inf_m_s: TUNNEL_SPEED_M_S,
        nu_m2_s: 1.5e-5,
        thrust_coefficient: MEASURED_CT,
        upstream_radii: 4.0,
        downstream_radii: 20.0,
        outer_radii: 1.0 / TUNNEL_BLOCKAGE.sqrt(),
        turbulence_intensity: Some(FREE_STREAM_TURBULENCE),
        downstream_cells: 160,
        outer_is_wall: true,
        radial_cells: 20,
        iterations: 3000,
        ..DiskSpec::default()
    }
}

/// The result of the comparison.
#[derive(Clone, Debug, PartialEq)]
pub struct WakeResult {
    /// Simulated `u / U` against radius (mm) at the plane, at the measured radii.
    pub profile: Vec<(f64, f64, f64)>,
    pub sim_disk_mean: f64,
    pub measured_disk_mean: f64,
    pub sim_centre: f64,
    pub plane_x_m: f64,
}

impl WakeResult {
    /// Simulated deficit over the measured one, as a percent error.
    pub fn deficit_error_percent(&self) -> f64 {
        let (sim, exp) = (1.0 - self.sim_disk_mean, 1.0 - self.measured_disk_mean);
        100.0 * (sim / exp - 1.0)
    }

    /// Error over the tolerance: ADV-20.1 holds when this is at most 1.
    pub fn error_over_tolerance(&self) -> f64 {
        self.deficit_error_percent().abs() / TOLERANCE_PERCENT
    }
}

/// Linear interpolation of `(radius, u)` samples sorted by radius; clamped at the ends.
fn interpolate(samples: &[(f64, f64)], r: f64) -> f64 {
    if samples.is_empty() {
        return f64::NAN;
    }
    if r <= samples[0].0 {
        return samples[0].1;
    }
    for w in samples.windows(2) {
        if r <= w[1].0 {
            let t = (r - w[0].0) / (w[1].0 - w[0].0).max(1e-300);
            return w[0].1 + t * (w[1].1 - w[0].1);
        }
    }
    samples[samples.len() - 1].1
}

/// Area mean of `u(r)` over `r < r_max` by midpoint integration of `u r dr`.
fn area_mean(samples: &[(f64, f64)], r_max: f64) -> f64 {
    let n = 2000;
    let (mut num, mut den) = (0.0, 0.0);
    for k in 0..n {
        let r = (k as f64 + 0.5) / n as f64 * r_max;
        num += interpolate(samples, r) * r;
        den += r;
    }
    num / den
}

/// Reads the plane `WAKE_DISTANCE_DIAMETERS` behind the disk from a solved case (after
/// `postProcess -func writeCellCentres -latestTime`) and compares it with the measurements.
pub fn wake_report(dir: &Path, time: &str, spec: &DiskSpec) -> Result<WakeResult, String> {
    let centres = internal_vectors(&read_field(dir, time, "C")?)?;
    let u = internal_vectors(&read_field(dir, time, "U")?)?;
    if centres.len() != u.len() || centres.is_empty() {
        return Err(
            "The solved fields differ in size. Run the solver and the post-processing again."
                .into(),
        );
    }
    let x_target = WAKE_DISTANCE_DIAMETERS * 2.0 * spec.radius_m;
    let nearest = centres
        .iter()
        .map(|c| c[0])
        .min_by(|a, b| (a - x_target).abs().total_cmp(&(b - x_target).abs()))
        .unwrap_or(0.0);
    if (nearest - x_target).abs() > 0.2 * 2.0 * spec.radius_m {
        return Err(format!(
            "The domain ends before the plane {WAKE_DISTANCE_DIAMETERS} diameters behind the rotor. Make it longer."
        ));
    }
    let mut column: Vec<(f64, f64)> = (0..centres.len())
        .filter(|&i| (centres[i][0] - nearest).abs() < 1e-7 * (1.0 + nearest.abs()))
        .map(|i| {
            let r = (centres[i][1].powi(2) + centres[i][2].powi(2)).sqrt();
            (r, u[i][0] / spec.u_inf_m_s)
        })
        .collect();
    column.sort_by(|a, b| a.0.total_cmp(&b.0));
    let profile = MEASURED_PROFILE
        .iter()
        .map(|&(r_mm, exp, _)| (r_mm, interpolate(&column, r_mm / 1000.0), exp))
        .collect();
    Ok(WakeResult {
        profile,
        sim_disk_mean: area_mean(&column, spec.radius_m),
        measured_disk_mean: MEASURED_DISK_MEAN,
        sim_centre: interpolate(&column, 0.0),
        plane_x_m: nearest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_20_tunnel_case_has_the_published_blockage() {
        let s = tunnel_spec();
        let area_ratio = std::f64::consts::PI * s.radius_m.powi(2)
            / (std::f64::consts::PI * (s.outer_radii * s.radius_m).powi(2));
        assert!((area_ratio - TUNNEL_BLOCKAGE).abs() < 1e-12);
        assert!(s.problems().is_empty(), "{:?}", s.problems());
        assert!(s.downstream_radii * 2.0 * s.radius_m / ROTOR_DIAMETER_M > 6.0 * 2.0);
    }

    #[test]
    fn adv_20_reference_numbers_are_consistent() {
        // The profile's centre point and the disk mean sit between the centre and the 450 mm band.
        assert!((MEASURED_PROFILE[0].1 - 0.6005).abs() < 1e-9);
        assert!(MEASURED_DISK_MEAN > MEASURED_PROFILE[0].1 && MEASURED_DISK_MEAN < 0.8146);
        assert!(MEASURED_PROFILE.windows(2).all(|w| w[1].1 > w[0].1));
    }

    #[test]
    fn adv_20_area_mean_of_a_linear_profile() {
        // u = 0.5 + r (r in m up to 1): the area mean over r < 1 is 0.5 + 2/3.
        let samples: Vec<(f64, f64)> = (0..=100)
            .map(|k| (k as f64 / 100.0, 0.5 + k as f64 / 100.0))
            .collect();
        assert!((area_mean(&samples, 1.0) - (0.5 + 2.0 / 3.0)).abs() < 1e-4);
    }

    #[test]
    fn adv_20_deficit_error_is_binary_on_the_tolerance() {
        let mk = |m: f64| WakeResult {
            profile: vec![],
            sim_disk_mean: m,
            measured_disk_mean: MEASURED_DISK_MEAN,
            sim_centre: 0.0,
            plane_x_m: 0.0,
        };
        // Deficit 0.318655 measured; a deficit 10 percent high passes, 20 percent high does not.
        let ok = mk(1.0 - 0.318655 * 1.10);
        assert!((ok.deficit_error_percent() - 10.0).abs() < 1e-6);
        assert!(ok.error_over_tolerance() <= 1.0);
        let bad = mk(1.0 - 0.318655 * 1.20);
        assert!(bad.error_over_tolerance() > 1.0);
    }

    #[test]
    fn adv_20_case_files_are_written_with_turbulence() {
        let dir = std::env::temp_dir().join(format!("orion-adv20-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        crate::actuator_disk::write_disk(&dir, &tunnel_spec()).expect("case");
        for f in ["0/k", "0/omega", "0/nut", "constant/momentumTransport"] {
            assert!(dir.join(f).exists(), "{f}");
        }
        let t = std::fs::read_to_string(dir.join("constant/turbulenceProperties")).unwrap();
        assert!(t.contains("kOmegaSST"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
