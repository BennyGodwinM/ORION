//! MSH-18, opt-in: the cell count ORION estimates before meshing is within 25 percent of the
//! cell count OpenFOAM v2406 actually makes, on 5 reference geometries.
//!
//! For each geometry (a cube, a sphere, a cylinder, a NACA 0012 wing and an elongated
//! ellipsoidal body, all closed STLs generated here) the test takes the mesh settings the Mesh
//! Workspace derives by default (`resolution_defaults::default_settings`) and the default domain
//! (10 chords up- and downstream), writes the case with `case_writer::write_case`, and meshes it
//! with `runner::run_mesh_sequence` (blockMesh, snappyHexMesh, checkMesh). The estimate is
//! computed exactly as the Mesh Workspace computes it (`refinement_shells::estimate_cells` from
//! the body's bounding box, `case_writer::domain_bounds`, the base size and
//! `refinement_shells::distance_levels`); the actual count is read from the written mesh
//! (`PolyTopology`). The estimate is "cells before layers", so the layer stage is switched off for
//! the comparison (`ORION_REAL_MSH18_LAYERS=1` runs it with layers and prints the count, without
//! asserting on it).
//!
//! Gate: set `ORION_REAL_MSH18=1`; without it the test returns at once. Needs OpenFOAM v2406 at
//! `ORION_REAL_MSH18_OPENFOAM` (default `/usr/lib/openfoam/openfoam2406`). On Linux the test puts
//! a `wsl.exe` shim (drops `-d <distribution>` and `--exec`, runs the rest) on PATH when there
//! is no real one, so the runner's own WSL2 route is exercised.
//!
//! `ORION_REAL_MSH18=1 cargo test -p meshing --test real_msh18_estimate -- --nocapture`

use geometry::domain::DomainBox;
use geometry::mesh::TriangleMesh;
use geometry::patch::{Patch, PatchSet};
use meshing::case_writer::{domain_bounds, write_case, LengthUnit, MeshSettings};
use meshing::poly_topology::PolyTopology;
use meshing::resolution_defaults::default_settings;
use std::path::Path;
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

const TOLERANCE: f64 = 0.25;

struct Tris {
    vertices: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
}

impl Tris {
    fn new() -> Self {
        Tris {
            vertices: Vec::new(),
            triangles: Vec::new(),
        }
    }
    fn vertex(&mut self, p: [f64; 3]) -> u32 {
        self.vertices.push([p[0] as f32, p[1] as f32, p[2] as f32]);
        (self.vertices.len() - 1) as u32
    }
    fn finish(self, name: &str) -> (TriangleMesh, PatchSet) {
        let n = self.triangles.len() as u32;
        (
            TriangleMesh {
                vertices: self.vertices,
                triangles: self.triangles,
            },
            PatchSet {
                patches: vec![Patch {
                    name: name.to_string(),
                    face_indices: (0..n).collect(),
                    kind: Default::default(),
                }],
            },
        )
    }
}

/// An axis-aligned box of the given side lengths with its low corner at the origin.
fn cube(side: f64) -> (TriangleMesh, PatchSet) {
    let mut t = Tris::new();
    let v: Vec<u32> = (0..8)
        .map(|i| {
            t.vertex([
                side * (i & 1) as f64,
                side * ((i >> 1) & 1) as f64,
                side * ((i >> 2) & 1) as f64,
            ])
        })
        .collect();
    for q in [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ] {
        t.triangles.push([v[q[0]], v[q[1]], v[q[2]]]);
        t.triangles.push([v[q[0]], v[q[2]], v[q[3]]]);
    }
    t.finish("body")
}

/// An ellipsoid with semi-axes `a` (along X), `b`, `c`, centred on the origin.
fn ellipsoid(a: f64, b: f64, c: f64, around: usize, rings: usize) -> (TriangleMesh, PatchSet) {
    let mut t = Tris::new();
    let south = t.vertex([-a, 0.0, 0.0]);
    let mut ring_start = Vec::new();
    for r in 1..rings {
        let theta = std::f64::consts::PI * r as f64 / rings as f64;
        ring_start.push(t.vertices.len() as u32);
        for k in 0..around {
            let phi = 2.0 * std::f64::consts::PI * k as f64 / around as f64;
            t.vertex([
                -a * theta.cos(),
                b * theta.sin() * phi.cos(),
                c * theta.sin() * phi.sin(),
            ]);
        }
    }
    let north = t.vertex([a, 0.0, 0.0]);
    let n = around as u32;
    for k in 0..n {
        let k1 = (k + 1) % n;
        t.triangles
            .push([south, ring_start[0] + k1, ring_start[0] + k]);
        let last = ring_start[ring_start.len() - 1];
        t.triangles.push([north, last + k, last + k1]);
    }
    for w in ring_start.windows(2) {
        for k in 0..n {
            let k1 = (k + 1) % n;
            t.triangles.push([w[0] + k, w[0] + k1, w[1] + k1]);
            t.triangles.push([w[0] + k, w[1] + k1, w[1] + k]);
        }
    }
    t.finish("body")
}

