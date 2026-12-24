//! ADV-31: far-field noise from surface data by the Ffowcs Williams-Hawkings acoustic analogy.
//!
//! The integral is Farassat's formulation 1A (F. Farassat, "Derivation of Formulations 1 and 1A
//! of Farassat", NASA TM-2007-214853, 2007) for a fixed integration surface and a fixed observer
//! in air at rest. On a fixed surface (the surface may be a solid body or a permeable surface
//! the flow passes through) the source terms are
//!
//! - thickness: `Q = rho u_n`,
//! - loading: `L_i = (p - p0) n_i + rho u_i u_n`,
//!
//! with `n` the unit normal pointing into the fluid, and the acoustic pressure at the observer
//! `x`, time `t` is
//!
//! `4 pi p'(x, t) = sum over panels [ dQ/dt / r + dL_r/dt / (c r) + L_r / r^2 ]_ret dS`
//!
//! where `r` is the distance from the panel to the observer, `L_r = L . (x - y) / r`, and every
//! term is taken at the panel's retarded (emission) time `tau = t - r / c`. Time derivatives are
//! central differences of the sampled history and values between samples are interpolated
//! linearly. The quadrupole (volume) term is left out: it is zero when the surface encloses all
//! the nonlinear flow, and small for a low-Mach source.
//!
//! The surface data are the `raw` files OpenFOAM's `surfaces` function object writes every time
//! step (`postProcessing/surfaces/<time>/<field>_<surface>.raw`, one line `x y z value...` per
//! face); the panel areas and normals come from the case's mesh.

use std::f64::consts::PI;
use std::path::Path;

/// One integration panel: face centre, unit normal into the fluid, area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub centre: [f64; 3],
    pub normal: [f64; 3],
    pub area: f64,
}

/// The surface data at one time: per panel, in panel order.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceSample {
    pub time: f64,
    pub p: Vec<f64>,
    pub u: Vec<[f64; 3]>,
    pub rho: Vec<f64>,
}

/// The medium at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medium {
    pub pressure_pa: f64,
    pub speed_of_sound_m_s: f64,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The acoustic pressure history at `observer`: `(t, p')` for every observer time whose
