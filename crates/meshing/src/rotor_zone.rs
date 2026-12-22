//! MSH-26 / MSH-27: a rotating zone for a multiple reference frame (MRF) run.
//!
//! The user gives an axis, an origin, a radius and an extent (the cylinder's length along the
//! axis, centred on the origin). ORION writes a `topoSetDict` that makes the cell zone from the
//! cells whose centres lie in that cylinder (`cylinderToCell` into a cell set, then
//! `setToCellZone` into the zone), and the `constant/MRFProperties` entry that spins the zone
//! about the same axis and origin at the rotation rate the user gives, in rpm or rad/s, with
//! any patches that do not rotate with it.

use std::path::Path;

/// The rotation rate as the user gives it.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Rotation {
    Rpm(f64),
    RadPerSecond(f64),
}

impl Rotation {
    /// The rate in rad/s, which is what `MRFProperties` takes.
    pub fn omega(self) -> f64 {
        match self {
            Rotation::Rpm(rpm) => rpm * 2.0 * std::f64::consts::PI / 60.0,
            Rotation::RadPerSecond(w) => w,
        }
    }
}

/// A rotating cylinder of cells.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RotorZone {
    /// The cell zone's name (an OpenFOAM word: a letter, then letters, digits and `_`).
    pub name: String,
    /// The centre of the cylinder, which the axis passes through.
    pub origin: [f64; 3],
    /// The rotation axis (any non-zero vector; it is normalised when written).
    pub axis: [f64; 3],
    pub radius: f64,
    /// The cylinder's length along the axis, centred on the origin.
    pub extent: f64,
    pub rotation: Rotation,
    /// Patches that stay still while the zone rotates (walls of the stationary casing inside
    /// the zone).
    pub non_rotating_patches: Vec<String>,
}

fn is_word(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic())
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
}

impl RotorZone {
    /// The first problem with the zone, with the fix, or `Ok`.
    pub fn validate(&self) -> Result<(), String> {
        if !is_word(&self.name) {
            return Err(
                "The rotor zone's name must start with a letter and use only letters, digits \
                 and underscores, such as rotor."
                    .into(),
            );
        }
        if let Some(p) = self.non_rotating_patches.iter().find(|p| !is_word(p)) {
            return Err(format!(
                "The non-rotating patch name \"{p}\" must start with a letter and use only \
                 letters, digits and underscores. Rename the patch or choose another."
            ));
        }
        let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
        if !finite(&self.origin) || !finite(&self.axis) {
            return Err("The rotor zone's origin and axis must be numbers.".into());
        }
        if self.axis.iter().all(|a| *a == 0.0) {
            return Err(
                "The rotor zone's axis is (0 0 0). Enter a direction such as (0 0 1).".into(),
            );
        }
        if !(self.radius.is_finite() && self.radius > 0.0) {
            return Err("The rotor zone's radius must be a number greater than 0.".into());
        }
        if !(self.extent.is_finite() && self.extent > 0.0) {
            return Err("The rotor zone's extent must be a number greater than 0.".into());
        }
        if !self.rotation.omega().is_finite() {
            return Err("The rotation rate must be a number.".into());
        }
        Ok(())
    }

    /// The unit axis.
    pub fn unit_axis(&self) -> [f64; 3] {
        let n = self.axis.iter().map(|a| a * a).sum::<f64>().sqrt();
        self.axis.map(|a| a / n)
    }

    /// The two ends of the cylinder's axis.
    pub fn end_points(&self) -> ([f64; 3], [f64; 3]) {
        let a = self.unit_axis();
        let h = self.extent / 2.0;
        (
            [0, 1, 2].map(|i| self.origin[i] - a[i] * h),
            [0, 1, 2].map(|i| self.origin[i] + a[i] * h),
        )
    }

    /// Whether a point lies inside the cylinder (what `cylinderToCell` asks of a cell centre).
    pub fn contains(&self, p: [f64; 3]) -> bool {
        let a = self.unit_axis();
        let d = [0, 1, 2].map(|i| p[i] - self.origin[i]);
        let along: f64 = (0..3).map(|i| d[i] * a[i]).sum();
        let radial2: f64 = (0..3).map(|i| (d[i] - along * a[i]).powi(2)).sum();
        along.abs() <= self.extent / 2.0 && radial2 <= self.radius * self.radius
    }

    /// Whether this cylinder shares any volume with `other`: a grid of points through this one
    /// (24 along the axis, 24 round, 24 along the radius) is tested against the other, and the
    /// other's against this one, so a overlap bigger than the grid step is found.
    pub fn overlaps(&self, other: &RotorZone) -> bool {
        self.samples_inside(other) || other.samples_inside(self)
    }

