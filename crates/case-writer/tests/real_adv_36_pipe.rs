//! ADV-36 on the real solver: ORION writes the wedge pipe case (`pipe::write_pipe_case`),
//! OpenFOAM v2406's `blockMesh` and `simpleFoam` solve it, and the friction factor over the
//! developed length (`pipe::measured_friction_factor`) is compared with the Moody chart value
//! (laminar `64 / Re`, turbulent Colebrook-White) for water at stated Reynolds numbers; each must
//! be within 3 percent.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_36_pipe -- --ignored --nocapture`.

use case_writer::pipe::{
    measured_friction_factor, write_pipe_case, Fluid, PipeDrive, PipeSpec, Regime,
};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str) -> String {
    let out = Command::new(program)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{program} failed:\n{}\n{}",
        text.chars()
            .rev()
            .take(3000)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>(),
        String::from_utf8_lossy(&out.stderr)
    );
    text
}

fn water_pipe(re: f64, length_m: f64, roughness_m: f64) -> PipeSpec {
    let fluid = Fluid::water_20c();
    let d = 0.05;
    let u = re * fluid.viscosity_pa_s / (fluid.density_kg_m3 * d);
    PipeSpec {
        diameter_m: d,
        length_m,
        roughness_m,
        developed_inlet: false,
        fluid,
        drive: PipeDrive::FlowRate(u * std::f64::consts::PI * d * d / 4.0),
    }
}

