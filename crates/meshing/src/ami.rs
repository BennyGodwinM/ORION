//! MSH-28 / MSH-29: rotating zones with a sliding (AMI) interface, for a true transient
//! rotor-stator run.
//!
//! Each rotating zone is a cylinder (a `RotorZone`: origin, axis, radius, extent, rotation rate)
//! plus the refinement level of its interface. ORION writes the zone into `snappyHexMeshDict` as
//! a `searchableCylinder` refined to that level, with a `cellZone` and a `faceZone` named for the
//! zone, so the mesher snaps the interface onto the smooth cylinder. After the mesher,
//! `createBaffles` turns the face zone into two `cyclicAMI` patches (`<zone>_AMI1`, master, and
//! `<zone>_AMI2`, slave) that couple the rotating cells to the cells around them, and
//! `constant/dynamicMeshDict` spins each cell zone about its own axis at its own rate with the
//! `multiSolidBodyMotionSolver`, so several zones can turn at different speeds, or in opposite
//! directions.
//!
//! OpenFOAM prints the sum of the AMI weights of every coupled face each time the interface is
//! rebuilt. `parse_ami_weights` reads those lines from the solver log and `weight_check` compares
//! them with the limits of MSH-28 (0.99 to 1.01).

use crate::rotor_zone::RotorZone;
use std::path::Path;

/// MSH-28: the weights of a coupled face sum to 1 within this.
pub const WEIGHT_TOLERANCE: f64 = 0.01;

/// The refinement level the interface gets until the user sets one.
pub const DEFAULT_INTERFACE_LEVEL: u32 = 2;

/// The highest interface level the Mesh Workspace accepts (`case_writer::MAX_SURFACE_LEVEL`).
pub const MAX_INTERFACE_LEVEL: u32 = 6;

const HEADER: &str =
    "/*--------------------------------*- C++ -*----------------------------------*\\\n\
  | ORION: written by ORION; edit through the application.                      |\n\
  \\*---------------------------------------------------------------------------*/\n";

/// A rotating zone with an AMI interface.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AmiZone {
    /// The cylinder and its rotation; `non_rotating_patches` is not used.
    pub zone: RotorZone,
    /// The `snappyHexMesh` refinement level of the interface surface (cells on both sides of the
    /// interface get this level, so they are about the same size).
    #[serde(default = "default_level")]
    pub interface_level: u32,
}

fn default_level() -> u32 {
    DEFAULT_INTERFACE_LEVEL
}

impl AmiZone {
    pub fn new(zone: RotorZone) -> Self {
        Self {
            zone,
            interface_level: DEFAULT_INTERFACE_LEVEL,
        }
    }

    /// The master patch of the pair `createBaffles` makes.
    pub fn master_patch(&self) -> String {
        format!("{}_AMI1", self.zone.name)
    }

    /// The slave patch of the pair.
    pub fn slave_patch(&self) -> String {
        format!("{}_AMI2", self.zone.name)
    }

    /// The first problem with the zone, with the fix, or `Ok`.
    pub fn validate(&self) -> Result<(), String> {
        self.zone
            .validate()
            .map_err(|e| e.replace("rotor", "rotating"))?;
        if self.interface_level == 0 || self.interface_level > MAX_INTERFACE_LEVEL {
            return Err(format!(
                "The interface level of rotating zone {} must be from 1 to {MAX_INTERFACE_LEVEL}. \
                 Enter a level in that range.",
                self.zone.name
            ));
        }
        Ok(())
    }

    /// The geometry entry of `snappyHexMeshDict` under `key`: the zone's cylinder, in metres.
    pub fn snappy_geometry(&self, key: &str) -> String {
        let (p1, p2) = self.zone.end_points();
        let v = |p: [f64; 3]| format!("({} {} {})", p[0], p[1], p[2]);
        format!(
            "    {key}\n    {{\n        type searchableCylinder;\n        point1 {};\n        point2 {};\n        radius {};\n    }}\n",
            v(p1),
            v(p2),
            self.zone.radius
        )
    }

    /// The `refinementSurfaces` entry of `snappyHexMeshDict` for the geometry under `key`: the
    /// interface level, and the cell and face zones the interface makes.
    pub fn snappy_refinement(&self, key: &str) -> String {
        let l = self.interface_level;
        format!(
            "        {key}\n        {{\n            level ({l} {l});\n            faceZone {name};\n            cellZone {name};\n            cellZoneInside inside;\n        }}\n",
            name = self.zone.name
        )
    }
}

