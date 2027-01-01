//! PST-10: the frequency spectrum of a probe signal.
//!
//! The signal is first put on an even time grid with as many samples as it has (linear
//! interpolation; evenly sampled data is used as it is, and a run with adjustable time steps
//! samples unevenly), its mean is taken out and a Hann window is applied, then it is padded with
//! zeros to a power-of-two length and a radix-2 FFT gives the one-sided amplitude spectrum,
//! scaled so a sine of amplitude A shows a peak of height A. (Resampling onto a finer grid
//! instead would smooth away content near the Nyquist frequency.) The peak
//! frequency is refined between bins by fitting a parabola to the log amplitudes of the highest
//! bin and its two neighbours (exact for a Gaussian peak, and within a few percent of a bin for
//! the Hann window's), so the peak is found far more finely than the bin width 1 / T.

use std::f64::consts::PI;

/// The fewest samples a spectrum is made from.
pub const MIN_SAMPLES: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Spectrum {
    /// Bin frequencies, Hz, from the first bin above zero up to the Nyquist frequency.
    pub frequencies: Vec<f64>,
    /// One-sided amplitude per bin, in the signal's unit.
    pub amplitudes: Vec<f64>,
    /// The even sampling rate the signal was put on, Hz.
    pub sample_rate_hz: f64,
    /// The highest peak's frequency, refined between bins, Hz.
    pub peak_hz: f64,
    /// The highest bin's amplitude.
    pub peak_amplitude: f64,
}

impl Spectrum {
    /// `frequency_hz,amplitude` rows with a header.
    pub fn to_csv(&self) -> String {
        // not-ui-text: CSV header
        let mut out = String::from("frequency_hz,amplitude\n");
        for (f, a) in self.frequencies.iter().zip(&self.amplitudes) {
            out.push_str(&format!("{f:e},{a:e}\n"));
        }
        out
    }
}

