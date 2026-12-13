//! Test-only fault/latency injection and data-reset switches. Read once at startup and
//! ignored entirely in a release build, so a packaged install can never be driven by them.

#[derive(Clone, Copy, Debug, Default)]
pub struct TestSwitches {
    pub fault: bool,
    pub latency_ms: u64,
}

impl TestSwitches {
    /// Reads `ORION_TEST_FAULT` / `ORION_TEST_LATENCY_MS`. Always returns the
    /// all-disabled default outside a debug build.
    pub fn from_env() -> Self {
        #[cfg(debug_assertions)]
        {
            let fault = std::env::var("ORION_TEST_FAULT")
                .or_else(|_| std::env::var("STOKESFOAM_TEST_FAULT"))
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let latency_ms = std::env::var("ORION_TEST_LATENCY_MS")
                .or_else(|_| std::env::var("STOKESFOAM_TEST_LATENCY_MS"))
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            Self { fault, latency_ms }
        }
        #[cfg(not(debug_assertions))]
        Self::default()
    }
}

/// Returns a project-storage directory override for tests (`ORION_TEST_PROJECT_DIR`), so
/// empty/populated-state and autosave tests never touch a real user's data. Ignored outside a
/// debug build.
pub fn test_project_dir() -> Option<std::path::PathBuf> {
    #[cfg(debug_assertions)]
    {
        std::env::var("ORION_TEST_PROJECT_DIR")
            .or_else(|_| std::env::var("STOKESFOAM_TEST_PROJECT_DIR"))
            .ok()
            .map(std::path::PathBuf::from)
    }
    #[cfg(not(debug_assertions))]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // Both cases live in one test, run sequentially — `std::env` is process-global, and
    // `cargo test` runs tests in parallel threads, so two tests each setting/clearing the same
    // vars race with each other.
    #[test]
    fn test_defaults_disabled_then_env_vars_honored_in_debug() {
        std::env::remove_var("ORION_TEST_FAULT");
        std::env::remove_var("ORION_TEST_LATENCY_MS");
        let switches = TestSwitches::from_env();
        assert!(!switches.fault);
        assert_eq!(switches.latency_ms, 0);

        std::env::set_var("ORION_TEST_FAULT", "1");
        std::env::set_var("ORION_TEST_LATENCY_MS", "250");
        let switches = TestSwitches::from_env();
        #[cfg(debug_assertions)]
        {
            assert!(switches.fault);
            assert_eq!(switches.latency_ms, 250);
        }
        // Release builds ignore the switches entirely.
        #[cfg(not(debug_assertions))]
        {
            assert!(!switches.fault);
            assert_eq!(switches.latency_ms, 0);
        }
        std::env::remove_var("ORION_TEST_FAULT");
        std::env::remove_var("ORION_TEST_LATENCY_MS");
    }
}
