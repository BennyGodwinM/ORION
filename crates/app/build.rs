//! Embeds the ORION icon (`assets/brand/icons/orion.ico`) in `orion.exe`, so File Explorer,
//! shortcuts and the installer show it. Only Windows targets get a resource; other targets
//! build unchanged.

fn main() {
    const ICON: &str = "../../assets/brand/icons/orion.ico";
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ICON);
    // A missing resource compiler leaves the .exe with the default icon; the build goes on.
    if let Err(err) = resource.compile() {
        println!("cargo:warning=could not embed the ORION .exe icon: {err}");
    }
}
