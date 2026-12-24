//! VER-01 against the real solvers (OpenFOAM v2406): ten tutorial cases, each run twice, and the
//! two runs compared.
//!
//! - The application run: `orion import-case` (PRJ-06) makes a project from the case, then
//!   `orion run-script --headless` runs the project's case folder through ORION's own meshing,
//!   pre-run check and `RunSession` (the one the Run screen uses).
//! - The manual run: a second copy, `blockMesh` and the tutorial's own solver, typed in a shell
//!   that sourced the bashrc.
//!
//! Both copies are prepared identically (the utilities of the tutorial's Allrun that ORION has
//! no step for, the end-time cut, the added forceCoeffs). Serial only. For every field the
//! initial residual, final residual and iteration count of its last solve in the last time step
//! must agree, and Cd, Cl and Cm where forces are written. See
//! `docs/verification/ver-01-tutorials.md`.
//!
//! Opt-in, about 15 minutes:
//! `ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc cargo test -p app --test
//! real_ver_01_tutorials -- --nocapture`. `ORION_VER01_ONLY=cavity,damBreak` runs some cases.
//! On Linux the test puts its own `wsl.exe` shim on the PATH of the processes it starts.
//! Debug builds only (`--app-state`).
#![cfg(debug_assertions)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

/// Relative difference allowed between the two runs. Serial runs of the same files by the same
/// binaries repeat exactly, and the log prints residuals to 6 significant figures, so any
/// difference beyond this is a difference in what was run.
const TOLERANCE: f64 = 1e-6;

struct Forces {
    patch: &'static str,
    /// `rhoInf` for an incompressible solver, `rho` for a compressible one.
    rho: &'static str,
    rho_inf: f64,
    speed: f64,
}

struct Case {
    name: &'static str,
    /// Under `$FOAM_TUTORIALS`.
    tutorial: &'static str,
    /// The solver the tutorial's controlDict names.
    solver: &'static str,
    /// Allrun utilities ORION has no step for, run in the case folder on both copies.
    prepare: &'static str,
    /// The case still has no mesh after `prepare`: ORION meshes it, and the manual run does too.
    block_mesh: bool,
    end_time: Option<&'static str>,
    forces: Option<Forces>,
}

const CASES: [Case; 10] = [
    Case {
        name: "cavity",
        tutorial: "incompressible/icoFoam/cavity/cavity",
        solver: "icoFoam",
        prepare: "",
        block_mesh: true,
        end_time: None,
        forces: None,
    },
    Case {
        name: "pitzDaily",
        tutorial: "incompressible/simpleFoam/pitzDaily",
        solver: "simpleFoam",
        prepare: "",
        block_mesh: true,
        end_time: None,
        forces: None,
    },
    Case {
        name: "airFoil2D",
        tutorial: "incompressible/simpleFoam/airFoil2D",
        solver: "simpleFoam",
        prepare: "cp -r constant/polyMesh.orig constant/polyMesh",
        block_mesh: false,
        end_time: None,
        forces: Some(Forces {
            patch: "walls",
            rho: "rhoInf",
            rho_inf: 1.0,
            speed: 26.0,
        }),
    },
    Case {
        name: "aerofoilNACA0012",
        tutorial: "compressible/rhoSimpleFoam/aerofoilNACA0012",
        solver: "rhoSimpleFoam",
        prepare: "mkdir -p constant/geometry && \
                  cp \"$FOAM_TUTORIALS/resources/geometry/NACA0012.obj.gz\" constant/geometry/ && \
                  cp -r 0.orig 0 && blockMesh && transformPoints -scale '(1 0 1)' && \
                  extrudeMesh && topoSet",
        block_mesh: false,
        end_time: None,
        forces: Some(Forces {
            patch: "aerofoil",
            rho: "rho",
            rho_inf: 1.0,
            speed: 250.0,
        }),
    },
    Case {
        name: "pimplePitzDaily",
        tutorial: "incompressible/pimpleFoam/RAS/pitzDaily",
        solver: "pimpleFoam",
        prepare: "",
        block_mesh: true,
        end_time: Some("0.05"),
        forces: None,
    },
    Case {
        name: "forwardStep",
        tutorial: "compressible/rhoCentralFoam/forwardStep",
        solver: "rhoCentralFoam",
        prepare: "",
        block_mesh: true,
        end_time: Some("1"),
        forces: Some(Forces {
            patch: "obstacle",
            rho: "rho",
            rho_inf: 1.0,
            speed: 3.0,
        }),
    },
    Case {
        name: "damBreak",
        tutorial: "multiphase/interFoam/laminar/damBreak/damBreak",
        solver: "interFoam",
        prepare: "cp -r 0.orig 0 && blockMesh && setFields",
        block_mesh: false,
        end_time: Some("0.5"),
        forces: None,
    },
    Case {
        name: "buoyantCavity",
        tutorial: "heatTransfer/buoyantSimpleFoam/buoyantCavity",
        solver: "buoyantSimpleFoam",
        prepare: "",
        block_mesh: true,
        end_time: None,
        forces: None,
    },
    Case {
        name: "hotRoom",
        tutorial: "heatTransfer/buoyantBoussinesqSimpleFoam/hotRoom",
        solver: "buoyantBoussinesqSimpleFoam",
        prepare: "cp -r 0.orig 0 && blockMesh && setFields",
        block_mesh: false,
        end_time: None,
        forces: None,
    },
    Case {
        name: "scalarTransport",
        tutorial: "basic/scalarTransportFoam/pitzDaily",
        solver: "scalarTransportFoam",
        prepare: "",
        block_mesh: true,
        end_time: None,
        forces: None,
    },
];