/// A closed prism: the outline `ring` (counter-clockwise in X-Y, around `centre`) extruded from
/// z = 0 to `span`, with fan end caps.
fn extrude(ring: &[[f64; 2]], centre: [f64; 2], span: f64) -> (TriangleMesh, PatchSet) {
    let mut t = Tris::new();
    let n = ring.len() as u32;
    for z in [0.0, span] {
        for p in ring {
            t.vertex([p[0], p[1], z]);
        }
    }
    let bottom = t.vertex([centre[0], centre[1], 0.0]);
    let top = t.vertex([centre[0], centre[1], span]);
    for k in 0..n {
        let k1 = (k + 1) % n;
        t.triangles.push([k, k1, n + k1]);
        t.triangles.push([k, n + k1, n + k]);
        t.triangles.push([bottom, k1, k]);
        t.triangles.push([top, n + k, n + k1]);
    }
    t.finish("body")
}

fn cylinder(radius: f64, span: f64) -> (TriangleMesh, PatchSet) {
    let n = 48;
    let ring: Vec<[f64; 2]> = (0..n)
        .map(|k| {
            let a = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
            [radius * a.cos(), radius * a.sin()]
        })
        .collect();
    extrude(&ring, [0.0, 0.0], span)
}

/// A NACA 0012 wing of chord 1 m and span `span` m (closed trailing edge), X along the chord.
fn naca_wing(span: f64) -> (TriangleMesh, PatchSet) {
    let t = 0.12;
    let y = |x: f64| {
        5.0 * t
            * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
                - 0.1036 * x.powi(4))
    };
    let n = 40;
    // Cosine-spaced stations, lower surface leading edge to trailing edge, then back on top.
    let xs: Vec<f64> = (0..=n)
        .map(|i| 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / n as f64).cos()))
        .collect();
    let mut ring: Vec<[f64; 2]> = xs.iter().map(|&x| [x, -y(x)]).collect();
    ring.extend(xs.iter().rev().skip(1).take(n - 1).map(|&x| [x, y(x)]));
    extrude(&ring, [0.4, 0.0], span)
}

/// The folder the cases go in. The runner only accepts a Windows drive path (`C:/...`, which it
/// hands to WSL2 as `/mnt/c/...`), so on Linux the test makes that name resolve: `/mnt/c` and
/// `/C:` both link to `/` and the working directory is `/`, so `C:/tmp/x` is `/tmp/x` both to
/// this process and to the OpenFOAM programs the shim runs.
fn case_root() -> std::path::PathBuf {
    let leaf = format!("orion-real-msh18-{}", std::process::id());
    #[cfg(unix)]
    {
        for link in ["/mnt/c", "/C:"] {
            if std::fs::symlink_metadata(link).is_err() {
                std::os::unix::fs::symlink("/", link)
                    .unwrap_or_else(|e| panic!("cannot create {link} -> / for the test: {e}"));
            }
        }
        std::env::set_current_dir("/").unwrap();
        std::path::PathBuf::from(format!("C:/tmp/{leaf}"))
    }
    #[cfg(not(unix))]
    {
        std::env::temp_dir().join(leaf)
    }
}

