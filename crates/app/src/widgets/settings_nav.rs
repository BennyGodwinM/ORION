//! The tab strip that joins the five Settings pages (OpenFOAM, General, Shortcuts, All
//! settings, Theme): every page draws it under its heading, the current page is marked, and a
//! click on another page records a request the app shell turns into closing this page and
//! opening that one with the focus hand-over intact.

use crate::widgets::selectable;

/// One of the Settings pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPage {
    OpenFoam,
    General,
    Shortcuts,
    AllSettings,
    Theme,
}

impl SettingsPage {
    /// The pages in tab order.
    pub const ALL: [SettingsPage; 5] = [
        SettingsPage::OpenFoam,
        SettingsPage::General,
        SettingsPage::Shortcuts,
        SettingsPage::AllSettings,
        SettingsPage::Theme,
    ];

    /// The tab's text.
    pub fn label(self) -> &'static str {
        match self {
            SettingsPage::OpenFoam => "OpenFOAM",
            SettingsPage::General => "General",
            SettingsPage::Shortcuts => "Shortcuts",
            SettingsPage::AllSettings => "All settings",
            SettingsPage::Theme => "Theme",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            SettingsPage::OpenFoam => "Open Settings > OpenFOAM: choose the OpenFOAM installation",
            SettingsPage::General => "Open Settings > General: units, autosave and sounds",
            SettingsPage::Shortcuts => "Open Settings > Shortcuts: view and change the keys",
            SettingsPage::AllSettings => "Open Settings > All settings: edit settings.txt",
            SettingsPage::Theme => "Open Settings > Theme: edit the colours in theme.txt",
        }
    }
}

fn request_id() -> egui::Id {
    egui::Id::new("settings_nav_request")
}

/// Draws the strip with `current` marked; the controls' ids go on `order` (Tab order).
pub fn show(ui: &mut egui::Ui, current: SettingsPage, order: &mut Vec<egui::Id>) {
    ui.horizontal_wrapped(|ui| {
        for page in SettingsPage::ALL {
            let tab = selectable::selectable_label(ui, page == current, page.label())
                .on_hover_text(page.hint());
            order.push(tab.id);
            if tab.clicked() && page != current {
                ui.ctx().data_mut(|d| d.insert_temp(request_id(), page));
            }
        }
    });
    ui.add_space(6.0);
}

/// The page a tab asked for this frame, if any.
pub fn take_request(ctx: &egui::Context) -> Option<SettingsPage> {
    ctx.data_mut(|d| {
        let page = d.get_temp::<SettingsPage>(request_id());
        d.remove::<SettingsPage>(request_id());
        page
    })
}
