//! UIX-04: a help button beside each option that is hard to understand. `option_help.txt` is the
//! list of those options (the "marked hard options"): one block per option with four parts, what
//! the option is, what it does, what values are normal, and the risk of a wrong value. The screens
//! draw the button with [`button`], keyed by the option's id, and the button opens that block in a
//! small popup under it (Escape or a click outside closes it).

use crate::widgets::tool_button::{self, Icon};
use std::sync::OnceLock;

/// The text of `option_help.txt`, read at build time so it ships inside the program.
pub const HELP_TXT: &str = include_str!("../option_help.txt");

/// The help of one hard option.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionHelp {
    pub id: String,
    pub label: String,
    /// What the option is.
    pub what: String,
    /// What it does.
    pub does: String,
    /// What values are normal.
    pub normal: String,
    /// The risk of a wrong value.
    pub risk: String,
}

impl OptionHelp {
    /// The four parts in order, each with the heading the popup shows.
    pub fn parts(&self) -> [(&'static str, &str); 4] {
        [
            (ui_text::tr!("option_help.what_it_is"), &self.what),
            (ui_text::tr!("option_help.what_it_does"), &self.does),
            (ui_text::tr!("option_help.normal_values"), &self.normal),
            (
                ui_text::tr!("option_help.risk_of_a_wrong_value"),
                &self.risk,
            ),
        ]
    }
}

/// Reads a help file. Returns the first problem as a message naming its line: a block without
/// all four parts, a part outside a block, an unknown key, or an id given twice.
pub fn parse(text: &str) -> Result<Vec<OptionHelp>, String> {
    let mut out: Vec<OptionHelp> = Vec::new();
    let mut current: Option<(usize, OptionHelp)> = None;
    let finish = |current: Option<(usize, OptionHelp)>, out: &mut Vec<OptionHelp>| {
        let Some((line, help)) = current else {
            return Ok(());
        };
        for (heading, text) in help.parts() {
            if text.trim().is_empty() {
                return Err(ui_text::tr!(
                    "option_help.option_help_txt_line_has_no",
                    line = line,
                    id = help.id,
                    heading = heading,
                    tr = match heading {
                        "What it is" => ui_text::tr!("option_help.what"),
                        "What it does" => ui_text::tr!("option_help.does"),
                        "Normal values" => ui_text::tr!("option_help.normal"),
                        _ => ui_text::tr!("option_help.risk"),
                    }
                ));
            }
        }
        if out.iter().any(|h| h.id == help.id) {
            return Err(ui_text::tr!(
                "option_help.option_help_txt_line_is_listed",
                line = line,
                id = help.id
            ));
        }
        out.push(help);
        Ok(())
    };
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let number = n + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some((id, label)) = rest.split_once(']') else {
                return Err(ui_text::tr!(
                    "option_help.option_help_txt_line_a_block",
                    number = number
                ));
            };
            finish(current.take(), &mut out)?;
            current = Some((
                number,
                OptionHelp {
                    id: id.trim().to_string(),
                    label: label.trim().to_string(),
                    what: String::new(),
                    does: String::new(),
                    normal: String::new(),
                    risk: String::new(),
                },
            ));
            continue;
        }
        let Some((_, help)) = current.as_mut() else {
            return Err(ui_text::tr!(
                "option_help.option_help_txt_line_text_before",
                number = number
            ));
        };
        let Some((key, value)) = line.split_once(':') else {
            return Err(ui_text::tr!(
                "option_help.option_help_txt_line_expected_what",
                number = number
            ));
        };
        let slot = match key.trim() {
            "what" => &mut help.what,
            "does" => &mut help.does,
            "normal" => &mut help.normal,
            "risk" => &mut help.risk,
            other => {
                return Err(ui_text::tr!(
                    "option_help.option_help_txt_line_unknown_part",
                    number = number,
                    other = other
                ))
            }
        };
        *slot = value.trim().to_string();
    }
    finish(current, &mut out)?;
    Ok(out)
}

/// Every hard option of the shipped list.
pub fn all() -> &'static [OptionHelp] {
    static ALL: OnceLock<Vec<OptionHelp>> = OnceLock::new();
    ALL.get_or_init(|| parse(HELP_TXT).expect("the shipped option_help.txt is valid"))
}

/// The help of one option, if it is a marked hard option.
pub fn get(id: &str) -> Option<&'static OptionHelp> {
    all().iter().find(|h| h.id == id)
}

/// The name the help button gives assistive technology.
pub fn button_name(help: &OptionHelp) -> String {
    ui_text::tr!("option_help.help_on", label = help.label)
}

