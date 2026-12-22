//! MSH-34, opt-in: real snappyHexMesh runs (OpenFOAM v2406) that show the documented failure
//! patterns, the remedy ORION's Suggested Fix rule table (`suggested_fix::suggest_fix`) gives
//! for each, and the re-mesh with that remedy applied.
//!
//! Gate: `ORION_REAL_MSH34=1` (OpenFOAM at `ORION_REAL_MSH34_OPENFOAM`, default
//! `/usr/lib/openfoam/openfoam2406`). `ORION_REAL_MSH34_ONLY=<scenario>` runs one scenario.
//! On Linux a `wsl.exe` shim is put on PATH (as in `real_msh18_estimate`).
//!
//! `ORION_REAL_MSH34=1 cargo test -p meshing --test real_msh34_suggested_fix -- --nocapture`

use geometry::domain::DomainBox;
use geometry::mesh::TriangleMesh;
use geometry::patch::PatchSet;
use meshing::case_writer::{write_case, LengthUnit, MeshSettings};
use meshing::poly_topology::PolyTopology;
use meshing::resolution_defaults::default_settings;
use meshing::runner::MeshRunOutcome;
use meshing::suggested_fix::{
    layer_check_illegal_faces, suggest_fix, SettingsChange, SuggestedFix,
    LOW_LAYER_COVERAGE_PERCENT,
};
use std::path::Path;
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

mod common;
use common::{case_root, extrude, install_wsl_shim};

struct Run {
    outcome: MeshRunOutcome,
    fix: Option<SuggestedFix>,
    coverage: Option<f64>,
    illegal: Vec<u64>,
    snap_failed: bool,
}

fn mesh(
    root: &Path,
    name: &str,
    (surface, patches): &(TriangleMesh, PatchSet),
    settings: &MeshSettings,
    installation: &OpenFoamInstallation,
    loosen_quality: bool,
) -> Run {
    let domain = DomainBox {
        upstream_chords: 5.0,
        downstream_chords: 5.0,
        ..Default::default()
    };
    let bbox = surface.bounding_box();
    let material_point = [
        bbox.min[0] - 1.0,
        0.5 * (bbox.min[1] + bbox.max[1]),
        0.5 * (bbox.min[2] + bbox.max[2]),
    ];
    let case = root.join(name);
    let _ = std::fs::remove_dir_all(&case);
    write_case(
        &case,
        surface,
        LengthUnit::Metre,
        &domain,
        &[],
        patches,
        material_point,
        settings,
    )
    .unwrap_or_else(|e| panic!("{name}: write_case: {e}"));
    if loosen_quality {
        loosen_quality_limits(&case);
    }
    let mut bridge = Wsl2Bridge::for_installation(installation);
    let stop = std::sync::atomic::AtomicBool::new(false);
    let started = std::time::Instant::now();
    let outcome = meshing::runner::run_mesh_sequence(&mut bridge, installation, &case, 1, &stop);
    assert!(
        outcome.stage_failed.is_none(),
        "{name}: {:?} {:?}\n{}",
        outcome.stage_failed,
        outcome.failure_cause,
        outcome.log_text
    );
    std::fs::write(case.join("orion-mesh.log"), &outcome.log_text).unwrap();
    let topology = if outcome.checks.iter().all(|c| c.passed) {
        None
    } else {
        Some(PolyTopology::load(&case).unwrap())
    };
    let fix = suggest_fix(
        &outcome.checks,
        &outcome.log_text,
        surface,
        topology.as_ref(),
        settings,
    );
    let coverage = meshing::layer_coverage::parse_wall_face_coverage(&outcome.log_text)
        .map(|c| 100.0 * c.extruded_faces as f64 / c.total_faces.max(1) as f64);
    let run = Run {
        illegal: layer_check_illegal_faces(&outcome.log_text),
        snap_failed: outcome.log_text.contains("Did not successfully snap mesh."),
        coverage,
        fix,
        outcome,
    };
    println!(
        "{name}: {:.0?}, cells {}, failed checks {:?}, first {:?}, coverage {:?}, layer illegal {:?}, snap warning {}, fix {:?}",
        started.elapsed(),
        PolyTopology::load(&case).map(|t| t.n_cells()).unwrap_or(0),
        run.outcome.checks.iter().filter(|c| !c.passed).map(|c| c.name.clone()).collect::<Vec<_>>(),
        meshing::suggested_fix::first_iteration_coverage_percent(&run.outcome.log_text),
        run.coverage,
        run.illegal,
        run.snap_failed,
        run.fix.as_ref().map(|f| f.change),
    );
    run
}

