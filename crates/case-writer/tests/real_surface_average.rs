//! MON-06, opt-in: writes the surface-average function object for the patch `outlet` into a real
//! case's controlDict (`ORION_REAL_CASE=<case dir>`, e.g. pitzDaily), for a real solver to run;
//! `post-processing --test real_surface_values` then reads what it wrote.
//! Run with `ORION_REAL_CASE=<case> cargo test -p case-writer --test real_surface_average -- --ignored`.

use case_writer::function_objects::{apply_function_objects, FunctionObjectsConfig};

#[test]
#[ignore = "needs a real case (ORION_REAL_CASE)"]
fn real_case_gets_a_surface_average_on_its_outlet() {
    let case =
        std::path::PathBuf::from(std::env::var("ORION_REAL_CASE").expect("set ORION_REAL_CASE"));
    let file = case.join("system/controlDict");
    let text = std::fs::read_to_string(&file).unwrap();
    let config = FunctionObjectsConfig {
        surface_average_patches: Some(vec!["outlet".to_string()]),
        ..Default::default()
    };
    std::fs::write(&file, apply_function_objects(&text, &config)).unwrap();
}
