//! UIX-29.4: a scan of all text, icons and installer files finds no third-party brand name,
//! logo or icon set that is not in the licence lists.
//!
//! - Text: every shipped string literal of every crate, the help text files, and the
//!   installer's script and notice. A third-party product name may only appear where ORION
//!   names something it works with (the solver it runs, the file formats it reads and writes,
//!   the operating system), each listed in `NAMED_WITH_REASON` with why. Any other brand name
//!   fails the scan, and the product itself is only ever called ORION.
//! - Icons and pictures: every picture or font file in the repository's shipped folders is
//!   under `assets/brand` (ORION's own artwork, plus the open-licence fonts in
//!   `assets/brand/fonts`), with no icon-set or licence marker in it.
//! - Fonts: the fonts egui builds into the program are each listed, with their licence, in
//!   `bundled_assets.txt` (shown in Help > About), and their licence files are installed.

mod common;

use common::source_scan::{language_texts, shipped_files, shipped_source, string_literals};
use std::path::{Path, PathBuf};

/// Third-party product, company and icon-set names the scan looks for (whole words).
const BRANDS: &[&str] = &[
    "ANSYS",
    "Ansys",
    "Fluent",
    "STAR-CCM",
    "Simcenter",
    "SimScale",
    "Pointwise",
    "COMSOL",
    "CONVERGE",
    "ParaView",
    "Tecplot",
    "EnSight",
    "MATLAB",
    "Simulink",
    "Excel",
    "SolidWorks",
    "SOLIDWORKS",
    "CATIA",
    "AutoCAD",
    "Autodesk",
    "Siemens",
    "Dassault",
    "Gmsh",
    "Salome",
    "SALOME",
    "OpenVSP",
    "XFOIL",
    "Cart3D",
    "ICEM",
    "HyperMesh",
    "Altair",
    "Kitware",
    "VTK",
    "OpenCASCADE",
    "Open CASCADE",
    "OpenFOAM",
    "OpenCFD",
    "Ubuntu",
    "Canonical",
    "WSL",
    "Windows",
    "Microsoft",
    "Linux",
    "Debian",
    "Google",
    "Apple",
    "macOS",
    "Adobe",
    "Boeing",
    "Airbus",
    "Lockheed",
    "AVIDES",
    "ALDER",
    "Font Awesome",
    "FontAwesome",
    "Material Icons",
    "Material Symbols",
    "Lucide",
    "Feather",
    "Heroicons",
    "Ionicons",
    "Bootstrap Icons",
    "Tabler",
    "Phosphor",
    "Segoe",
    "Noto",
    "Inno Setup",
    "GitHub",
    "NVIDIA",
    "CUDA",
    "Python",
    "Notepad",
    "PowerShell",
    "Chrome",
    "Firefox",
    "Slack",
    "Claude",
    "Anthropic",
    "OpenAI",
    "Jupyter",
];

/// Third-party names ORION may use, and why: each names something ORION works with, never
/// ORION itself or its artwork.
const NAMED_WITH_REASON: &[(&str, &str)] = &[
    ("OpenFOAM", "the solver ORION runs as a separate program; About and the installer carry its licence and trademark notice (INT-20)"),
    ("OpenCFD", "the OpenFOAM trademark owner, named in the trademark notice (INT-20)"),
    ("Open CASCADE", "the STEP reader's library, named in its LGPL notice in About (GEO-02)"),
    ("OpenCASCADE", "the STEP reader's library (GEO-02)"),
    ("Windows", "the operating system ORION runs on"),
    ("WSL", "the Windows feature that runs OpenFOAM"),
    ("Ubuntu", "the WSL distribution OpenFOAM is installed in"),
    ("Linux", "the system OpenFOAM runs on inside WSL"),
    ("PowerShell", "the Windows shell the setup guide tells the user to open"),
    ("Notepad", "the Windows editor a file is opened in"),
    ("ParaView", "the viewer ORION's exported VTK files open in (PST-13)"),
    ("VTK", "the file format ORION exports (PST-13)"),
    ("Fluent", "a mesh file format ORION imports (MSH-05)"),
    ("Gmsh", "a mesh file format ORION imports (MSH-05)"),
    ("AVIDES", "ORION's sibling app by the same author, which ORION sends polars to"),
    ("ALDER", "ORION's sibling app by the same author"),
];

