//! RUN-16: a Windows notification when a run finishes, fails, or converges — one per event,
//! shown without waiting for the window (the toast is raised on its own thread, so a slow
//! notification service never holds a frame). The user may turn on a sound in Settings >
//! General. Outside Windows the notification is only logged: ORION ships for Windows.
//!
//! The text names the project and what to do next; it never carries a file path (the log is
//! public to anyone who can read the screen).

use std::sync::Arc;

/// The three events that raise a notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunNotice {
    Converged,
    Finished,
    Failed,
}

impl RunNotice {
    /// The toast's title.
    pub fn title(self) -> &'static str {
        match self {
            RunNotice::Converged => ui_text::tr!("run_notification.orion_run_converged"),
            RunNotice::Finished => ui_text::tr!("run_notification.orion_run_finished"),
            RunNotice::Failed => ui_text::tr!("run_notification.orion_run_failed"),
        }
    }

    /// The toast's text: what happened to which project, and the next action.
    pub fn body(self, project: &str) -> String {
        let project = project.trim();
        let project = if project.is_empty() {
            ui_text::tr!("run_notification.the_project")
        } else {
            project
        };
        match self {
            RunNotice::Converged => ui_text::tr!(
                "run_notification.the_solver_met_its_convergence_criteria",
                project = project
            ),
            RunNotice::Finished => ui_text::tr!(
                "run_notification.the_solver_reached_its_end_time",
                project = project
            ),
            RunNotice::Failed => ui_text::tr!(
                "run_notification.the_solver_stopped_with_an_error",
                project = project
            ),
        }
    }
}

/// Shows a notification. `sound` is the user's setting. Implementations return at once.
pub trait RunNotifier: Send + Sync {
    fn notify(&self, notice: RunNotice, project: &str, sound: bool);
}

/// A notifier that shows nothing (tests, and the test execution backend).
pub struct NullNotifier;

impl RunNotifier for NullNotifier {
    fn notify(&self, _notice: RunNotice, _project: &str, _sound: bool) {}
}

/// The Windows toast, raised on a short-lived thread. Elsewhere it only logs.
pub struct SystemNotifier;

impl RunNotifier for SystemNotifier {
    fn notify(&self, notice: RunNotice, project: &str, sound: bool) {
        let body = notice.body(project);
        let title = notice.title();
        let spawned = std::thread::Builder::new()
            .name("run-notification".into())
            .spawn(move || show(title, &body, sound));
        if let Err(e) = spawned {
            tracing::warn!("the run notification could not be started: {e}");
        }
    }
}

#[cfg(windows)]
fn show(title: &str, body: &str, sound: bool) {
    let mut toast = notify_rust::Notification::new();
    toast.summary(title).body(body);
    if sound {
        toast.sound_name(ui_text::tr!("run_notification.default"));
    }
    if let Err(e) = toast.show() {
        tracing::warn!("the run notification could not be shown: {e}");
    }
}

#[cfg(not(windows))]
fn show(title: &str, body: &str, _sound: bool) {
    tracing::info!("notification (shown on Windows only): {title}: {body}");
}

/// The notifier the app starts with.
pub fn default_notifier() -> Arc<dyn RunNotifier> {
    if cfg!(test) {
        Arc::new(NullNotifier)
    } else {
        Arc::new(SystemNotifier)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_each_notice_has_its_own_title_and_a_next_action() {
        let all = [RunNotice::Converged, RunNotice::Finished, RunNotice::Failed];
        let titles: std::collections::HashSet<_> = all.iter().map(|n| n.title()).collect();
        assert_eq!(titles.len(), 3);
        for notice in all {
            let body = notice.body("wing");
            assert!(body.starts_with("wing:"), "{body}");
            assert!(body.contains("Open ORION"), "{body}");
        }
        assert!(RunNotice::Failed.body(" ").starts_with("The project:"));
    }
}
