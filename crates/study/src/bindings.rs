//! PHY-26: parameters bound to case settings. Alpha and beta turn the inflow vector and the
//! force axes together (the drag axis is the inflow; the lift axis is perpendicular to it in
//! the plane of symmetry), velocity or Mach number (at the altitude parameter's standard
//! atmosphere) sets the inflow speed.

use crate::parameters::{ParameterKind, ParameterSet};
use case_writer::wizard_state::{cross, flow_direction};
use std::collections::BTreeMap;

/// The inflow direction and the force axes for one alpha and beta, in the meshing domain's
/// axes (x downstream along the chord, y span, z up), all unit length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindAxes {
    /// The inflow direction (`flow_direction(α, β)`): `(cos α cos β, sin β, sin α cos β)`.
    pub flow: [f64; 3],
    /// `dragDir`: along the inflow.
    pub drag: [f64; 3],
    /// `liftDir`: perpendicular to the inflow in the x-z plane of symmetry: `(-sin α, 0, cos α)`.
    pub lift: [f64; 3],
    /// `pitchAxis`: lift x drag (the +y span axis at alpha = beta = 0).
    pub pitch: [f64; 3],
}

impl WindAxes {
    pub fn new(alpha_deg: f64, beta_deg: f64) -> WindAxes {
        let flow = flow_direction(alpha_deg, beta_deg);
        let a = alpha_deg.to_radians();
        let lift = [-a.sin(), 0.0, a.cos()];
        let p = cross(lift, flow);
        let n = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        WindAxes {
            flow,
            drag: flow,
            lift,
            pitch: [p[0] / n, p[1] / n, p[2] / n],
        }
    }
}

/// The case settings one case's parameter values set. `None` where no parameter is bound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundSettings {
    pub alpha_deg: f64,
    pub beta_deg: f64,
    /// The inflow speed, m/s: from a velocity parameter, else a Mach number parameter times the
    /// speed of sound at the altitude parameter (0 m when there is none).
    pub speed_mps: Option<f64>,
    /// The inflow velocity vector, m/s (`speed * flow`), when the speed is bound.
    pub velocity: Option<[f64; 3]>,
    pub axes: WindAxes,
}

