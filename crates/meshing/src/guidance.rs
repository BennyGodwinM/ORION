//! MSH-21 / MSH-22: meshing guidance for the turbulence approach.
//!
//! - MSH-21 (incompressible RANS): the first-cell y+ target for each wall treatment, the wake
//!   refinement, and a layer growth ratio below 1.3.
//! - MSH-22 (LES / DES): isotropic cells in the resolved region, the filter width (the cell
//!   size), and the cell size that resolves a chosen share (80 %) of the turbulent kinetic
//!   energy for a given integral length scale. The share comes from Pope's model spectrum
//!   (Pope, *Turbulent Flows*, 2000, eq. 6.246, high-Reynolds-number form with `f_η = 1`):
//!   `E(κ) ∝ κ^(-5/3) f_L(κL)`, `f_L(x) = (x / √(x² + c_L))^(5/3 + p0)`, `c_L = 6.78`,
//!   `p0 = 2`. The longitudinal integral length scale is `L11 = (π / 2u'²) ∫ E(κ)/κ dκ` with
//!   `u'² = 2k/3` (Pope eq. 6.211), which gives `L11 ≈ 0.43 L` for this spectrum. The
//!   smallest resolved wavelength is two cells, so a cell size `Δ` resolves wavenumbers up to
//!   `κ_c = π / Δ`.

/// MSH-21: the largest layer growth ratio the guidance recommends.
pub const MAX_GROWTH_RATIO: f64 = 1.3;

/// MSH-21: the wall treatments the guidance knows (as the Case Setup wizard offers them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallTreatment {
    WallFunctions,
    ResolveWall,
}

/// MSH-21: the first-cell y+ the guidance gives for a wall treatment: the value to aim for
/// and the acceptable range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YPlusTarget {
    pub target: f64,
    pub min: f64,
    pub max: f64,
}

pub fn y_plus_target(treatment: WallTreatment) -> YPlusTarget {
    match treatment {
        WallTreatment::WallFunctions => YPlusTarget {
            target: 50.0,
            min: 30.0,
            max: 300.0,
        },
        WallTreatment::ResolveWall => YPlusTarget {
            target: 1.0,
            min: 0.0,
            max: 1.0,
        },
    }
}

/// MSH-21: the RANS guidance lines for a wall treatment.
pub fn rans_guidance(treatment: WallTreatment) -> Vec<String> {
    let t = y_plus_target(treatment);
    let wall = match treatment {
        WallTreatment::WallFunctions => format!(
            "Wall functions: first-cell y+ {} (between {} and {}); keep it out of the buffer \
             layer (5 to 30).",
            t.target, t.min, t.max
        ),
        WallTreatment::ResolveWall => format!(
            "Resolve the wall (low-Reynolds): first-cell y+ about {} (at most {}), with 10 or \
             more cells across the boundary layer.",
            t.target, t.max
        ),
    };
    vec![
        wall,
        format!("Boundary layers: growth ratio below {MAX_GROWTH_RATIO}."),
        "Wake: refine a region downstream of the body (a refinement box about two body \
         lengths long) so the wake is resolved as finely as the body's surroundings."
            .to_string(),
    ]
}

const C_L: f64 = 6.78;
const P0: f64 = 2.0;

/// Pope's model spectrum, up to a constant factor, with `L = 1`.
fn spectrum(kappa: f64) -> f64 {
    let x = kappa;
    kappa.powf(-5.0 / 3.0) * (x / (x * x + C_L).sqrt()).powf(5.0 / 3.0 + P0)
}

/// `∫ f(κ) dκ` from `a` to `b` on a logarithmic grid (Simpson's rule in ln κ).
fn integrate_log(f: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    let n = 4000; // even
    let (la, lb) = (a.ln(), b.ln());
    let h = (lb - la) / n as f64;
    let g = |i: usize| {
        let k = (la + i as f64 * h).exp();
        f(k) * k
    };
    let mut sum = g(0) + g(n);
    for i in 1..n {
        sum += if i % 2 == 1 { 4.0 } else { 2.0 } * g(i);
    }
    sum * h / 3.0
}

/// The integration range, in units of `1/L`: the spectrum is negligible below and its tail
/// above is added in closed form (`∫ κ^(-5/3) = 1.5 κ^(-2/3)`).
const K_MIN: f64 = 1e-6;
const K_MAX: f64 = 1e6;

fn energy_below(kappa_c: f64) -> f64 {
    integrate_log(spectrum, K_MIN, kappa_c)
}

fn total_energy() -> f64 {
    energy_below(K_MAX) + 1.5 * K_MAX.powf(-2.0 / 3.0)
}

