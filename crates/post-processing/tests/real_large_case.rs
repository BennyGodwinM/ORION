//! PST-16 (opt-in, `ORION_LARGE_CELLS=<n>`): builds an n x n x n hexahedral case on disk (ASCII
//! polyMesh, `U` and `p` at one time, a wall patch around it), opens it with `load_case`, and
//! prints the open time and the process's peak memory (`VmHWM`). `ORION_LARGE_DIR=<dir>` keeps
//! the case between runs (it is built only when absent). `ORION_LARGE_TIMES=<n>` adds n more time
//! directories (200, 300, ...) holding hard links to `U`, `p` and three copies of `p` named `k`,
//! `epsilon` and `nut`, so the case is as big as a long run's: about 0.9 GB a time directory at
//! 15.6 million cells, 55 of them make a 50 GB case that takes no more disk.
use post_processing::case_loader::load_case;
use std::fmt::Write as _;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

const HEADER: &str =
    "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class X;\n    object Y;\n}\n";

fn writer(path: &Path) -> BufWriter<std::fs::File> {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    BufWriter::with_capacity(1 << 20, std::fs::File::create(path).unwrap())
}

fn build(dir: &Path, n: usize) {
    let np = n + 1;
    let pid = |i: usize, j: usize, k: usize| i + np * (j + np * k);
    let cid = |i: usize, j: usize, k: usize| i + n * (j + n * k);
    let mesh = dir.join("constant/polyMesh");
    let mut w = writer(&mesh.join("points"));
    write!(w, "{HEADER}{}\n(\n", np * np * np).unwrap();
    let h = 1.0 / n as f64;
    for k in 0..np {
        for j in 0..np {
            for i in 0..np {
                writeln!(w, "({} {} {})", i as f64 * h, j as f64 * h, k as f64 * h).unwrap();
            }
        }
    }
    writeln!(w, ")").unwrap();
    w.flush().unwrap();

    let mut faces = writer(&mesh.join("faces"));
    let mut owner = writer(&mesh.join("owner"));
    let mut neigh = writer(&mesh.join("neighbour"));
    let internal = 3 * n * n * (n - 1);
    let total = internal + 6 * n * n;
    write!(faces, "{HEADER}{total}\n(\n").unwrap();
    write!(owner, "{HEADER}{total}\n(\n").unwrap();
    write!(neigh, "{HEADER}{internal}\n(\n").unwrap();
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                let c = cid(i, j, k);
                if i + 1 < n {
                    let (a, b, cc, d) = (
                        pid(i + 1, j, k),
                        pid(i + 1, j + 1, k),
                        pid(i + 1, j + 1, k + 1),
                        pid(i + 1, j, k + 1),
                    );
                    writeln!(faces, "4({a} {b} {cc} {d})").unwrap();
                    writeln!(owner, "{c}").unwrap();
                    writeln!(neigh, "{}", cid(i + 1, j, k)).unwrap();
                }
                if j + 1 < n {
                    let (a, b, cc, d) = (
                        pid(i, j + 1, k),
                        pid(i, j + 1, k + 1),
                        pid(i + 1, j + 1, k + 1),
                        pid(i + 1, j + 1, k),
                    );
                    writeln!(faces, "4({a} {b} {cc} {d})").unwrap();
                    writeln!(owner, "{c}").unwrap();
                    writeln!(neigh, "{}", cid(i, j + 1, k)).unwrap();
                }
                if k + 1 < n {
                    let (a, b, cc, d) = (
                        pid(i, j, k + 1),
                        pid(i + 1, j, k + 1),
                        pid(i + 1, j + 1, k + 1),
                        pid(i, j + 1, k + 1),
                    );
                    writeln!(faces, "4({a} {b} {cc} {d})").unwrap();
                    writeln!(owner, "{c}").unwrap();
                    writeln!(neigh, "{}", cid(i, j, k + 1)).unwrap();
                }
            }
        }
    }
    // Boundary faces: x- , x+, y-, y+, z-, z+ (one wall patch).
    for k in 0..n {
        for j in 0..n {
            let (a, b, cc, d) = (
                pid(0, j, k),
                pid(0, j, k + 1),
                pid(0, j + 1, k + 1),
                pid(0, j + 1, k),
            );
            writeln!(faces, "4({a} {b} {cc} {d})").unwrap();
            writeln!(owner, "{}", cid(0, j, k)).unwrap();
            let (a, b, cc, d) = (
                pid(n, j, k),
                pid(n, j + 1, k),
                pid(n, j + 1, k + 1),
                pid(n, j, k + 1),
            );
            writeln!(faces, "4({a} {b} {cc} {d})").unwrap();
            writeln!(owner, "{}", cid(n - 1, j, k)).unwrap();
        }
    }
    for k in 0..n {
        for i in 0..n {
            let (a, b, cc, d) = (
                pid(i, 0, k),
                pid(i + 1, 0, k),
                pid(i + 1, 0, k + 1),
                pid(i, 0, k + 1),
            );
            writeln!(faces, "4({a} {b} {cc} {d})").unwrap();
            writeln!(owner, "{}", cid(i, 0, k)).unwrap();
            let (a, b, cc, d) = (
                pid(i, n, k),
                pid(i, n, k + 1),
                pid(i + 1, n, k + 1),
                pid(i + 1, n, k),
            );
            writeln!(faces, "4({a} {b} {cc} {d})").unwrap();
            writeln!(owner, "{}", cid(i, n - 1, k)).unwrap();
        }
    }
    for j in 0..n {
        for i in 0..n {
            let (a, b, cc, d) = (
                pid(i, j, 0),
                pid(i, j + 1, 0),
                pid(i + 1, j + 1, 0),
                pid(i + 1, j, 0),
            );
            writeln!(faces, "4({a} {b} {cc} {d})").unwrap();
            writeln!(owner, "{}", cid(i, j, 0)).unwrap();
            let (a, b, cc, d) = (
                pid(i, j, n),
                pid(i + 1, j, n),
                pid(i + 1, j + 1, n),
                pid(i, j + 1, n),
            );
            writeln!(faces, "4({a} {b} {cc} {d})").unwrap();
            writeln!(owner, "{}", cid(i, j, n - 1)).unwrap();
        }
    }
    for f in [&mut faces, &mut owner, &mut neigh] {
        writeln!(f, ")").unwrap();
        f.flush().unwrap();
    }
    let mut b = String::new();
    write!(
        b,
        "{HEADER}1\n(\n    walls\n    {{\n        type wall;\n        nFaces {};\n        startFace {internal};\n    }}\n)\n",
        6 * n * n
    )
    .unwrap();
    std::fs::write(mesh.join("boundary"), b).unwrap();

    let cells = n * n * n;
    let mut p = writer(&dir.join("100/p"));
    write!(
        p,
        "{HEADER}dimensions [0 2 -2 0 0 0 0];\ninternalField nonuniform List<scalar>\n{cells}\n(\n"
    )
    .unwrap();
    let mut u = writer(&dir.join("100/U"));
    write!(
        u,
        "{HEADER}dimensions [0 1 -1 0 0 0 0];\ninternalField nonuniform List<vector>\n{cells}\n(\n"
    )
    .unwrap();
    for c in 0..cells {
        writeln!(p, "{}", (c % 1000) as f64 * 0.01).unwrap();
        writeln!(
            u,
            "({} {} 0)",
            (c % 97) as f64 * 0.1,
            (c % 13) as f64 * 0.01
        )
        .unwrap();
    }
    for f in [&mut p, &mut u] {
        writeln!(
            f,
            ")\n;\nboundaryField\n{{\n    walls\n    {{\n        type zeroGradient;\n    }}\n}}"
        )
        .unwrap();
        f.flush().unwrap();
    }
    // A kinematic viscosity, as a real case has: the wall y+ then needs the wall fields too.
    std::fs::write(
        dir.join("constant/transportProperties"),
        format!("{HEADER}transportModel Newtonian;\nnu 1e-05;\n"),
    )
    .unwrap();
    let sys = dir.join("system");
    std::fs::create_dir_all(&sys).unwrap();
    std::fs::write(
        sys.join("controlDict"),
        format!("{HEADER}application simpleFoam;\n"),
    )
    .unwrap();
}