/// The settings `values` (one case's parameter values, from [`ParameterSet::evaluate`] or a
/// study case) give, reading each parameter by its kind. The first parameter of a kind wins
/// when there are several. Errors for an altitude the standard atmosphere does not cover.
pub fn bound_settings(
    set: &ParameterSet,
    values: &BTreeMap<String, f64>,
) -> Result<BoundSettings, String> {
    let first = |kind: ParameterKind| {
        set.parameters
            .iter()
            .find(|p| p.kind == kind)
            .and_then(|p| values.get(&p.name).copied())
    };
    let alpha_deg = first(ParameterKind::Alpha).unwrap_or(0.0);
    let beta_deg = first(ParameterKind::Beta).unwrap_or(0.0);
    let speed_mps = match (first(ParameterKind::Velocity), first(ParameterKind::Mach)) {
        (Some(v), _) => Some(v),
        (None, Some(m)) => {
            let altitude = first(ParameterKind::Altitude).unwrap_or(0.0);
            let air = case_writer::atmosphere::standard_atmosphere(altitude)?;
            Some(m * air.speed_of_sound_mps)
        }
        (None, None) => None,
    };
    let axes = WindAxes::new(alpha_deg, beta_deg);
    Ok(BoundSettings {
        alpha_deg,
        beta_deg,
        speed_mps,
        velocity: speed_mps.map(|s| axes.flow.map(|c| c * s)),
        axes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parameters::Parameter;

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-12)
    }

    /// PHY-26: a change of alpha changes the inlet velocity vector and the force axes together,
    /// equal to a hand calculation. At alpha = 0 the inflow is +x at 50 m/s, drag (1 0 0), lift
    /// (0 0 1). At alpha = 30 (sin 0.5, cos sqrt(3)/2) the inflow is 50 (0.866025, 0, 0.5) =
    /// (43.30127, 0, 25) m/s, drag (0.866025 0 0.5), lift (-0.5 0 0.866025), and the pitch axis
    /// stays (0 1 0). Drag and lift stay perpendicular and unit length.
    #[test]
    fn test_phy_26_alpha_turns_the_inflow_and_the_force_axes_together() {
        let mut set = ParameterSet::default();
        set.add(Parameter::new("V", ParameterKind::Velocity, 50.0))
            .unwrap();
        let mut alpha = Parameter::new("alpha", ParameterKind::Alpha, 0.0);
        alpha.max = 30.0;
        set.add(alpha).unwrap();
        let at = |alpha: f64| {
            let values = set
                .evaluate_with(&BTreeMap::from([("alpha".to_string(), alpha)]))
                .unwrap();
            bound_settings(&set, &values).unwrap()
        };
        let zero = at(0.0);
        assert!(close(zero.velocity.unwrap(), [50.0, 0.0, 0.0]));
        assert!(close(zero.axes.drag, [1.0, 0.0, 0.0]));
        assert!(close(zero.axes.lift, [0.0, 0.0, 1.0]));
        assert!(close(zero.axes.pitch, [0.0, 1.0, 0.0]));

        let thirty = at(15.0 + 15.0);
        let half_root3 = 3f64.sqrt() / 2.0;
        assert!(close(
            thirty.velocity.unwrap(),
            [50.0 * half_root3, 0.0, 25.0]
        ));
        assert!(close(thirty.axes.drag, [half_root3, 0.0, 0.5]));
        assert!(close(thirty.axes.lift, [-0.5, 0.0, half_root3]));
        assert!(close(thirty.axes.pitch, [0.0, 1.0, 0.0]));

        for alpha in [-10.0, -3.5, 0.0, 7.0, 20.0] {
            let s = at(alpha);
            let d = s.axes.drag;
            let l = s.axes.lift;
            assert!((d[0] * l[0] + d[1] * l[1] + d[2] * l[2]).abs() < 1e-12);
            // The inflow and the drag axis are the same direction for every alpha.
            let u = s.velocity.unwrap();
            assert!(close(u.map(|c| c / 50.0), d));
        }
    }

    /// PHY-26: with sideslip, the drag axis follows the inflow out of the symmetry plane and
    /// the lift axis stays in it, perpendicular to the inflow.
    #[test]
    fn test_phy_26_sideslip_keeps_lift_in_the_plane_of_symmetry() {
        let axes = WindAxes::new(5.0, 2.0);
        let (a, b) = (5f64.to_radians(), 2f64.to_radians());
        assert!(close(
            axes.drag,
            [a.cos() * b.cos(), b.sin(), a.sin() * b.cos()]
        ));
        assert_eq!(axes.lift[1], 0.0);
        let d = axes.drag;
        let l = axes.lift;
        assert!((d[0] * l[0] + d[1] * l[1] + d[2] * l[2]).abs() < 1e-12);
        let p = axes.pitch;
        assert!(((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - 1.0).abs() < 1e-12);
    }

    /// Mach number sets the speed through the altitude's speed of sound (ISA: 340.294 m/s at
    /// sea level, 295.07 m/s in the isothermal layer at 15 km).
    #[test]
    fn test_phy_26_mach_and_altitude_set_the_speed() {
        let mut set = ParameterSet::default();
        set.add(Parameter::new("M", ParameterKind::Mach, 0.5))
            .unwrap();
        let s = bound_settings(&set, &set.evaluate().unwrap()).unwrap();
        assert!((s.speed_mps.unwrap() - 0.5 * 340.294).abs() < 0.01);
        set.add(Parameter::new("h", ParameterKind::Altitude, 15_000.0))
            .unwrap();
        let s = bound_settings(&set, &set.evaluate().unwrap()).unwrap();
        assert!((s.speed_mps.unwrap() - 0.5 * 295.07).abs() < 0.01);
    }

    /// PHY-25: a flap deflection of 20 degrees rotates the flap surface about its hinge axis;
    /// the measured angle is within 0.01 degrees, the hinge line does not move, and the rest of
    /// the wing does not move. The flap is a flat plate from x = 0.7 to 1.0 on a swept hinge
    /// line (so the axis is not a coordinate axis).
    #[test]
    fn test_phy_25_flap_deflection_rotates_the_flap_about_its_hinge() {
        use geometry::mesh::TriangleMesh;
        use geometry::transform::{rotation_about_line, transform_triangles};
        // Main plate 0..0.7 (triangles 0, 1) and flap 0.7..1.0 (triangles 2, 3), span 0..2,
        // the flap's hinge from (0.7, 0, 0) to (0.8, 2, 0) (swept).
        let mut mesh = TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [0.7, 0.0, 0.0],
                [0.8, 2.0, 0.0],
                [0.0, 2.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.1, 2.0, 0.0],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3], [1, 4, 5], [1, 5, 2]],
        };
        let before = mesh.clone();
        let hinge_point = [0.7, 0.0, 0.0];
        let hinge_dir = [0.1, 2.0, 0.0];
        let mut set = ParameterSet::default();
        set.add(Parameter::new("flap", ParameterKind::Flap, 20.0))
            .unwrap();
        let deflection = set.evaluate().unwrap()["flap"];
        let rotation = rotation_about_line(hinge_point, hinge_dir, deflection).unwrap();
        assert_eq!(transform_triangles(&mut mesh, &[2, 3], &rotation), 4);

        // The angle between the flap's plane before and after, measured from the normals.
        let normal = |m: &TriangleMesh| {
            let [a, b, c] = m.triangles[2].map(|i| m.vertices[i as usize].map(f64::from));
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = cross(u, v);
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            n.map(|x| x / len)
        };
        let (n0, n1) = (normal(&before), normal(&mesh));
        let cos = (n0[0] * n1[0] + n0[1] * n1[1] + n0[2] * n1[2]).clamp(-1.0, 1.0);
        let measured = cos.acos().to_degrees();
        assert!((measured - 20.0).abs() < 0.01, "measured {measured} deg");
        // Hinge vertices and the main plate stay where they were.
        for i in [0, 1, 2, 3] {
            for k in 0..3 {
                assert!((mesh.vertices[i][k] - before.vertices[i][k]).abs() < 1e-6);
            }
        }
        // Trailing edge goes down (positive deflection, right-handed about +y-ish hinge, moves
        // +x points towards -z).
        assert!(mesh.vertices[4][2] < -0.09, "{:?}", mesh.vertices[4]);
    }
}
