//! MIL-09: forces and moments in the body, stability and wind axis systems.
//!
//! The case's own x, y, z are taken as the body axes. The stability axes are the body axes
//! turned about y by the angle of attack `alpha`; the wind axes are those turned about z by the
//! sideslip angle `beta` (MIL-HDBK-1797B, ANSI/AIAA R-004-1992), so the wind x axis lies along
//! the freestream `(cos a cos b, sin b, sin a cos b)` written in body axes:
//!
//! ```text
//! F_stability = R_y(alpha) F_body      R_y = [[ cos a, 0, sin a], [0, 1, 0], [-sin a, 0, cos a]]
//! F_wind      = R_z(beta)  F_stability R_z = [[ cos b, sin b, 0], [-sin b, cos b, 0], [0, 0, 1]]
//! ```
//!
//! Forces and moments are both vectors, so one rotation carries each; the moment reference
//! point does not change with the axis system.

use crate::forces_reader::{ForceMomentComponents, PatchForces};

/// The axis systems a force or moment can be reported in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AxisSystem {
    /// The case's own x, y, z.
    #[default]
    Body,
    /// Body axes turned about y by the angle of attack.
    Stability,
    /// Stability axes turned about z by the sideslip angle: x along the freestream.
    Wind,
}

impl AxisSystem {
    pub const ALL: [AxisSystem; 3] = [AxisSystem::Body, AxisSystem::Stability, AxisSystem::Wind];

    pub fn label(self) -> &'static str {
        match self {
            AxisSystem::Body => ui_text::tr!("post_processing.axis_systems.body_axes"),
            AxisSystem::Stability => ui_text::tr!("post_processing.axis_systems.stability_axes"),
            AxisSystem::Wind => ui_text::tr!("post_processing.axis_systems.wind_axes"),
        }
    }

    /// Whether the system depends on the flow angles.
    pub fn uses_angles(self) -> bool {
        self != AxisSystem::Body
    }
}

type Matrix = [[f64; 3]; 3];

/// The rotation that takes a vector written in body axes to `system` for the angle of attack
/// `alpha_deg` and the sideslip `beta_deg`. The identity for the body axes.
pub fn rotation_from_body(system: AxisSystem, alpha_deg: f64, beta_deg: f64) -> Matrix {
    let (sa, ca) = alpha_deg.to_radians().sin_cos();
    let (sb, cb) = beta_deg.to_radians().sin_cos();
    let ry = [[ca, 0.0, sa], [0.0, 1.0, 0.0], [-sa, 0.0, ca]];
    let rz = [[cb, sb, 0.0], [-sb, cb, 0.0], [0.0, 0.0, 1.0]];
    match system {
        AxisSystem::Body => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        AxisSystem::Stability => ry,
        AxisSystem::Wind => multiply(rz, ry),
    }
}

