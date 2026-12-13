//! Issue #153 against the real solvers (WSL2 "Ubuntu" with OpenFOAM v2406 at
//! /usr/lib/openfoam/openfoam2406 and OpenFOAM 11 at /opt/openfoam11): Post-Processing reads a
//! case OpenFOAM wrote in binary format, and shows the same results as the same solved case in
//! ascii; a case written with compression on is refused with a named message. Each version's own
//! steady pitzDaily tutorial is meshed with its own `blockMesh` and run for 10 iterations (2 for
//! the compressed case) with its own solver. The binary case is the solved ascii case converted
//! by that version's own `foamFormatConvert`, so the two hold the very same solution and differ
//! only in file format. Nothing here is mocked.
//!
//! Run with `cargo test -p app --test real_binary_postprocessing -- --ignored --nocapture`.

use post_processing::case_loader::{load_case, CaseLoadError, LoadedCase};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion};

/// Runs `script` in Ubuntu with `args` as positional parameters (never interpolated).
fn wsl_script(script: &str, args: &[&str]) -> std::process::Output {
    let mut cmd = std::process::Command::new("wsl.exe");
    cmd.args(["-d", "Ubuntu", "--exec", "bash", "-c", script, "sf-test"]);
    cmd.args(args);
    cmd.output().expect("wsl.exe runs")
}

/// Copies the version's pitzDaily tutorial to `case`, sets `writeFormat`, `writeCompression` and
/// a short run, meshes it with `blockMesh`, and runs the tutorial's own solver.
fn run_case(
    installation: &OpenFoamInstallation,
    tutorial: &str,
    case: &Path,
    write_format: &str,
    compression: &str,
    end_time: u32,
) {
    std::fs::create_dir_all(case.parent().unwrap()).unwrap();
    let case_wsl = wsl2_bridge::windows_to_wsl_path(case).unwrap();
    let end = end_time.to_string();
    let out = wsl_script(
        r#"env_file="$1"; tut="$2"; case="$3"; fmt="$4"; comp="$5"; end="$6"; set --
. "$env_file" >/dev/null 2>&1 || exit 11
. "$WM_PROJECT_DIR/bin/tools/RunFunctions" >/dev/null 2>&1 || exit 12
cp -r "$FOAM_TUTORIALS/$tut" "$case" || exit 13
cd "$case" || exit 14
foamDictionary system/controlDict -entry writeFormat -set "$fmt" >/dev/null || exit 15
foamDictionary system/controlDict -entry writeCompression -set "$comp" >/dev/null || exit 16
foamDictionary system/controlDict -entry endTime -set "$end" >/dev/null || exit 17
foamDictionary system/controlDict -entry writeInterval -set "$end" >/dev/null || exit 18
blockMesh > log.blockMesh 2>&1 || exit 19
$(getApplication) > log.solver 2>&1 || exit 20
"#,
        &[
            &installation.bashrc(),
            tutorial,
            &case_wsl,
            write_format,
            compression,
            &end,
        ],
    );
    assert!(
        out.status.success(),
        "{} {tutorial} {write_format}/{compression}: {out:?}",
        installation.version.label()
    );
}

/// Copies the solved ascii case to `to` and converts every mesh and result file in the copy to
/// binary with the installation's own `foamFormatConvert`.
fn convert_to_binary(installation: &OpenFoamInstallation, from: &Path, to: &Path) {
    let from_wsl = wsl2_bridge::windows_to_wsl_path(from).unwrap();
    let to_wsl = wsl2_bridge::windows_to_wsl_path(to).unwrap();
    let out = wsl_script(
        r#"env_file="$1"; from="$2"; to="$3"; set --
. "$env_file" >/dev/null 2>&1 || exit 11
cp -r "$from" "$to" || exit 12
foamDictionary "$to/system/controlDict" -entry writeFormat -set binary >/dev/null || exit 13
foamFormatConvert -case "$to" > "$to/log.foamFormatConvert" 2>&1 || exit 14
"#,
        &[&installation.bashrc(), &from_wsl, &to_wsl],
    );
    assert!(
        out.status.success(),
        "{} foamFormatConvert: {out:?}",
        installation.version.label()
    );
}

fn load(case: &Path) -> Result<LoadedCase, CaseLoadError> {
    load_case(case, &AtomicBool::new(false))
}

fn relative_l2(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    let diff: f64 = a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum();
    let norm: f64 = b.iter().map(|y| y * y).sum();
    (diff / norm).sqrt()
}

fn assert_format(file: PathBuf, format: &str) {
    let bytes = std::fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1500)]).into_owned();
    assert!(
        head.contains(&format!("format      {format};")),
        "{} is not {format}",
        file.display()
    );
}