fn install_wsl_shim() {
    #[cfg(unix)]
    {
        let dir = std::env::temp_dir().join(format!("orion-msh18-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let on_path = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).any(|d| d.join("wsl.exe").exists()))
            .unwrap_or(false);
        if on_path {
            return;
        }
        let shim = dir.join("wsl.exe");
        std::fs::write(
            &shim,
            "#!/bin/bash\nwhile [ $# -gt 0 ]; do case \"$1\" in -d) shift 2;; --exec|-e) shift; break;; *) break;; esac; done\nexec \"$@\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![dir];
        paths.extend(std::env::split_paths(&path));
        std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
    }
}

/// Meshes one geometry; returns (estimate, actual cells).
fn mesh_one(
    root: &Path,
    name: &str,
    surface: &TriangleMesh,
    patches: &PatchSet,
    installation: &OpenFoamInstallation,
    layers: bool,
) -> (f64, usize) {
    let domain = DomainBox {
        upstream_chords: 10.0,
        downstream_chords: 10.0,
        ..Default::default()
    };
    let mut settings: MeshSettings = default_settings(surface, patches);
    settings.stages.add_layers = layers;
    let bbox = surface.bounding_box();
    let (domain_min, domain_max) = domain_bounds(surface, &domain);
    let estimate = meshing::refinement_shells::estimate_cells(
        bbox.min.map(f64::from),
        bbox.max.map(f64::from),
        domain_min,
        domain_max,
        settings.base_cell_size.unwrap(),
        &meshing::refinement_shells::distance_levels(&settings),
    );
    // Upstream of the body, inside the domain, level with its centre.
    let material_point = [
        bbox.min[0] - 1.0,
        0.5 * (bbox.min[1] + bbox.max[1]),
        0.5 * (bbox.min[2] + bbox.max[2]),
    ];
    let case = root.join(name);
    write_case(
        &case,
        surface,
        LengthUnit::Metre,
        &domain,
        &[],
        patches,
        material_point,
        &settings,
    )
    .unwrap_or_else(|e| panic!("{name}: write_case: {e}"));
    let mut bridge = Wsl2Bridge::for_installation(installation);
    let stop = std::sync::atomic::AtomicBool::new(false);
    let started = std::time::Instant::now();
    let outcome = meshing::runner::run_mesh_sequence(&mut bridge, installation, &case, 1, &stop);
    assert!(
        outcome.stage_failed.is_none(),
        "{name}: {:?} {:?}\n{}",
        outcome.stage_failed,
        outcome.failure_cause,
        outcome.log_text
    );
    let actual = PolyTopology::load(&case).unwrap().n_cells();
    if std::env::var("ORION_REAL_MSH18_VERBOSE").is_ok() {
        let at = outcome
            .log_text
            .rfind("Cells per refinement level")
            .unwrap_or(0);
        println!(
            "{}",
            outcome.log_text[at..]
                .lines()
                .take(12)
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    println!(
        "{name}: base {:?}, levels {:?}, meshed in {:.0?}",
        settings.base_cell_size,
        settings
            .surface_levels
            .iter()
            .map(|l| (l.min, l.max))
            .collect::<Vec<_>>(),
        started.elapsed()
    );
    (estimate, actual)
}

#[test]
fn real_msh_18_estimated_cell_count_within_25_percent_of_actual_on_five_geometries() {
    if std::env::var("ORION_REAL_MSH18").as_deref() != Ok("1") {
        eprintln!("skipped: set ORION_REAL_MSH18=1 (needs OpenFOAM v2406)");
        return;
    }
    let layers = std::env::var("ORION_REAL_MSH18_LAYERS").as_deref() == Ok("1");
    let openfoam = std::env::var("ORION_REAL_MSH18_OPENFOAM")
        .unwrap_or_else(|_| "/usr/lib/openfoam/openfoam2406".to_string());
    let root = case_root();
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    install_wsl_shim();
    std::env::set_var("OMPI_ALLOW_RUN_AS_ROOT", "1");
    std::env::set_var("OMPI_ALLOW_RUN_AS_ROOT_CONFIRM", "1");
    let installation = OpenFoamInstallation::new("Ubuntu", openfoam, OpenFoamVersion::V2406);

    let geometries: Vec<(&str, (TriangleMesh, PatchSet))> = vec![
        ("cube", cube(1.0)),
        ("sphere", ellipsoid(0.5, 0.5, 0.5, 32, 16)),
        ("cylinder", cylinder(0.5, 0.25)),
        ("naca0012-wing", naca_wing(2.0)),
        ("elongated-body", ellipsoid(1.5, 0.5, 0.5, 32, 24)),
    ];
    let mut failures = Vec::new();
    println!(
        "{:<16}{:>12}{:>12}{:>9}",
        "geometry", "estimate", "actual", "error"
    );
    for (name, (surface, patches)) in &geometries {
        if let Ok(only) = std::env::var("ORION_REAL_MSH18_ONLY") {
            if only != *name {
                continue;
            }
        }
        let (estimate, actual) = mesh_one(&root, name, surface, patches, &installation, layers);
        let error = (estimate - actual as f64) / actual as f64;
        println!(
            "{name:<16}{:>12.0}{actual:>12}{:>8.1}%",
            estimate,
            100.0 * error
        );
        if !layers && error.abs() >= TOLERANCE {
            failures.push(format!(
                "{name}: estimate {estimate:.0} vs actual {actual} ({:+.1} %)",
                100.0 * error
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        failures.is_empty(),
        "estimate not within 25 percent: {failures:?}"
    );
}