/// `L11 / L` for the model spectrum.
fn l11_over_l() -> f64 {
    // u'² = 2k/3, so π / (2 u'²) = 3π / (4k).
    3.0 * std::f64::consts::PI / (4.0 * total_energy())
        * integrate_log(|k| spectrum(k) / k, K_MIN, K_MAX)
}

/// MSH-22: the share of the turbulent kinetic energy resolved by cells of size `cell` when
/// the longitudinal integral length scale is `l11` (same unit).
pub fn resolved_fraction(cell: f64, l11: f64) -> f64 {
    let l = l11 / l11_over_l();
    let kappa_c = std::f64::consts::PI / cell * l;
    (energy_below(kappa_c) / total_energy()).clamp(0.0, 1.0)
}

/// MSH-22: the largest cell size that resolves at least `fraction` (0..1) of the turbulent
/// kinetic energy for integral length scale `l11`; `None` for an input that is not positive.
pub fn les_cell_size(l11: f64, fraction: f64) -> Option<f64> {
    if !(l11.is_finite() && l11 > 0.0 && fraction > 0.0 && fraction < 1.0) {
        return None;
    }
    // Resolved share falls as the cells grow: bisect on ln(cell).
    let (mut lo, mut hi) = ((l11 * 1e-4).ln(), (l11 * 1e2).ln());
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if resolved_fraction(mid.exp(), l11) >= fraction {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(lo.exp())
}

/// MSH-22: where the estimate comes from, shown under it.
pub const SPECTRUM_NOTE: &str = "From Pope's model energy spectrum (Turbulent Flows, 2000) at \
    high Reynolds number; a cell resolves wavelengths down to two cells.";

/// MSH-22: the share of the turbulent kinetic energy LES cells should resolve.
pub const LES_RESOLVED_TARGET: f64 = 0.8;

/// MSH-22: the LES / DES guidance lines for integral length scale `l11` in `unit`.
pub fn les_guidance(l11: f64, unit: &str) -> Option<Vec<String>> {
    let cell = les_cell_size(l11, LES_RESOLVED_TARGET)?;
    let number = |v: f64| format!("{v:.4}");
    Some(vec![
        format!(
            "Cell size at most {} {unit} in the resolved region: it resolves {:.0} % of the \
             turbulent kinetic energy for an integral length scale of {} {unit} (L11 / Δ = {:.1}).",
            number(cell),
            100.0 * resolved_fraction(cell, l11),
            number(l11),
            l11 / cell
        ),
        format!(
            "Filter width: about the cell size, Δ = (cell volume)^(1/3) ≈ {} {unit}.",
            number(cell)
        ),
        "Keep cells isotropic (aspect ratio near 1) in the resolved region.".to_string(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MSH-21: changing the wall treatment changes the y+ target.
    #[test]
    fn test_msh_21_wall_treatment_changes_the_y_plus_target() {
        let wf = y_plus_target(WallTreatment::WallFunctions);
        let lr = y_plus_target(WallTreatment::ResolveWall);
        assert_ne!(wf.target, lr.target);
        assert!(wf.min >= 30.0 && lr.target <= 1.0);
        let lines = rans_guidance(WallTreatment::ResolveWall).join(" ");
        assert!(lines.contains("y+ about 1"), "{lines}");
        assert!(lines.contains("growth ratio below 1.3"), "{lines}");
        assert!(lines.to_lowercase().contains("wake"), "{lines}");
        assert!(rans_guidance(WallTreatment::WallFunctions)
            .join(" ")
            .contains("y+ 50 (between 30 and 300)"));
    }

    /// MSH-22: for a given integral length scale, the cell size given resolves at least 80 %
    /// of the turbulent kinetic energy (and a cell twice as large resolves less); the size
    /// scales with the length scale.
    #[test]
    fn test_msh_22_les_cell_size_resolves_80_percent() {
        // The model spectrum's own ratio: L11 ≈ 0.43 L at high Reynolds number (Pope 2000).
        let ratio = l11_over_l();
        assert!((ratio - 0.43).abs() < 0.02, "L11/L = {ratio}");
        let cell = les_cell_size(0.1, LES_RESOLVED_TARGET).unwrap();
        let resolved = resolved_fraction(cell, 0.1);
        assert!((resolved - 0.8).abs() < 1e-6, "{resolved}");
        assert!(resolved_fraction(2.0 * cell, 0.1) < 0.8);
        assert!(resolved_fraction(0.5 * cell, 0.1) > 0.8);
        let doubled = les_cell_size(0.2, LES_RESOLVED_TARGET).unwrap();
        assert!((doubled / cell - 2.0).abs() < 1e-6);
        assert_eq!(les_cell_size(0.0, 0.8), None);
        let lines = les_guidance(0.1, "m").unwrap().join(" ");
        assert!(lines.contains("80 %"), "{lines}");
        assert!(lines.contains("isotropic"), "{lines}");
    }
}
