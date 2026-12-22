//! MON-01.2, MON-02.1, MON-02.2 and MON-21.1, opt-in (`ORION_REAL_MON=1`, Linux with OpenFOAM
//! v2406 at `/usr/lib/openfoam/openfoam2406`, about 5 to 15 minutes): the steady pitzDaily
//! tutorial, with no `residualControl`, is run for 10,000 iterations through ORION's own
//! `RunSession` (the `wsl.exe` route, with a shim on Linux). `writeInterval` is 1 so the solver
//! writes every iteration, and `purgeWrite` is 5 so disk use stays bounded.
//!
//! While it runs:
//! - the `wsl.exe` shim passes the solver's stdout through a small perl filter that stamps every
//!   `Time = N` line with the wall clock the moment it leaves the solver's pipe;
//! - a reader thread reads the newest time directory's fields with the post-processing field
//!   reader over and over, the way the GUI does while a run writes.
//!
//! - MON-01.2: the delay from a `Time =` line appearing in the log file to its residual sample
//!   being in the session (polled every 5 ms here; the GUI polls every 100 ms to 1 s,
//!   `live_repaint_interval`) is reported, and the worst case plus one second of GUI repaint
//!   wait must stay under 2 s while the median stays under 0.2 s. The same numbers tell whether
//!   OpenFOAM flushes stdout every iteration: bursts would show as large delays.
//! - MON-01.1: at every poll (5 ms) the panel's time and clock time (`LiveValues::from_log`)
//!   equal the last `Time =` and `ClockTime =` the log prints, found by plain text search.
//! - MON-02.2: all 10,000 iterations are in the session's samples, contiguous from 1.
//! - MON-02.1: the samples' initial residuals equal the log's own numbers (the opt-in
//!   `real_residual_log` test is run on the saved log; the path is printed).
//! - MON-21.1: the log has no `FOAM FATAL` or write error, every field read during the run
//!   either succeeded with finite values or said the file was incomplete or not yet there (never
//!   a panic or a wrong cell count), and the last five times are on disk.
//!
//! Run with `ORION_REAL_MON=1 cargo test --release -p run-control --test
//! real_mon_10000_iterations -- --nocapture`.

use post_processing::field_reader::{read_result_fields, FieldData};
use run_control::session::{RunSession, RunStatus};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

const OPENFOAM: &str = "/usr/lib/openfoam/openfoam2406";

/// `C:/tmp/<leaf>`, made to resolve on Linux (see `real_msh27_mixer_mrf`).
fn case_root(leaf: &str) -> PathBuf {
    #[cfg(unix)]
    {
        for link in ["/mnt/c", "/C:"] {
            if std::fs::symlink_metadata(link).is_err() {
                std::os::unix::fs::symlink("/", link).unwrap();
            }
        }
        std::env::set_current_dir("/").unwrap();
        PathBuf::from(format!("C:/tmp/{leaf}"))
    }
    #[cfg(not(unix))]
    {
        std::env::temp_dir().join(leaf)
    }
}

/// A `wsl.exe` on PATH that runs its command directly (Linux only).
fn install_wsl_shim() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("orion-wsl-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shim = dir.join("wsl.exe");
        std::fs::write(
            &shim,
            "#!/bin/bash\nwhile [ $# -gt 0 ]; do case \"$1\" in -d) shift 2;; --exec|-e) shift; \
             break;; *) break;; esac; done\n\
             if [ -n \"$ORION_STAMP_FILE\" ] && [[ \"$*\" == *simpleFoam* ]]; then\n\
             \"$@\" | perl -MTime::HiRes=time -e '$|=1; open(S, \">>\", $ENV{ORION_STAMP_FILE}); \
             select((select(S), $|=1)[0]); while (<STDIN>) { printf S \"%d %.6f\\n\", $1, time \
             if /^Time = (\\d+)\\s*$/; print; }'\n\
             exit ${PIPESTATUS[0]}\nfi\nexec \"$@\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![dir];
        paths.extend(std::env::split_paths(&path));
        std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
    }
}

fn openfoam(case: &Path, script: &str) {
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(". {OPENFOAM}/etc/bashrc && cd \"$1\" && {script}"))
        .arg("bash")
        .arg(case)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{script} failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The text of `system/fvSolution` without its `residualControl { ... }` block.