#[test]
fn real_msh_34_suggested_fix_patterns() {
    if std::env::var("ORION_REAL_MSH34").as_deref() != Ok("1") {
        eprintln!("skipped: set ORION_REAL_MSH34=1 (needs OpenFOAM v2406)");
        return;
    }
    let openfoam = std::env::var("ORION_REAL_MSH34_OPENFOAM")
        .unwrap_or_else(|_| "/usr/lib/openfoam/openfoam2406".to_string());
    let root = case_root("msh34");
    std::fs::create_dir_all(&root).unwrap();
    install_wsl_shim();
    let installation = OpenFoamInstallation::new("Ubuntu", openfoam, OpenFoamVersion::V2406);
    let only = std::env::var("ORION_REAL_MSH34_ONLY").ok();
    let want = |s: &str| only.as_deref().is_none_or(|o| o == s);

    let mut failures: Vec<String> = Vec::new();
    let mut check = |ok: bool, what: String| {
        println!("{} {what}", if ok { "PASS" } else { "FAIL" });
        if !ok {
            failures.push(what);
        }
    };
    let star = star();

    // Pattern 3: snapping does not converge with too few snap iterations.
    if want("snap") {
        let mut s = default_settings(&star.0, &star.1);
        s.stages.add_layers = false;
        s.tuning.n_solve_iter = 1;
        s.tuning.n_relax_iter = 1;
        s.tuning.n_feature_snap_iter = 1;
        let before = mesh(&root, "snap", &star, &s, &installation, false);
        let fix = before.fix.clone();
        check(
            before.snap_failed
                && fix.as_ref().map(|f| f.change)
                    == Some(SettingsChange::SnapIterations {
                        from: [1, 1, 1],
                        to: [60, 10, 20],
                    }),
            format!("pattern 3 (snap not converged) -> more snap iterations: {fix:?}"),
        );
        if let Some(fix) = fix {
            fix.change.apply(&mut s);
            let after = mesh(&root, "snap-fixed", &star, &s, &installation, false);
            check(
                !after.snap_failed,
                "pattern 3 remedy applied: snapping converges".to_string(),
            );
        }
    }

    // Pattern 4: on the star's sharp concave and convex edges snappyHexMesh removes layers
    // that break its quality limits.
    if want("quality") {
        let mut s = default_settings(&star.0, &star.1);
        s.stages.add_layers = true;
        let before = mesh(&root, "quality", &star, &s, &installation, false);
        let c0 = before.coverage.unwrap_or(100.0);
        check(
            c0 < LOW_LAYER_COVERAGE_PERCENT
                && before.illegal.iter().any(|&n| n > 0)
                && before.fix.as_ref().map(|f| f.change)
                    == Some(SettingsChange::RelaxedLayerQuality),
            format!(
                "pattern 4 (layers removed for quality, {c0:.1}%) -> relaxed quality: {:?}",
                before.fix
            ),
        );
        if let Some(fix) = before.fix {
            fix.change.apply(&mut s);
            let after = mesh(&root, "quality-fixed", &star, &s, &installation, false);
            let c1 = after.coverage.unwrap_or(0.0);
            check(
                c1 > c0 + 2.0 && after.outcome.passes_quality_gate(),
                format!("pattern 4 remedy applied: coverage {c0:.1}% -> {c1:.1}%, gate passes"),
            );
            if let Some(next) = after.fix {
                next.change.apply(&mut s);
                let third = mesh(&root, "quality-then", &star, &s, &installation, false);
                println!(
                    "then {:?}: coverage {c1:.1}% -> {:.1}%",
                    next.change,
                    third.coverage.unwrap_or(0.0)
                );
            }
        }
    }

    // Pattern 5: a triangular prism's edges bend the surface by 90 and 120 degrees, more than
    // the layer featureAngle of 60, so layers are left out there from the first iteration.
    // Relaxed quality is already on, so pattern 4 has nothing left to give.
    if want("corners") {
        let h = 0.5 * 3f64.sqrt();
        let ring = vec![[0.0, 0.0], [1.0, 0.0], [0.5, h]];
        let prism = extrude(&ring, [0.5, h / 3.0], 0.4);
        let mut s = default_settings(&prism.0, &prism.1);
        s.stages.add_layers = true;
        s.tuning.relaxed_quality = true;
        // One level coarser than the default, so the edges hold a larger share of the faces.
        for l in &mut s.surface_levels {
            l.min = l.min.saturating_sub(1);
            l.max = l.max.saturating_sub(1);
        }
        let before = mesh(&root, "corners", &prism, &s, &installation, false);
        let c0 = before.coverage.unwrap_or(100.0);
        check(
            c0 < LOW_LAYER_COVERAGE_PERCENT
                && before.fix.as_ref().map(|f| f.change)
                    == Some(SettingsChange::LayerRelaxation {
                        feature_angle: (60, 130),
                        relax_iter: (3, 5),
                    }),
            format!(
                "pattern 5 (layers stopped at corners, {c0:.1}%) -> layer relaxation: {:?}",
                before.fix
            ),
        );
        if let Some(fix) = before.fix {
            fix.change.apply(&mut s);
            let after = mesh(&root, "corners-fixed", &prism, &s, &installation, false);
            let c1 = after.coverage.unwrap_or(0.0);
            check(
                c1 > c0 + 2.0 && after.outcome.passes_quality_gate(),
                format!("pattern 5 remedy applied: coverage {c0:.1}% -> {c1:.1}%, gate passes"),
            );
        }
    }

    // Pattern 1: a thin wedge's 4.6-degree tip, meshed with snappyHexMesh's own quality limits
    // loosened, keeps cells over 70 degrees non-orthogonal at the tip and trailing edges.
    if want("feature") {
        let ring = vec![[0.0, -0.04], [1.0, 0.0], [0.0, 0.04]];
        let wedge = extrude(&ring, [0.3, 0.0], 0.3);
        let mut s = default_settings(&wedge.0, &wedge.1);
        s.stages.add_layers = false;
        let before = mesh(&root, "feature", &wedge, &s, &installation, true);
        let from = s.surface_levels.iter().map(|l| l.max).min().unwrap();
        let failed = |r: &Run| {
            r.outcome
                .checks
                .iter()
                .find(|c| c.name == "Non-orthogonality" && !c.passed)
                .map_or(0, |c| c.failed_cells.len())
        };
        let n0 = failed(&before);
        check(
            n0 > 0
                && before.fix.as_ref().map(|f| f.change)
                    == Some(SettingsChange::FeatureRefinementLevel { from, to: from + 1 }),
            format!(
                "pattern 1 (non-orthogonality at a sharp feature, {n0} cells) -> feature level: {:?}",
                before.fix
            ),
        );
        if let Some(fix) = before.fix {
            fix.change.apply(&mut s);
            let after = mesh(&root, "feature-fixed", &wedge, &s, &installation, true);
            let n1 = failed(&after);
            check(
                n1 < n0,
                format!("pattern 1 remedy applied: non-orthogonal cells {n0} -> {n1}"),
            );
        }
    }

    // Pattern 2: surface skewness. snappyHexMesh enforces the skewness limits the gate uses, so
    // this needs its own limits loosened; the thin wedge, turned 11 degrees off the grid and
    // snapped with one smoothing-free pass, then keeps 4 cells over the limit (4.5), together
    // with other failures. Pattern 1 would rank first, so the rule is given the Skewness row alone.
    if want("skew") {
        let (sn, cs) = 11.0f64.to_radians().sin_cos();
        let ring: Vec<[f64; 2]> = [[0.0, -0.05], [1.0, 0.0], [0.0, 0.05]]
            .iter()
            .map(|p| [p[0] * cs - p[1] * sn, p[0] * sn + p[1] * cs])
            .collect();
        let wedge = extrude(&ring, [0.3, 0.0], 0.3);
        let mut s = default_settings(&wedge.0, &wedge.1);
        s.stages.add_layers = false;
        for l in &mut s.surface_levels {
            l.min = 2;
            l.max = 2;
        }
        s.tuning.n_smooth_patch = 0;
        s.tuning.n_solve_iter = 2;
        s.tuning.n_relax_iter = 1;
        s.tuning.n_feature_snap_iter = 1;
        let before = mesh(&root, "skew", &wedge, &s, &installation, true);
        let skew_cells = |r: &Run| {
            r.outcome
                .checks
                .iter()
                .find(|c| c.name == "Skewness" && !c.passed)
                .map_or(0, |c| c.failed_cells.len())
        };
        let n0 = skew_cells(&before);
        let only_skew: Vec<_> = before
            .outcome
            .checks
            .iter()
            .filter(|c| c.name == "Skewness")
            .cloned()
            .collect();
        let topology = PolyTopology::load(&root.join("skew")).unwrap();
        let fix = suggest_fix(
            &only_skew,
            &before.outcome.log_text,
            &wedge.0,
            Some(&topology),
            &s,
        );
        check(
            n0 > 0
                && fix.as_ref().map(|f| f.change)
                    == Some(SettingsChange::PatchSmoothing { from: 0, to: 3 }),
            format!("pattern 2 (skewness at the surface, {n0} cells) -> patch smoothing: {fix:?}"),
        );
        if let Some(fix) = fix {
            fix.change.apply(&mut s);
            let after = mesh(&root, "skew-fixed", &wedge, &s, &installation, true);
            let n1 = skew_cells(&after);
            check(
                n1 < n0,
                format!("pattern 2 remedy applied: skewed cells {n0} -> {n1}"),
            );
        }
    }

    if std::env::var("ORION_REAL_MSH34_KEEP").is_err() {
        let _ = std::fs::remove_dir_all(&root);
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// A five-pointed star prism: sharp convex and concave edges where layers struggle.
fn star() -> (TriangleMesh, PatchSet) {
    let ring: Vec<[f64; 2]> = (0..10)
        .map(|k| {
            let a = std::f64::consts::PI * k as f64 / 5.0;
            let r = if k % 2 == 0 { 0.5 } else { 0.2 };
            [r * a.cos(), r * a.sin()]
        })
        .collect();
    extrude(&ring, [0.0, 0.0], 0.3)
}

/// Loosens snappyHexMesh's own quality limits in the written dictionary, so cells that the
/// default limits would have stopped survive into the mesh checkMesh then checks — the way a
/// mesh made with looser hand-set limits arrives with failed quality rows.
fn loosen_quality_limits(case: &Path) {
    let path = case.join("system/snappyHexMeshDict");
    let mut text = std::fs::read_to_string(&path).unwrap();
    for (from, to) in [
        ("    maxNonOrtho 70;", "    maxNonOrtho 180;"),
        ("    maxBoundarySkewness 20;", "    maxBoundarySkewness -1;"),
        ("    maxInternalSkewness 4;", "    maxInternalSkewness -1;"),
        ("    maxConcave 80;", "    maxConcave 180;"),
        ("    minDeterminant 0.001;", "    minDeterminant -1;"),
        ("    minTwist 0.02;", "    minTwist -1;"),
    ] {
        assert!(text.contains(from), "{from}");
        text = text.replace(from, to);
    }
    std::fs::write(&path, text).unwrap();
}
