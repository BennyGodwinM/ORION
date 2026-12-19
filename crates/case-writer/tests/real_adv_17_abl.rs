//! ADV-17 on the real solver: ORION writes a 2D flat-terrain case with the atmospheric
//! boundary layer inlet (`abl::write_abl_case`), OpenFOAM v2406 runs `blockMesh`, `simpleFoam`
//! (k-epsilon, rough-wall ground) and `writeCellCentres`, and
//! (a) the inlet velocity at 10 heights from 2 m to 400 m follows the log law within 1 percent
//!     (the ADV-17 pass criterion), and
//! (b) for information, the profile half-way down the domain after the solve is printed against
//!     the log law (horizontal homogeneity, not part of ADV-17).
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_17_abl -- --ignored --nocapture`.

use case_writer::abl::{write_abl_case, AblCaseSpec};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str, args: &[&str]) {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout);
    let tail: String = text
        .chars()
        .rev()
        .take(3000)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    assert!(
        out.status.success(),
        "{program} failed:\n{tail}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The vectors of a `nonuniform List<vector>` starting in `text`.
fn vectors(text: &str) -> Vec<[f64; 3]> {
    let start = text.find("List<vector>").expect("nonuniform list");
    let body = &text[start..];
    let open = body.find("\n(").unwrap() + 2;
    let mut out = Vec::new();
    for line in body[open..].lines() {
        let t = line.trim();
        if t == ")" {
            break;
        }
        if let Some(inner) = t.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            let v: Vec<f64> = inner
                .split_whitespace()
                .map(|x| x.parse().unwrap())
                .collect();
            out.push([v[0], v[1], v[2]]);
        }
    }
    out
}

/// The internal field and the `inlet` patch values of a written vector field.
fn internal_and_inlet(path: &Path) -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let internal = vectors(&text[text.find("internalField").unwrap()..]);
    let b = text.find("boundaryField").unwrap();
    let inlet = &text[b + text[b..].find("inlet").unwrap()..];
    let value = inlet.find("value").unwrap();
    (internal, vectors(&inlet[value..]))
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_17_inlet_profile_follows_the_log_law_at_10_heights() {
    let spec = AblCaseSpec::default();
    let abl = spec.abl;
    let dir = std::env::temp_dir().join(format!("orion-adv17-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_abl_case(&dir, &spec).expect("case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "simpleFoam", &[]);
    run(
        &dir,
        "postProcess",
        &["-func", "writeCellCentres", "-latestTime"],
    );
    let last = dir.join(spec.iterations.to_string());
    let (u, u_in) = internal_and_inlet(&last.join("U"));
    let (c, c_in) = internal_and_inlet(&last.join("C"));
    assert_eq!(u_in.len(), spec.cells_z);
    assert_eq!(c_in.len(), spec.cells_z);

    // (a) 10 inlet faces spread over the height range 2..400 m.
    let targets = [2.0, 5.0, 10.0, 20.0, 40.0, 70.0, 100.0, 150.0, 250.0, 400.0];
    let mut worst = 0.0_f64;
    for zt in targets {
        let i = (0..c_in.len())
            .min_by(|&a, &b| (c_in[a][2] - zt).abs().total_cmp(&(c_in[b][2] - zt).abs()))
            .unwrap();
        let z = c_in[i][2];
        let law = abl.velocity(z);
        let err = (u_in[i][0] - law) / law * 100.0;
        worst = worst.max(err.abs());
        println!(
            "ADV-17 inlet z {z:8.3} m: U {:.4} m/s, log law {law:.4} m/s, {err:+.4} percent",
            u_in[i][0]
        );
    }
    assert!(
        worst < 1.0,
        "ADV-17: worst inlet difference {worst:.4} percent"
    );

    // (b) mid-domain column, for information.
    let xm = spec.length_m / 2.0;
    let dx = spec.length_m / spec.cells_x as f64;
    let mut column: Vec<(f64, f64)> = c
        .iter()
        .zip(&u)
        .filter(|(p, _)| (p[0] - xm).abs() < 0.51 * dx)
        .map(|(p, v)| (p[2], v[0]))
        .collect();
    column.sort_by(|a, b| a.0.total_cmp(&b.0));
    for zt in [5.0, 20.0, 100.0, 400.0] {
        let (z, v) = *column
            .iter()
            .min_by(|a, b| (a.0 - zt).abs().total_cmp(&(b.0 - zt).abs()))
            .unwrap();
        println!(
            "ADV-17 x {xm} m after {} iterations, z {z:8.3} m: U {v:.4}, log law {:.4} ({:+.2} percent)",
            spec.iterations,
            abl.velocity(z),
            (v - abl.velocity(z)) / abl.velocity(z) * 100.0
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}
