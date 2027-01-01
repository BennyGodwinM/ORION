//! REL-07: History & Trust's "Earlier versions" section: the project's last 10 autosaves and
//! last 5 explicit saves, newest first, each with a Restore button. Restoring one puts that
//! version on screen exactly as it was written (it can be undone, and is kept only on Save).

use crate::widgets::group::GroupExt;
use project_store::versions::Version;
use std::path::Path;

pub const VERSIONS_HEADING: ui_text::Text = ui_text::text!("project_versions.versions_heading");
pub const RESTORE_LABEL: ui_text::Text = ui_text::text!("project_versions.restore_label");
pub const REFRESH_LABEL: ui_text::Text = ui_text::text!("project_versions.refresh_label");
pub const LOADING_TEXT: ui_text::Text = ui_text::text!("project_versions.loading_text");
pub const EMPTY_TEXT: ui_text::Text = ui_text::text!("project_versions.empty_text");

/// What the section shows: the listing (`None` until first read), and the outcome of the last
/// restore.
#[derive(Default)]
pub struct VersionsPanel {
    pub listed: Option<Result<Vec<Version>, String>>,
    pub status: Option<String>,
}

/// `YYYY-MM-DD HH:MM:SS UTC` for a version's stamp.
pub fn stamp_text(saved_at_unix_ns: u64) -> String {
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_nanos(saved_at_unix_ns);
    change_history::rfc3339_from_system_time(time)
        .replace('T', " ")
        .replace('Z', " UTC")
}

impl VersionsPanel {
    /// Reads the project's kept versions again.
    pub fn refresh(&mut self, dir: &Path, name: &str) {
        self.listed = Some(project_store::versions::list(dir, name).map_err(|e| {
            ui_text::tr!(
                "project_versions.could_not_list_the_kept_versions",
                e = e,
                REFRESH_LABEL = REFRESH_LABEL
            )
        }));
    }

    /// Draws the folded section. Returns the version whose Restore was clicked.
    pub fn render(&mut self, ui: &mut egui::Ui, dir: &Path, name: &str) -> Option<Version> {
        let mut restore = None;
        egui::CollapsingHeader::new(VERSIONS_HEADING)
            .default_open(false)
            .show_remembered(ui, "project_versions/versions", |ui| {
                if self.listed.is_none() {
                    // Shown for the one frame the listing takes to read.
                    ui.label(LOADING_TEXT);
                    self.refresh(dir, name);
                    ui.ctx().request_repaint();
                    return;
                }
                if ui
                    .button(REFRESH_LABEL)
                    .on_hover_text(ui_text::tr!(
                        "project_versions.read_the_list_of_saved_versions"
                    ))
                    .clicked()
                {
                    self.refresh(dir, name);
                }
                match &self.listed {
                    Some(Err(error)) => {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                    Some(Ok(versions)) if versions.is_empty() => {
                        ui.label(EMPTY_TEXT);
                    }
                    Some(Ok(versions)) => {
                        egui::Grid::new("project_versions_grid")
                            .num_columns(3)
                            .striped(true)
                            .show(ui, |ui| {
                                for version in versions {
                                    ui.label(version.kind.label());
                                    ui.label(stamp_text(version.saved_at_unix_ns));
                                    ui.push_id(
                                        ("restore_version", version.saved_at_unix_ns),
                                        |ui| {
                                            if ui
                                                .button(RESTORE_LABEL)
                                                .on_hover_text(ui_text::tr!(
                                                    "project_versions.bring_back_the_project_as_it"
                                                ))
                                                .clicked()
                                            {
                                                restore = Some(version.clone());
                                            }
                                        },
                                    );
                                    ui.end_row();
                                }
                            });
                    }
                    None => {}
                }
                if let Some(status) = &self.status {
                    ui.label(status);
                }
            });
        restore
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rel_07_stamp_text_is_a_readable_utc_time() {
        // 2026-12-13 10:15:43 UTC.
        assert_eq!(
            stamp_text(1_797_156_943_000_000_000),
            "2026-12-13 10:15:43 UTC"
        );
    }
}
