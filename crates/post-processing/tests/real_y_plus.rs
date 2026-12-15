//! PST-07, opt-in: on a real solved OpenFOAM case on which OpenFOAM's `yPlus` function object
//! has been run (`<solver> -postProcess -func yPlus -latestTime`, which writes the `yPlus`
//! field), ORION's y+ on every wall face equals the value OpenFOAM wrote.
//!
//! Run with `ORION_REAL_YPLUS_CASE=<case folder> cargo test -p post-processing --test
//! real_y_plus -- --ignored --nocapture`.

use std::sync::atomic::AtomicBool;

/// The `value` list of `patch` in a written `yPlus` field.
fn written_values(text: &str, patch: &str) -> Vec<f64> {
    let at = text
        .find(&format!("    {patch}\n"))
        .expect("the patch is in yPlus");
    let block = &text[at..];
    let block = &block[..block.find('}').unwrap()];
    let list = &block[block.find("List<scalar>").unwrap() + 12..];
    let open = list.find('(').unwrap();
    let count: usize = list[..open].trim().parse().unwrap();
    let values: Vec<f64> = list[open + 1..list.rfind(')').unwrap()]
        .split_whitespace()
        .map(|t| t.parse().unwrap())
        .collect();
    assert_eq!(values.len(), count);
    values
}

#[test]
#[ignore = "needs a solved OpenFOAM case with a written yPlus field (ORION_REAL_YPLUS_CASE)"]
fn real_pst_07_y_plus_matches_openfoams_y_plus_function_object() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_YPLUS_CASE").expect("set ORION_REAL_YPLUS_CASE"),
    );
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    assert_eq!(
        loaded.derived.y_plus_method,
        post_processing::derived_fields::YPlusMethod::OpenFoam
    );
    let text =
        post_processing::foam_files::read_field_text(&case.join(&loaded.time_name).join("yPlus"))
            .expect("run the yPlus function object first");
    let samples = loaded.derived.wall.expect("wall values");
    for patch in loaded.poly_mesh.wall_faces.keys() {
        let theirs = written_values(&text, patch);
        let ours: Vec<f64> = samples
            .iter()
            .filter(|s| &s.patch == patch)
            .map(|s| s.y_plus)
            .collect();
        assert_eq!(ours.len(), theirs.len());
        let worst = ours
            .iter()
            .zip(&theirs)
            .map(|(a, b)| (a - b).abs() / b.abs().max(1e-12))
            .fold(0.0, f64::max);
        let max_ours = ours.iter().copied().fold(f64::MIN, f64::max);
        let max_theirs = theirs.iter().copied().fold(f64::MIN, f64::max);
        eprintln!(
            "{patch}: {} faces, max y+ ORION {max_ours:.6} OpenFOAM {max_theirs:.6}, \
             worst face relative difference {worst:.2e}",
            ours.len()
        );
        // OpenFOAM writes 6 significant figures.
        assert!(worst < 1e-5, "{patch}: worst relative difference {worst}");
    }
}
