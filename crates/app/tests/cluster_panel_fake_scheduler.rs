//! RUN-14: the Run screen's cluster section drives a whole run, start to copy back, and Cancel
//! stops the job. The cluster here is a folder on this machine: `ssh`, `scp`, `sbatch`,
//! `scontrol` and `scancel` are small scripts placed first on the PATH, so the program's own
//! code (job script, scp argument lists, ssh polling, log parsing, copy back) is what runs.
//! The real Slurm run is `real_run_14_slurm`.
#![cfg(unix)]

use app::screens::cluster_run_panel::{ClusterRunPanel, ClusterState};
use std::path::Path;
use std::time::{Duration, Instant};

fn script(dir: &Path, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/bash\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn fake_cluster_tools(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    // ssh [options] -- host command: run the command here.
    script(
        dir,
        "ssh",
        r#"while [ "$1" != "--" ]; do shift; done; shift; shift; exec bash -c "$1""#,
    );
    // scp -r -p -q -- from to: drop a "host:" prefix and copy.
    script(
        dir,
        "scp",
        r#"shift 4; a="${1#*:}"; b="${2#*:}"; if [ "$a" != "$1" ] && [ -d "$a" ]; then mkdir -p "$b" && cp -r "$a" "$b"; else mkdir -p "$b" && cp -r "$a" "$b"; fi"#,
    );
    // sbatch job.slurm: start a "solver" that writes a residual log, one iteration a moment.
    script(
        dir,
        "sbatch",
        r#"S="$FAKE_CLUSTER/job-7.state"; echo RUNNING > "$S"
( for i in $(seq 1 12); do
    [ "$(cat "$S")" = CANCELLED ] && exit 0
    echo "Time = $i"; echo "smoothSolver:  Solving for Ux, Initial residual = 0.$((100 - i))e-2, Final residual = 1e-6, No Iterations 1"
    sleep 0.5
  done >> log.icoFoam
  echo COMPLETED > "$S" ) > /dev/null 2>&1 &
echo "Submitted batch job 7""#,
    );
    script(
        dir,
        "scontrol",
        r#"echo "JobId=7 JobState=$(cat "$FAKE_CLUSTER/job-7.state" 2>/dev/null || echo PENDING)""#,
    );
    script(
        dir,
        "scancel",
        r#"echo CANCELLED > "$FAKE_CLUSTER/job-7.state""#,
    );
}

fn wait_for(
    panel: &mut ClusterRunPanel,
    what: &str,
    mut done: impl FnMut(&ClusterRunPanel) -> bool,
) {
    let start = Instant::now();
    while !done(panel) {
        panel.poll();
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn cluster_section_runs_a_case_and_cancels_one() {
    let root = std::env::temp_dir().join(format!("orion-run14-panel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let tools = root.join("tools");
    fake_cluster_tools(&tools);
    let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
    std::env::set_var("PATH", path);
    std::env::set_var("FAKE_CLUSTER", &root);

    let case = root.join("local/cavity");
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(case.join("system/controlDict"), "application icoFoam;\n").unwrap();
    let cluster_dir = root.join("cluster");
    std::fs::create_dir_all(&cluster_dir).unwrap();

    let mut panel = ClusterRunPanel::default();
    panel.folder = format!("me@fakehost:{}", cluster_dir.display());
    panel.bashrc = "/opt/of/etc/bashrc".into();
    panel.ranks = "2".into();
    panel.poll_seconds = 1;

    // The section draws in every state without a panic, and says what it shows.
    let ctx = egui::Context::default();
    let draw = |panel: &mut ClusterRunPanel| {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                panel.render(ui, true);
            });
        });
    };
    draw(&mut panel);
    assert_eq!(panel.state, ClusterState::Empty);

    // A whole run: residuals arrive while it runs, the case comes back.
    panel.start(case.clone(), None);
    assert!(panel.problem.is_none(), "{:?}", panel.problem);
    assert_eq!(panel.state, ClusterState::Running);
    wait_for(&mut panel, "residuals", |p| {
        p.series.fields().contains("Ux")
    });
    draw(&mut panel);
    wait_for(&mut panel, "the run to end", |p| !p.is_running());
    match &panel.state {
        ClusterState::Finished(Ok(text)) => assert!(text.contains("finished"), "{text}"),
        other => panic!("{other:?}"),
    }
    let mirrored = std::fs::read_to_string(case.join("log.icoFoam")).unwrap();
    assert_eq!(
        mirrored
            .lines()
            .filter(|l| l.starts_with("Time = "))
            .count(),
        12
    );
    assert_eq!(panel.series.plotted("Ux").len(), 12);
    draw(&mut panel);

    // Cancel: the scheduler is asked, the job ends as cancelled, the case still comes back.
    panel.start(case.clone(), None);
    wait_for(&mut panel, "residuals again", |p| {
        p.series.fields().contains("Ux")
    });
    panel.cancel();
    wait_for(&mut panel, "the cancelled run to end", |p| !p.is_running());
    match &panel.state {
        ClusterState::Finished(Err(text)) => assert!(text.contains("CANCELLED"), "{text}"),
        other => panic!("{other:?}"),
    }
    assert!(
        panel.progress.iter().any(|l| l.contains("cancel")),
        "{:?}",
        panel.progress
    );
    let _ = std::fs::remove_dir_all(&root);
}