    fn samples_inside(&self, other: &RotorZone) -> bool {
        let a = self.unit_axis();
        // Two directions across the axis.
        let helper = if a[0].abs() < 0.9 {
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
        let u = cross(a, helper);
        let un = u.iter().map(|x| x * x).sum::<f64>().sqrt();
        let u = u.map(|x| x / un);
        let v = cross(a, u);
        const N: usize = 24;
        for i in 0..=N {
            let along = self.extent * (i as f64 / N as f64 - 0.5);
            for j in 0..N {
                let th = std::f64::consts::TAU * j as f64 / N as f64;
                for k in 0..=N {
                    let r = self.radius * k as f64 / N as f64;
                    let p = [0, 1, 2].map(|c| {
                        self.origin[c] + a[c] * along + r * (th.cos() * u[c] + th.sin() * v[c])
                    });
                    if other.contains(p) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// The cell set `topoSetDict` makes the zone from.
    pub fn set_name(&self) -> String {
        format!("{}Cells", self.name)
    }

    /// `system/topoSetDict`: the cylinder's cells into a cell set, then into the cell zone.
    pub fn topo_set_dict(&self) -> String {
        zones_topo_set_dict(std::slice::from_ref(self))
    }

    /// `constant/MRFProperties`: the zone's entry, with the axis and origin of the cylinder and
    /// the rate in rad/s.
    pub fn mrf_properties(&self) -> String {
        zones_mrf_properties(std::slice::from_ref(self))
    }

    /// The two `topoSetDict` actions that make this zone's cell set and cell zone.
    fn topo_set_actions(&self) -> String {
        let (p1, p2) = self.end_points();
        let v = |p: [f64; 3]| format!("({} {} {})", p[0], p[1], p[2]);
        format!(
            "    {{\n        name    {set};\n        type    cellSet;\n        action  \
             new;\n        source  cylinderToCell;\n        sourceInfo\n        {{\n            \
             p1      {p1};\n            p2      {p2};\n            radius  {radius};\n        \
             }}\n    }}\n    {{\n        name    {name};\n        type    cellZoneSet;\n        \
             action  new;\n        source  setToCellZone;\n        sourceInfo\n        {{\n            \
             set     {set};\n        }}\n    }}\n",
            name = self.name,
            set = self.set_name(),
            p1 = v(p1),
            p2 = v(p2),
            radius = self.radius,
        )
    }

    /// One `MRFProperties` entry, called `MRF<number>`.
    fn mrf_entry(&self, number: usize) -> String {
        let a = self.unit_axis();
        let patches = self.non_rotating_patches.join(" ");
        format!(
            "MRF{number}\n{{\n    cellZone    {name};\n    active      yes;\n    nonRotatingPatches \
             ({patches});\n    origin      ({ox} {oy} {oz});\n    axis        ({ax} {ay} {az});\n    \
             omega       {omega};\n}}\n",
            name = self.name,
            ox = self.origin[0],
            oy = self.origin[1],
            oz = self.origin[2],
            ax = a[0],
            ay = a[1],
            az = a[2],
            omega = self.rotation.omega(),
        )
    }

    /// Writes `system/topoSetDict` and `constant/MRFProperties` into `case_dir`.
    pub fn write_files(&self, case_dir: &Path) -> Result<(), String> {
        self.validate()?;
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
        write("system/topoSetDict", self.topo_set_dict())?;
        write("constant/MRFProperties", self.mrf_properties())
    }

    /// The number of cells of the finished mesh in `case_dir` whose centres lie in the cylinder:
    /// the count the cell zone `topoSet` made is checked against. Cell centres are the mean of
    /// the centres of the cell's faces (`post_processing::poly_mesh::compute_cell_centers`).
    pub fn count_cells_inside(&self, case_dir: &Path) -> Result<usize, String> {
        use post_processing::foam_files::{read_faces_compact, read_labels_u32, read_points};
        let dir = case_dir.join("constant").join("polyMesh");
        let points = read_points(&dir.join("points")).map_err(|e| e.to_string())?;
        let faces = read_faces_compact(&dir.join("faces")).map_err(|e| e.to_string())?;
        let owner = read_labels_u32(&dir.join("owner")).map_err(|e| e.to_string())?;
        let neighbour = read_labels_u32(&dir.join("neighbour")).map_err(|e| e.to_string())?;
        let centres =
            post_processing::poly_mesh::compute_cell_centers(&points, &faces, &owner, &neighbour);
        Ok(centres.iter().filter(|c| self.contains(**c)).count())
    }
}

/// ADV-21: `system/topoSetDict` for several rotating zones: each zone's cylinder of cells into
/// a cell set and a cell zone.
pub fn zones_topo_set_dict(zones: &[RotorZone]) -> String {
    let names: Vec<&str> = zones.iter().map(|z| z.name.as_str()).collect();
    let actions: String = zones.iter().map(RotorZone::topo_set_actions).collect();
    format!(
        "{HEADER}FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       \
         dictionary;\n    object      topoSetDict;\n}}\n\n// ORION: rotor zone {names}\n\n\
         actions\n(\n{actions});\n",
        names = names.join(" "),
    )
}

/// ADV-21: `constant/MRFProperties` for several rotating zones, `MRF1` to `MRFn`, each with its
/// own axis, origin and rate (a negative rate, or an opposite axis, turns the other way).
pub fn zones_mrf_properties(zones: &[RotorZone]) -> String {
    let names: Vec<&str> = zones.iter().map(|z| z.name.as_str()).collect();
    let entries: String = zones
        .iter()
        .enumerate()
        .map(|(i, z)| z.mrf_entry(i + 1))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "{HEADER}FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       \
         dictionary;\n    object      MRFProperties;\n}}\n\n// ORION: rotor zone {names}\n\n\
         {entries}",
        names = names.join(" "),
    )
}

/// ADV-21: the first problem with a set of rotating zones, with the fix, or `Ok`: each zone
/// valid, names unique, and no two cylinders sharing cells (a cell cannot turn at two speeds).
pub fn validate_zones(zones: &[RotorZone]) -> Result<(), String> {
    if zones.is_empty() {
        return Err("No rotor zone was given. Add at least one rotor.".into());
    }
    for z in zones {
        z.validate()?;
    }
    for (i, a) in zones.iter().enumerate() {
        for b in &zones[i + 1..] {
            if a.name == b.name {
                return Err(format!(
                    "Two rotor zones are both called \"{}\". Give each rotor its own name.",
                    a.name
                ));
            }
            if a.overlaps(b) {
                return Err(format!(
                    "The rotor zones \"{}\" and \"{}\" overlap, so some cells would turn at \
                     two speeds. Move the rotors apart or make their zones smaller.",
                    a.name, b.name
                ));
            }
        }
    }
    Ok(())
}

/// ADV-21: writes `system/topoSetDict` and `constant/MRFProperties` for several rotating zones.
pub fn write_zone_files(zones: &[RotorZone], case_dir: &Path) -> Result<(), String> {
    validate_zones(zones)?;
    let write = |rel: &str, text: String| {
        let path = case_dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap_or(case_dir))
            .and_then(|()| std::fs::write(&path, text))
            .map_err(|e| {
                format!(
                    "{rel} could not be written ({}). Check that the project folder is writable \
                     and try again.",
                    e.kind()
                )
            })
    };
    write("system/topoSetDict", zones_topo_set_dict(zones))?;
    write("constant/MRFProperties", zones_mrf_properties(zones))
}

const HEADER: &str =
    "/*--------------------------------*- C++ -*----------------------------------*\\\n\
  | ORION: written by ORION; edit through the application.                      |\n\
  \\*---------------------------------------------------------------------------*/\n";

/// The number of cells in the cell zone `name` of `constant/polyMesh/cellZones`, or why it
/// cannot be read.
pub fn cell_zone_size(case_dir: &Path, name: &str) -> Result<usize, String> {
    let path = case_dir.join("constant/polyMesh/cellZones");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "constant/polyMesh/cellZones could not be read ({}). Run the mesh step with the \
             rotor zone set, then try again.",
            e.kind()
        )
    })?;
    let missing = || {
        format!(
            "constant/polyMesh/cellZones has no zone named {name}. Check the rotor zone's name \
             and run the mesh step again."
        )
    };
    // The zone's block is its name followed by `{`, after a line break or the list's `(`
    // (OpenFOAM v2406 writes the first zone as `(rotor`).
    let start = text
        .match_indices(name)
        .map(|(at, _)| at)
        .find(|&at| {
            let before = text[..at].chars().next_back();
            let after = text[at + name.len()..].trim_start();
            matches!(before, Some('\n' | '(')) && after.starts_with('{')
        })
        .ok_or_else(missing)?;
    let block = &text[start..];
    let labels = block.find("cellLabels").ok_or_else(missing)?;
    let after = &block[labels + "cellLabels".len()..];
    let after = after.trim_start();
    let after = after
        .strip_prefix("List<label>")
        .unwrap_or(after)
        .trim_start();
    let count: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    count.parse().map_err(|_| {
        "constant/polyMesh/cellZones is in a layout ORION cannot count. Re-run the mesh step."
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone() -> RotorZone {
        RotorZone {
            name: "rotor".into(),
            origin: [0.0, 0.0, 0.5],
            axis: [0.0, 0.0, 2.0],
            radius: 0.3,
            extent: 0.4,
            rotation: Rotation::Rpm(600.0),
            non_rotating_patches: vec!["shroud".into()],
        }
    }

    #[test]
    fn test_msh_27_rpm_and_rad_per_second_give_the_same_omega() {
        let w = Rotation::Rpm(600.0).omega();
        assert!((w - 62.83185307179586).abs() < 1e-9);
        assert_eq!(Rotation::RadPerSecond(62.5).omega(), 62.5);
    }

    #[test]
    fn test_msh_26_topo_set_dict_makes_the_cylinder_zone() {
        let t = zone().topo_set_dict();
        assert!(t.contains("source  cylinderToCell;"), "{t}");
        assert!(t.contains("p1      (0 0 0.3);"), "{t}");
        assert!(t.contains("p2      (0 0 0.7);"), "{t}");
        assert!(t.contains("radius  0.3;"), "{t}");
        assert!(t.contains("type    cellZoneSet;"), "{t}");
        assert!(t.contains("set     rotorCells;"), "{t}");
    }

    #[test]
    fn test_msh_27_mrf_properties_has_the_origin_axis_and_omega() {
        let m = zone().mrf_properties();
        assert!(m.contains("cellZone    rotor;"), "{m}");
        assert!(m.contains("origin      (0 0 0.5);"), "{m}");
        assert!(m.contains("axis        (0 0 1);"), "{m}");
        assert!(m.contains("omega       62.83185307179586;"), "{m}");
        assert!(m.contains("nonRotatingPatches (shroud);"), "{m}");
    }

    #[test]
    fn test_msh_26_contains_matches_the_cylinder() {
        let z = zone();
        assert!(z.contains([0.0, 0.0, 0.5]));
        assert!(z.contains([0.29, 0.0, 0.69]));
        assert!(!z.contains([0.31, 0.0, 0.5]));
        assert!(!z.contains([0.0, 0.0, 0.71]));
        // A tilted axis.
        let tilted = RotorZone {
            axis: [1.0, 0.0, 0.0],
            ..z
        };
        assert!(tilted.contains([0.19, 0.2, 0.5]));
        assert!(!tilted.contains([0.21, 0.0, 0.5]));
    }

    #[test]
    fn test_msh_26_validation_names_the_problem_and_the_fix() {
        let mut z = zone();
        z.name = "1 rotor".into();
        assert!(z.validate().unwrap_err().contains("start with a letter"));
        let mut z = zone();
        z.axis = [0.0; 3];
        assert!(z.validate().unwrap_err().contains("Enter a direction"));
        let mut z = zone();
        z.radius = 0.0;
        assert!(z.validate().unwrap_err().contains("radius"));
        let mut z = zone();
        z.extent = -1.0;
        assert!(z.validate().unwrap_err().contains("extent"));
        let mut z = zone();
        z.non_rotating_patches = vec!["a b".into()];
        assert!(z.validate().unwrap_err().contains("non-rotating patch"));
        assert!(zone().validate().is_ok());
    }

    #[test]
    fn test_msh_26_cell_zone_size_reads_the_count_from_cell_zones() {
        let dir = std::env::temp_dir().join(format!("orion-rotor-zones-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        std::fs::write(
            dir.join("constant/polyMesh/cellZones"),
            "FoamFile\n{\n    class regIOobject;\n}\n\n2\n(other\n{\n    type cellZone;\n    \
             cellLabels      List<label> 3(1 2 3);\n}\n\nrotor\n{\n    type cellZone;\n    \
             cellLabels      List<label> \n120\n(\n0\n1\n)\n;\n}\n)\n",
        )
        .unwrap();
        assert_eq!(cell_zone_size(&dir, "rotor"), Ok(120));
        assert_eq!(cell_zone_size(&dir, "other"), Ok(3));
        assert!(cell_zone_size(&dir, "fan")
            .unwrap_err()
            .contains("no zone named fan"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
