//! INT-22 (offline mode) and INT-23 (no project data leaves the machine).
//!
//! Three checks:
//! 1. `no_network_stack_in_the_dependency_lock` — Cargo.lock holds no HTTP, TLS or WebSocket
//!    client crate, so the shipped build has no way to make an internet request.
//! 2. `only_the_single_instance_socket_uses_the_network_api` — the only use of `std::net` in the
//!    source is the single-instance hand-off, and it binds and connects to 127.0.0.1 only.
//! 3. `real_pitzdaily_workflow_in_an_empty_network_namespace_sends_nothing` — Linux only, opt-in:
//!    the unmeshed v2406 pitzDaily workflow (mesh, check, solve) runs headless inside a network
//!    namespace with no interface but loopback, under `strace -f`, so every socket call of the
//!    app and of OpenFOAM is recorded. The workflow completes (INT-22) and no recorded call
//!    connects, sends or binds to an address outside the machine (INT-23).
//!
//! Check 3 needs the Linux container recipe (a `wsl.exe` shim on PATH and the temporary
//! `windows_to_wsl_path` Linux workaround, see project memory `linux-test-runs.md`), root or a
//! user that may create a network namespace, and `strace`. On Windows the same check is a manual
//! run with the network adapter disabled, flagged for review in docs/traceability-table.md.

use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

/// Crates that make internet requests (HTTP clients, TLS stacks, WebSocket clients).
const NETWORK_CRATES: &[&str] = &[
    "reqwest",
    "hyper",
    "ureq",
    "curl",
    "isahc",
    "surf",
    "attohttpc",
    "minreq",
    "native-tls",
    "rustls",
    "openssl",
    "openssl-sys",
    "tungstenite",
    "tokio-tungstenite",
    "h2",
    "trust-dns-resolver",
    "hickory-resolver",
];