/// Every problem that makes `zones` unusable together, with the fix, or `Ok`.
pub fn validate_all(zones: &[AmiZone]) -> Result<(), String> {
    for zone in zones {
        zone.validate()?;
    }
    for (i, a) in zones.iter().enumerate() {
        for b in &zones[i + 1..] {
            if a.zone.name == b.zone.name {
                return Err(format!(
                    "Two rotating zones are named {}. Give each zone its own name.",
                    a.zone.name
                ));
            }
            if overlap(&a.zone, &b.zone) {
                return Err(format!(
                    "Rotating zones {} and {} overlap. Move them apart or make them smaller, \
                     so that each zone is surrounded by stationary cells.",
                    a.zone.name, b.zone.name
                ));
            }
        }
    }
    Ok(())
}

/// Whether two zones' cylinders may touch: a test on spheres that enclose them, so a pair that is
/// near is refused even where the cylinders themselves would just miss. A zone stays clear of
/// another when the gap between their enclosing spheres is not negative.
fn overlap(a: &RotorZone, b: &RotorZone) -> bool {
    let reach = |z: &RotorZone| (z.radius * z.radius + (z.extent / 2.0).powi(2)).sqrt();
    let d: f64 = (0..3)
        .map(|i| (a.origin[i] - b.origin[i]).powi(2))
        .sum::<f64>()
        .sqrt();
    d < reach(a) + reach(b) && cylinders_touch(a, b)
}

/// The exact test behind `overlap`, by sampling: a point inside one cylinder that is inside the
/// other, or within a 5 percent margin of it.
fn cylinders_touch(a: &RotorZone, b: &RotorZone) -> bool {
    let grown = |z: &RotorZone| RotorZone {
        radius: z.radius * 1.05,
        extent: z.extent * 1.05,
        ..z.clone()
    };
    let (ga, gb) = (grown(a), grown(b));
    let samples = |z: &RotorZone| -> Vec<[f64; 3]> {
        let ax = z.unit_axis();
        // Two vectors perpendicular to the axis.
        let helper = if ax[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let cross = |u: [f64; 3], v: [f64; 3]| {
            [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ]
        };
        let n1 = cross(ax, helper);
        let len = n1.iter().map(|x| x * x).sum::<f64>().sqrt();
        let e1 = n1.map(|x| x / len);
        let e2 = cross(ax, e1);
        let mut points = Vec::new();
        for ia in -4..=4 {
            let along = z.extent / 2.0 * f64::from(ia) / 4.0;
            for ir in 0..=4 {
                let r = z.radius * f64::from(ir) / 4.0;
                let n = if ir == 0 { 1 } else { 16 };
                for k in 0..n {
                    let t = 2.0 * std::f64::consts::PI * f64::from(k) / f64::from(n);
                    points.push([0, 1, 2].map(|c| {
                        z.origin[c] + along * ax[c] + r * (t.cos() * e1[c] + t.sin() * e2[c])
                    }));
                }
            }
        }
        points
    };
    samples(a).iter().any(|p| gb.contains(*p)) || samples(b).iter().any(|p| ga.contains(*p))
}

/// `system/createBafflesDict`: one `faceZone` baffle per rotating zone, split into the two
/// `cyclicAMI` patches that face each other.
pub fn create_baffles_dict(zones: &[AmiZone]) -> String {
    let mut baffles = String::new();
    for z in zones {
        let (m, s) = (z.master_patch(), z.slave_patch());
        baffles.push_str(&format!(
            "    {name}\n    {{\n        type        faceZone;\n        zoneName    {name};\n\n        patches\n        {{\n            master\n            {{\n                name            {m};\n                type            cyclicAMI;\n                matchTolerance  0.0001;\n                neighbourPatch  {s};\n                transform       noOrdering;\n            }}\n\n            slave\n            {{\n                name            {s};\n                type            cyclicAMI;\n                matchTolerance  0.0001;\n                neighbourPatch  {m};\n                transform       noOrdering;\n            }}\n        }}\n    }}\n",
            name = z.zone.name
        ));
    }
    format!(
        "{HEADER}FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    object      createBafflesDict;\n}}\n\ninternalFacesOnly true;\n\nbaffles\n{{\n{baffles}}}\n"
    )
}

/// `constant/dynamicMeshDict`: each zone's cells turn about the zone's own axis and origin at
/// its own rate (rad/s; a negative rate turns the other way).
pub fn dynamic_mesh_dict(zones: &[AmiZone]) -> String {
    let mut coeffs = String::new();
    for z in zones {
        let a = z.zone.unit_axis();
        let o = z.zone.origin;
        coeffs.push_str(&format!(
            "    {name}\n    {{\n        solidBodyMotionFunction rotatingMotion;\n        rotatingMotionCoeffs\n        {{\n            origin  ({ox} {oy} {oz});\n            axis    ({ax} {ay} {az});\n            omega   {omega};\n        }}\n    }}\n",
            name = z.zone.name,
            ox = o[0],
            oy = o[1],
            oz = o[2],
            ax = a[0],
            ay = a[1],
            az = a[2],
            omega = z.zone.rotation.omega()
        ));
    }
    format!(
        "{HEADER}FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    object      dynamicMeshDict;\n}}\n\ndynamicFvMesh       dynamicMotionSolverFvMesh;\n\nmotionSolverLibs    (fvMotionSolvers);\n\nmotionSolver        multiSolidBodyMotionSolver;\n\nmultiSolidBodyMotionSolverCoeffs\n{{\n{coeffs}}}\n"
    )
}

/// Writes `system/createBafflesDict` and `constant/dynamicMeshDict` into `case_dir` for lengths
/// already in metres.
pub fn write_files(zones: &[AmiZone], case_dir: &Path) -> Result<(), String> {
    validate_all(zones)?;
    let write = |rel: &str, text: String| {
        let path = case_dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap_or(case_dir))
            .and_then(|()| std::fs::write(&path, text))
            .map_err(|e| {
                format!(
                    "{rel} could not be written ({}). Check that the project folder is \
                     writable and try again.",
                    e.kind()
                )
            })
    };
    write("system/createBafflesDict", create_baffles_dict(zones))?;
    write("constant/dynamicMeshDict", dynamic_mesh_dict(zones))
}

