//! PST-14, opt-in: the report sections for a real solver run (`ORION_REAL_CASE=<case dir>` with
//! its solver output in `<case>/log`): the sampled last iteration's pressure residual equals the
//! last `Solving for p, Initial residual` in the log (found by plain text search), and the mesh
//! cell count equals the owner file's note.
//! Run with `ORION_REAL_CASE=<case> cargo test -p run-control --test real_report_sections -- --ignored --nocapture`.

use run_control::history::{RunRecord, RunSource, RunStatusRecord, RunSummary};

#[test]
#[ignore = "needs a real run (ORION_REAL_CASE)"]
fn real_run_sections_match_the_log_and_mesh() {
    let case =
        std::path::PathBuf::from(std::env::var("ORION_REAL_CASE").expect("set ORION_REAL_CASE"));
    let log = case.join("log");
    let text = std::fs::read_to_string(&log).unwrap();
    let record = RunRecord {
        id: "run-1".into(),
        started_at: "2026-12-17T08:00:00Z".into(),
        status: RunStatusRecord::Converged,
        source: RunSource::Interactive,
        log_path: Some(log),
        locked: false,
        case_dir: Some(case.clone()),
        final_iteration: None,
        solver_process: None,
        summary: RunSummary {
            solver: Some("simpleFoam".into()),
            ..RunSummary::default()
        },
        inputs: None,
    };
    let sections = run_control::report_sections::sections_text(&case, Some(&record), 0);
    println!("{sections}");
    let last_p = text
        .lines()
        .rfind(|l| l.contains("Solving for p,"))
        .and_then(|l| l.split("Initial residual = ").nth(1))
        .and_then(|r| r.split(',').next())
        .and_then(|v| v.trim().parse::<f64>().ok())
        .expect("p residual in the log");
    let last_line = sections
        .lines()
        .rev()
        .find(|l| l.starts_with("    ") && l.contains("p "))
        .expect("a sampled iteration");
    let shown: f64 = last_line
        .split("p ")
        .nth(1)
        .unwrap()
        .split(',')
        .next()
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(
        (shown - last_p).abs() <= 0.006 * last_p,
        "{shown} vs {last_p}"
    );
    let owner = std::fs::read_to_string(case.join("constant/polyMesh/owner")).unwrap();
    let cells = owner
        .split("nCells:")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    let cells: String = cells.chars().take_while(|c| c.is_ascii_digit()).collect();
    assert!(sections.contains(&format!("  cells: {cells}")));
    std::fs::write(
        "/tmp/real-report.pdf",
        post_processing::pdf::text_pdf("ORION report: real", &sections),
    )
    .unwrap();
}