/// Runs `script` (after sourcing the bashrc) with `args` as `$1`…, never interpolated.
fn foam(bashrc: &str, path: &str, script: &str, args: &[&str]) -> Output {
    let script = format!(
        "env_file=\"$1\"; shift; args=(\"$@\"); set --; . \"$env_file\" >/dev/null 2>&1; \
         set -- \"${{args[@]}}\"; {script}"
    );
    let mut cmd = Command::new("wsl.exe");
    cmd.env("PATH", path)
        .args(["-d", "Ubuntu", "--exec", "bash", "-c", &script, "ver01"])
        .arg(bashrc)
        .args(args);
    cmd.output().expect("wsl.exe runs")
}

fn check(output: &Output, what: &str) -> Result<(), String> {
    if output.status.success() {
        return Ok(());
    }
    let text = |b: &[u8]| {
        let s = String::from_utf8_lossy(b);
        let lines: Vec<&str> = s.lines().collect();
        lines[lines.len().saturating_sub(15)..].join("\n")
    };
    Err(format!(
        "{what} failed ({}):\n{}\n{}",
        output.status,
        text(&output.stdout),
        text(&output.stderr)
    ))
}

/// The PATH for the processes of this test: on Linux, with a `wsl.exe` that execs its arguments.
fn path_with_shim(root: &Path) -> String {
    let path = std::env::var("PATH").unwrap_or_default();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let shim = bin.join("wsl.exe");
        std::fs::write(
            &shim,
            "#!/bin/sh\nif [ \"$1\" = --list ]; then\n  printf '  NAME STATE VERSION\\n* Ubuntu \
             Running 2\\n'; exit 0\nfi\nwhile [ \"$1\" != --exec ]; do shift; done\nshift\nexec \
             \"$@\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        // `Command` looks the program up on the PATH it is given.
        format!("{}:{path}", bin.to_string_lossy())
    }
    #[cfg(not(unix))]
    {
        let _ = root;
        path
    }
}

/// A fresh, prepared copy of the case's tutorial at `dir`.
fn prepare(case: &Case, bashrc: &str, path: &str, dir: &Path) -> Result<(), String> {
    let wsl = wsl2_bridge::windows_to_wsl_path(dir).map_err(|e| e.to_string())?;
    let script = format!(
        "cp -r \"$FOAM_TUTORIALS/$1\" \"$2\" && cd \"$2\" && {{ {}; }} > log.prepare 2>&1",
        if case.prepare.is_empty() {
            "true"
        } else {
            case.prepare
        }
    );
    check(
        &foam(bashrc, path, &script, &[case.tutorial, &wsl]),
        "preparing the tutorial",
    )?;
    let control = dir.join("system/controlDict");
    let mut text = std::fs::read_to_string(&control).map_err(|e| e.to_string())?;
    if let Some(end) = case.end_time {
        text = run_control::sweep::set_top_level_entry(&text, "endTime", end)
            .ok_or("controlDict has no endTime")?;
    }
    if let Some(f) = &case.forces {
        // A second `functions` dictionary is merged with the tutorial's own.
        text.push_str(&format!(
            "\nfunctions\n{{\n    ver01Forces\n    {{\n        type forceCoeffs;\n        \
             libs (forces);\n        writeControl timeStep;\n        writeInterval 1;\n        \
             patches ({});\n        rho {};\n        rhoInf {};\n        CofR (0.25 0 0);\n        \
             liftDir (0 1 0);\n        dragDir (1 0 0);\n        pitchAxis (0 0 1);\n        \
             magUInf {};\n        lRef 1;\n        Aref 1;\n    }}\n}}\n",
            f.patch, f.rho, f.rho_inf, f.speed
        ));
    }
    std::fs::write(control, text).map_err(|e| e.to_string())
}

