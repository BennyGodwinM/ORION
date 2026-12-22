//! PHY-42 / PHY-42.1 / PHY-42.2: the history is complete up to the last append after a forced
//! stop, and is plain text a standard comparison tool reads. A child process appends entries one
//! at a time and tells this process the count of each one it finished; this process kills the
//! child (SIGKILL / TerminateProcess, no clean-up runs) at a random moment and loads the log.

use change_history::{append_entry, ChangeEntry, ChangeLog};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

const CHILD_ENV: &str = "ORION_PHY_42_CHILD_DIR";

fn entry(n: u64) -> ChangeEntry {
    ChangeEntry {
        description: format!("edit {n} {}", "x".repeat((n as usize * 37) % 900)),
        ..ChangeEntry::default()
    }
}

/// The child's work: appends forever, printing each finished count.
fn child(dir: &Path) {
    let mut n = 0;
    loop {
        n += 1;
        append_entry(dir, "demo", &entry(n)).expect("append");
        println!("{n}");
    }
}

#[test]
fn test_phy_42_a_forced_stop_loses_no_entry_that_was_written_and_the_file_is_plain_text() {
    if let Ok(dir) = std::env::var(CHILD_ENV) {
        child(Path::new(&dir));
        return;
    }
    let root = std::env::temp_dir().join(format!("orion-phy42-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for round in 0..12u64 {
        let dir = root.join(format!("round-{round}"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut proc = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "test_phy_42_a_forced_stop_loses_no_entry_that_was_written_and_the_file_is_plain_text",
                "--nocapture",
            ])
            .env(CHILD_ENV, &dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the child");
        let mut lines = BufReader::new(proc.stdout.take().unwrap()).lines();
        // Let it write a different number of entries each round, then kill it with no warning.
        let stop_after = 5 + round * 13;
        let mut acknowledged = 0u64;
        while acknowledged < stop_after {
            let line = lines.next().expect("the child ended early").unwrap();
            if let Ok(n) = line.trim().parse::<u64>() {
                acknowledged = n;
            }
        }
        proc.kill().expect("kill the child");
        let _ = proc.wait();

        // Recovery: every entry the child finished is there, in order, and nothing is damaged.
        let log = ChangeLog::load(&dir, "demo")
            .unwrap_or_else(|e| panic!("round {round}: the log did not load: {e}"));
        assert!(
            log.len() as u64 >= acknowledged,
            "round {round}: {} entries after {acknowledged} were finished",
            log.len()
        );
        for (i, e) in log.entries().iter().enumerate() {
            assert!(
                e.description.starts_with(&format!("edit {} ", i + 1)),
                "round {round}: entry {i} is out of order"
            );
        }
        // PHY-42.2: one JSON object per line, valid text, every line ends with a newline.
        let bytes = std::fs::read(change_history::history_path(&dir, "demo")).unwrap();
        let text = String::from_utf8(bytes).expect("the history is text");
        assert!(text.ends_with('\n'), "round {round}: a torn last line");
        assert_eq!(text.lines().count(), log.len());
    }
    let _ = std::fs::remove_dir_all(&root);
}