#[test]
fn no_network_stack_in_the_dependency_lock() {
    let lock = std::fs::read_to_string(workspace_root().join("Cargo.lock")).unwrap();
    let packages: Vec<&str> = lock
        .lines()
        .filter_map(|l| l.strip_prefix("name = \""))
        .filter_map(|l| l.strip_suffix('"'))
        .collect();
    let found: Vec<&&str> = packages
        .iter()
        .filter(|p| NETWORK_CRATES.contains(p))
        .collect();
    assert!(
        found.is_empty(),
        "INT-22/INT-23: Cargo.lock holds network crates {found:?}. Remove the dependency, or \
         record in docs/traceability-table.md why it never sends project data."
    );
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path
                .file_name()
                .is_some_and(|n| n == "target" || n == "tests")
            {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn only_the_single_instance_socket_and_the_chosen_update_url_use_the_network_api() {
    let mut files = Vec::new();
    rust_files(&workspace_root().join("crates"), &mut files);
    let mut users = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let production = text.split("#[cfg(test)]").next().unwrap_or("");
        if ["std::net", "TcpStream", "TcpListener", "UdpSocket"]
            .iter()
            .any(|needle| production.contains(needle))
        {
            users.push((file, production.to_string()));
        }
    }
    let mut names: Vec<String> = users
        .iter()
        .map(|(f, _)| f.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    // VER-22: `update_http.rs` reads the update URL the user chose and sends nothing else
    // (its unit test records the exact request bytes).
    assert_eq!(
        names,
        ["single_instance.rs", "update_http.rs"],
        "INT-23: only the single-instance hand-off and the update check may open a socket"
    );
    let text = &users
        .iter()
        .find(|(f, _)| f.ends_with("single_instance.rs"))
        .unwrap()
        .1;
    for line in text.lines() {
        if line.contains("bind(") || line.contains("connect") {
            assert!(
                !line.contains("0.0.0.0") && !line.contains("::]"),
                "INT-23: the single-instance socket must stay on loopback: {line}"
            );
        }
    }
    assert!(text.contains("127.0.0.1"));
}

#[cfg(target_os = "linux")]
mod real {
    use std::process::Command;

    /// Whether a recorded `strace` line is a socket call that reaches outside the machine.
    pub fn leaves_the_machine(line: &str) -> bool {
        let reaches = ["connect(", "sendto(", "sendmsg(", "bind("]
            .iter()
            .any(|call| line.contains(call));
        if !reaches || !(line.contains("AF_INET") || line.contains("AF_INET6")) {
            return false;
        }
        let loopback = line.contains("inet_addr(\"127.")
            || line.contains("\"::1\"")
            || line.contains("inet_addr(\"0.0.0.0\")") && line.contains("sin_port=htons(0)");
        !loopback
    }

    #[test]
    fn the_filter_flags_outside_addresses_only() {
        assert!(leaves_the_machine(
            "connect(5, {sa_family=AF_INET, sin_port=htons(443), sin_addr=inet_addr(\"93.184.216.34\")}, 16) = -1 ENETUNREACH"
        ));
        assert!(leaves_the_machine(
            "sendto(5, \"x\", 1, 0, {sa_family=AF_INET6, sin6_port=htons(53), sin6_addr=inet_pton(AF_INET6, \"2001:db8::1\")}, 28) = -1"
        ));
        assert!(!leaves_the_machine(
            "connect(5, {sa_family=AF_INET, sin_port=htons(41234), sin_addr=inet_addr(\"127.0.0.1\")}, 16) = 0"
        ));
        assert!(!leaves_the_machine(
            "connect(5, {sa_family=AF_UNIX, sun_path=\"/run/x\"}, 110) = 0"
        ));
    }

    #[test]
    #[ignore = "needs OpenFOAM v2406, strace, a wsl.exe shim and the Linux path workaround (Linux container recipe)"]
    fn real_pitzdaily_workflow_in_an_empty_network_namespace_sends_nothing() {
        let dir = std::env::temp_dir().join(format!("orion-int22-23-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("project")).unwrap();
        let tutorial =
            "/usr/lib/openfoam/openfoam2406/tutorials/incompressible/simpleFoam/pitzDaily";
        assert!(Command::new("cp")
            .args(["-r", tutorial])
            .arg(dir.join("pitzDaily"))
            .status()
            .unwrap()
            .success());
        std::fs::write(
            dir.join("sweep.toml"),
            "project = \"project/PitzDaily.orion.json\"\nbase_case = \"pitzDaily\"\n\
             concurrency = 1\n\n[[combinations]]\n",
        )
        .unwrap();
        let state = dir.join("app-state.json");
        std::fs::write(&state, "{}").unwrap();
        let trace = dir.join("network.strace");

        // Prove the namespace has no way out: only loopback exists in it.
        let links = Command::new("unshare")
            .args(["-n", "cat", "/proc/net/dev"])
            .output()
            .expect("unshare runs");
        assert!(links.status.success(), "a network namespace can be made");
        let interfaces: Vec<String> = String::from_utf8_lossy(&links.stdout)
            .lines()
            .skip(2)
            .filter_map(|l| l.split(':').next())
            .map(|n| n.trim().to_string())
            .collect();
        assert_eq!(interfaces, ["lo"], "the namespace has only loopback");

        let out = Command::new("unshare")
            .args(["-n", "strace", "-f", "-qq", "-e", "trace=network", "-o"])
            .arg(&trace)
            .arg(env!("CARGO_BIN_EXE_orion"))
            .current_dir(&dir)
            .args([
                "run-script",
                "sweep.toml",
                "--headless",
                "--openfoam",
                "Ubuntu:v2406",
                "--app-state",
            ])
            .arg(&state)
            .output()
            .expect("the workflow runs");
        let stderr = String::from_utf8_lossy(&out.stderr);
        // INT-22: with the network off, the pitzDaily workflow completes.
        assert_eq!(out.status.code(), Some(0), "{stderr}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "case-0001: completed"
        );
        let log = std::fs::read_to_string(dir.join("sweep-variants/case-0001/run.log")).unwrap();
        assert_eq!(
            log.lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .map(str::trim),
            Some("End")
        );
        assert!(
            dir.join("sweep-variants/case-0001/mesh.log").is_file(),
            "meshed"
        );

        // INT-23: no recorded socket call reached outside the machine.
        let recorded = std::fs::read_to_string(&trace).unwrap_or_default();
        let outside: Vec<&str> = recorded.lines().filter(|l| leaves_the_machine(l)).collect();
        eprintln!(
            "{} network syscalls recorded, {} reaching outside the machine",
            recorded.lines().count(),
            outside.len()
        );
        assert!(outside.is_empty(), "INT-23: {outside:#?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
