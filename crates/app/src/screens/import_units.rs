//! GEO-04: the unit of an imported geometry file. STL carries no unit field, but many CAD
//! exporters write one into the header text (`UNITS=mm`, `units: inch`, ...). The unit used is,
//! in order: the one the user picked for the import, the one the file declares, the project's.
//! A geometry in another unit than the project's is scaled into the project unit on import, and
//! a part whose size is not plausible (over 1 km, or under 1 micrometre) gets a warning that
//! names the unit that would make it plausible.

use crate::project::Units;
use geometry::mesh::TriangleMesh;

/// How many bytes of the file's start are searched for a declared unit.
pub const HEADER_BYTES: usize = 256;

/// A largest bounding-box side over this (metres) is not a plausible part.
pub const MAX_PLAUSIBLE_M: f64 = 1000.0;
/// A largest bounding-box side under this (metres) is not a plausible part.
pub const MIN_PLAUSIBLE_M: f64 = 1e-6;

/// The unit a file's header text declares, if any: a `unit`/`units` word followed (after `=`,
/// `:` or spaces) by a unit name.
pub fn declared_unit(head: &[u8]) -> Option<Units> {
    let text = String::from_utf8_lossy(&head[..head.len().min(HEADER_BYTES)]).to_ascii_lowercase();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("unit") {
        let after = rest[at + 4..].trim_start_matches('s');
        let after = after.trim_start_matches(|c: char| c == '=' || c == ':' || c.is_whitespace());
        let word: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        if let Some(unit) = unit_from_word(&word) {
            return Some(unit);
        }
        rest = &rest[at + 4..];
    }
    None
}

fn unit_from_word(word: &str) -> Option<Units> {
    Some(match word {
        "mm" | "millimeter" | "millimeters" | "millimetre" | "millimetres" => Units::Millimeters,
        "cm" | "centimeter" | "centimeters" | "centimetre" | "centimetres" => Units::Centimeters,
        "m" | "meter" | "meters" | "metre" | "metres" => Units::Meters,
        "in" | "inch" | "inches" => Units::Inches,
        "ft" | "foot" | "feet" => Units::Feet,
        _ => return None,
    })
}

/// The factor that turns a length in `from` into the same length in `to`.
pub fn scale_factor(from: Units, to: Units) -> f64 {
    use meshing::case_writer::LengthUnit;
    LengthUnit::from(from).metres_per_unit() / LengthUnit::from(to).metres_per_unit()
}

/// Scales `mesh` (in `from`) into `to`, in place.
pub fn convert(mesh: &mut TriangleMesh, from: Units, to: Units) {
    let k = scale_factor(from, to);
    if k == 1.0 {
        return;
    }
    for v in &mut mesh.vertices {
        for c in v.iter_mut() {
            *c = (*c as f64 * k) as f32;
        }
    }
}

/// The largest bounding-box side of `mesh` (in `unit`), in metres.
pub fn largest_side_m(mesh: &TriangleMesh, unit: Units) -> f64 {
    let bbox = mesh.bounding_box();
    let side = (0..3)
        .map(|i| (bbox.max[i] - bbox.min[i]) as f64)
        .fold(0.0f64, f64::max);
    meshing::case_writer::LengthUnit::from(unit).to_metres(side)
}

/// GEO-04: the wrong-unit warning for a part whose largest side is `largest_m` metres when read
/// in `unit`, or `None` when that size is plausible. Names the unit that would make it so.
pub fn size_warning(largest_m: f64, unit: Units) -> Option<String> {
    if !largest_m.is_finite() || (MIN_PLAUSIBLE_M..=MAX_PLAUSIBLE_M).contains(&largest_m) {
        return None;
    }
    let raw = largest_m / scale_factor(unit, Units::Meters);
    let plausible = Units::ALL.into_iter().find(|u| {
        let m = raw * scale_factor(*u, Units::Meters);
        (0.01..=100.0).contains(&m)
    });
    let size = if largest_m > MAX_PLAUSIBLE_M {
        ui_text::tr!(
            "import_units.km",
            largest_m = format!("{:.3}", largest_m / 1000.0)
        )
    } else {
        format!("{largest_m:.3e} m")
    };
    let fix = match plausible {
        Some(u) => ui_text::tr!(
            "import_units.if_it_was_drawn_in_import",
            u = u,
            u2 = format!("{:.3}", raw * scale_factor(u, Units::Meters))
        ),
        None => ui_text::tr!("import_units.check_the_file_s_unit_and").to_string(),
    };
    Some(ui_text::tr!(
        "import_units.check_the_unit_read_as_this",
        unit = unit,
        size = size,
        fix = fix
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(side: f32) -> TriangleMesh {
        TriangleMesh {
            vertices: vec![[0.0, 0.0, 0.0], [side, 0.0, 0.0], [0.0, side, side]],
            triangles: vec![[0, 1, 2]],
        }
    }

    #[test]
    fn test_geo_04_header_declares_the_unit() {
        assert_eq!(
            declared_unit(b"solid part UNITS=mm"),
            Some(Units::Millimeters)
        );
        assert_eq!(declared_unit(b"COLOR= units: Inch"), Some(Units::Inches));
        assert_eq!(declared_unit(b"Exported, unit = feet"), Some(Units::Feet));
        assert_eq!(declared_unit(b"solid wing_v2"), None);
        assert_eq!(
            declared_unit(b"units unknown, unit cm"),
            Some(Units::Centimeters)
        );
        assert_eq!(declared_unit(&[0xff; 80]), None);
    }

    /// GEO-04 pass criterion: a 1000 mm part imported as mm reads 1.0 m in SI.
    #[test]
    fn test_geo_04_1000_mm_reads_one_metre() {
        let mut mesh = cube(1000.0);
        assert_eq!(largest_side_m(&mesh, Units::Millimeters), 1.0);
        convert(&mut mesh, Units::Millimeters, Units::Meters);
        assert_eq!(largest_side_m(&mesh, Units::Meters), 1.0);
        let mut ft = cube(1.0);
        convert(&mut ft, Units::Feet, Units::Inches);
        assert!((ft.vertices[1][0] - 12.0).abs() < 1e-5);
        assert_eq!(scale_factor(Units::Centimeters, Units::Millimeters), 10.0);
    }

    #[test]
    fn test_geo_04_implausible_size_warns_and_names_the_likely_unit() {
        assert_eq!(size_warning(1.0, Units::Meters), None);
        // A 1500 mm part read as metres is 1.5 km across.
        let w = size_warning(1500.0, Units::Meters).expect("too big");
        assert!(w.contains("1.500 km"), "{w}");
        assert!(w.contains("File unit \"mm\""), "{w}");
        // 0.0005 mm across.
        let w = size_warning(5e-7, Units::Millimeters).expect("too small");
        assert!(w.contains("not a plausible part size"), "{w}");
    }
}
