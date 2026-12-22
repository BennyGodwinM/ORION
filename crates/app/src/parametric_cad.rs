//! INT-08: a parametric CAD model read through an open-source CAD kernel. A model is an
//! OpenSCAD file (`.scad`); its named dimensions are the numeric assignments at the top of the
//! file (`chord = 100;`). ORION lists them, runs `openscad -D name=value` with the values the
//! user chose (the program runs as its own process, every value one argument, nothing through a
//! shell), and imports the STL it writes, so a changed dimension gives a new geometry.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One named dimension of a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Dimension {
    pub name: String,
    pub value: f64,
    /// The comment after the assignment, if any (`// mm`).
    pub note: String,
}

pub fn is_model_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("scad"))
}

fn name_ok(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && name.len() <= 64
}

/// The named dimensions of a model: numeric assignments outside any braces, up to a
/// `/* [Hidden] */` marker. Strings, vectors, expressions and a name set twice are left out.
pub fn dimensions(text: &str) -> Vec<Dimension> {
    let mut out: Vec<Dimension> = Vec::new();
    let mut depth = 0i32;
    for raw in text.lines() {
        let (code, note) = match raw.split_once("//") {
            Some((c, n)) => (c, n.trim().to_string()),
            None => (raw, String::new()),
        };
        if raw.contains("[Hidden]") {
            break;
        }
        let line = code.trim();
        if depth == 0 {
            if let Some((lhs, rhs)) = line.split_once('=') {
                let name = lhs.trim();
                let rhs = rhs.trim().trim_end_matches(';').trim();
                if name_ok(name) && !rhs.contains(['=', '[', '"', '(']) && line.ends_with(';') {
                    if let Ok(v) = rhs.parse::<f64>() {
                        if v.is_finite() && !out.iter().any(|d| d.name == name) {
                            out.push(Dimension {
                                name: name.to_string(),
                                value: v,
                                note,
                            });
                        }
                    }
                }
            }
        }
        depth += code.matches('{').count() as i32 - code.matches('}').count() as i32;
        depth = depth.max(0);
    }
    out
}

/// The OpenSCAD program: `ORION_OPENSCAD`, else the usual places, else `openscad` on the PATH.
pub fn openscad_program() -> PathBuf {
    if let Some(p) = std::env::var_os("ORION_OPENSCAD") {
        return PathBuf::from(p);
    }
    // Only reads the folder the installer uses; nothing is written there. The folder comes from
    // the system's own 64-bit programs variable, so no administrator-only location is named.
    if let Some(base) = std::env::var_os("ProgramW6432") {
        for folder in ["OpenSCAD", "OpenSCAD (Nightly)"] {
            let candidate = Path::new(&base).join(folder).join("openscad.exe");
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("openscad")
}

const NOT_FOUND: &str = "OpenSCAD was not found. Install it from openscad.org, or set the \
ORION_OPENSCAD environment variable to its program file, then try again.";

/// The `openscad` arguments for a build: every chosen value as `-D name=value`. A name the model
/// does not have, or a value that is not a finite number, is refused.
pub fn build_args(
    model: &Path,
    out: &Path,
    known: &[Dimension],
    values: &BTreeMap<String, f64>,
) -> Result<Vec<std::ffi::OsString>, String> {
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    for (name, value) in values {
        if !known.iter().any(|d| &d.name == name) {
            return Err(format!(
                "The model has no dimension named '{name}'. Use one of: {}.",
                known
                    .iter()
                    .map(|d| d.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if !value.is_finite() {
            return Err(format!(
                "The value of '{name}' must be a finite number. Change it."
            ));
        }
        args.push("-D".into());
        args.push(format!("{name}={value}").into());
    }
    args.push("-o".into());
    args.push(out.as_os_str().to_os_string());
    args.push(model.as_os_str().to_os_string());
    Ok(args)
}

/// Runs OpenSCAD on `model` with the chosen values and writes the STL to `out`.
pub fn build(
    model: &Path,
    out: &Path,
    values: &BTreeMap<String, f64>,
) -> Result<Vec<Dimension>, String> {
    let text = std::fs::read_to_string(model).map_err(|_| {
        "The model file could not be read. Check that the file exists and can be opened."
            .to_string()
    })?;
    let known = dimensions(&text);
    let args = build_args(model, out, &known, values)?;
    let result = std::process::Command::new(openscad_program())
        .args(&args)
        .output()
        .map_err(|_| NOT_FOUND.to_string())?;
    if !result.status.success() || !out.is_file() {
        let log = String::from_utf8_lossy(&result.stderr);
        let first = log
            .lines()
            .find(|l| l.contains("ERROR") || l.contains("error"))
            .or_else(|| log.lines().next())
            .unwrap_or("no message");
        return Err(format!(
            "OpenSCAD could not build the model ({}). Fix the model file, then try again.",
            first.trim()
        ));
    }
    Ok(known)
}

/// Builds the model and reads the STL: the mesh and the model's dimensions. The temporary STL
/// is removed.
pub fn build_mesh(
    model: &Path,
    values: &BTreeMap<String, f64>,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<(geometry::mesh::TriangleMesh, Vec<Dimension>), String> {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out = std::env::temp_dir().join(format!("orion-parametric-{}-{n}.stl", std::process::id()));
    let dims = build(model, &out, values)?;
    let parsed = geometry::stl::parse_cancelable(&out, cancelled);
    let _ = std::fs::remove_file(&out);
    match parsed {
        Ok(mesh) if !mesh.triangles.is_empty() => Ok((mesh, dims)),
        Ok(_) => Err("The model builds to nothing. Check that it makes a 3D object.".to_string()),
        Err(e) => Err(format!(
            "The built model could not be read ({e}). Check that it makes a 3D object."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "// A wing block.\nspan = 400; // mm\nchord = 100;\nthickness = 12.5;\n\
name = \"block\";\nsize = [1,2,3];\nmodule body() {\n  inner = 5;\n  cube([chord, span, thickness]);\n}\n\
body();\n/* [Hidden] */\nhidden = 9;\n";

    #[test]
    fn test_int_08_named_dimensions_are_the_top_level_numbers_before_hidden() {
        let d = dimensions(MODEL);
        let names: Vec<&str> = d.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["span", "chord", "thickness"]);
        assert_eq!(d[0].value, 400.0);
        assert_eq!(d[0].note, "mm");
        assert_eq!(d[2].value, 12.5);
    }

    #[test]
    fn test_int_08_build_arguments_are_separate_and_refuse_unknown_or_odd_values() {
        let d = dimensions(MODEL);
        let mut values = BTreeMap::new();
        values.insert("chord".to_string(), 110.0);
        let args = build_args(Path::new("m.scad"), Path::new("o.stl"), &d, &values).unwrap();
        let text: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(text, ["-D", "chord=110", "-o", "o.stl", "m.scad"]);
        values.insert("evil; rm".to_string(), 1.0);
        assert!(build_args(Path::new("m.scad"), Path::new("o.stl"), &d, &values).is_err());
        let mut values = BTreeMap::new();
        values.insert("chord".to_string(), f64::NAN);
        assert!(build_args(Path::new("m.scad"), Path::new("o.stl"), &d, &values).is_err());
    }
}
