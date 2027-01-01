//! ADV-18.3 / ADV-21 / ADV-23: a rotor's performance from the forces on its blades.
//!
//! The user names the rotor (radius, rotation rate, axis, the freestream speed along the axis and
//! the air density). The blades' total force and moment (pressure plus viscous, moment about a
//! point on the axis, as the `forces` function object writes them) give the six outputs of
//! ADV-18.3: thrust, torque, power, thrust coefficient, power coefficient and figure of merit.
//!
//! Conventions (rotor, as for a helicopter or a turbine, with `A = pi R^2` and tip speed
//! `Omega R`): `CT = T / (rho A (Omega R)^2)`, `CP = P / (rho A (Omega R)^3)`, and the figure of
//! merit `FM = CT^1.5 / (sqrt(2) CP)`, which compares the power with the ideal induced power of
//! a hovering rotor. The propeller convention (`n` revolutions per second, diameter `D`) is given
//! beside it: `CT_p = T / (rho n^2 D^4)`, `CP_p = P / (rho n^3 D^5)`, advance ratio
//! `J = V / (n D)` and propulsive efficiency `eta = T V / P`. Thrust is along `axis`; torque is
//! the fluid's resisting torque about it, so power is `Q |Omega|`.

/// The rotor and the air it turns in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotorSetup {
    pub radius_m: f64,
    /// Rotation rate, rad/s (sign gives the direction about `axis`).
    pub omega_rad_s: f64,
    /// The rotation axis; thrust is measured along it. Any non-zero vector.
    pub axis: [f64; 3],
    /// The freestream speed along `axis`, m/s (0 for hover or static thrust).
    pub axial_speed_m_s: f64,
    pub density_kg_m3: f64,
}

/// ADV-18.3: the six outputs, and the propeller-convention numbers beside them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotorPerformance {
    pub thrust_n: f64,
    pub torque_nm: f64,
    pub power_w: f64,
    pub thrust_coefficient: f64,
    pub power_coefficient: f64,
    /// `CT^1.5 / (sqrt(2) CP)`; meaningful in hover (axial speed 0), shown for any case.
    pub figure_of_merit: f64,
    /// Tip speed ratio `Omega R / V`; `None` in hover (no axial speed).
    pub tip_speed_ratio: Option<f64>,
    /// Advance ratio `V / (n D)`.
    pub advance_ratio: f64,
    pub propeller_ct: f64,
    pub propeller_cp: f64,
    /// `T V / P`; 0 in hover.
    pub efficiency: f64,
}