/// The process's resident memory now (`VmRSS`), MB.
fn vm_rss_mb() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f64>().ok())
        .map_or(f64::NAN, |kb| kb / 1024.0)
}

fn vm_hwm_mb() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f64>().ok())
        .map_or(f64::NAN, |kb| kb / 1024.0)
}

/// Hard-links the time directory `100` into `times` more (`200`, `300`, ...), with `k`, `epsilon`
/// and `nut` linked to `p`: the case grows by the files' sizes (`apparent_size_gb`) with no
/// extra disk. A directory that exists already is left as it is.
fn add_linked_times(dir: &Path, times: u32) {
    let first = dir.join("100");
    for extra in ["k", "epsilon", "nut"] {
        let _ = std::fs::hard_link(first.join("p"), first.join(extra));
    }
    for t in 2..2 + times {
        let target = dir.join((t * 100).to_string());
        if target.exists() {
            continue;
        }
        std::fs::create_dir_all(&target).unwrap();
        for name in ["U", "p", "k", "epsilon", "nut"] {
            std::fs::hard_link(first.join(name), target.join(name)).unwrap();
        }
    }
    let mut bytes = 0u64;
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        if entry.path().is_dir() {
            for file in std::fs::read_dir(entry.path()).unwrap().flatten() {
                bytes += file.metadata().map_or(0, |m| m.len());
            }
        }
    }
    eprintln!(
        "the case's time directories hold {:.1} GB (hard links counted each time)",
        bytes as f64 / 1e9
    );
}

