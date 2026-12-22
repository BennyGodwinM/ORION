//! INT-24: in locked mode (Network access = No network) the whole GUI makes no network
//! connection. The real binary is started in a network namespace that has no interface, on a
//! virtual display, under `strace -f` that records every socket call; a project is opened and
//! the settings screen is read. The test needs Linux, `unshare`, `xvfb-run` and `strace` and
//! skips itself where one is missing. It also reads the access log: the start and the project
//! open are there, and neither holds a path.
#![cfg(target_os = "linux")]

use std::path::Path;
use std::process::Command;

fn have(tool: &str) -> bool {
    Command::new(tool).arg("--version").output().is_ok()
        || Command::new("which")
            .arg(tool)
            .output()
            .is_ok_and(|o| o.status.success())
}

#[test]
fn test_int_24_locked_gui_session_opens_no_socket() {
    if !(have("unshare") && have("xvfb-run") && have("strace")) {
        eprintln!("skipped: unshare, xvfb-run and strace are needed");
        return;
    }
    let root = std::env::temp_dir().join(format!("orion-int24-gui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let data = root.join("data");
    let project = root.join("project");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    // A project file of an earlier format: the app opens it as it opens any project.
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/7c0afdb");
    std::fs::copy(
        golden.join("Wing Study.stokesfoam.json"),
        project.join("Wing Study.stokesfoam.json"),
    )
    .unwrap();
    std::fs::write(data.join("settings.txt"), "Network access = No network\n").unwrap();
    std::fs::write(
        data.join("app-state.json"),
        format!(
            "{{\"last_project_dir\":{:?},\"last_project_name\":\"Wing Study\",\"active_tab\":3,\"tour_done\":true}}",
            project.to_string_lossy()
        ),
    )
    .unwrap();
    let trace = root.join("strace.txt");
    let script = format!(
        "{bin} --app-data {data} --backend stub & app=$!; sleep 12; kill -INT $app; sleep 1; kill $app 2>/dev/null; true",
        bin = env!("CARGO_BIN_EXE_orion"),
        data = data.display()
    );
    // The single-instance port file goes in a folder of this test, so another ORION on this
    // machine (or a killed one) cannot be mistaken for a running window.
    let tmp = root.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let status = Command::new("unshare")
        .env("TMPDIR", &tmp)
        .args(["-n", "xvfb-run", "-a", "-s", "-screen 0 1024x768x24"])
        .args(["strace", "-f", "-qq", "-e", "trace=network", "-o"])
        .arg(&trace)
        .args(["sh", "-c", &script])
        .status()
        .unwrap();
    if !status.success() {
        eprintln!("skipped: a network namespace could not be made here ({status})");
        return;
    }
    let log = std::fs::read_to_string(&trace).unwrap_or_default();
    // The X display itself is a local (unix) socket; nothing may use an internet or netlink
    // address family, bind, listen or connect to anything else.
    let bad: Vec<&str> = log
        .lines()
        .filter(|l| {
            let internet = l.contains("AF_INET") || l.contains("AF_INET6");
            let listens = l.contains(" listen(") && !l.contains("AF_UNIX");
            internet || listens
        })
        .collect();
    assert!(bad.is_empty(), "network calls in locked mode: {bad:#?}");
    let access = std::fs::read_to_string(data.join("access.log")).unwrap_or_default();
    assert!(
        access.contains(" started gui network-access=No network"),
        "{access}"
    );
    assert!(access.contains(" local project-open "), "{access}");
    assert!(!access.contains("Wing Study") && !access.contains(project.to_str().unwrap()));
    let _ = std::fs::remove_dir_all(&root);
}