fn multiply(a: Matrix, b: Matrix) -> Matrix {
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

/// `m` applied to the vector `v`.
pub fn rotate(m: Matrix, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// A vector written in body axes, written in `system` instead.
pub fn from_body(system: AxisSystem, alpha_deg: f64, beta_deg: f64, v: [f64; 3]) -> [f64; 3] {
    rotate(rotation_from_body(system, alpha_deg, beta_deg), v)
}

/// A vector written in `system`, written in body axes (the inverse: the transpose).
pub fn to_body(system: AxisSystem, alpha_deg: f64, beta_deg: f64, v: [f64; 3]) -> [f64; 3] {
    let m = rotation_from_body(system, alpha_deg, beta_deg);
    [0, 1, 2].map(|j| m[0][j] * v[0] + m[1][j] * v[1] + m[2][j] * v[2])
}

impl PatchForces {
    /// The same forces and moments (pressure and viscous parts each) written in `system`.
    pub fn in_axis_system(&self, system: AxisSystem, alpha_deg: f64, beta_deg: f64) -> Self {
        let m = rotation_from_body(system, alpha_deg, beta_deg);
        let turn = |p: &ForceMomentComponents| ForceMomentComponents {
            pressure: rotate(m, p.pressure),
            viscous: rotate(m, p.viscous),
        };
        PatchForces {
            patch: self.patch.clone(),
            force: turn(&self.force),
            moment: turn(&self.moment),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3]) {
        for i in 0..3 {
            assert!((a[i] - b[i]).abs() < 1e-9, "{a:?} vs {b:?}");
        }
    }

    /// MIL-09: a known force vector (100, 20, -300) at alpha 10 deg and beta 5 deg against a
    /// hand calculation: the decimals below come from writing out
    /// `x_s = x cos a + z sin a`, `z_s = -x sin a + z cos a`, `x_w = x_s cos b + y_s sin b`,
    /// `y_w = -x_s sin b + y_s cos b` with a calculator, not from this module's matrices.
    #[test]
    fn test_mil_09_known_force_vector_matches_a_hand_calculation() {
        let f = [100.0, 20.0, -300.0];
        close(
            from_body(AxisSystem::Body, 10.0, 5.0, f),
            [100.0, 20.0, -300.0],
        );
        close(
            from_body(AxisSystem::Stability, 10.0, 5.0, f),
            [46.386_322_001_141_7, 20.0, -312.807_143_670_355_4],
        );
        close(
            from_body(AxisSystem::Wind, 10.0, 5.0, f),
            [
                47.952_922_896_467_015,
                15.881_059_614_493_367,
                -312.807_143_670_355_4,
            ],
        );
    }

    /// The wind x axis is the freestream direction and the transforms keep the length and
    /// invert exactly.
    #[test]
    fn test_mil_09_wind_x_is_the_freestream_and_the_round_trip_is_exact() {
        let (a, b) = (10f64.to_radians(), 5f64.to_radians());
        let stream = [a.cos() * b.cos(), b.sin(), a.sin() * b.cos()];
        close(
            from_body(AxisSystem::Wind, 10.0, 5.0, stream),
            [1.0, 0.0, 0.0],
        );
        let f = [3.0, -4.0, 12.0];
        for system in AxisSystem::ALL {
            let there = from_body(system, 10.0, 5.0, f);
            let norm = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            assert!((norm(there) - 13.0).abs() < 1e-9);
            close(to_body(system, 10.0, 5.0, there), f);
        }
    }

    /// Zero angles leave every system equal to the body axes; a pure alpha turns drag into
    /// lift components about y only.
    #[test]
    fn test_mil_09_zero_angles_and_pure_alpha() {
        let f = [1.0, 2.0, 3.0];
        for system in AxisSystem::ALL {
            close(from_body(system, 0.0, 0.0, f), f);
        }
        close(
            from_body(AxisSystem::Wind, 90.0, 0.0, [0.0, 0.0, 1.0]),
            [1.0, 0.0, 0.0],
        );
        close(
            from_body(AxisSystem::Stability, 90.0, 33.0, [1.0, 2.0, 3.0]),
            [3.0, 2.0, -1.0],
        );
    }

    /// A row's pressure and viscous parts, force and moment, are all turned.
    #[test]
    fn test_mil_09_patch_forces_rotate_every_part() {
        let row = PatchForces {
            patch: "wing".into(),
            force: ForceMomentComponents {
                pressure: [1.0, 0.0, 0.0],
                viscous: [0.0, 0.0, 1.0],
            },
            moment: ForceMomentComponents {
                pressure: [0.0, 1.0, 0.0],
                viscous: [1.0, 0.0, 0.0],
            },
        };
        let turned = row.in_axis_system(AxisSystem::Stability, 90.0, 0.0);
        close(turned.force.pressure, [0.0, 0.0, -1.0]);
        close(turned.force.viscous, [1.0, 0.0, 0.0]);
        close(turned.moment.pressure, [0.0, 1.0, 0.0]);
        close(turned.moment.viscous, [0.0, 0.0, -1.0]);
        assert_eq!(turned.patch, "wing");
    }
}