/// The hand run: blockMesh when the case has no mesh yet, then its own solver.
fn manual_run(case: &Case, bashrc: &str, path: &str, dir: &Path) -> Result<String, String> {
    let wsl = wsl2_bridge::windows_to_wsl_path(dir).map_err(|e| e.to_string())?;
    let mesh = if case.block_mesh {
        "blockMesh > log.blockMesh 2>&1 && "
    } else {
        ""
    };
    // `restore0Dir` of the tutorial's Allrun.
    let script =
        format!("cd \"$1\" && {{ [ -d 0 ] || cp -r 0.orig 0; }} && {mesh}\"$2\" > log.manual 2>&1");
    check(
        &foam(bashrc, path, &script, &[&wsl, case.solver]),
        "the manual run",
    )?;
    std::fs::read_to_string(dir.join("log.manual")).map_err(|e| e.to_string())
}

/// `import-case` then `run-script --headless`; returns the run's case folder and solver log.
fn application_run(path: &str, source: &Path, work: &Path) -> Result<(PathBuf, String), String> {
    let orion = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_orion"))
            .current_dir(work)
            .env("PATH", path)
            .args(args)
            .output()
            .expect("orion runs")
    };
    let source = source.to_string_lossy();
    check(
        &orion(&["import-case", &source, "--into", ".", "--name", "Ver01"]),
        "orion import-case",
    )?;
    std::fs::write(
        work.join("sweep.toml"),
        "project = \"Ver01.orion.json\"\nbase_case = \"Ver01.case\"\nconcurrency = 1\n\n\
         [[combinations]]\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(work.join("app-state.json"), "{}").map_err(|e| e.to_string())?;
    let out = orion(&[
        "run-script",
        "sweep.toml",
        "--headless",
        "--openfoam",
        "Ubuntu:v2406",
        "--app-state",
        "app-state.json",
    ]);
    check(&out, "orion run-script")?;
    let variant = work.join("sweep-variants/case-0001");
    let log = std::fs::read_to_string(variant.join("run.log")).map_err(|e| e.to_string())?;
    Ok((variant, log))
}

/// The last time step's `Time = ` value and, per field, `[initial residual, final residual,
/// iterations]` of the field's last solve in it.
fn last_step(log: &str) -> (String, BTreeMap<String, [f64; 3]>) {
    let mut time = String::new();
    let mut fields = BTreeMap::new();
    for line in log.lines() {
        if let Some(t) = line.strip_prefix("Time = ") {
            time = t.trim().to_string();
            fields.clear();
        }
        let Some((_, rest)) = line.split_once("Solving for ") else {
            continue;
        };
        let mut parts = rest.split(", ");
        let field = parts.next().unwrap_or_default().to_string();
        let values: Vec<f64> = parts
            .filter_map(|p| p.rsplit(' ').next()?.parse().ok())
            .collect();
        if let [initial, last, iterations] = values[..] {
            fields.insert(field, [initial, last, iterations]);
        }
    }
    (time, fields)
}

/// `Cd`, `Cl` and `CmPitch` of the last row of the added forceCoeffs.
fn last_coefficients(dir: &Path) -> Result<Vec<(String, f64)>, String> {
    let post = dir.join("postProcessing/ver01Forces");
    let file = std::fs::read_dir(&post)
        .map_err(|e| format!("no force coefficients ({e})"))?
        .flatten()
        .map(|e| e.path().join("coefficient.dat"))
        .find(|p| p.is_file())
        .ok_or("no coefficient.dat")?;
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let header = text
        .lines()
        .find(|l| l.starts_with('#') && l.split_whitespace().any(|w| w == "Time"))
        .ok_or("coefficient.dat has no header")?;
    let names: Vec<&str> = header.split_whitespace().skip(1).collect();
    let row: Vec<&str> = text
        .lines()
        .rfind(|l| !l.starts_with('#') && !l.trim().is_empty())
        .ok_or("coefficient.dat has no rows")?
        .split_whitespace()
        .collect();
    ["Cd", "Cl", "CmPitch"]
        .iter()
        .map(|want| {
            let at = names.iter().position(|n| n == want);
            at.and_then(|i| row.get(i)?.parse().ok())
                .map(|v| (want.to_string(), v))
                .ok_or_else(|| format!("coefficient.dat has no {want}"))
        })
        .collect()
}