/// The crates whose text never reaches a user.
const NOT_USER_TEXT: [&str; 3] = ["spec-check", "readme-status", "stub-backend"];

/// Markers an icon set or third-party picture carries in its file (lower case).
const ICON_SET_MARKERS: &[&str] = &[
    "fontawesome",
    "font awesome",
    "material",
    "lucide",
    "feather",
    "heroicons",
    "ionicons",
    "bootstrap",
    "tabler",
    "phosphor",
    "flaticon",
    "icons8",
    "noun project",
    "creative commons",
    "license",
    "licence",
    "copyright",
];

const PICTURE_OR_FONT: &[&str] = &[
    "svg", "png", "ico", "bmp", "jpg", "jpeg", "gif", "ttf", "otf", "woff", "woff2",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Whether `brand` appears in `text` as a whole word.
fn has_word(text: &str, brand: &str) -> bool {
    let mut start = 0;
    while let Some(i) = text[start..].find(brand) {
        let at = start + i;
        let end = at + brand.len();
        let before = text[..at].chars().last();
        let after = text[end..].chars().next();
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        if edge(before) && edge(after) {
            return true;
        }
        start = end;
    }
    false
}

/// The brand names in `text` that are not named with a reason.
fn unexplained_brands(text: &str) -> Vec<&'static str> {
    BRANDS
        .iter()
        .copied()
        .filter(|b| has_word(text, b))
        .filter(|b| !NAMED_WITH_REASON.iter().any(|(n, _)| n == b))
        .collect()
}

/// Every user-facing text: (where, text).
fn shipped_texts() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for path in shipped_files() {
        if NOT_USER_TEXT
            .iter()
            .any(|c| path.components().any(|p| p.as_os_str() == *c))
        {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for (line, literal) in string_literals(&shipped_source(&path)) {
            out.push((format!("{name}:{line}"), literal));
        }
    }
    for (file, key, text) in language_texts() {
        out.push((format!("{file}:{key}"), text));
    }
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    let installer = root().join("installer");
    for file in [
        app.join("option_help.txt"),
        app.join("help_topics.txt"),
        installer.join("orion.iss"),
        installer.join("openfoam-notice.txt"),
    ] {
        let text = std::fs::read_to_string(&file).unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        for (n, line) in text.lines().enumerate() {
            // The installer script's comments (`;`) and preprocessor lines (`#`) are not shown.
            if name.ends_with(".iss") && (line.starts_with(';') || line.starts_with('#')) {
                continue;
            }
            out.push((format!("{name}:{}", n + 1), line.to_string()));
        }
    }
    out
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy();
        if path.is_dir() {
            // Test inputs and build output are not shipped.
            if !["target", "tests", "golden", ".git"].contains(&name.as_ref()) {
                files_under(&path, out);
            }
        } else {
            out.push(path);
        }
    }
}

fn is_picture_or_font(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| PICTURE_OR_FONT.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// (asset, source, licence, licence file) rows of `bundled_assets.txt`.
fn bundled_assets() -> Vec<[String; 4]> {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bundled_assets.txt"),
    )
    .unwrap();
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let parts: Vec<&str> = l.split('\t').collect();
            assert_eq!(parts.len(), 4, "bundled_assets.txt row: {l}");
            [0, 1, 2, 3].map(|i| parts[i].to_string())
        })
        .collect()
}