#[test]
#[ignore = "needs ORION_LARGE_CELLS (cube edge length); builds a case on disk"]
fn open_a_large_generated_case() {
    let n: usize = std::env::var("ORION_LARGE_CELLS")
        .expect("set ORION_LARGE_CELLS")
        .parse()
        .unwrap();
    let dir = std::env::var("ORION_LARGE_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join(format!("orion-large-case-{n}")));
    if !dir.join("100/U").exists() {
        let started = std::time::Instant::now();
        build(&dir, n);
        eprintln!(
            "built {} cells in {:.1} s",
            n * n * n,
            started.elapsed().as_secs_f64()
        );
    }
    if let Some(times) = std::env::var("ORION_LARGE_TIMES")
        .ok()
        .and_then(|t| t.parse::<u32>().ok())
    {
        add_linked_times(&dir, times);
    }
    let before = vm_hwm_mb();
    let started = std::time::Instant::now();
    let loaded = load_case(&dir, &AtomicBool::new(false)).expect("the case opens");
    eprintln!(
        "opened {} cells in {:.2} s; peak memory {:.0} MB, resident now {:.0} MB (before {:.0} MB)",
        loaded.poly_mesh.cell_centers.len(),
        started.elapsed().as_secs_f64(),
        vm_hwm_mb(),
        vm_rss_mb(),
        before
    );
    // PST-16: the cell fields are computed when selected, not at the open.
    for field in [
        post_processing::derived_fields::CellField::Vorticity,
        post_processing::derived_fields::CellField::QCriterion,
    ] {
        let started = std::time::Instant::now();
        let values = post_processing::derived_fields::compute_cell_field(
            &loaded.poly_mesh,
            &loaded.fields,
            None,
            field,
            &AtomicBool::new(false),
        )
        .expect("the field computes");
        eprintln!(
            "{field:?}: {} values in {:.2} s; peak memory {:.0} MB, resident now {:.0} MB",
            values.len(),
            started.elapsed().as_secs_f64(),
            vm_hwm_mb(),
            vm_rss_mb()
        );
    }
}

/// PST-16 on a solved case (opt-in, `ORION_PST16_CASE=<case>`): a real OpenFOAM result of 50 GB
/// or more opens in less than 30 seconds and uses less than 4 GB.
#[test]
#[ignore = "needs ORION_PST16_CASE (a solved case of 50 GB or more)"]
fn test_pst_16_a_real_50_gb_case_opens_within_the_limits() {
    let dir =
        std::path::PathBuf::from(std::env::var("ORION_PST16_CASE").expect("set ORION_PST16_CASE"));
    let bytes = size_of(&dir);
    assert!(bytes >= 50_000_000_000, "the case holds only {bytes} bytes");
    let before = vm_hwm_mb();
    let started = std::time::Instant::now();
    let loaded = load_case(&dir, &AtomicBool::new(false)).expect("the case opens");
    let took = started.elapsed();
    let peak = vm_hwm_mb();
    eprintln!(
        "{:.1} GB, {} cells: opened in {:.2} s; peak memory {peak:.0} MB (before {before:.0} MB)",
        bytes as f64 / 1e9,
        loaded.poly_mesh.cell_centers.len(),
        took.as_secs_f64()
    );
    assert!(took.as_secs_f64() < 30.0, "the open took {took:?}");
    assert!(peak < 4096.0, "peak memory {peak:.0} MB");
}

/// The bytes of every file under `dir`.
fn size_of(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => size_of(&e.path()),
            _ => e.metadata().map_or(0, |m| m.len()),
        })
        .sum()
}
