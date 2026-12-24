//! UIX-39.2: the application makes no network request while it opens the wiki and 10 examples. The
//! real binary runs with its default settings (not locked mode) in a network namespace that has no
//! interface, on a virtual display, under `strace -f` recording every network call. For each of 10
//! example cases of the shipped pack it imports the case (`orion import-case`, the code that
//! File > Import OpenFOAM Case and the example guides use), then starts the GUI on the imported project
//! and waits until it is open. Nothing may connect or send to an internet address; the one
//! internet-family socket allowed is the single-instance listener bound to the loopback address
//! (one per launch), which never leaves the machine. The wiki side is a static check of every page
//! (`wiki` crate, `test_uix_19_nothing_is_loaded_from_outside_the_wiki`) plus a browser trace
//! recorded in docs/verification/uix-39-network-trace.md: a help button hands the page to the
//! browser as a `file://` address, so the application itself opens no connection. Needs Linux,
//! `unshare`, `xvfb-run` and `strace`; skips itself where one is missing.
#![cfg(target_os = "linux")]

use std::path::Path;
use std::process::Command;

fn have(tool: &str) -> bool {
    Command::new("which")
        .arg(tool)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Ten examples across solver families (the pack has 28).
const EXAMPLES: [&str; 10] = [
    "airfoil",
    "icofoam-step",
    "simplefoam-channel",
    "pimplefoam-step",
    "rhocentralfoam-forward-step",
    "interfoam-channel",
    "buoyantfoam-step",
    "reactingfoam-channel",
    "water-pipe",
    "wedge-shock",
];

#[test]
fn test_uix_39_opening_10_examples_makes_no_network_request() {
    if !(have("unshare") && have("xvfb-run") && have("strace")) {
        eprintln!("skipped: unshare, xvfb-run and strace are needed");
        return;
    }
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/pack");
    let root = std::env::temp_dir().join(format!("orion-uix39-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let tmp = root.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let bin = env!("CARGO_BIN_EXE_orion");
    let mut script = String::new();
    for name in EXAMPLES {
        let case = pack.join(name).join(format!("{name}.case"));
        assert!(case.is_dir(), "example {name} has no case folder");
        let projects = root.join("projects").join(name);
        let data = root.join("data").join(name);
        std::fs::create_dir_all(&data).unwrap();
        // import-case puts the project in an existing folder, as File > Import does.
        std::fs::create_dir_all(&projects).unwrap();
        std::fs::write(
            data.join("app-state.json"),
            format!(
                "{{\"last_project_dir\":{:?},\"last_project_name\":\"{name}\",\"active_tab\":0,\"tour_done\":true}}",
                projects.to_string_lossy()
            ),
        )
        .unwrap();
        let access = data.join("access.log");
        script.push_str(&format!(
            "if '{bin}' import-case '{case}' --into '{projects}' --name '{name}' >/dev/null; then \
             '{bin}' --app-data '{data}' --backend stub & app=$!; i=0; \
             while [ $i -lt 180 ] && kill -0 $app 2>/dev/null && ! grep -q ' local project-open ' '{access}' 2>/dev/null; \
             do sleep 0.5; i=$((i+1)); done; sleep 2; kill -INT $app 2>/dev/null; sleep 1; kill $app 2>/dev/null; wait $app 2>/dev/null; \
             else echo 'import failed: {name}' >&2; fi; ",
            case = case.display(),
            projects = projects.display(),
            data = data.display(),
            access = access.display(),
        ));
    }
    script.push_str("true");
    let trace = root.join("strace.txt");
    let output = Command::new("unshare")
        .env("TMPDIR", &tmp)
        .args(["-n", "xvfb-run", "-a", "-s", "-screen 0 1280x800x24"])
        .args(["strace", "-f", "-qq", "-e", "trace=network", "-o"])
        .arg(&trace)
        .args(["sh", "-c", &script])
        .output()
        .unwrap();
    if !output.status.success() {
        eprintln!(
            "skipped: a network namespace could not be made here ({})",
            output.status
        );
        return;
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("import failed"), "{stderr}");
    let log = std::fs::read_to_string(&trace).unwrap_or_default();
    // The only internet-family socket allowed is the single-instance listener on the loopback
    // address (127.0.0.1, port chosen by the system), which a second launch uses to bring this
    // window forward; it never leaves the machine. Any address other than loopback, and any
    // connect or send to an internet address, is a network request.
    let loopback = |l: &str| {
        l.contains("inet_addr(\"127.0.0.1\")") || l.contains("inet_pton(AF_INET6, \"::1\"")
    };
    let bad: Vec<&str> = log
        .lines()
        .filter(|l| {
            let inet = l.contains("AF_INET");
            let names_address = l.contains("inet_addr(") || l.contains("inet_pton(");
            let sends = ["connect(", "sendto(", "sendmsg(", "sendmmsg("]
                .iter()
                .any(|c| l.contains(c));
            (inet && names_address && !loopback(l)) || (inet && sends)
        })
        .collect();
    assert!(
        bad.is_empty(),
        "network calls while opening examples: {bad:#?}"
    );
    let listeners = log
        .lines()
        .filter(|l| l.contains(" bind(") && l.contains("AF_INET"))
        .count();
    assert!(
        listeners <= EXAMPLES.len(),
        "{listeners} loopback listeners for {} launches",
        EXAMPLES.len()
    );
    // Every example was really opened (the trace would be empty if the GUI never started).
    for name in EXAMPLES {
        let access = std::fs::read_to_string(root.join("data").join(name).join("access.log"))
            .unwrap_or_default();
        assert!(
            access.contains(" local project-open "),
            "the GUI did not open example {name} within 90 s. If it panicked, the display \
             libraries are missing (for example libxkbcommon-x11-0). Stderr:\n{stderr}"
        );
    }
    let calls = log.lines().count();
    eprintln!(
        "UIX-39.2: {} examples opened, {calls} network-class calls traced, all local",
        EXAMPLES.len()
    );
    let _ = std::fs::remove_dir_all(&root);
}
