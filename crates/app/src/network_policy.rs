//! INT-24: locked mode. ORION is offline by design (INT-22): its only network use is the
//! loopback hand-off of a second launch to the first window, and the cluster commands the user
//! starts (INT-15, `scp` and `ssh`). The setting "Network access" (Settings > All settings)
//! decides what is allowed:
//!
//! - `Open`: as now.
//! - `Approved hosts only`: a cluster command may name only a host listed in
//!   `approved-hosts.txt` (one host name per line, `#` lines are comments) beside the
//!   settings; any other host is refused before anything is run.
//! - `No network`: no cluster command runs, and the first window opens no listener at all, so
//!   a second launch cannot hand over to it (it says so and exits).
//!
//! Every decision is written to the access log (`access_log`).
//!
//! INT-23: no project data leaves the machine unless the user starts a transfer.

use crate::app_settings::{self, Values, NETWORK_MODE};
use std::path::{Path, PathBuf};

pub const APPROVED_HOSTS_FILE: &str = "approved-hosts.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Open,
    ApprovedOnly,
    NoNetwork,
}

impl Mode {
    pub fn from_setting(text: &str) -> Mode {
        match text {
            "Approved hosts only" => Mode::ApprovedOnly,
            "No network" => Mode::NoNetwork,
            _ => Mode::Open,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            // not-ui-text: settings.txt choice value
            Mode::Open => "Open",
            // not-ui-text: settings.txt choice value
            Mode::ApprovedOnly => "Approved hosts only",
            // not-ui-text: settings.txt choice value
            Mode::NoNetwork => "No network",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Policy {
    pub mode: Mode,
    pub approved_hosts: Vec<String>,
}

impl Policy {
    pub fn open() -> Policy {
        Policy {
            mode: Mode::Open,
            approved_hosts: Vec::new(),
        }
    }

    /// The policy from the settings file and the approved-hosts file in `dir`. A missing or
    /// unreadable file leaves the default (`Open`, no hosts). A damaged value is the default
    /// too, never a looser mode than the file says.
    pub fn load(dir: &Path) -> Policy {
        let settings = std::fs::read_to_string(dir.join(app_settings::SETTINGS_FILE_NAME))
            .map(|t| Values::from_text(&t).0)
            .unwrap_or_default();
        let hosts = std::fs::read_to_string(dir.join(APPROVED_HOSTS_FILE)).unwrap_or_default();
        Policy {
            mode: Mode::from_setting(settings.get(NETWORK_MODE)),
            approved_hosts: parse_hosts(&hosts),
        }
    }

    /// The default app-data folder (`%APPDATA%\ORION`).
    pub fn default_dir() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("ORION"))
    }

    /// Whether a cluster command may use `host` (a bare host name, or `user@host`).
    pub fn check_host(&self, host: &str) -> Result<(), String> {
        let name = host.rsplit('@').next().unwrap_or(host);
        match self.mode {
            Mode::Open => Ok(()),
            Mode::NoNetwork => {
                Err(ui_text::tr!("network_policy.network_access_is_set_to_no").to_string())
            }
            Mode::ApprovedOnly => {
                if self
                    .approved_hosts
                    .iter()
                    .any(|h| h.eq_ignore_ascii_case(name))
                {
                    Ok(())
                } else {
                    Err(ui_text::tr!(
                        "network_policy.the_host_is_not_on_the",
                        name = name,
                        APPROVED_HOSTS_FILE = APPROVED_HOSTS_FILE
                    ))
                }
            }
        }
    }

    /// Whether the first window may open its loopback listener.
    pub fn allows_listener(&self) -> bool {
        self.mode != Mode::NoNetwork
    }
}

/// The host names in the text of an approved-hosts file.
pub fn parse_hosts(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(label: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orion-int24-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn test_int_24_default_is_open_and_modes_read_from_the_settings_file() {
        let d = dir("modes");
        assert_eq!(Policy::load(&d).mode, Mode::Open);
        std::fs::write(d.join("settings.txt"), "Network access = No network\n").unwrap();
        let p = Policy::load(&d);
        assert_eq!(p.mode, Mode::NoNetwork);
        assert!(!p.allows_listener());
        assert!(p.check_host("node1").unwrap_err().contains("No network"));
        std::fs::write(
            d.join("settings.txt"),
            "Network access = Approved hosts only\n",
        )
        .unwrap();
        std::fs::write(
            d.join(APPROVED_HOSTS_FILE),
            "# our cluster\nhpc.example.org\n\nlogin2  # spare\n",
        )
        .unwrap();
        let p = Policy::load(&d);
        assert_eq!(p.approved_hosts, vec!["hpc.example.org", "login2"]);
        assert!(p.check_host("me@HPC.example.org").is_ok());
        assert!(p.check_host("login2").is_ok());
        let e = p.check_host("evil.example.com").unwrap_err();
        assert!(
            e.contains("evil.example.com") && e.contains(APPROVED_HOSTS_FILE),
            "{e}"
        );
        assert!(p.allows_listener());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn test_int_24_a_damaged_value_is_not_a_looser_mode_than_open_default() {
        let d = dir("damaged");
        std::fs::write(d.join("settings.txt"), "Network access = whatever\n").unwrap();
        assert_eq!(Policy::load(&d).mode, Mode::Open);
        let _ = std::fs::remove_dir_all(&d);
    }
}