/// emission times, from every panel, lie inside the sampled history. Samples must be at evenly
/// spaced, increasing times.
pub fn observer_pressure(
    panels: &[Panel],
    samples: &[SurfaceSample],
    medium: Medium,
    observer: [f64; 3],
) -> Result<Vec<(f64, f64)>, String> {
    if samples.len() < 4 {
        return Err(
            "The surface history has fewer than 4 time steps. Run the solver longer, \
                    with the surfaces function object writing every time step."
                .into(),
        );
    }
    if let Some(s) = samples.iter().find(|s| {
        s.p.len() != panels.len() || s.u.len() != panels.len() || s.rho.len() != panels.len()
    }) {
        return Err(format!(
            "The surface data at time {} has {} values but the surface has {} faces. Sample the \
             same patch with `interpolate false` and `triangulate false`.",
            s.time,
            s.p.len(),
            panels.len()
        ));
    }
    let n = samples.len();
    let dt = (samples[n - 1].time - samples[0].time) / (n - 1) as f64;
    if dt.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
        || samples
            .windows(2)
            .any(|w| ((w[1].time - w[0].time) / dt - 1.0).abs() > 1e-3)
    {
        return Err(
            "The surface samples are not evenly spaced in time. Run with a fixed time \
                    step (adjustTimeStep no) and write the surface every step."
                .into(),
        );
    }
    let c = medium.speed_of_sound_m_s;
    // Per panel, per sample: Q, and L_r for this observer.
    let geom: Vec<(f64, [f64; 3])> = panels
        .iter()
        .map(|pa| {
            let d = [
                observer[0] - pa.centre[0],
                observer[1] - pa.centre[1],
                observer[2] - pa.centre[2],
            ];
            let r = dot(d, d).sqrt();
            (r, [d[0] / r, d[1] / r, d[2] / r])
        })
        .collect();
    let q: Vec<Vec<f64>> = samples
        .iter()
        .map(|s| {
            (0..panels.len())
                .map(|j| s.rho[j] * dot(s.u[j], panels[j].normal))
                .collect()
        })
        .collect();
    let lr: Vec<Vec<f64>> = samples
        .iter()
        .map(|s| {
            (0..panels.len())
                .map(|j| {
                    let un = dot(s.u[j], panels[j].normal);
                    let pp = s.p[j] - medium.pressure_pa;
                    let li = [
                        pp * panels[j].normal[0] + s.rho[j] * s.u[j][0] * un,
                        pp * panels[j].normal[1] + s.rho[j] * s.u[j][1] * un,
                        pp * panels[j].normal[2] + s.rho[j] * s.u[j][2] * un,
                    ];
                    dot(li, geom[j].1)
                })
                .collect()
        })
        .collect();
    // Central differences in time (one-sided at the ends).
    let deriv = |f: &Vec<Vec<f64>>, k: usize, j: usize| -> f64 {
        if k == 0 {
            (f[1][j] - f[0][j]) / dt
        } else if k == n - 1 {
            (f[n - 1][j] - f[n - 2][j]) / dt
        } else {
            (f[k + 1][j] - f[k - 1][j]) / (2.0 * dt)
        }
    };
    let t0 = samples[0].time;
    let (r_min, r_max) = geom
        .iter()
        .fold((f64::MAX, 0.0f64), |(lo, hi), g| (lo.min(g.0), hi.max(g.0)));
    // Observer times whose emission times all fall within [t0 + dt, t_end - dt].
    let first_t = t0 + dt + r_max / c;
    let last_t = samples[n - 1].time - dt + r_min / c;
    if last_t <= first_t {
        return Err(
            "The surface history is shorter than the time sound takes to cross the \
                    surface. Run the solver longer."
                .into(),
        );
    }
    let mut out = Vec::new();
    let mut t = first_t;
    while t <= last_t {
        let mut sum = 0.0;
        for (j, pa) in panels.iter().enumerate() {
            let (r, _) = geom[j];
            let s = (t - r / c - t0) / dt;
            let k = (s.floor() as usize).min(n - 2);
            let f = s - k as f64;
            let at = |g: &dyn Fn(usize) -> f64| (1.0 - f) * g(k) + f * g(k + 1);
            let qdot = at(&|k| deriv(&q, k, j));
            let ldot = at(&|k| deriv(&lr, k, j));
            let l = at(&|k| lr[k][j]);
            sum += (qdot / r + ldot / (c * r) + l / (r * r)) * pa.area;
        }
        out.push((t, sum / (4.0 * PI)));
        t += dt;
    }
    Ok(out)
}

/// The least-squares fit `p = A sin(omega t) + B cos(omega t) + C` over `series`: amplitude
/// `sqrt(A^2 + B^2)` and phase `atan2(B, A)` (so `p = amp sin(omega t + phase) + C`).
pub fn sine_fit(series: &[(f64, f64)], omega: f64) -> Option<(f64, f64, f64)> {
    let mut m = [[0.0f64; 3]; 3];
    let mut v = [0.0f64; 3];
    for &(t, p) in series {
        let b = [(omega * t).sin(), (omega * t).cos(), 1.0];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += b[i] * b[j];
            }
            v[i] += b[i] * p;
        }
    }
    // Gaussian elimination on the 3 x 3 normal equations.
    for col in 0..3 {
        let piv = (col..3).max_by(|&a, &b| m[a][col].abs().total_cmp(&m[b][col].abs()))?;
        if m[piv][col].abs() < 1e-300 {
            return None;
        }
        m.swap(col, piv);
        v.swap(col, piv);
        for row in 0..3 {
            if row != col {
                let f = m[row][col] / m[col][col];
                let pivot_row = m[col];
                for (x, p) in m[row].iter_mut().zip(pivot_row) {
                    *x -= f * p;
                }
                v[row] -= f * v[col];
            }
        }
    }
    let (a, b, c) = (v[0] / m[0][0], v[1] / m[1][1], v[2] / m[2][2]);
    Some((a.hypot(b), b.atan2(a), c))
}

/// One face of a `raw` surface file: its centre and its values.
type RawFace = ([f64; 3], Vec<f64>);

