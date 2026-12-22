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

fn main() {
    emit_build_id();
    const ICON: &str = "../../assets/brand/icons/orion.ico";
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The derived command-line parser builds every subcommand in one function whose frame is
    // about 2 MB in a debug build, more than Windows' default 1 MB main-thread stack: `orion.exe`
    // overflowed it on every start. 16 MB gives the parser room to keep growing.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:16777216");
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ICON);
    // A missing resource compiler leaves the .exe with the default icon; the build goes on.
    if let Err(err) = resource.compile() {
        println!("cargo:warning=could not embed the ORION .exe icon: {err}");
    }
}