fn without_residual_control(text: &str) -> String {
    let start = text.find("residualControl").expect("tutorial has one");
    let open = start + text[start..].find('{').unwrap();
    let mut depth = 0;
    let mut end = open;
    for (i, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + i + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    format!("{}{}", &text[..start], &text[end..])
}

fn time_of(line: &str) -> Option<u32> {
    line.trim().strip_prefix("Time = ")?.trim().parse().ok()
}

/// The newest numeric time directory (other than `0`) under `case`, if any.
fn newest_time_dir(case: &Path) -> Option<PathBuf> {
    std::fs::read_dir(case)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let t = name.parse::<f64>().ok()?;
            (t > 0.0).then(|| (t, e.path()))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

#[derive(Default, Debug)]
struct ReadTally {
    ok: u64,
    incomplete: u64,
    vanished: u64,
    wrong: Vec<String>,
    messages: std::collections::BTreeSet<String>,
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

#[test]
fn real_mon_pitzdaily_10000_iterations_through_the_session() {
    if std::env::var("ORION_REAL_MON").as_deref() != Ok("1") {
        eprintln!("skipped: set ORION_REAL_MON=1 (needs OpenFOAM v2406)");
        return;
    }
    // ORION_MON_ITERATIONS shortens the run for a quick try; the check is the full 10,000.
    let n_iter: u32 = std::env::var("ORION_MON_ITERATIONS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10_000);
    let root = case_root(&format!("orion-real-mon-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let stamp_file = std::env::temp_dir().join(format!("orion-mon-stamps-{}", std::process::id()));
    let _ = std::fs::remove_file(&stamp_file);
    std::env::set_var("ORION_STAMP_FILE", &stamp_file);
    install_wsl_shim();
    let case = root.join("pitzDaily");
    let tutorial = format!("{OPENFOAM}/tutorials/incompressible/simpleFoam/pitzDaily");
    assert!(Command::new("cp")
        .arg("-r")
        .arg(&tutorial)
        .arg(&case)
        .status()
        .unwrap()
        .success());
    openfoam(&case, "blockMesh > /dev/null");
    let solution = case.join("system/fvSolution");
    let text = without_residual_control(&std::fs::read_to_string(&solution).unwrap());
    std::fs::write(&solution, text).unwrap();
    let control = case.join("system/controlDict");
    let mut text = std::fs::read_to_string(&control).unwrap();
    for (key, value) in [
        ("endTime", n_iter.to_string()),
        ("writeInterval", "1".to_string()),
        ("purgeWrite", "5".to_string()),
    ] {
        text = match run_control::sweep::set_top_level_entry(&text, key, &value) {
            Some(t) => t,
            None => text.replace("\n\n", &format!("\n\n{key} {value};\n")),
        };
    }
    std::fs::write(&control, &text).unwrap();
    assert!(text.contains("purgeWrite") && text.contains("writeInterval"));

    let installation = OpenFoamInstallation::new("Ubuntu", OPENFOAM, OpenFoamVersion::V2406);
    let mut session = RunSession::start(
        &installation,
        &case,
        Box::new(Wsl2Bridge::for_installation(&installation)),
        1,
    )
    .expect("simpleFoam starts");

    let stop = Arc::new(AtomicBool::new(false));
    // Field reader: the newest time directory, over and over.
    let tally: Arc<Mutex<ReadTally>> = Arc::default();
    let reader = {
        let (stop, tally, case) = (stop.clone(), tally.clone(), case.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Some(dir) = newest_time_dir(&case) else {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                };
                let outcome = read_result_fields(&dir);
                let mut t = tally.lock().unwrap();
                match outcome {
                    Ok(fields) => {
                        let p_ok = matches!(fields.fields.get("p"), Some(FieldData::Scalars(v))
                            if v.len() == 12_225 && v.iter().all(|x| x.is_finite()));
                        let u_ok = matches!(fields.fields.get("U"), Some(FieldData::Vectors(v))
                            if v.len() == 12_225 && v.iter().all(|c| c.iter().all(|x| x.is_finite())));
                        if p_ok && u_ok {
                            t.ok += 1;
                        } else {
                            t.wrong.push(format!("{}: p/U not whole", dir.display()));
                        }
                    }
                    Err(e) => {
                        if dir.exists() {
                            t.incomplete += 1;
                            if t.messages.len() < 5 {
                                let m = format!("{e:?}");
                                t.messages.insert(m.chars().take(160).collect());
                            }
                        } else {
                            t.vanished += 1;
                        }
                    }
                }
                drop(t);
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };

    // The run, polled as the GUI does but faster; stamp each new residual sample.
    let mut arrived: BTreeMap<u32, f64> = BTreeMap::new();
    let mut checked_values = 0u64;
    let mut differing_values: Vec<String> = Vec::new();
    let started = Instant::now();
    let deadline = started + Duration::from_secs(3 * 3600);
    while session.status == RunStatus::Running {
        assert!(Instant::now() < deadline, "the run took too long");
        session.poll();
        // MON-01.1: the panel's values are the last values the log prints.
        {
            let log = session.log_text();
            let live = run_control::live_panel::LiveValues::from_log(log);
            let last_time = log
                .rfind("\nTime = ")
                .map(|at| log[at + 8..].lines().next().unwrap().trim().to_string());
            let last_clock = log.rfind("ClockTime = ").and_then(|at| {
                log[at + 12..]
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
            });
            checked_values += 2;
            if live.time != last_time {
                differing_values.push(format!("time {:?} vs {last_time:?}", live.time));
            }
            if live.clock_time_s != last_clock {
                differing_values.push(format!("clock {:?} vs {last_clock:?}", live.clock_time_s));
            }
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64();
        let n = session.samples().len();
        if n > arrived.len() {
            for s in &session.samples()[arrived.len()..] {
                arrived.insert(s.iteration, now);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    // Let the reader see the end, then stop them.
    std::thread::sleep(Duration::from_millis(300));
    stop.store(true, Ordering::Relaxed);
    reader.join().unwrap();
    let wall = started.elapsed();
    let log = session.log_text().to_string();
    let saved = std::env::temp_dir().join("orion-mon-solver.log");
    std::fs::write(&saved, &log).unwrap();
    println!(
        "run ended {:?} after {:.1} s; solver log saved to {}",
        session.status,
        wall.as_secs_f64(),
        saved.display()
    );

    // MON-02.2: all points, contiguous.
    let samples = session.samples();
    let iterations: Vec<u32> = samples.iter().map(|s| s.iteration).collect();
    let missing: Vec<u32> = (1..=n_iter)
        .filter(|i| !iterations.contains(i))
        .take(10)
        .collect();
    println!(
        "{} samples, first {:?}, last {:?}, missing (first 10): {missing:?}",
        samples.len(),
        iterations.first(),
        iterations.last()
    );
    assert_eq!(samples.len() as u32, n_iter, "one sample per iteration");
    assert!(missing.is_empty());
    assert!(iterations.windows(2).all(|w| w[1] == w[0] + 1));
    // The log's own iteration count, by plain text search.
    let log_iterations = log.lines().filter(|l| time_of(l).is_some()).count();
    assert_eq!(log_iterations as u32, n_iter);

    // MON-01.1: no panel value differed from the log's last value, at any of the polls.
    println!(
        "MON-01.1: {checked_values} panel values compared with the log, {} differ",
        differing_values.len()
    );
    assert!(
        differing_values.is_empty(),
        "{:?}",
        &differing_values[..differing_values.len().min(5)]
    );
    assert!(checked_values > 1000);

    // MON-21.1: no solver write errors.
    assert!(!log.contains("FOAM FATAL"), "solver error in the log");
    assert!(!log.to_lowercase().contains("cannot open file for writing"));
    assert!(!log.to_lowercase().contains("write error"));
    let tally = tally.lock().unwrap();
    println!(
        "field reads: {} complete, {} said incomplete or not yet there, {} directory purged \
         mid-read, {} wrong",
        tally.ok,
        tally.incomplete,
        tally.vanished,
        tally.wrong.len()
    );
    println!("incomplete-read messages seen: {:?}", tally.messages);
    assert!(tally.wrong.is_empty(), "{:?}", tally.wrong);
    assert!(tally.ok > 100, "the reader should get many whole reads");
    for t in (n_iter - 4)..=n_iter {
        assert!(
            case.join(t.to_string()).join("p").is_file(),
            "time {t} on disk"
        );
    }

    // MON-01.2: delay from the log line appearing to the sample being in the session.
    let stamps = std::fs::read_to_string(&stamp_file).unwrap();
    let seen: BTreeMap<u32, f64> = stamps
        .lines()
        .filter_map(|l| {
            let (i, t) = l.split_once(' ')?;
            Some((i.parse().ok()?, t.parse().ok()?))
        })
        .collect();
    let mut delays: Vec<f64> = arrived
        .iter()
        .filter_map(|(i, got)| Some((got - seen.get(i)?).max(0.0)))
        .collect();
    println!("{} of {n_iter} log lines stamped", delays.len());
    assert!(delays.len() as u32 > n_iter * 9 / 10, "most lines stamped");
    delays.sort_by(f64::total_cmp);
    let (p50, p99, max) = (
        percentile(&delays, 0.5),
        percentile(&delays, 0.99),
        *delays.last().unwrap(),
    );
    println!(
        "MON-01.2 log line to session: median {:.1} ms, p99 {:.1} ms, max {:.1} ms",
        p50 * 1e3,
        p99 * 1e3,
        max * 1e3
    );
    assert!(p50 < 0.2, "median delay {p50} s");
    assert!(max + 1.0 < 2.0, "worst delay {max} s plus the repaint wait");
    let _ = std::fs::remove_dir_all(&root);
}