fn parse_raw(text: &str, width: usize) -> Result<Vec<RawFace>, String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let v: Vec<f64> = line
            .split_whitespace()
            .map(str::parse::<f64>)
            .collect::<Result<_, _>>()
            .map_err(|_| {
                format!("The surface line '{line}' is not numbers. Use surfaceFormat raw.")
            })?;
        if v.len() != 3 + width {
            return Err(format!(
                "The surface line '{line}' has {} numbers, not {}. Use surfaceFormat raw.",
                v.len(),
                3 + width
            ));
        }
        out.push(([v[0], v[1], v[2]], v[3..].to_vec()));
    }
    Ok(out)
}

/// Reads every time folder of `surfaces_dir` (`postProcessing/surfaces`): the files
/// `p_<surface>.raw`, `U_<surface>.raw` and `rho_<surface>.raw`. Returns the face centres of the
/// first time and the samples, in time order.
pub fn read_raw_series(
    surfaces_dir: &Path,
    surface: &str,
) -> Result<(Vec<[f64; 3]>, Vec<SurfaceSample>), String> {
    let entries = std::fs::read_dir(surfaces_dir).map_err(|e| {
        format!(
            "Could not read postProcessing/surfaces ({}). Run the solver with the surfaces \
             function object first.",
            e.kind()
        )
    })?;
    let mut times: Vec<(f64, std::path::PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.parse::<f64>().ok().map(|t| (t, e.path()))
        })
        .collect();
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut centres = Vec::new();
    let mut samples = Vec::new();
    for (time, dir) in times {
        let read = |field: &str, width: usize| {
            let name = format!("{field}_{surface}.raw");
            std::fs::read_to_string(dir.join(&name))
                .map_err(|e| {
                    format!(
                        "Could not read {name} at time {time} ({}). Sample the fields p, U and rho on the surface.",
                        e.kind()
                    )
                })
                .and_then(|t| parse_raw(&t, width))
        };
        let p = read("p", 1)?;
        let u = read("U", 3)?;
        let rho = read("rho", 1)?;
        if centres.is_empty() {
            centres = p.iter().map(|r| r.0).collect();
        }
        samples.push(SurfaceSample {
            time,
            p: p.iter().map(|r| r.1[0]).collect(),
            u: u.iter().map(|r| [r.1[0], r.1[1], r.1[2]]).collect(),
            rho: rho.iter().map(|r| r.1[0]).collect(),
        });
    }
    if samples.is_empty() {
        return Err(
            "postProcessing/surfaces holds no time folders. Run the solver with the \
                    surfaces function object first."
                .into(),
        );
    }
    Ok((centres, samples))
}

