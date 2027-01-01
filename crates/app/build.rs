//! Embeds the ORION icon (`assets/brand/icons/orion.ico`) in `orion.exe`, so File Explorer,
//! shortcuts and the installer show it. Only Windows targets get a resource; other targets
//! build unchanged.

/// MIL-03: the build identifier stamped on every export — `ORION_BUILD_ID` when the release
/// pipeline sets it, else the source commit (`git rev-parse --short=12 HEAD`), else "unknown".
fn emit_build_id() {
    println!("cargo:rerun-if-env-changed=ORION_BUILD_ID");
    let git_dir = std::path::Path::new("../../.git");
    if git_dir.join("HEAD").is_file() {
        println!("cargo:rerun-if-changed=../../.git/HEAD");
        if let Ok(head) = std::fs::read_to_string(git_dir.join("HEAD")) {
            if let Some(reference) = head.trim().strip_prefix("ref: ") {
                println!("cargo:rerun-if-changed=../../.git/{reference}");
            }
        }
    }
    let id = std::env::var("ORION_BUILD_ID")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::process::Command::new("git")
                .args(["rev-parse", "--short=12", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=ORION_BUILD_ID={id}");
}

/// True when the target's linker (Cargo's `RUSTC_LINKER`, set only when one is configured) is
/// LLD or GNU ld itself rather than a compiler driver such as gcc or clang.
fn links_without_driver() -> bool {
    println!("cargo:rerun-if-env-changed=RUSTC_LINKER");
    std::env::var("RUSTC_LINKER").is_ok_and(|linker| {
        let stem = std::path::Path::new(&linker)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        matches!(stem.as_str(), "rust-lld" | "ld.lld" | "lld" | "ld")
    })
}

fn main() {
    emit_build_id();
    const ICON: &str = "../../assets/brand/icons/orion.ico";
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The main thread of a Windows program gets 1 MiB of stack by default. The debug build of
    // `main` (the command dispatch) needs more than that and overflowed at start-up on the
    // Windows CI runner, so every `orion` command crashed (exit code 0xC00000FD). Ask the linker
    // for 16 MiB for the binaries.
    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => println!("cargo:rustc-link-arg-bins=/STACK:16777216"),
        // A build that links with LLD or ld directly (no gcc/clang driver in between, as on a
        // Windows PC with only the Rust toolchain: `linker = "rust-lld"`) takes the bare flag;
        // `-Wl,` is understood only by a compiler driver.
        _ if links_without_driver() => println!("cargo:rustc-link-arg-bins=--stack=16777216"),
        _ => println!("cargo:rustc-link-arg-bins=-Wl,--stack,16777216"),
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ICON);
    // A missing resource compiler leaves the .exe with the default icon; the build goes on.
    if let Err(err) = resource.compile() {
        println!("cargo:warning=could not embed the ORION .exe icon: {err}");
    }
}
