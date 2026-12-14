//! PST-09: the time average and root-mean-square of a transient signal from a start time the
//! user chooses (to leave out the start-up transient; NUM-07's `averaging_start` suggests one).
//!
//! The signal is taken as linear between samples, so uneven (adjustable) time steps weigh each
//! sample by the time it covers, and both integrals are exact for that piecewise-linear signal:
//! the mean is ∫x dt / T and the RMS is the root-mean-square of the fluctuation about that mean,
//! √(∫(x − mean)² dt / T) (OpenFOAM's `fieldAverage` prime2Mean, square-rooted). A start between
//! two samples is interpolated.

/// The average of one signal over `[start, end]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeAverage {
    pub start: f64,
    pub end: f64,
    pub mean: f64,
    /// Root-mean-square of the fluctuation about `mean`.
    pub rms: f64,
    /// Samples at or after `start` (the interpolated start point not counted).
    pub samples: usize,
}

/// The average of `values` at `times` (ascending) from `start` to the last time.
pub fn time_average(times: &[f64], values: &[f64], start: f64) -> Result<TimeAverage, String> {
    if times.len() != values.len() || times.len() < 2 {
        return Err("the signal needs at least two samples. Run the case longer".into());
    }
    if times.windows(2).any(|w| w[1] <= w[0]) || values.iter().any(|v| !v.is_finite()) {
        return Err(
            "the signal's times do not increase or a value is not a number. Check the output \
             files, then try again"
                .into(),
        );
    }
    let end = times[times.len() - 1];
    if !start.is_finite() || start >= end {
        return Err(format!(
            "the averaging start {start} s is not before the last time {end} s. Choose an \
             earlier start"
        ));
    }
    // The piecewise-linear signal from `start` on.
    let mut t = Vec::new();
    let mut x = Vec::new();
    let first = times
        .iter()
        .position(|&ti| ti >= start)
        .unwrap_or(times.len());
    if first > 0 && times[first] > start {
        let (ta, tb) = (times[first - 1], times[first]);
        let w = (start - ta) / (tb - ta);
        t.push(start);
        x.push(values[first - 1] + w * (values[first] - values[first - 1]));
    }
    t.extend_from_slice(&times[first..]);
    x.extend_from_slice(&values[first..]);
    let span = t[t.len() - 1] - t[0];
    let integral: f64 = t
        .windows(2)
        .zip(x.windows(2))
        .map(|(tw, xw)| 0.5 * (xw[0] + xw[1]) * (tw[1] - tw[0]))
        .sum();
    let mean = integral / span;
    let square: f64 = t
        .windows(2)
        .zip(x.windows(2))
        .map(|(tw, xw)| {
            let (a, b) = (xw[0] - mean, xw[1] - mean);
            (a * a + a * b + b * b) / 3.0 * (tw[1] - tw[0])
        })
        .sum();
    Ok(TimeAverage {
        start: t[0],
        end,
        mean,
        rms: (square / span).max(0.0).sqrt(),
        samples: times.len() - first,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// PST-09: for a sine wave test signal the average and root-mean-square equal the exact
    /// values (offset, amplitude / √2) within 0.1 percent, with even and uneven time steps and
    /// a start that falls between samples.
    #[test]
    fn test_pst_09_sine_mean_and_rms_match_the_exact_values() {
        let (offset, amplitude, f) = (1.25, 0.4, 7.0);
        let x = |t: f64| offset + amplitude * (2.0 * PI * f * t).sin();
        // A start-up transient before t = 1 that the average must leave out.
        let signal = |t: f64| {
            if t < 1.0 {
                50.0 * (1.0 - t) + x(t)
            } else {
                x(t)
            }
        };
        let even: Vec<f64> = (0..=4000).map(|i| i as f64 * 1e-3).collect();
        let mut uneven = vec![0.0];
        while *uneven.last().unwrap() < 4.0 {
            let i = uneven.len() as f64;
            uneven.push(uneven.last().unwrap() + 8e-4 * (1.0 + 0.6 * (i * 0.41).sin()));
        }
        // 21 whole periods (3 s) ending at the last time, so the start is past the transient.
        for times in [even, uneven] {
            let values: Vec<f64> = times.iter().map(|&t| signal(t)).collect();
            let last = *times.last().unwrap();
            let start = last - (21.0 / f);
            let avg = time_average(&times, &values, start + 0.000_37).unwrap();
            assert!((avg.mean - offset).abs() / offset < 1e-3, "{}", avg.mean);
            let exact_rms = amplitude / 2f64.sqrt();
            assert!(
                (avg.rms - exact_rms).abs() / exact_rms < 1e-3,
                "{}",
                avg.rms
            );
            assert!(avg.samples > 100 && avg.end == last);
        }
    }

    #[test]
    fn a_constant_signal_has_zero_rms_and_bad_starts_name_the_fix() {
        let t = [0.0, 0.5, 1.0, 2.0];
        let a = time_average(&t, &[3.0; 4], 0.25).unwrap();
        assert_eq!((a.mean, a.rms, a.start, a.samples), (3.0, 0.0, 0.25, 3));
        // Before the first sample: the whole signal.
        assert_eq!(time_average(&t, &[3.0; 4], -1.0).unwrap().start, 0.0);
        assert!(time_average(&t, &[3.0; 4], 2.0)
            .unwrap_err()
            .contains("Choose an earlier start"));
        assert!(time_average(&[0.0], &[1.0], 0.0).is_err());
        assert!(time_average(&[0.0, 0.0], &[1.0, 2.0], 0.0)
            .unwrap_err()
            .contains("do not increase"));
    }

    #[test]
    fn a_ramp_has_the_exact_mean_and_rms() {
        // x = t on [0, 2]: mean 1, rms of (t - 1) = sqrt(1/3).
        let t: Vec<f64> = (0..=4).map(|i| i as f64 * 0.5).collect();
        let a = time_average(&t, &t, 0.0).unwrap();
        assert!((a.mean - 1.0).abs() < 1e-12);
        assert!((a.rms - (1.0f64 / 3.0).sqrt()).abs() < 1e-12);
    }
}
