//! GEO-02: `orion-step`, the helper that reads STEP files with OpenCASCADE.
//!
//! ```text
//! orion-step tessellate <file.step|file.igs|file.iges> --tolerance-mm <mm> [--angle-deg <deg>] --out <surface.stl>
//! orion-step write-reference <file.step> [--schema AP203|AP214|AP242|IGES] [--unit MM|M|INCH]
//! orion-step --version
//! ```
//!
//! `tessellate` writes the surface as binary STL in millimetres and prints a JSON report
//! (`step_import::StepReport`) on stdout. `write-reference` writes a small STEP assembly (two
//! instances of a box, a cylinder, a sphere) made by OpenCASCADE itself, for tests and checks,
//! and prints `{"faces": N}`. Exit codes follow the project convention: 0 success, 1 the file
//! could not be read or written (`Error: ...` on stderr), 2 invalid invocation.

use std::path::PathBuf;
use std::process::ExitCode;

#[cxx::bridge(namespace = "orion_step")]
mod ffi {
    struct Tessellation {
        error: String,
        /// x, y, z of every node, millimetres.
        nodes: Vec<f64>,
        /// Three node indices per triangle, outward-facing.
        triangles: Vec<u32>,
        /// ORN-C-003: the body (solid, shell or loose faces) of each triangle, an index into
        /// `body_names`; triangles of one body are one run.
        triangle_body: Vec<u32>,
        /// The name the STEP file gives each body, or `solid_N` / `shell_N` / `faces`.
        body_names: Vec<String>,
        face_count: u32,
        solid_count: u32,
        untessellated_faces: u32,
        max_deviation_mm: f64,
        /// The deflection BRepMesh was last given (smaller than the tolerance when the first
        /// pass strayed further than asked).
        mesh_deflection_mm: f64,
        sampled_points: u64,
        length_unit: String,
    }

    struct Written {
        error: String,
        face_count: u32,
    }

    unsafe extern "C++" {
        include!("step_shim.h");
        fn tessellate_step(
            path: &str,
            linear_tolerance_mm: f64,
            angular_tolerance_rad: f64,
        ) -> Tessellation;
        /// GEO-03: the same for an IGES file.
        fn tessellate_iges(
            path: &str,
            linear_tolerance_mm: f64,
            angular_tolerance_rad: f64,
        ) -> Tessellation;
        fn write_reference_assembly(path: &str, schema: &str, unit: &str) -> Written;
    }
}

fn usage() -> ExitCode {
    eprintln!(
        "{}",
        ui_text::tr!("step_import.bin.orion_step.error_invalid_arguments_usage_orion_step")
    );
    ExitCode::from(2)
}

fn fail(problem: &str) -> ExitCode {
    // not-ui-text: "Error: " prefix is parsed by step-import
    eprintln!("Error: {problem}.");
    ExitCode::from(1)
}

/// The value after `flag`, if present.
fn option<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") => {
            // not-ui-text: parseable --version output
            println!("orion-step v{}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("tessellate") => tessellate(&args[1..]),
        Some("write-reference") => write_reference(&args[1..]),
        _ => usage(),
    }
}

fn tessellate(args: &[String]) -> ExitCode {
    let Some(input) = args.first().filter(|a| !a.starts_with("--")) else {
        return usage();
    };
    let Some(tolerance_mm) = option(args, "--tolerance-mm").and_then(|v| v.parse::<f64>().ok())
    else {
        return usage();
    };
    let angle_deg = match option(args, "--angle-deg") {
        Some(v) => match v.parse::<f64>() {
            Ok(a) => a,
            Err(_) => return usage(),
        },
        None => step_import::DEFAULT_ANGLE_DEG,
    };
    let Some(out) = option(args, "--out").map(PathBuf::from) else {
        return usage();
    };
    if !(tolerance_mm.is_finite() && tolerance_mm >= step_import::MIN_TOLERANCE_MM)
        || !(angle_deg.is_finite() && angle_deg > 0.0 && angle_deg < 90.0)
    {
        return usage();
    }
    let t = if step_import::is_iges_extension(std::path::Path::new(input)) {
        if let Err(e) = step_import::read_iges_header(std::path::Path::new(input)) {
            return fail(&e.to_string());
        }
        ffi::tessellate_iges(input, tolerance_mm, angle_deg.to_radians())
    } else {
        if let Err(e) = step_import::read_header(std::path::Path::new(input)) {
            return fail(&e.to_string());
        }
        ffi::tessellate_step(input, tolerance_mm, angle_deg.to_radians())
    };
    if !t.error.is_empty() {
        return fail(&t.error);
    }
    // Nodes closer than a millionth of the part's size are one point (shared face edges, the
    // seams of closed surfaces); far below any tolerance the reader accepts.
    let size_mm = bounding_diagonal(&t.nodes);
    let (mesh, kept) =
        step_import::weld_tracked(&t.nodes, &t.triangles, (size_mm * 1e-6).max(1e-9));
    let bodies = step_import::body_runs(&t.body_names, &t.triangle_body, &kept);
    if mesh.triangles.is_empty() {
        return fail(ui_text::tr!(
            "step_import.bin.orion_step.opencascade_made_no_triangles_for_this"
        ));
    }
    if let Err(e) = geometry::stl::write(&mesh, &out) {
        return fail(&ui_text::tr!(
            "step_import.bin.orion_step.could_not_write_the_tessellated_surface",
            e = e
        ));
    }
    let report = step_import::StepReport {
        faces: t.face_count,
        solids: t.solid_count,
        untessellated_faces: t.untessellated_faces,
        triangles: mesh.triangles.len() as u64,
        tolerance_mm,
        angle_deg,
        max_deviation_mm: t.max_deviation_mm,
        mesh_deflection_mm: t.mesh_deflection_mm,
        sampled_points: t.sampled_points,
        file_unit: (!t.length_unit.is_empty()).then(|| t.length_unit.clone()),
        bodies,
    };
    println!(
        "{}",
        serde_json::to_string(&report).expect("the report serialises")
    );
    ExitCode::SUCCESS
}

fn bounding_diagonal(nodes: &[f64]) -> f64 {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in nodes.as_chunks::<3>().0.iter() {
        for a in 0..3 {
            min[a] = min[a].min(p[a]);
            max[a] = max[a].max(p[a]);
        }
    }
    ((max[0] - min[0]).powi(2) + (max[1] - min[1]).powi(2) + (max[2] - min[2]).powi(2)).sqrt()
}

fn write_reference(args: &[String]) -> ExitCode {
    let Some(path) = args.first().filter(|a| !a.starts_with("--")) else {
        return usage();
    };
    let schema = match option(args, "--schema").unwrap_or("AP214") {
        "AP203" => "AP203",
        "AP214" => "AP214IS",
        "AP242" => "AP242DIS",
        "IGES" => "IGES",
        _ => return usage(),
    };
    let unit = option(args, "--unit").unwrap_or("MM");
    if !matches!(unit, "MM" | "M" | "INCH") {
        return usage();
    }
    let w = ffi::write_reference_assembly(path, schema, unit);
    if !w.error.is_empty() {
        return fail(&w.error);
    }
    println!("{{\"faces\":{}}}", w.face_count);
    ExitCode::SUCCESS
}
