//! PST-08, opt-in: moments moved to another centre equal OpenFOAM's own forces output
//! computed about that centre.
//!
//! Make two copies of a solved case whose `<patch>_forces` function object differs only in
//! `CofR`, run `<solver> -postProcess -latestTime` in each, then run with
//! `ORION_REAL_FRAME_A=<copy A> ORION_REAL_FRAME_B=<copy B> ORION_REAL_FRAME_PATCH=<patch>
//! cargo test -p post-processing --test real_force_frame -- --ignored --nocapture`.

use post_processing::forces_reader::{read_forces_settings, read_patch_forces};

#[test]
#[ignore = "needs two solved OpenFOAM cases (ORION_REAL_FRAME_A/_B/_PATCH)"]
fn real_pst_08_moments_about_another_centre_match_openfoam() {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("set {k}"));
    let (a, b) = (
        std::path::PathBuf::from(var("ORION_REAL_FRAME_A")),
        std::path::PathBuf::from(var("ORION_REAL_FRAME_B")),
    );
    let patch = var("ORION_REAL_FRAME_PATCH");
    let patches = [patch.clone()];
    let centre_a = read_forces_settings(&a, &patches).unwrap().moment_centre;
    let centre_b = read_forces_settings(&b, &patches).unwrap().moment_centre;
    assert_ne!(centre_a, centre_b, "the two copies need different CofR");
    let moved = read_patch_forces(&a, &patch)
        .unwrap()
        .about(centre_a, centre_b);
    let theirs = read_patch_forces(&b, &patch).unwrap();
    let scale = theirs
        .moment
        .total()
        .iter()
        .chain(moved.moment.total().iter())
        .fold(0.0_f64, |m, v| m.max(v.abs()));
    for (ours, of) in [
        (moved.moment.pressure, theirs.moment.pressure),
        (moved.moment.viscous, theirs.moment.viscous),
    ] {
        for i in 0..3 {
            let d = (ours[i] - of[i]).abs();
            eprintln!(
                "component {i}: ORION {:.9e} OpenFOAM {:.9e}",
                ours[i], of[i]
            );
            // OpenFOAM writes about 6 significant figures.
            assert!(d <= 2e-5 * scale, "component {i}: {} vs {}", ours[i], of[i]);
        }
    }
    assert_eq!(moved.force, theirs.force);
}