/// The boundary-field entry a field file needs for each AMI patch of `zones`.
pub fn patch_field_entries(zones: &[AmiZone]) -> String {
    let mut text = String::new();
    for z in zones {
        for patch in [z.master_patch(), z.slave_patch()] {
            text.push_str(&format!(
                "    {patch}\n    {{\n        type            cyclicAMI;\n    }}\n"
            ));
        }
    }
    text
}

/// One `AMI: Patch <side> sum(weights) min:<a> max:<b> average:<c>` line of a solver log: the
/// range of the weight sums over the faces of one side of an interface when it was rebuilt.
#[derive(Clone, Debug, PartialEq)]
pub struct WeightSample {
    /// `source` or `target` side, or the patch name some versions print.
    pub side: String,
    pub min: f64,
    pub max: f64,
    pub average: f64,
}

/// Every `sum(weights)` line of `log`, in order.
pub fn parse_ami_weights(log: &str) -> Vec<WeightSample> {
    log.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("AMI: Patch ")?;
            let (side, numbers) = rest.split_once(" sum(weights)")?;
            let value = |key: &str| -> Option<f64> {
                let after = numbers.split(key).nth(1)?;
                after.split_whitespace().next()?.parse().ok()
            };
            Some(WeightSample {
                side: side.trim().to_string(),
                min: value("min:")?,
                max: value("max:")?,
                average: value("average:")?,
            })
        })
        .collect()
}

/// MSH-28: the lowest and highest weight sum over a run, and whether both are within 0.01 of 1.
#[derive(Clone, Debug, PartialEq)]
pub struct WeightCheck {
    pub samples: usize,
    pub lowest: f64,
    pub highest: f64,
    /// Samples whose range goes outside 1 ± `WEIGHT_TOLERANCE`.
    pub outside: usize,
}

impl WeightCheck {
    pub fn passes(&self) -> bool {
        self.samples > 0 && self.outside == 0
    }

    /// One line for the run report.
    pub fn summary(&self) -> String {
        if self.samples == 0 {
            return "No AMI weights in the log. Run the solver with the rotating zones on, then check again."
                .to_string();
        }
        format!(
            "AMI weights over {} interface updates: lowest {:.5}, highest {:.5} ({}).",
            self.samples,
            self.lowest,
            self.highest,
            if self.passes() {
                "within 1 ± 0.01".to_string()
            } else {
                format!("{} outside 1 ± 0.01", self.outside)
            }
        )
    }
}