fn check(tag: &str, spec: PipeSpec, limit: f64) {
    let dir = std::env::temp_dir().join(format!("orion-adv36-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let summary = write_pipe_case(&dir, &spec).expect("case written");
    run(&dir, "blockMesh");
    let log = run(&dir, "simpleFoam");
    let converged = log.contains("SIMPLE solution converged");
    let f = measured_friction_factor(&dir, &spec).expect("friction factor");
    let moody = summary.friction_factor;
    let error = (f - moody).abs() / moody * 100.0;
    println!(
        "ADV-36 {tag}: Re {:.0} ({}) mesh {}x{} converged {converged}: measured f {f:.5}, Moody {moody:.5}, error {error:.2} percent",
        summary.reynolds,
        summary.regime.label(),
        summary.mesh.axial_cells,
        summary.mesh.radial_cells,
    );
    assert!(
        error < limit,
        "{tag}: friction factor error {error:.2} percent"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_36_water_pipe_friction_factor_is_within_3_percent_of_the_moody_chart() {
    let laminar = water_pipe(1000.0, 7.0, 0.0);
    assert_eq!(laminar.regime(), Regime::Laminar);
    check("laminar", laminar, 3.0);
    // A smooth turbulent pipe resolves the wall with k-omega SST (the standard k-epsilon model
    // with wall functions gave 2 to 3.4 percent below the chart); the limit is the
    // requirement's 3 percent.
    check("turbulent-5e4", water_pipe(50_000.0, 4.0, 0.0), 3.0);
    check("turbulent-5e5", water_pipe(500_000.0, 4.0, 0.0), 3.0);
}

/// ADV-38: a shear-thinning power-law fluid (n = 0.6) in a laminar pipe: the developed velocity
/// profile of the solved case matches `U (3n+1)/(n+1) (1 - (r/R)^((n+1)/n))` within 2 percent of
/// the centreline velocity, and the friction factor `64 / Re` of the generalised Reynolds number.
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_38_power_law_pipe_profile_is_within_2_percent_of_the_analytic_result() {
    // Density 1000, 50 mm pipe: shear-thinning K = 0.5 Pa s^n, n = 0.6 at 0.15 m/s, and
    // shear-thickening K = 0.05, n = 1.4 at 0.5 m/s.
    power_law_case("thinning", 0.5, 0.6, 0.15);
    power_law_case("thickening", 0.05, 1.4, 0.5);
}

fn power_law_case(tag: &str, k: f64, n: f64, u: f64) {
    use case_writer::pipe::{measured_velocity_profile, PowerLaw};
    let fluid = Fluid::power_law("Power-law fluid", 1000.0, k, n);
    let d = 0.05;
    let spec = PipeSpec {
        diameter_m: d,
        length_m: 3.0,
        roughness_m: 0.0,
        developed_inlet: false,
        fluid,
        drive: PipeDrive::FlowRate(u * std::f64::consts::PI * d * d / 4.0),
    };
    assert_eq!(
        spec.fluid.power_law,
        Some(PowerLaw {
            consistency: k,
            index: n
        })
    );
    assert_eq!(spec.regime(), Regime::Laminar);
    let dir = std::env::temp_dir().join(format!("orion-adv38-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let summary = write_pipe_case(&dir, &spec).expect("case written");
    run(&dir, "blockMesh");
    let log = run(&dir, "simpleFoam");
    assert!(log.contains("SIMPLE solution converged"));
    let profile = measured_velocity_profile(&dir, &spec).expect("profile");
    let centre = spec.analytic_profile(0.0);
    let mut worst: f64 = 0.0;
    for (r, measured) in &profile {
        let expected = spec.analytic_profile(*r);
        worst = worst.max((measured - expected).abs() / centre * 100.0);
    }
    let f = measured_friction_factor(&dir, &spec).expect("friction factor");
    println!(
        "ADV-38 {tag}: n {n}, Re {:.1}, profile worst error {worst:.2} percent of the centreline velocity, friction factor {f:.4} vs {:.4}",
        summary.reynolds, summary.friction_factor
    );
    assert!(worst < 2.0, "profile error {worst:.2} percent");
    assert!(((f - summary.friction_factor) / summary.friction_factor).abs() < 0.03);
    std::fs::remove_dir_all(&dir).ok();
}

/// ADV-37 on the real solver: the mass flow balance of a solved pipe is under 0.1 percent, and
/// the static pressure drop of the laminar pipe from a uniform inlet is `f L / D + K(inf)` dynamic
/// heads (K(inf) = 1.28, Shah and London 1978) within 3 percent.
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_37_pipe_balances_mass_and_gives_the_pressure_drop() {
    use post_processing::flow_balance::{flow_balance, pressure_loss};
    for (tag, spec, entrance_k) in [
        ("laminar", water_pipe(1000.0, 7.0, 0.0), Some(1.28)),
        ("turbulent", water_pipe(50_000.0, 4.0, 0.0), None),
    ] {
        let dir = std::env::temp_dir().join(format!("orion-adv37-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let summary = write_pipe_case(&dir, &spec).expect("case written");
        run(&dir, "blockMesh");
        run(&dir, "simpleFoam");
        let density = spec.fluid.density_kg_m3;
        let balance = flow_balance(&dir, density).expect("flow balance");
        let loss =
            pressure_loss(&dir, &balance, "inlet", "outlet", density, true).expect("pressure loss");
        let dynamic = 0.5 * density * summary.mean_velocity_m_s.powi(2);
        let expected_static = (summary.friction_factor * spec.length_m / spec.diameter_m
            + entrance_k.unwrap_or(f64::NAN))
            * dynamic;
        println!(
            "ADV-37 {tag}: imbalance {:.5} percent, inflow {:.5e} kg/s, static drop {:.3} Pa (expected {:.3}), total drop {:.3} Pa, K {:.3}",
            balance.imbalance_percent,
            balance.inflow,
            loss.static_drop_pa,
            expected_static,
            loss.total_drop_pa,
            loss.loss_coefficient
        );
        assert!(balance.imbalance_percent < 0.1);
        // The wedge case is a 5 degree sector: its inlet patch is that sector's area.
        let inlet = balance.patches.iter().find(|p| p.name == "inlet").unwrap();
        let q = summary.mean_velocity_m_s * inlet.area_m2 * density;
        assert!(
            (balance.inflow - q).abs() / q < 0.001,
            "inflow {} vs {q}",
            balance.inflow
        );
        if entrance_k.is_some() {
            assert!((loss.static_drop_pa - expected_static).abs() / expected_static < 0.03);
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}

/// ADV-37 on the real solver: the loss of a 90 degree bend (r/D = 1.5, water, Re 100000) is the
/// total pressure drop of the bend case less that of the straight pipe of the same centre-line
/// length, over the dynamic head of the bulk velocity, plus the friction of the bend's own length;
/// it must be within 10 percent of the Rennels, Miller and Ito handbook coefficients.
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_37_90_degree_bend_loss_coefficient() {
    use case_writer::pipe_bend::{write_bend_case, BendSpec};
    use post_processing::flow_balance::{flow_balance, pressure_loss};
    let d = 0.05;
    let fluid = Fluid::water_20c();
    let u = 1e5 * fluid.viscosity_pa_s / (fluid.density_kg_m3 * d);
    let bend = BendSpec {
        pipe: PipeSpec {
            diameter_m: d,
            length_m: 1.0,
            roughness_m: 0.0,
            developed_inlet: false,
            fluid: fluid.clone(),
            drive: PipeDrive::FlowRate(u * std::f64::consts::PI * d * d / 4.0),
        },
        bend_radius_m: 1.5 * d,
        inlet_length_m: 1.0,
        outlet_length_m: 1.0,
    };
    let root = std::env::temp_dir().join(format!("orion-adv37-bend-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let density = fluid.density_kg_m3;
    let solve = |dir: &Path| {
        if !dir.join("constant/polyMesh/points").is_file() {
            run(dir, "blockMesh");
        }
        let log = run(dir, "simpleFoam");
        let balance = flow_balance(dir, density).expect("flow balance");
        let loss = pressure_loss(dir, &balance, "inlet", "outlet", density, true).expect("loss");
        (balance, loss, log.contains("SIMPLE solution converged"))
    };
    let bend_dir = root.join("bend");
    write_bend_case(&bend_dir, &bend).expect("bend case");
    run(&bend_dir, "blockMesh");
    let check = run(&bend_dir, "checkMesh");
    assert!(
        check.contains("Mesh OK"),
        "{}",
        &check[check.len().saturating_sub(1500)..]
    );
    let (balance, bend_loss, bend_converged) = solve(&bend_dir);
    let straight_dir = root.join("straight");
    // The same model as the bend (k-epsilon with wall functions), so the difference is the bend.
    case_writer::pipe::write_pipe_case_with(
        &straight_dir,
        &bend.straight_equivalent(),
        case_writer::pipe::WallTreatment::WallFunctions,
    )
    .expect("straight case");
    let (_, straight_loss, straight_converged) = solve(&straight_dir);
    let dynamic = 0.5 * density * u * u;
    let k = (bend_loss.total_drop_pa - straight_loss.total_drop_pa) / dynamic;
    // Handbook bend losses include the friction of the bend's own length, so it is added back
    // (Moody friction factor, as the handbooks do). Values for a 90 degree bend, r/D 1.5, Re
    // 100000, smooth, from python-fluids 1.x `bend_rounded`: Rennels, Miller, Ito.
    let f = bend.pipe.friction_factor();
    let k_with_friction = k + f * bend.arc_length_m() / d;
    let handbook = [("Rennels", 0.2253), ("Miller", 0.2449), ("Ito", 0.2270)];
    println!(
        "ADV-37 bend: balance {:.5} percent, converged {bend_converged}/{straight_converged}, total drop bend {:.2} Pa, straight {:.2} Pa, bend loss beyond straight pipe {k:.3}, with the bend's friction {k_with_friction:.3}; handbook {handbook:?}",
        balance.imbalance_percent, bend_loss.total_drop_pa, straight_loss.total_drop_pa,
    );
    assert!(balance.imbalance_percent < 0.1);
    for (name, value) in handbook {
        let error = (k_with_friction - value).abs() / value * 100.0;
        assert!(
            error < 10.0,
            "{name}: {value}, bend {k_with_friction:.3}, error {error:.1} percent"
        );
    }
    std::fs::remove_dir_all(&root).ok();
}

/// ADV-39 on the real solver: a developed (mapped) inlet. The inlet takes its profile from the
/// section at 90 percent of the pipe, so after the solution has converged the exit profile is the
/// inlet profile: it must differ by less than 1 percent of the peak velocity. The same pipes with
/// a uniform inlet differ by far more (a short pipe is still developing at its exit).
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_39_developed_inlet_gives_an_exit_profile_equal_to_the_inlet_profile() {
    use case_writer::pipe::exit_profile_difference;
    for (tag, re, length) in [("laminar", 1000.0, 1.0), ("turbulent", 50_000.0, 1.0)] {
        let mut spec = water_pipe(re, length, 0.0);
        spec.developed_inlet = true;
        let dir = std::env::temp_dir().join(format!("orion-adv39-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_pipe_case(&dir, &spec).expect("case written");
        run(&dir, "blockMesh");
        let log = run(&dir, "simpleFoam");
        let converged = log.contains("SIMPLE solution converged");
        let difference = exit_profile_difference(&dir, &spec).expect("profile difference");
        // The same pipe with a uniform inlet, for comparison.
        let mut uniform = spec.clone();
        uniform.developed_inlet = false;
        let udir = std::env::temp_dir().join(format!("orion-adv39u-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&udir).ok();
        write_pipe_case(&udir, &uniform).expect("case written");
        run(&udir, "blockMesh");
        run(&udir, "simpleFoam");
        let (uniform_inlet_peak, uniform_exit_peak) = uniform_peaks(&udir, &uniform);
        println!(
            "ADV-39 {tag}: Re {re}, converged {converged}, exit profile differs from the inlet profile by {:.3} percent of the peak (uniform inlet: inlet peak {uniform_inlet_peak:.4}, exit peak {uniform_exit_peak:.4} m/s)",
            difference * 100.0
        );
        assert!(converged, "{tag} did not converge");
        assert!(
            difference < 0.01,
            "{tag}: {:.3} percent",
            difference * 100.0
        );
        // The profile that repeats itself is the developed one: the parabola for laminar flow,
        // and for turbulent flow a centreline 1.15 to 1.25 times the mean (1.2 at this Re).
        let profile = case_writer::pipe::measured_velocity_profile(&dir, &spec).expect("profile");
        let peak = profile.iter().map(|p| p.1).fold(0.0, f64::max);
        if re < 2300.0 {
            let worst = profile
                .iter()
                .map(|(r, u)| (u - spec.analytic_profile(*r)).abs() / spec.analytic_profile(0.0))
                .fold(0.0, f64::max);
            println!("ADV-39 {tag}: developed profile differs from the parabola by {:.3} percent of the centreline velocity", worst * 100.0);
            assert!(
                worst < 0.01,
                "{tag}: parabola error {:.3} percent",
                worst * 100.0
            );
        } else {
            let ratio = peak / spec.mean_velocity();
            println!("ADV-39 {tag}: centreline over mean {ratio:.3}");
            assert!((1.15..1.25).contains(&ratio), "{tag}: {ratio}");
        }
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&udir).ok();
    }
}

/// The uniform inlet velocity and the largest velocity in the last cell column of a case.
fn uniform_peaks(dir: &Path, spec: &PipeSpec) -> (f64, f64) {
    let mesh = spec.mesh();
    let (nx, ny) = (mesh.axial_cells, mesh.radial_cells);
    let profile = case_writer::pipe::measured_velocity_profile(dir, spec).expect("profile");
    assert_eq!(profile.len(), ny);
    let _ = nx;
    (
        spec.mean_velocity(),
        profile.iter().map(|p| p.1).fold(0.0, f64::max),
    )
}

/// NUM-03 on the real solver: the momentum balance of the laminar water pipe (Re 1000, a
/// uniform inlet, developed by the outlet) with its `wallShearStress` field. The report's
/// residual over its largest term (the imbalance) stays under 1 percent, the mass imbalance under
/// 0.1 percent, and the axial wall force equals an independent calculation from the area-averaged
/// pressures of the inlet and outlet (the `surfaceAverage` function object, not the face values
/// the balance sums) and the analytic momentum-flux change of a Poiseuille profile that develops
/// from a uniform one (`rho Q U (4/3 - 1)`): within 3 percent. An incompressible solver's energy
/// balance is reported as not computed.
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_num_03_pipe_balances_momentum() {
    use post_processing::domain_balance::{domain_balance, EnergyBalance};
    use post_processing::flow_balance::{flow_balance, patch_average_pressure};
    let spec = water_pipe(1000.0, 7.0, 0.0);
    let dir = std::env::temp_dir().join(format!("orion-num03-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let summary = write_pipe_case(&dir, &spec).expect("case written");
    run(&dir, "blockMesh");
    run(&dir, "simpleFoam");
    let post = Command::new("simpleFoam")
        .args(["-postProcess", "-func", "wallShearStress", "-latestTime"])
        .current_dir(&dir)
        .output()
        .expect("simpleFoam -postProcess starts");
    assert!(post.status.success(), "wallShearStress failed");
    let density = spec.fluid.density_kg_m3;
    let mass = flow_balance(&dir, density).expect("mass balance");
    let balance = domain_balance(&dir, density, false).expect("domain balance");
    let m = &balance.momentum;
    println!("{}", balance.report());
    assert!(mass.imbalance_percent < 0.1, "{}", mass.imbalance_percent);
    assert!(m.viscous_included);
    assert!(
        m.imbalance_percent < 1.0,
        "momentum imbalance {} percent",
        m.imbalance_percent
    );
    let inlet = mass.patches.iter().find(|p| p.name == "inlet").unwrap();
    let a = inlet.area_m2;
    let q = summary.mean_velocity_m_s * a;
    let dp = (patch_average_pressure(&dir, "inlet").unwrap()
        - patch_average_pressure(&dir, "outlet").unwrap())
        * density;
    let independent = dp * a - density * q * summary.mean_velocity_m_s * (4.0 / 3.0 - 1.0);
    let relative = (m.wall_force[0] - independent).abs() / independent.abs();
    println!(
        "axial wall force {:.6e} N, independent {independent:.6e} N ({:.2} percent)",
        m.wall_force[0],
        relative * 100.0
    );
    assert!(
        relative < 0.03,
        "wall force {} vs {independent}",
        m.wall_force[0]
    );
    assert!(matches!(balance.energy, EnergyBalance::NotComputed(_)));
    std::fs::remove_dir_all(&dir).ok();
}