/// Draws the help button of `option_id` (the Help icon alone) and, while it is open, its popup with the
/// four parts. An id that is not in the list draws nothing (a test checks every id the screens
/// use is listed).
pub fn button(ui: &mut egui::Ui, option_id: &str) -> Option<egui::Response> {
    let Some(help) = get(option_id) else {
        debug_assert!(false, "option_help.txt has no '{option_id}'");
        return None;
    };
    let id = egui::Id::new(("option_help_button", option_id));
    let popup_id = popup_id(option_id);
    // Full row height (not `small()`): a shorter button sits lower in its row than the field
    // after it, and the keyboard order would then step up the screen.
    // The id is pushed so two buttons in one row never share an id.
    let name = button_name(help);
    let response = ui
        .push_id(id, |ui| {
            tool_button::icon_only_button(ui, Icon::Help, &name)
        })
        .inner
        .on_hover_text(ui_text::tr!(
            "option_help.what_it_is_what_it_does",
            help = button_name(help)
        ));
    if response.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    egui::popup_below_widget(
        ui,
        popup_id,
        &response,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_max_width(360.0);
            ui.strong(&help.label);
            for (heading, text) in help.parts() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(heading).strong());
                ui.label(text);
            }
            ui.add_space(6.0);
            crate::wiki_link::button(ui, &format!("options/{}.html", help.id));
        },
    );
    Some(response)
}

/// Whether the popup of `option_id` is open.
pub fn is_open(ctx: &egui::Context, option_id: &str) -> bool {
    ctx.memory(|m| m.is_popup_open(popup_id(option_id)))
}

fn popup_id(option_id: &str) -> egui::Id {
    egui::Id::new(("option_help_popup", option_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UIX-04: the list holds 100 marked hard options, each with the four parts.
    #[test]
    fn test_uix_04_one_hundred_hard_options_each_with_four_parts() {
        let all = parse(HELP_TXT).expect("the shipped list parses");
        assert!(all.len() >= 100, "only {} hard options listed", all.len());
        for help in &all {
            assert!(!help.label.is_empty(), "{} has no label", help.id);
            for (heading, text) in help.parts() {
                // A part is a sentence, not a stub.
                assert!(
                    text.split_whitespace().count() >= 3 && text.ends_with('.'),
                    "{} part \"{heading}\" is not a sentence: {text}",
                    help.id
                );
            }
        }
    }

    #[test]
    fn test_uix_04_parse_names_the_problem() {
        let missing = "[a] A\nwhat: x.\ndoes: y.\nnormal: z.\n";
        let e = parse(missing).unwrap_err();
        assert!(e.contains("line 1") && e.contains("risk:"), "{e}");
        let twice = "[a] A\nwhat: x.\ndoes: y.\nnormal: z.\nrisk: r.\n[a] B\nwhat: x.\ndoes: \
                     y.\nnormal: z.\nrisk: r.\n";
        assert!(parse(twice).unwrap_err().contains("twice"));
        assert!(parse("what: x.\n")
            .unwrap_err()
            .contains("before the first"));
        assert!(parse("[a] A\nwhy: x.\n")
            .unwrap_err()
            .contains("unknown part"));
    }

    /// The button opens the popup with the four parts, and Escape closes it.
    #[cfg(debug_assertions)]
    #[test]
    fn test_uix_04_button_opens_the_four_parts_and_escape_closes() {
        let ctx = egui::Context::default();
        // egui keeps widget labels only with this on (tests find the button by its name).
        ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
        let run = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    button(ui, "case.turbulence_model");
                });
            })
        };
        run(vec![]);
        let name = button_name(get("case.turbulence_model").unwrap());
        let rect = ctx.viewport(|v| {
            let widgets = &v.prev_frame.widgets;
            widgets.layer_ids().find_map(|layer| {
                widgets.get_layer(layer).find_map(|w| {
                    let info = widgets.info(w.id)?;
                    (info.label.as_deref() == Some(name.as_str())).then_some(w.rect)
                })
            })
        });
        let rect = rect.expect("the button is drawn with its id");
        let at = rect.center();
        run(vec![egui::Event::PointerMoved(at)]);
        run(vec![
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            },
        ]);
        let out = run(vec![]);
        assert!(is_open(&ctx, "case.turbulence_model"));
        let text: String = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        for heading in [
            "What it is",
            "What it does",
            "Normal values",
            "Risk of a wrong value",
        ] {
            assert!(text.contains(heading), "popup lacks {heading}: {text}");
        }
        run(vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]);
        run(vec![]);
        assert!(!is_open(&ctx, "case.turbulence_model"));
    }
}