/// The labels, units and values of the six ADV-18.3 outputs, in report order.
pub fn report_rows(p: &RotorPerformance) -> [(&'static str, &'static str, f64); 6] {
    [
        (
            ui_text::tr!("post_processing.rotor_performance.thrust"),
            "N",
            p.thrust_n,
        ),
        (
            ui_text::tr!("post_processing.rotor_performance.torque"),
            "N m",
            p.torque_nm,
        ),
        (
            ui_text::tr!("post_processing.rotor_performance.power"),
            "W",
            p.power_w,
        ),
        (
            ui_text::tr!("post_processing.rotor_performance.thrust_coefficient"),
            "",
            p.thrust_coefficient,
        ),
        (
            ui_text::tr!("post_processing.rotor_performance.power_coefficient"),
            "",
            p.power_coefficient,
        ),
        (
            ui_text::tr!("post_processing.rotor_performance.figure_of_merit"),
            "",
            p.figure_of_merit,
        ),
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The performance from the blades' total `force` (N) and `moment` (N m about a point on the
/// rotation axis).
pub fn performance(
    rotor: &RotorSetup,
    force: [f64; 3],
    moment: [f64; 3],
) -> Result<RotorPerformance, String> {
    let norm = dot(rotor.axis, rotor.axis).sqrt();
    if !(norm > 0.0 && norm.is_finite()) {
        return Err(
            ui_text::tr!("post_processing.rotor_performance.the_rotor_axis_is_zero_enter").into(),
        );
    }
    if !(rotor.radius_m > 0.0 && rotor.density_kg_m3 > 0.0)
        || !rotor.radius_m.is_finite()
        || !rotor.density_kg_m3.is_finite()
    {
        return Err(
            ui_text::tr!("post_processing.rotor_performance.the_rotor_radius_and_the_air").into(),
        );
    }
    if !(rotor.omega_rad_s.abs() > 0.0 && rotor.omega_rad_s.is_finite()) {
        return Err(ui_text::tr!(
            "post_processing.rotor_performance.the_rotor_is_not_turning_enter"
        )
        .into());
    }
    let axis = [
        rotor.axis[0] / norm,
        rotor.axis[1] / norm,
        rotor.axis[2] / norm,
    ];
    let thrust = dot(force, axis);
    // The fluid's torque on the blades opposes the rotation: the moment about the axis has the
    // opposite sign to omega, so the shaft torque is its magnitude along the turning sense.
    let torque = -dot(moment, axis) * rotor.omega_rad_s.signum();
    let omega = rotor.omega_rad_s.abs();
    let power = torque * omega;
    let area = std::f64::consts::PI * rotor.radius_m * rotor.radius_m;
    let tip = omega * rotor.radius_m;
    let rho = rotor.density_kg_m3;
    let ct = thrust / (rho * area * tip * tip);
    let cp = power / (rho * area * tip * tip * tip);
    let n = omega / (2.0 * std::f64::consts::PI);
    let d = 2.0 * rotor.radius_m;
    let v = rotor.axial_speed_m_s;
    Ok(RotorPerformance {
        thrust_n: thrust,
        torque_nm: torque,
        power_w: power,
        thrust_coefficient: ct,
        power_coefficient: cp,
        figure_of_merit: if cp > 0.0 && ct > 0.0 {
            ct.powf(1.5) / (std::f64::consts::SQRT_2 * cp)
        } else {
            0.0
        },
        tip_speed_ratio: (v.abs() > 0.0).then(|| tip / v.abs()),
        advance_ratio: v / (n * d),
        propeller_ct: thrust / (rho * n * n * d.powi(4)),
        propeller_cp: power / (rho * n * n * n * d.powi(5)),
        efficiency: if power > 0.0 { thrust * v / power } else { 0.0 },
    })
}

/// ADV-18.3: the performance of the rotor whose blades are the wall patches `blade_patches`, read
/// from their `<patch>_forces` output in `case_dir`. The moments are moved from the `CofR` the
/// forces were taken about to `origin` (a point on the rotation axis).
pub fn case_performance(
    case_dir: &std::path::Path,
    blade_patches: &[String],
    origin: [f64; 3],
    rotor: &RotorSetup,
) -> Result<RotorPerformance, String> {
    if blade_patches.is_empty() {
        return Err(ui_text::tr!(
            "post_processing.rotor_performance.no_blade_patch_was_named_give"
        )
        .into());
    }
    let rows = crate::forces_reader::read_all_patch_forces(case_dir, blade_patches)?;
    let settings = crate::forces_reader::read_forces_settings(case_dir, blade_patches)?;
    let total = rows
        .last()
        .ok_or(ui_text::tr!(
            "post_processing.rotor_performance.the_forces_output_is_empty_run"
        ))?
        .about(settings.moment_centre, origin);
    performance(rotor, total.force.total(), total.moment.total())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rotor() -> RotorSetup {
        RotorSetup {
            radius_m: 0.5,
            omega_rad_s: 100.0,
            axis: [0.0, 0.0, 2.0],
            axial_speed_m_s: 0.0,
            density_kg_m3: 1.2,
        }
    }

    #[test]
    fn adv_18_outputs_follow_the_definitions() {
        // Thrust 150 N along the axis, resisting moment -12 N m about it (the rotor turns +z).
        let p = performance(&rotor(), [3.0, 4.0, 150.0], [0.0, 0.0, -12.0]).unwrap();
        assert!((p.thrust_n - 150.0).abs() < 1e-12);
        assert!((p.torque_nm - 12.0).abs() < 1e-12);
        assert!((p.power_w - 1200.0).abs() < 1e-9);
        let (a, tip) = (std::f64::consts::PI * 0.25, 50.0);
        assert!((p.thrust_coefficient - 150.0 / (1.2 * a * tip * tip)).abs() < 1e-12);
        assert!((p.power_coefficient - 1200.0 / (1.2 * a * tip.powi(3))).abs() < 1e-12);
        let fm = p.thrust_coefficient.powf(1.5) / (2f64.sqrt() * p.power_coefficient);
        assert!((p.figure_of_merit - fm).abs() < 1e-12);
        // Ideal induced power T sqrt(T / (2 rho A)) over actual power is the same number.
        let ideal = 150.0 * (150.0 / (2.0 * 1.2 * a)).sqrt();
        assert!((p.figure_of_merit - ideal / 1200.0).abs() < 1e-9);
        assert!(p.tip_speed_ratio.is_none());
        assert_eq!(report_rows(&p).len(), 6);
    }

    #[test]
    fn adv_18_propeller_numbers_and_the_turning_sense() {
        // Turning the other way gives the same torque and power for the mirrored moment.
        let mut r = rotor();
        r.omega_rad_s = -100.0;
        r.axial_speed_m_s = 10.0;
        let p = performance(&r, [0.0, 0.0, 150.0], [0.0, 0.0, 12.0]).unwrap();
        assert!((p.torque_nm - 12.0).abs() < 1e-12 && (p.power_w - 1200.0).abs() < 1e-9);
        let n = 100.0 / (2.0 * std::f64::consts::PI);
        assert!((p.advance_ratio - 10.0 / (n * 1.0)).abs() < 1e-12);
        assert!((p.efficiency - 150.0 * 10.0 / 1200.0).abs() < 1e-12);
        assert!((p.tip_speed_ratio.unwrap() - 5.0).abs() < 1e-12);
        assert!((p.propeller_ct - 150.0 / (1.2 * n * n)).abs() < 1e-9);
    }

    #[test]
    fn adv_18_bad_inputs_name_the_fix() {
        let mut r = rotor();
        r.axis = [0.0; 3];
        assert!(performance(&r, [0.0; 3], [0.0; 3])
            .unwrap_err()
            .contains("axis"));
        let mut r = rotor();
        r.omega_rad_s = 0.0;
        assert!(performance(&r, [0.0; 3], [0.0; 3])
            .unwrap_err()
            .contains("not turning"));
        let mut r = rotor();
        r.radius_m = -1.0;
        assert!(performance(&r, [0.0; 3], [0.0; 3])
            .unwrap_err()
            .contains("positive"));
    }
}