fn installations() -> [(OpenFoamInstallation, &'static str); 2] {
    [
        (
            OpenFoamInstallation::new(
                "Ubuntu",
                "/usr/lib/openfoam/openfoam2406",
                OpenFoamVersion::V2406,
            ),
            "incompressible/simpleFoam/pitzDaily",
        ),
        (
            OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11),
            "incompressibleFluid/pitzDailySteady",
        ),
    ]
}

/// Issue #153: Post-Processing loads a binary pitzDaily case and shows the same mesh and the same
/// p and U as the same solved case in ascii, on v2406 and OpenFOAM 11.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_issue_153_real_binary_case_post_processes_like_ascii_on_both_versions() {
    let root = std::env::temp_dir().join(format!(
        "orion-real-binary-postprocessing-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    for (installation, tutorial) in installations() {
        let label = installation.version.label();
        let ascii = root.join(format!("{label}-ascii"));
        let binary = root.join(format!("{label}-binary"));
        run_case(&installation, tutorial, &ascii, "ascii", "off", 10);
        convert_to_binary(&installation, &ascii, &binary);

        let a = load(&ascii).unwrap_or_else(|e| panic!("{label}: the ascii case: {e:?}"));
        let latest = &a.time_name;
        // The binary case's files really are binary: the mesh and the fields.
        assert_format(binary.join("constant/polyMesh/points"), "binary");
        assert_format(binary.join("constant/polyMesh/faces"), "binary");
        assert_format(binary.join(latest).join("U"), "binary");
        assert_format(binary.join(latest).join("p"), "binary");
        assert_format(ascii.join(latest).join("p"), "ascii");

        let b = load(&binary)
            .unwrap_or_else(|e| panic!("{label}: the binary case did not load: {e:?}"));
        assert_eq!(a.time_name, b.time_name, "{label}: final time");
        let cells = a.poly_mesh.cell_centers.len();
        assert_eq!(cells, b.poly_mesh.cell_centers.len(), "{label}: cells");
        assert!(cells > 10_000, "{label}: {cells} cells is a real pitzDaily");
        // The same mesh (ascii writes 6 significant digits, binary the full double).
        let flat = |m: &post_processing::poly_mesh::PolyMesh| -> Vec<f64> {
            m.points.iter().flatten().copied().collect()
        };
        let mesh_error = relative_l2(&flat(&b.poly_mesh), &flat(&a.poly_mesh));
        assert!(
            mesh_error < 1e-5,
            "{label}: mesh points differ by {mesh_error}"
        );
        // The same results: p and U.
        let p_error = relative_l2(
            &b.fields.scalar_values("p", cells).expect("binary p"),
            &a.fields.scalar_values("p", cells).expect("ascii p"),
        );
        let flat_u = |c: &LoadedCase| -> Vec<f64> {
            c.fields
                .vector_values("U", cells)
                .expect("U")
                .into_iter()
                .flatten()
                .collect()
        };
        let u_error = relative_l2(&flat_u(&b), &flat_u(&a));
        assert!(p_error < 1e-5, "{label}: p differs by {p_error}");
        assert!(u_error < 1e-5, "{label}: U differs by {u_error}");
        assert_eq!(a.fields.unit("p"), b.fields.unit("p"), "{label}: p unit");
        assert_eq!(a.fields.unit("U"), b.fields.unit("U"), "{label}: U unit");
        assert_eq!(
            a.poly_mesh.wall_faces.keys().collect::<Vec<_>>(),
            b.poly_mesh.wall_faces.keys().collect::<Vec<_>>(),
            "{label}: wall patches"
        );
        println!(
            "{label}: binary and ascii agree: {cells} cells, final time {}, mesh {mesh_error:.2e}, \
             p {p_error:.2e}, U {u_error:.2e}",
            a.time_name
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// Issue #153: a case written with `writeCompression on` (real `.gz` mesh and result files) is
/// refused with the named "compressed" error, not reported as a missing mesh or an incomplete
/// time directory, on v2406 and OpenFOAM 11.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_issue_153_real_compressed_case_is_refused_with_a_named_error_on_both_versions() {
    let root = std::env::temp_dir().join(format!(
        "orion-real-compressed-postprocessing-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    for (installation, tutorial) in installations() {
        let label = installation.version.label();
        let case = root.join(format!("{label}-gz"));
        run_case(&installation, tutorial, &case, "ascii", "on", 2);
        assert!(
            case.join("constant/polyMesh/points.gz").is_file(),
            "{label}: OpenFOAM wrote compressed mesh files"
        );
        assert!(!case.join("constant/polyMesh/points").exists(), "{label}");
        assert_eq!(
            load(&case).err(),
            Some(CaseLoadError::Compressed(
                "constant/polyMesh/points".to_string()
            )),
            "{label}"
        );
        println!("{label}: compressed case refused");
    }
    let _ = std::fs::remove_dir_all(&root);
}
