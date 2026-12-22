//! Builds OpenCASCADE (only with the `occt` feature) and the narrow C++ shim the `orion-step`
//! helper calls through `cxx`. Without the feature this does nothing, so `cargo build` and
//! `cargo test` for the workspace never compile the CAD kernel.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "occt")]
    occt::build();
}

#[cfg(feature = "occt")]
mod occt {
    /// OpenCASCADE toolkits the shim uses, dependents before their dependencies (static
    /// linking resolves symbols left to right).
    const LIBS: &[&str] = &[
        "TKDEIGES",
        "TKDESTEP",
        "TKXCAF",
        "TKVCAF",
        "TKV3d",
        "TKService",
        "TKCAF",
        "TKLCAF",
        "TKCDF",
        "TKDE",
        "TKXSBase",
        "TKMesh",
        "TKShHealing",
        "TKPrim",
        "TKBool",
        "TKBO",
        "TKTopAlgo",
        "TKGeomAlgo",
        "TKBRep",
        "TKGeomBase",
        "TKG3d",
        "TKG2d",
        "TKMath",
        "TKernel",
    ];

    pub fn build() {
        let occt = match std::env::var_os("ORION_OCCT_ROOT") {
            // A prebuilt static OpenCASCADE 7.8 (same layout as the one occt-sys installs).
            Some(root) => std::path::PathBuf::from(root),
            None => {
                occt_sys::build_occt();
                occt_sys::occt_path()
            }
        };
        println!("cargo:rerun-if-env-changed=ORION_OCCT_ROOT");
        let lib_dir = find_lib_dir(&occt);
        println!("cargo:rustc-link-search=native={}", lib_dir.display());
        let available: Vec<String> = std::fs::read_dir(&lib_dir)
            .map(|d| {
                d.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        for lib in LIBS {
            // Toolkits the patched occt-sys build leaves out (visualisation) are skipped.
            if available
                .iter()
                .any(|f| f.contains(lib) && !f.contains(&format!("{lib}X")))
            {
                println!("cargo:rustc-link-lib=static={lib}");
            }
        }
        let target = std::env::var("TARGET").unwrap_or_default();
        if target.contains("windows") {
            println!("cargo:rustc-link-lib=dylib=user32");
            println!("cargo:rustc-link-lib=dylib=advapi32");
        } else {
            println!("cargo:rustc-link-lib=dylib=pthread");
            println!("cargo:rustc-link-lib=dylib=dl");
        }

        cxx_build::bridge("src/bin/orion_step.rs")
            .file("cpp/step_shim.cpp")
            .include("cpp")
            .include(occt.join("include"))
            .include(occt.join("include").join("opencascade"))
            .define("_USE_MATH_DEFINES", None)
            .flag_if_supported("-std=c++17")
            .flag_if_supported("/std:c++17")
            .flag_if_supported("/EHsc")
            .compile("orion-step-shim");
        println!("cargo:rerun-if-changed=cpp/step_shim.cpp");
        println!("cargo:rerun-if-changed=cpp/step_shim.h");
        println!("cargo:rerun-if-changed=src/bin/orion_step.rs");
    }

    fn find_lib_dir(root: &std::path::Path) -> std::path::PathBuf {
        for candidate in ["lib", "win64/vc14/lib", "win64/vc14/libd"] {
            let dir = root.join(candidate);
            if dir.is_dir() {
                return dir;
            }
        }
        root.join("lib")
    }
}
