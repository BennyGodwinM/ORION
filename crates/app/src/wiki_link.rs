//! UIX-19 / UIX-22.4: opening a page of the offline help wiki. The installer puts the wiki in the
//! `help` folder beside `orion.exe`; a help button hands its page to the computer's browser as a
//! `file://` address, so no server and no network are involved.

use std::path::{Path, PathBuf};

/// The text of the button.
pub const OPEN_LABEL: ui_text::Text = ui_text::text!("wiki_link.open_label");

/// What the button says when the wiki is not beside the program.
pub const MISSING: ui_text::Text = ui_text::text!("wiki_link.missing");

fn override_id() -> egui::Id {
    egui::Id::new("wiki_help_folder")
}

/// Uses `folder` as the wiki folder for this window (tests).
pub fn set_folder(ctx: &egui::Context, folder: PathBuf) {
    ctx.data_mut(|d| d.insert_temp(override_id(), folder));
}

fn folder(ctx: &egui::Context) -> PathBuf {
    ctx.data(|d| d.get_temp::<PathBuf>(override_id()))
        .unwrap_or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_path_buf))
                .unwrap_or_default()
                .join("help")
        })
}

/// The `file://` address of `page` (a wiki path, maybe with `#anchor`) in the wiki `folder`.
pub fn file_url(folder: &Path, page: &str) -> String {
    let (file, anchor) = match page.split_once('#') {
        Some((f, a)) => (f, Some(a)),
        None => (page, None),
    };
    // path-ok: builds the file:// URL the browser opens, not a message.
    let path = folder.join(file).to_string_lossy().replace('\\', "/");
    let mut url = String::from("file://");
    if !path.starts_with('/') {
        url.push('/');
    }
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'.' | b'-' | b'_' | b'~' => {
                url.push(byte as char)
            }
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    if let Some(anchor) = anchor {
        url.push('#');
        url.push_str(anchor);
    }
    url
}

/// The "Open in wiki" button of `page`. Without an installed wiki it says so instead.
pub fn button(ui: &mut egui::Ui, page: &str) {
    let missing = egui::Id::new(("wiki_missing", page));
    if ui
        .button(OPEN_LABEL)
        .on_hover_text(ui_text::tr!("wiki_link.open_the_matching_page_of_the"))
        .clicked()
    {
        let folder = folder(ui.ctx());
        let file = page.split('#').next().unwrap_or(page);
        if folder.join(file).is_file() {
            ui.ctx()
                .open_url(egui::OpenUrl::new_tab(file_url(&folder, page)));
        } else {
            ui.data_mut(|d| d.insert_temp(missing, true));
        }
    }
    if ui.data(|d| d.get_temp::<bool>(missing)).unwrap_or(false) {
        ui.add(egui::Label::new(MISSING).wrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        draw: &dyn Fn(&mut egui::Ui),
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 768.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(ui));
        })
    }

    /// Clicks the control named `name` and returns the address the click asked to open.
    fn click(ctx: &egui::Context, name: &str, draw: &dyn Fn(&mut egui::Ui)) -> Option<String> {
        frame(ctx, vec![], draw);
        let output = frame(ctx, vec![], draw);
        let bounds = output
            .platform_output
            .accesskit_update
            .expect("accesskit")
            .nodes
            .iter()
            .find(|(_, n)| n.name() == Some(name))
            .and_then(|(_, n)| n.bounds())
            .unwrap_or_else(|| panic!("no control '{name}'"));
        let pos = egui::pos2(
            ((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32,
        );
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            ctx,
            vec![egui::Event::PointerMoved(pos), button(true)],
            draw,
        );
        let output = frame(ctx, vec![button(false)], draw);
        output.platform_output.open_url.map(|u| u.url)
    }

    fn installed_wiki() -> tempfile::TempDir {
        let dir = tempfile::Builder::new()
            .prefix("orion wiki ")
            .tempdir()
            .unwrap();
        wiki::write(dir.path()).expect("the wiki builds");
        dir
    }

    /// UIX-22.4: every help button (over 100 of them), clicked, then its "Open in wiki", asks for the
    /// page of its own option, and that page is in the wiki.
    #[test]
    fn test_uix_22_every_help_button_opens_its_wiki_page() {
        let wiki = installed_wiki();
        let options = crate::option_help::all();
        assert!(options.len() >= 100, "{} help buttons", options.len());
        let mut wrong = Vec::new();
        for option in options {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            set_folder(&ctx, wiki.path().to_path_buf());
            let draw = |ui: &mut egui::Ui| {
                crate::option_help::button(ui, &option.id);
            };
            click(&ctx, &crate::option_help::button_name(option), &draw);
            let url = click(&ctx, OPEN_LABEL.get(), &draw);
            let page = format!("options/{}.html", option.id);
            let text = std::fs::read_to_string(wiki.path().join(&page)).unwrap_or_default();
            let heading = format!("<h1>{}</h1>", option.label.replace('&', "&amp;"));
            if url != Some(file_url(wiki.path(), &page)) || !text.contains(&heading) {
                wrong.push((option.id.clone(), url));
            }
        }
        assert!(wrong.is_empty(), "wrong wiki page: {wrong:?}");
    }

    /// UIX-22.4: the button of each topic of the F1 help leads to that topic's section.
    #[test]
    fn test_uix_22_each_help_topic_has_its_wiki_section() {
        let wiki = installed_wiki();
        for topic in crate::help_page::topics() {
            let page = crate::help_page::wiki_page(topic);
            let (file, anchor) = page.split_once('#').expect("a section");
            let text = std::fs::read_to_string(wiki.path().join(file))
                .unwrap_or_else(|_| panic!("{}: no {file}", topic.title));
            assert!(
                text.contains(&format!("id=\"{anchor}\"")),
                "{}: no section {anchor} in {file}",
                topic.title
            );
        }
    }

    #[test]
    fn test_uix_19_without_an_installed_wiki_the_button_says_so() {
        let empty = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        set_folder(&ctx, empty.path().to_path_buf());
        let draw = |ui: &mut egui::Ui| button(ui, "index.html");
        assert_eq!(click(&ctx, OPEN_LABEL.get(), &draw), None);
        let output = frame(&ctx, vec![], &draw);
        let update = output.platform_output.accesskit_update.expect("accesskit");
        assert!(update
            .nodes
            .iter()
            .any(|(_, n)| n.name() == Some(MISSING.get())));
    }

    #[test]
    fn test_uix_19_the_file_address_escapes_spaces_and_keeps_the_anchor() {
        let url = file_url(Path::new(r"C:\Program Files\ORION\help"), "a.html#b");
        assert!(url.starts_with("file:///C:"), "{url}");
        assert!(url.contains("Program%20Files") && url.ends_with("a.html#b"));
    }
}
