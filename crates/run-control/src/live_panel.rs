//! MON-01: the live iteration panel's values — the current iteration or time, the time step,
//! the Courant number and the clock time — read from the end of the solver log. OpenFOAM prints
//! them every step:
//!
//! ```text
//! Courant Number mean: 0.0153 max: 0.912
//! deltaT = 0.00125
//! Time = 0.25
//! ...
//! ExecutionTime = 12.3 s  ClockTime = 14 s
//! ```
//!
//! A steady solver prints no Courant number or `deltaT` line; those values are then `None`.

/// The latest of each value in a solver log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveValues {
    /// The last `Time = ` value, as printed (an iteration for a steady solver).
    pub time: Option<String>,
    pub delta_t: Option<f64>,
    pub courant_mean: Option<f64>,
    pub courant_max: Option<f64>,
    /// The last `ClockTime = ` value, seconds.
    pub clock_time_s: Option<f64>,
}

/// How much of the log's end `LiveValues::from_log` reads: several steps of even a verbose
/// solver, so the scan costs the same however long the run gets.
pub const TAIL_BYTES: usize = 64 * 1024;

impl LiveValues {
    /// The latest values in `log` (only its last `TAIL_BYTES` are read).
    pub fn from_log(log: &str) -> Self {
        let mut start = log.len().saturating_sub(TAIL_BYTES);
        while !log.is_char_boundary(start) {
            start += 1;
        }
        let tail = &log[start..];
        let mut out = LiveValues::default();
        for line in tail.lines().rev() {
            let line = line.trim();
            if out.time.is_none() {
                if let Some(v) = line.strip_prefix("Time = ") {
                    let v = v.trim();
                    if !v.is_empty() {
                        out.time = Some(v.to_string());
                    }
                    continue;
                }
            }
            if out.delta_t.is_none() {
                if let Some(v) = line.strip_prefix("deltaT = ") {
                    out.delta_t = v.trim().parse().ok();
                    continue;
                }
            }
            if out.courant_mean.is_none() {
                // PHY-06: both forms, `rhoCentralFoam` prints `Mean and max Courant Numbers =`.
                if let Some((mean, max)) = case_writer::compressible::courant_from_line(line) {
                    out.courant_mean = Some(mean);
                    out.courant_max = Some(max);
                    continue;
                }
            }
            if out.clock_time_s.is_none() {
                if let Some((_, rest)) = line.split_once("ClockTime = ") {
                    out.clock_time_s = rest.split_whitespace().next().and_then(|v| v.parse().ok());
                    continue;
                }
            }
            if out.time.is_some()
                && out.delta_t.is_some()
                && out.courant_mean.is_some()
                && out.clock_time_s.is_some()
            {
                break;
            }
        }
        out
    }

    /// The panel's text, `Time 0.25 · Time step 0.00125 · Courant mean 0.0153, max 0.912 ·
    /// Clock time 0:00:14`. A value the solver does not print reads "n/a (steady)" or "—".
    pub fn panel_text(&self) -> String {
        let time = self.time.as_deref().unwrap_or("—");
        let delta_t = self.delta_t.map_or_else(
            || ui_text::tr!("run_control.live_panel.n_a_steady").to_string(),
            |v| format!("{v}"),
        );
        let courant = match (self.courant_mean, self.courant_max) {
            (Some(mean), Some(max)) => {
                ui_text::tr!("run_control.live_panel.mean_max", mean = mean, max = max)
            }
            (Some(mean), None) => ui_text::tr!("run_control.live_panel.mean", mean = mean),
            _ => ui_text::tr!("run_control.live_panel.n_a_steady").to_string(),
        };
        let clock = self.clock_time_s.map_or_else(
            || "—".to_string(),
            |s| {
                let s = s.max(0.0).round() as u64;
                format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
            },
        );
        ui_text::tr!(
            "run_control.live_panel.time_time_step_courant_clock_time",
            time = time,
            delta_t = delta_t,
            courant = courant,
            clock = clock
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mon_01_transient_log_gives_every_latest_value() {
        let log = "Courant Number mean: 0.01 max: 0.5\ndeltaT = 0.002\nTime = 0.002\n\n\
                   ExecutionTime = 1.1 s  ClockTime = 2 s\n\n\
                   Courant Number mean: 0.0153 max: 0.912\ndeltaT = 0.00125\nTime = 0.00325\n\n\
                   smoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.01, No Iterations 2\n\
                   ExecutionTime = 12.3 s  ClockTime = 3725 s\n";
        let v = LiveValues::from_log(log);
        assert_eq!(v.time.as_deref(), Some("0.00325"));
        assert_eq!(v.delta_t, Some(0.00125));
        assert_eq!(v.courant_mean, Some(0.0153));
        assert_eq!(v.courant_max, Some(0.912));
        assert_eq!(v.clock_time_s, Some(3725.0));
        assert_eq!(
            v.panel_text(),
            "Time 0.00325 · Time step 0.00125 · Courant mean 0.0153, max 0.912 · Clock time 1:02:05"
        );
    }

    /// PHY-06: `rhoCentralFoam` prints `Mean and max Courant Numbers = A B`.
    #[test]
    fn test_phy_06_rho_central_foam_courant_line() {
        let log =
            "deltaT = 1.07e-06\nMean and max Courant Numbers = 0.104 0.105\nTime = 1.07e-06\n";
        let v = LiveValues::from_log(log);
        assert_eq!(v.courant_mean, Some(0.104));
        assert_eq!(v.courant_max, Some(0.105));
    }

    #[test]
    fn test_mon_01_steady_log_has_no_time_step_or_courant() {
        let log = "Time = 41\n\nExecutionTime = 3 s  ClockTime = 4 s\n\nTime = 42\n\n";
        let v = LiveValues::from_log(log);
        assert_eq!(v.time.as_deref(), Some("42"));
        assert_eq!(v.delta_t, None);
        assert_eq!(v.courant_mean, None);
        assert_eq!(v.clock_time_s, Some(4.0));
        assert!(v.panel_text().contains("Time step n/a (steady)"));
        assert!(v.panel_text().contains("Courant n/a (steady)"));
    }

    #[test]
    fn test_mon_01_only_the_tail_of_a_long_log_is_read() {
        let mut log = String::from("Time = 1\nExecutionTime = 1 s  ClockTime = 1 s\n");
        while log.len() < 4 * TAIL_BYTES {
            log.push_str("smoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.01, No Iterations 2\n");
        }
        log.push_str("Time = 9000\nExecutionTime = 9 s  ClockTime = 99 s\n");
        let v = LiveValues::from_log(&log);
        assert_eq!(v.time.as_deref(), Some("9000"));
        assert_eq!(v.clock_time_s, Some(99.0));
        assert_eq!(
            LiveValues::from_log("é".repeat(TAIL_BYTES).as_str()),
            LiveValues::default()
        );
    }
}
