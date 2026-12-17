//! ADV-33 on the real solver: a particle released at rest into a uniform flow approaches the flow
//! velocity with the Stokes relaxation time `tau = rho_p d^2 / (18 mu)`. ORION writes the cloud
//! files (`icing::write_cloud_files` with a zero release velocity), OpenFOAM v2406's
//! `uncoupledKinematicParcelFoam` tracks the particle, and its velocity at t = 0.5, 1, 2 and 3 tau is
//! compared with `U (1 - exp(-t / tau))`; the relaxation time fitted from each sample must be
//! within 5 percent of `tau`.
//!
//! The particle is scaled (density 7.2e6 kg/m3, d = 50 um, air viscosity 1e-3 Pa s) so that tau is
//! 1 s and the particle Reynolds number is at most 0.05, where `sphereDrag` is Stokes drag within
//! 2 percent. Sand, dust and sprays in real air use the same writer.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_33_particle_relaxation -- --ignored --nocapture`.

use case_writer::icing::{
    write_cloud_files, DropletCase, IcingCondition, IcingEnvelope, ReleaseWindow,
};
use std::path::Path;
use std::process::Command;

const MU: f64 = 1.0e-3;
const D: f64 = 5.0e-5;
const RHO_P: f64 = 7.2e6;
const U: f64 = 1.0;

fn run(dir: &Path, program: &str, args: &[&str]) -> String {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{program} failed:\n{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    text
}

fn write(dir: &Path, rel: &str, body: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let object = path.file_name().unwrap().to_string_lossy().to_string();
    let class = match object.as_str() {
        "U" => "volVectorField",
        "p" | "T" => "volScalarField",
        _ => "dictionary",
    };
    let head = format!(
        "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {class};\n    object {object};\n}}\n"
    );
    std::fs::write(path, format!("{head}{body}")).unwrap();
}

/// The first vector of a lagrangian field file written as `1((x y z))`.
fn first_vector(path: &Path) -> [f64; 3] {
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| panic!("no {}", path.display()));
    let at = text
        .find("((")
        .unwrap_or_else(|| panic!("no vector in {}", path.display()));
    let inner = &text[at + 2..];
    let inner = &inner[..inner.find("))").expect("closing brackets")];
    let v: Vec<f64> = inner
        .split_whitespace()
        .map(|n| n.parse().expect("number"))
        .collect();
    [v[0], v[1], v[2]]
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_33_particle_in_uniform_flow_relaxes_with_the_stokes_time_within_5_percent() {
    let tau = RHO_P * D * D / (18.0 * MU);
    assert!((tau - 1.0).abs() < 1e-9);
    let dir = std::env::temp_dir().join(format!("orion-adv33-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();

    // A 5 m x 1 m x 0.1 m box with uniform flow (potentialFoam gives phi).
    write(
        &dir,
        "system/blockMeshDict",
        "scale 1;\nvertices ((0 0 0) (5 0 0) (5 1 0) (0 1 0) (0 0 0.1) (5 0 0.1) (5 1 0.1) (0 1 0.1));\n\
         blocks (hex (0 1 2 3 4 5 6 7) (100 4 1) simpleGrading (1 1 1));\nedges ();\n\
         boundary (inlet {type patch; faces ((0 4 7 3));} outlet {type patch; faces ((1 2 6 5));}\n\
         sides {type patch; faces ((0 1 5 4) (3 7 6 2));} frontAndBack {type empty; faces ((0 3 2 1) (4 5 6 7));});\n",
    );
    write(&dir, "system/controlDict", "application uncoupledKinematicParcelFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime 4;\ndeltaT 0.001;\nwriteControl runTime;\nwriteInterval 0.5;\nwriteFormat ascii;\nwritePrecision 8;\ntimeFormat general;\ntimePrecision 6;\n");
    write(&dir, "system/fvSchemes", "ddtSchemes { default Euler; }\ngradSchemes { default Gauss linear; }\ndivSchemes { default none; }\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n");
    write(&dir, "system/fvSolution", "solvers { Phi { solver GAMG; smoother GaussSeidel; tolerance 1e-10; relTol 0; } p { solver GAMG; smoother GaussSeidel; tolerance 1e-10; relTol 0; } }\npotentialFlow { nNonOrthogonalCorrectors 2; }\n");
    write(&dir, "0/U", "dimensions [0 1 -1 0 0 0 0];\ninternalField uniform (1 0 0);\nboundaryField { inlet { type fixedValue; value uniform (1 0 0); } outlet { type zeroGradient; } sides { type slip; } frontAndBack { type empty; } }\n");
    write(&dir, "0/p", "dimensions [1 -1 -2 0 0 0 0];\ninternalField uniform 100000;\nboundaryField { inlet { type zeroGradient; } outlet { type fixedValue; value uniform 100000; } sides { type zeroGradient; } frontAndBack { type empty; } }\n");
    write(&dir, "0/T", "dimensions [0 0 0 1 0 0 0];\ninternalField uniform 347.6;\nboundaryField { inlet { type fixedValue; value uniform 347.6; } outlet { type zeroGradient; } sides { type zeroGradient; } frontAndBack { type empty; } }\n");

    let case = DropletCase {
        condition: IcingCondition {
            envelope: IcingEnvelope::OutsideEnvelopes,
            liquid_water_content_g_m3: 1.0,
            median_volume_diameter_um: D * 1e6,
            temperature_c: 20.0,
            exposure_s: 10.0,
        },
        speed_m_s: U,
        flow_direction: [1.0, 0.0, 0.0],
        pressure_pa: 1.0e5,
        droplet_density_kg_m3: RHO_P,
        air_viscosity_pa_s: Some(MU),
        window: ReleaseWindow {
            origin: [0.05, 0.495, 0.05],
            u_extent: [0.0, 0.01, 0.0],
            u_count: 1,
            v_extent: [0.0; 3],
            v_count: 1,
            depth_m: 0.1,
        },
        // A particle that enters the flow at rest.
        release_velocity_m_s: Some([0.0; 3]),
        gravity_m_s2: [0.0; 3],
        delta_t_s: 0.001,
        end_time_s: 4.0,
        ice_patches: Vec::new(),
    };
    write_cloud_files(&dir, &case).expect("ORION writes the particle case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "potentialFoam", &["-writePhi"]);
    run(&dir, "uncoupledKinematicParcelFoam", &[]);

    for (time, t_over_tau) in [("0.5", 0.5), ("1", 1.0), ("2", 2.0), ("3", 3.0)] {
        let u = first_vector(&dir.join(format!("{time}/lagrangian/kinematicCloud/U")))[0];
        let expected = U * (1.0 - (-t_over_tau * 1.0f64).exp());
        // The relaxation time that this sample implies.
        let fitted_tau = -t_over_tau / (1.0 - u / U).ln();
        let error = (fitted_tau - tau).abs() / tau;
        println!(
            "t = {time} tau: u = {u:.4} (expected {expected:.4}), fitted tau {fitted_tau:.4}, error {:.2} percent",
            error * 100.0
        );
        if std::env::var("ORION_ADV33_KEEP").is_ok() {
            println!("kept {}", dir.display());
        }
        assert!(error < 0.05, "t = {time}: u {u} vs {expected}");
    }
    if std::env::var("ORION_ADV33_KEEP").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    }
}