/// The panels of a wall patch of `case_dir`'s mesh, in the order of `centres` (the sampled face
/// centres), with normals pointing into the fluid (the mesh's boundary normals point out of it).
pub fn wall_panels(
    case_dir: &Path,
    patch: &str,
    centres: &[[f64; 3]],
) -> Result<Vec<Panel>, String> {
    let mesh = crate::poly_mesh::load_poly_mesh(case_dir).map_err(|e| match e {
        crate::PostProcessingError::File(f) => f.to_string(),
        crate::PostProcessingError::Incomplete => {
            "The mesh files end early. Run blockMesh in the case again.".to_string()
        }
    })?;
    let walls = mesh.wall_faces.get(patch).ok_or_else(|| {
        format!("The mesh has no wall patch '{patch}'. Name the body's wall patch.")
    })?;
    if walls.len() != centres.len() {
        return Err(format!(
            "The patch '{patch}' has {} faces but the surface data has {}. Sample the patch with \
             `interpolate false` and `triangulate false`.",
            walls.len(),
            centres.len()
        ));
    }
    let size = walls.iter().map(|w| w.area.sqrt()).fold(0.0, f64::max);
    walls
        .iter()
        .zip(centres)
        .map(|(w, c)| {
            let d = [w.centre[0] - c[0], w.centre[1] - c[1], w.centre[2] - c[2]];
            if dot(d, d).sqrt() > 0.5 * size {
                return Err(format!(
                    "The surface data are not in the patch '{patch}' face order. Sample the patch \
                     with `type patch`, `interpolate false` and `triangulate false`."
                ));
            }
            Ok(Panel {
                centre: *c,
                normal: [-w.normal[0], -w.normal[1], -w.normal[2]],
                area: w.area,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sphere of `n x 2n` latitude-longitude panels.
    fn sphere(a: f64, n: usize) -> Vec<Panel> {
        let mut out = Vec::new();
        for i in 0..n {
            for j in 0..2 * n {
                let th0 = PI * i as f64 / n as f64;
                let th1 = PI * (i + 1) as f64 / n as f64;
                let th = 0.5 * (th0 + th1);
                let ph = PI * (j as f64 + 0.5) / n as f64;
                let nrm = [th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos()];
                out.push(Panel {
                    centre: [a * nrm[0], a * nrm[1], a * nrm[2]],
                    normal: nrm,
                    area: a * a * (th0.cos() - th1.cos()) * PI / n as f64,
                });
            }
        }
        out
    }

    #[test]
    fn adv_31_monopole_surface_gives_the_exact_far_field() {
        // Feed the exact pulsating-sphere surface data (velocity u_a sin wt, the analytic
        // surface pressure) and recover the analytic far field.
        let (a, ka, ua, rho0, c, p0) = (0.1, 1.0, 0.1, 1.2, 340.0, 1e5);
        let k = ka / a;
        let omega = k * c;
        let amp = |r: f64| rho0 * c * ua * (a / r) * ka / (1.0f64 + ka * ka).sqrt();
        let phase0 = (1.0f64 / ka).atan();
        let panels = sphere(a, 24);
        let dt = 2.0 * PI / omega / 100.0;
        let samples: Vec<SurfaceSample> = (0..800)
            .map(|s| {
                let t = s as f64 * dt;
                let pp = p0 + amp(a) * (omega * t + phase0).sin();
                let un = ua * (omega * t).sin();
                SurfaceSample {
                    time: t,
                    p: vec![pp; panels.len()],
                    u: panels
                        .iter()
                        .map(|q| [un * q.normal[0], un * q.normal[1], un * q.normal[2]])
                        .collect(),
                    rho: vec![rho0; panels.len()],
                }
            })
            .collect();
        let medium = Medium {
            pressure_pa: p0,
            speed_of_sound_m_s: c,
        };
        let r_obs = 100.0 * a;
        let series = observer_pressure(
            &panels,
            &samples,
            medium,
            [0.3 * r_obs, 0.4 * r_obs, r_obs * 0.866_025_403_8],
        )
        .unwrap();
        let (got, phase, _) = sine_fit(&series, omega).unwrap();
        let want = amp(r_obs);
        assert!((got / want - 1.0).abs() < 0.01, "amplitude {got} vs {want}");
        // Phase: sin(omega (t - (r - a)/c) + phase0).
        let expect = (phase0 - k * (r_obs - a)).rem_euclid(2.0 * PI);
        let diff = (phase.rem_euclid(2.0 * PI) - expect + PI).rem_euclid(2.0 * PI) - PI;
        assert!(diff.abs() < 0.03, "phase off by {diff}");
    }

    #[test]
    fn adv_31_sine_fit_and_refusals() {
        let w = 3.0;
        let s: Vec<(f64, f64)> = (0..200)
            .map(|i| {
                let t = i as f64 * 0.01;
                (t, 2.0 * (w * t + 0.4).sin() + 5.0)
            })
            .collect();
        let (amp, ph, mean) = sine_fit(&s, w).unwrap();
        assert!((amp - 2.0).abs() < 1e-9 && (ph - 0.4).abs() < 1e-9 && (mean - 5.0).abs() < 1e-9);
        let panels = sphere(0.1, 4);
        let medium = Medium {
            pressure_pa: 0.0,
            speed_of_sound_m_s: 340.0,
        };
        let e = observer_pressure(&panels, &[], medium, [1.0, 0.0, 0.0]).unwrap_err();
        assert!(e.contains("Run the solver longer"), "{e}");
        let bad = SurfaceSample {
            time: 0.0,
            p: vec![0.0],
            u: vec![[0.0; 3]],
            rho: vec![1.0],
        };
        let e = observer_pressure(&panels, &vec![bad; 5], medium, [1.0, 0.0, 0.0]).unwrap_err();
        assert!(e.contains("faces"), "{e}");
        let e = parse_raw("1 2 3\n", 1).unwrap_err();
        assert!(e.contains("surfaceFormat raw"), "{e}");
    }
}