/// MSH-28: checks the weight samples against 1 ± `WEIGHT_TOLERANCE`.
pub fn weight_check(samples: &[WeightSample]) -> WeightCheck {
    let lowest = samples.iter().map(|s| s.min).fold(f64::INFINITY, f64::min);
    let highest = samples
        .iter()
        .map(|s| s.max)
        .fold(f64::NEG_INFINITY, f64::max);
    let outside = samples
        .iter()
        .filter(|s| s.min < 1.0 - WEIGHT_TOLERANCE || s.max > 1.0 + WEIGHT_TOLERANCE)
        .count();
    WeightCheck {
        samples: samples.len(),
        lowest: if samples.is_empty() { 0.0 } else { lowest },
        highest: if samples.is_empty() { 0.0 } else { highest },
        outside,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rotor_zone::Rotation;

    fn zone(name: &str, x: f64, rpm: f64) -> AmiZone {
        AmiZone::new(RotorZone {
            name: name.into(),
            origin: [x, 0.0, 0.25],
            axis: [0.0, 0.0, 2.0],
            radius: 0.4,
            extent: 1.0,
            rotation: Rotation::Rpm(rpm),
            non_rotating_patches: vec![],
        })
    }

    #[test]
    fn test_msh_28_files_name_both_patches_and_the_zone() {
        let z = [zone("rotor", 0.0, 60.0)];
        let baffles = create_baffles_dict(&z);
        assert!(baffles.contains("zoneName    rotor;"));
        assert!(baffles.contains("name            rotor_AMI1;"));
        assert!(baffles.contains("neighbourPatch  rotor_AMI2;"));
        assert!(baffles.contains("name            rotor_AMI2;"));
        assert!(baffles.contains("neighbourPatch  rotor_AMI1;"));
        assert_eq!(baffles.matches("cyclicAMI").count(), 2);
        let motion = dynamic_mesh_dict(&z);
        assert!(motion.contains("multiSolidBodyMotionSolver;"));
        // The axis is a unit vector; 60 rpm is 2 pi rad/s.
        assert!(motion.contains("axis    (0 0 1);"), "{motion}");
        assert!(motion.contains("omega   6.28318530717958"), "{motion}");
        let g = z[0].snappy_geometry("amiZone0");
        assert!(g.contains("searchableCylinder"));
        assert!(g.contains("point1 (0 0 -0.25);") && g.contains("point2 (0 0 0.75);"));
        assert!(g.contains("radius 0.4;"));
        let r = z[0].snappy_refinement("amiZone0");
        assert!(r.contains("level (2 2);") && r.contains("faceZone rotor;"));
        assert!(r.contains("cellZone rotor;") && r.contains("cellZoneInside inside;"));
    }

    #[test]
    fn test_msh_29_two_zones_turn_in_opposite_directions_at_their_own_rates() {
        let zones = [zone("left", -0.6, 60.0), zone("right", 0.6, -120.0)];
        assert_eq!(validate_all(&zones), Ok(()));
        let motion = dynamic_mesh_dict(&zones);
        let left = motion.find("    left\n").unwrap();
        let right = motion.find("    right\n").unwrap();
        assert!(left < right);
        assert!(motion[left..right].contains("omega   6.28318530717958"));
        assert!(motion[right..].contains("omega   -12.5663706143591"));
        assert!(motion[left..right].contains("origin  (-0.6 0 0.25)"));
        assert!(motion[right..].contains("origin  (0.6 0 0.25)"));
        let baffles = create_baffles_dict(&zones);
        assert_eq!(baffles.matches("type            cyclicAMI;").count(), 4);
        assert_eq!(patch_field_entries(&zones).matches("cyclicAMI").count(), 4);
    }

    #[test]
    fn test_overlapping_or_repeated_zones_are_refused_with_the_fix() {
        let e = validate_all(&[zone("a", 0.0, 1.0), zone("a", 3.0, 1.0)]).unwrap_err();
        assert!(e.contains("Two rotating zones are named a"), "{e}");
        let e = validate_all(&[zone("a", 0.0, 1.0), zone("b", 0.5, 1.0)]).unwrap_err();
        assert!(
            e.contains("overlap") && e.contains("Move them apart"),
            "{e}"
        );
        let mut z = zone("a", 0.0, 1.0);
        z.interface_level = 0;
        assert!(z.validate().unwrap_err().contains("from 1 to 6"));
        let mut z = zone("a", 0.0, 1.0);
        z.zone.name = "1bad".into();
        assert!(z.validate().unwrap_err().contains("rotating zone's name"));
    }

    #[test]
    fn test_msh_28_weights_are_read_from_the_log_and_checked_against_the_limits() {
        let log = "Time = 0.01\nAMI: Patch source sum(weights) min:1 max:1.00001 average:1\n\
                   AMI: Patch target sum(weights) min:0.995 max:1.004 average:0.9999\n\
                   AMI: Patch source identified 3 faces with weights less than 0.1\n";
        let samples = parse_ami_weights(log);
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].side, "source");
        assert_eq!(samples[1].min, 0.995);
        let check = weight_check(&samples);
        assert!(check.passes());
        assert_eq!((check.lowest, check.highest), (0.995, 1.004));
        // A weight sum of 0.98 anywhere fails the run.
        let bad = parse_ami_weights("AMI: Patch AMI1 sum(weights) min:0.98 max:1 average:0.999\n");
        let check = weight_check(&bad);
        assert!(!check.passes());
        assert!(check.summary().contains("1 outside"), "{}", check.summary());
        assert!(!weight_check(&[]).passes());
        assert!(weight_check(&[]).summary().contains("No AMI weights"));
    }
}