fn relative(a: f64, b: f64) -> f64 {
    if a == b {
        0.0
    } else {
        (a - b).abs() / a.abs().max(b.abs())
    }
}

/// Runs one case both ways; `Ok` is the report rows, `Err` why the case does not meet VER-01.
fn compare(case: &Case, bashrc: &str, root: &Path) -> Result<Vec<String>, String> {
    let dir = root.join(case.name);
    let work = dir.join("app");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let path = path_with_shim(root);
    let (source, hand) = (dir.join("source"), dir.join("manual"));
    prepare(case, bashrc, &path, &source)?;
    prepare(case, bashrc, &path, &hand)?;

    let started = Instant::now();
    let manual_log = manual_run(case, bashrc, &path, &hand)?;
    let manual_seconds = started.elapsed().as_secs();
    let started = Instant::now();
    let (app_dir, app_log) = application_run(&path, &source, &work)?;
    let app_seconds = started.elapsed().as_secs();

    let exec = app_log
        .lines()
        .find(|l| l.starts_with("Exec "))
        .unwrap_or("");
    if !exec.contains(case.solver) {
        return Err(format!(
            "the application ran '{exec}', not the case's solver {}",
            case.solver
        ));
    }
    let (app_time, app) = last_step(&app_log);
    let (hand_time, hand_fields) = last_step(&manual_log);
    if hand_fields.is_empty() {
        return Err("no residuals in the manual log".to_string());
    }
    if app_time != hand_time {
        return Err(format!(
            "the application stopped at time {app_time}, the manual run at {hand_time}"
        ));
    }
    if !app.keys().eq(hand_fields.keys()) {
        return Err(format!(
            "solved fields differ: {:?} and {:?}",
            app.keys(),
            hand_fields.keys()
        ));
    }
    let mut rows = vec![format!(
        "{}: {} to time {hand_time}, application {app_seconds} s, manual {manual_seconds} s",
        case.name, case.solver
    )];
    let mut differences = Vec::new();
    let mut add = |quantity: String, a: f64, m: f64| {
        let d = relative(a, m);
        rows.push(format!(
            "| {} | {quantity} | {a:e} | {m:e} | {d:.1e} |",
            case.name
        ));
        if d.is_nan() || d > TOLERANCE {
            differences.push(format!("{quantity}: application {a:e}, manual {m:e}"));
        }
    };
    for (field, a) in &app {
        let m = &hand_fields[field];
        for (i, what) in ["initial residual", "final residual", "iterations"]
            .iter()
            .enumerate()
        {
            add(format!("{field} {what}"), a[i], m[i]);
        }
    }
    if case.forces.is_some() {
        let (a, m) = (last_coefficients(&app_dir)?, last_coefficients(&hand)?);
        for ((name, a), (_, m)) in a.into_iter().zip(m) {
            add(name, a, m);
        }
    }
    if differences.is_empty() {
        Ok(rows)
    } else {
        Err(differences.join("; "))
    }
}

#[test]
fn test_ver_01_ten_tutorials_equal_their_manual_runs() {
    let Ok(bashrc) = std::env::var("ORION_OPENFOAM_BASHRC") else {
        eprintln!("skipped: set ORION_OPENFOAM_BASHRC to run the real VER-01 comparison");
        return;
    };
    let only = std::env::var("ORION_VER01_ONLY").ok();
    let root = std::env::temp_dir().join(format!("orion-ver01-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut failures = Vec::new();
    for case in CASES.iter().filter(|c| {
        only.as_deref()
            .is_none_or(|names| names.split(',').any(|n| n == c.name))
    }) {
        match compare(case, &bashrc, &root) {
            Ok(rows) => rows.iter().for_each(|r| eprintln!("{r}")),
            Err(why) => {
                eprintln!("{}: DIFFERS: {why}", case.name);
                failures.push(format!("{}: {why}", case.name));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} case(s) differ from the manual run (files under the temp folder orion-ver01-*):\n{}",
        failures.len(),
        failures.join("\n")
    );
    let _ = std::fs::remove_dir_all(&root);
}