/// In-place radix-2 FFT (`re.len()` a power of two).
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -2.0 * PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (angle * k as f64).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// The spectrum of `values` sampled at `times` (seconds, strictly increasing).
pub fn amplitude_spectrum(times: &[f64], values: &[f64]) -> Result<Spectrum, String> {
    if times.len() != values.len() {
        return Err(ui_text::tr!("post_processing.spectrum.the_times_and_values_differ_in").into());
    }
    if times.len() < MIN_SAMPLES {
        return Err(ui_text::tr!(
            "post_processing.spectrum.the_signal_has_samples_a_spectrum",
            times = times.len(),
            MIN_SAMPLES = MIN_SAMPLES
        ));
    }
    if times.windows(2).any(|w| w[1] <= w[0]) || values.iter().any(|v| !v.is_finite()) {
        return Err(ui_text::tr!("post_processing.spectrum.the_signal_s_times_do_not").into());
    }
    let m = times.len();
    let n = m.next_power_of_two();
    let (t0, t1) = (times[0], times[m - 1]);
    // m samples over the signal's span, the last landing on t1.
    let dt = (t1 - t0) / (m - 1) as f64;
    let mut re = Vec::with_capacity(n);
    let mut k = 0;
    for i in 0..m {
        let t = (t0 + i as f64 * dt).min(t1);
        while k + 2 < times.len() && times[k + 1] < t {
            k += 1;
        }
        let (ta, tb) = (times[k], times[k + 1]);
        let w = ((t - ta) / (tb - ta)).clamp(0.0, 1.0);
        re.push(values[k] + w * (values[k + 1] - values[k]));
    }
    let mean = re.iter().sum::<f64>() / m as f64;
    let mut window_sum = 0.0;
    for (i, x) in re.iter_mut().enumerate() {
        let w = 0.5 * (1.0 - (2.0 * PI * i as f64 / m as f64).cos());
        window_sum += w;
        *x = (*x - mean) * w;
    }
    re.resize(n, 0.0);
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    let sample_rate_hz = 1.0 / dt;
    let bin_hz = sample_rate_hz / n as f64;
    let amplitudes: Vec<f64> = (1..=n / 2)
        .map(|k| 2.0 * (re[k] * re[k] + im[k] * im[k]).sqrt() / window_sum)
        .collect();
    let frequencies: Vec<f64> = (1..=n / 2).map(|k| k as f64 * bin_hz).collect();
    let (top, &peak_amplitude) = amplitudes
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .ok_or(ui_text::tr!(
            "post_processing.spectrum.the_spectrum_is_empty"
        ))?;
    let mut peak_hz = frequencies[top];
    if top > 0 && top + 1 < amplitudes.len() {
        let (a, b, c) = (amplitudes[top - 1], peak_amplitude, amplitudes[top + 1]);
        if a > 0.0 && b > 0.0 && c > 0.0 {
            let (la, lb, lc) = (a.ln(), b.ln(), c.ln());
            let denom = la - 2.0 * lb + lc;
            if denom < 0.0 {
                let delta = (0.5 * (la - lc) / denom).clamp(-0.5, 0.5);
                peak_hz += delta * bin_hz;
            }
        }
    }
    Ok(Spectrum {
        frequencies,
        amplitudes,
        sample_rate_hz,
        peak_hz,
        peak_amplitude,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f64, amplitude: f64, offset: f64, times: &[f64]) -> Vec<f64> {
        times
            .iter()
            .map(|t| offset + amplitude * (2.0 * PI * f * t).sin())
            .collect()
    }

    /// PST-10: a 50 Hz test signal shows its largest peak at 50 Hz within 1 percent, for
    /// even and uneven sampling and with a second, weaker tone.
    #[test]
    fn test_pst_10_a_50_hz_signal_peaks_at_50_hz() {
        // 0.3 s at 1 kHz (15 periods; 300 samples, not a power of two).
        let even: Vec<f64> = (0..300).map(|i| i as f64 * 1e-3).collect();
        let s = amplitude_spectrum(&even, &sine(50.0, 2.0, 10.0, &even)).unwrap();
        assert!((s.peak_hz - 50.0).abs() / 50.0 < 0.01, "{}", s.peak_hz);
        // Hann scaling: the peak bin is close to the amplitude (within the scalloping loss).
        assert!(s.peak_amplitude > 2.0 * 0.8 && s.peak_amplitude < 2.0 * 1.05);

        // Uneven steps (an adjustable time step), plus a 120 Hz tone a third as strong.
        let mut uneven = vec![0.0];
        for i in 1..700 {
            let step = 4e-4 * (1.0 + 0.5 * ((i as f64) * 0.37).sin());
            uneven.push(uneven[i - 1] + step);
        }
        let values: Vec<f64> = sine(50.0, 1.0, 0.0, &uneven)
            .iter()
            .zip(sine(120.0, 0.33, 0.0, &uneven))
            .map(|(a, b)| a + b)
            .collect();
        let s = amplitude_spectrum(&uneven, &values).unwrap();
        assert!((s.peak_hz - 50.0).abs() / 50.0 < 0.01, "{}", s.peak_hz);
        assert_eq!(s.frequencies.len(), s.amplitudes.len());
        assert!(s.to_csv().starts_with("frequency_hz,amplitude\n"));
    }

    #[test]
    fn short_or_bad_signals_name_the_fix() {
        let t = [0.0, 1.0, 2.0];
        assert!(amplitude_spectrum(&t, &[1.0; 3])
            .unwrap_err()
            .contains("at least 8"));
        let t: Vec<f64> = (0..10).map(|i| (i % 5) as f64).collect();
        assert!(amplitude_spectrum(&t, &[0.0; 10])
            .unwrap_err()
            .contains("do not increase"));
    }

    #[test]
    fn the_fft_matches_a_direct_transform() {
        let n = 16;
        let x: Vec<f64> = (0..n).map(|i| ((i * 7) % 5) as f64 - 1.3).collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; n]);
        fft(&mut re, &mut im);
        for k in 0..n {
            let (mut dr, mut di) = (0.0, 0.0);
            for (j, v) in x.iter().enumerate() {
                let a = -2.0 * PI * (k * j) as f64 / n as f64;
                dr += v * a.cos();
                di += v * a.sin();
            }
            assert!((re[k] - dr).abs() < 1e-9 && (im[k] - di).abs() < 1e-9);
        }
    }
}