#[test]
fn test_uix_29_text_names_no_unexplained_third_party_brand() {
    let mut found = Vec::new();
    for (place, text) in shipped_texts() {
        for brand in unexplained_brands(&text) {
            found.push(format!("{place}: {brand}: {}", text.trim()));
        }
    }
    assert!(
        found.is_empty(),
        "{} third-party brand names with no reason in NAMED_WITH_REASON:\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn test_uix_29_the_product_is_only_called_orion() {
    let iss = std::fs::read_to_string(root().join("installer/orion.iss")).unwrap();
    for key in ["AppName", "VersionInfoProductName", "DefaultGroupName"] {
        let line = iss
            .lines()
            .find(|l| l.starts_with(&format!("{key}=")))
            .unwrap_or_else(|| panic!("{key} missing"));
        let value = line.split_once('=').unwrap().1;
        assert!(
            value.starts_with("ORION") || value == "{#AppName}",
            "{line}"
        );
    }
    let main =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    assert!(main.contains("name = \"orion\""), "binary is called orion");
}

#[test]
fn test_uix_29_every_picture_and_font_is_orions_own() {
    let root = root();
    let mut files = Vec::new();
    for dir in ["assets", "installer", "crates"] {
        files_under(&root.join(dir), &mut files);
    }
    let brand_dir = root.join("assets/brand");
    let mut found = Vec::new();
    let mut checked = 0;
    for path in files.iter().filter(|p| is_picture_or_font(p)) {
        let rel = path.strip_prefix(&root).unwrap().display().to_string();
        if !path.starts_with(&brand_dir) {
            found.push(format!("{rel}: a picture or font outside assets/brand"));
            continue;
        }
        checked += 1;
        let bytes = std::fs::read(path).unwrap();
        let text = String::from_utf8_lossy(&bytes).to_lowercase();
        for marker in ICON_SET_MARKERS {
            if text.contains(marker) {
                found.push(format!("{rel}: carries \"{marker}\""));
            }
        }
        for brand in BRANDS {
            if has_word(&String::from_utf8_lossy(&bytes), brand) {
                found.push(format!("{rel}: names {brand}"));
            }
        }
    }
    assert!(checked >= 17, "only {checked} brand files found");
    assert!(found.is_empty(), "{}", found.join("\n"));
    // ORION's own artwork is listed among the bundled assets.
    assert!(bundled_assets()
        .iter()
        .any(|row| row[1] == "ORION (assets/brand)" && row[2] == "ORION's own artwork"));
    // The installer's pictures are ORION's (no Inno Setup default artwork).
    let iss = std::fs::read_to_string(root.join("installer/orion.iss")).unwrap();
    for key in [
        "SetupIconFile=",
        "WizardImageFile=",
        "WizardSmallImageFile=",
    ] {
        let line = iss.lines().find(|l| l.starts_with(key)).expect(key);
        for file in line[key.len()..].split(',') {
            assert!(file.starts_with("..\\assets\\brand\\"), "{line}");
            let path = root.join("installer").join(file.replace('\\', "/"));
            assert!(path.is_file(), "{file} does not exist");
        }
    }
}

#[cfg(windows)]
const HOST: &str = "x86_64-pc-windows-msvc";
#[cfg(not(windows))]
const HOST: &str = "x86_64-unknown-linux-gnu";

/// The fonts egui builds into ORION, read from the egui crate actually used (`cargo metadata`),
/// are each listed with a licence, and each licence file is in the installer.
#[test]
fn test_uix_29_every_built_in_font_is_listed_with_its_licence() {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let output = std::process::Command::new(cargo)
        // Fonts do not depend on the platform; filtering to the build machine's own target keeps
        // the check working where only that platform's crates are downloaded (offline containers).
        .args([
            "metadata",
            "--format-version",
            "1",
            "--offline",
            "--filter-platform",
            HOST,
        ])
        // Flags set for this machine's own build (a gnu toolchain's linker flags) are rejected
        // when cargo asks rustc about the shipping target, and change nothing listed here.
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .current_dir(root())
        .output()
        .expect("cargo metadata runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let epaint = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "epaint")
        .expect("epaint is a dependency");
    let manifest = PathBuf::from(epaint["manifest_path"].as_str().unwrap());
    let fonts_dir = manifest.parent().unwrap().join("fonts");
    let mut fonts: Vec<String> = std::fs::read_dir(&fonts_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "ttf"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    fonts.sort();
    assert_eq!(
        fonts,
        [
            "Hack-Regular",
            "NotoEmoji-Regular",
            "Ubuntu-Light",
            "emoji-icon-font"
        ],
        "egui's built-in fonts changed: update bundled_assets.txt and installer/licences"
    );
    let listed = bundled_assets();
    let iss = std::fs::read_to_string(root().join("installer/orion.iss")).unwrap();
    for (font, asset) in [
        ("Hack-Regular", "Hack font"),
        ("NotoEmoji-Regular", "Noto Emoji font"),
        ("Ubuntu-Light", "Ubuntu Light font"),
        ("emoji-icon-font", "emoji-icon-font"),
    ] {
        let row = listed
            .iter()
            .find(|r| r[0] == asset)
            .unwrap_or_else(|| panic!("{font} is not in bundled_assets.txt"));
        assert!(
            !row[2].is_empty() && row[3].starts_with("LICENCE-"),
            "{row:?}"
        );
        let source = row[3].trim_start_matches("LICENCE-");
        assert!(
            root().join("installer/licences").join(source).is_file(),
            "{source} missing"
        );
        assert!(
            iss.contains(&format!("DestName: \"{}\"", row[3])),
            "installer does not install {}",
            row[3]
        );
    }
    // The installed list itself.
    assert!(iss.contains("DestName: \"THIRD-PARTY-ASSETS.txt\""));
}

/// The fonts ORION bundles itself (Inter, JetBrains Mono) live only in `assets/brand/fonts`;
/// each is listed in `bundled_assets.txt` with its open licence, and the licence file is in
/// the installer.
#[test]
fn test_uix_29_every_bundled_font_file_is_listed_with_its_licence() {
    let root = root();
    let mut files = Vec::new();
    files_under(&root.join("assets"), &mut files);
    let fonts_dir = root.join("assets/brand/fonts");
    let fonts: Vec<&PathBuf> = files
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "ttf" || e == "otf"))
        .collect();
    assert!(fonts.len() >= 2, "Inter and JetBrains Mono are bundled");
    let listed = bundled_assets();
    let iss = std::fs::read_to_string(root.join("installer/orion.iss")).unwrap();
    for font in fonts {
        assert!(
            font.starts_with(&fonts_dir),
            "{font:?} is outside assets/brand/fonts"
        );
        let stem = font.file_stem().unwrap().to_string_lossy().into_owned();
        let family = stem.split('-').next().unwrap();
        let row = listed
            .iter()
            .find(|r| {
                r[0].replace(' ', "").starts_with(family) && r[1].contains("assets/brand/fonts")
            })
            .unwrap_or_else(|| panic!("{stem} is not in bundled_assets.txt"));
        assert_eq!(row[2], "OFL-1.1", "{row:?}");
        assert!(row[3].starts_with("LICENCE-"), "{row:?}");
        let source = row[3].trim_start_matches("LICENCE-");
        let licence = std::fs::read_to_string(root.join("installer/licences").join(source))
            .unwrap_or_else(|_| panic!("{source} missing"));
        assert!(licence.contains("SIL OPEN FONT LICENSE"), "{source}");
        assert!(
            iss.contains(&format!("DestName: \"{}\"", row[3])),
            "installer does not install {}",
            row[3]
        );
    }
}

#[test]
fn test_uix_29_the_scan_finds_brand_names_and_markers() {
    assert_eq!(
        unexplained_brands("Open the result in Tecplot or MATLAB."),
        ["Tecplot", "MATLAB"]
    );
    assert!(unexplained_brands("Run OpenFOAM in WSL on Windows.").is_empty());
    // Whole words only: "Fluently" is not Fluent, "ALDERS" is not ALDER.
    assert!(!has_word("Speak Fluently", "Fluent"));
    assert!(has_word("a Fluent .msh file", "Fluent"));
    // Every allowed name is one the scan looks for, and says why.
    for (name, reason) in NAMED_WITH_REASON {
        assert!(BRANDS.contains(name), "{name}");
        assert!(reason.split_whitespace().count() >= 3, "{name}");
    }
}
