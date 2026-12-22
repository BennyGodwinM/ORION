//! UIX-07: the short guided tour shown on the first start. Five cards, each a few lines; Next and
//! Back move between them, "Skip tour" (or Escape) ends it at any card, and the last card's Done
//! ends it too. Once it has ended it never shows again: the state file keeps `tour_done`.

/// One card of the tour.
pub struct Card {
    pub title: &'static str,
    pub text: &'static [&'static str],
}

/// The cards, in order.
pub const CARDS: [Card; 5] = [
    Card {
        title: "Welcome to ORION",
        text: &[
            "ORION takes a case from a geometry file to a result you can check, and writes the OpenFOAM files for you.",
            "This tour takes about a minute. You can skip it at any time and open the help later with F1.",
        ],
    },
    Card {
        title: "Six steps, left to right",
        text: &[
            "The bar at the top has one tab for each step: Geometry, Mesh, Case Setup, Run & Monitor, Post-Processing, and History & Trust.",
            "Under it, a line in words shows the state of every step. Ctrl+1 to Ctrl+6 open the tabs.",
        ],
    },
    Card {
        title: "Start a project",
        text: &[
            "Choose New Project, give it a name and a unit, then import an STL surface on the Geometry tab.",
            "Each tab says what it needs before the next step can start, next to the control that is waiting for it.",
        ],
    },
    Card {
        title: "Find any command",
        text: &[
            "Ctrl+Shift+P opens the command palette: type part of a command's name to run it.",
            "Right-click in the 3D view for the actions on the part under the pointer. Settings > Keyboard shortcuts lists every shortcut.",
        ],
    },
    Card {
        title: "Your work is kept safe",
        text: &[
            "Save with Ctrl+S. ORION also writes autosave copies, and offers to recover them if it closes unexpectedly.",
            "Press F1 for the help. That is all: choose Done to start.",
        ],
    },
];

/// The window's title, with the card's place in it.
pub fn window_title(card: usize) -> String {
    format!("Tour: step {} of {}", card + 1, CARDS.len())
}

/// Where the tour stands.
#[derive(Default)]
pub struct Tour {
    /// The card showing, while the tour is open.
    card: Option<usize>,
    /// The tour has ended once, by Done or Skip, in this or an earlier run.
    pub done: bool,
    /// The Next button takes the focus when a card appears.
    focus_next: bool,
}

impl Tour {
    /// A tour that has already been shown.
    pub fn finished() -> Self {
        Self {
            card: None,
            done: true,
            focus_next: false,
        }
    }

    /// Opens the tour at its first card.
    pub fn start(&mut self) {
        self.card = Some(0);
        self.focus_next = true;
    }

    /// Shows card `card` (tests walk every card).
    #[cfg(test)]
    pub fn show_card(&mut self, card: usize) {
        self.card = Some(card.min(CARDS.len() - 1));
        self.focus_next = true;
    }

    /// Ends the tour for good.
    pub fn end(&mut self) {
        self.card = None;
        self.done = true;
    }

    /// Whether the tour is showing.
    pub fn is_open(&self) -> bool {
        self.card.is_some()
    }

    /// Draws the open card; Escape skips the tour.
    pub fn show(&mut self, ctx: &egui::Context) {
        let Some(card) = self.card else {
            return;
        };
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let content = &CARDS[card];
        let last = card + 1 == CARDS.len();
        let mut next = None;
        let mut skip = escape;
        egui::Window::new(window_title(card))
            // One window for every card, so it keeps its place from card to card.
            .id(egui::Id::new("first_start_tour"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.heading(content.title);
                for line in content.text {
                    ui.add(egui::Label::new(*line).wrap());
                    ui.add_space(2.0);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if card > 0
                        && ui
                            .button("Back")
                            .on_hover_text("Show the previous card")
                            .clicked()
                    {
                        next = Some(card - 1);
                    }
                    let forward =
                        ui.button(if last { "Done" } else { "Next" })
                            .on_hover_text(if last {
                                "End the tour"
                            } else {
                                "Show the next card"
                            });
                    if std::mem::take(&mut self.focus_next) {
                        forward.request_focus();
                    }
                    if forward.clicked() {
                        if last {
                            skip = true;
                        } else {
                            next = Some(card + 1);
                        }
                    }
                    if !last
                        && ui
                            .button("Skip tour")
                            .on_hover_text("End the tour now (Escape); it will not show again")
                            .clicked()
                    {
                        skip = true;
                    }
                });
            });
        if skip {
            self.end();
        } else if let Some(n) = next {
            self.card = Some(n);
            self.focus_next = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uix_07_the_tour_has_short_cards_that_say_what_to_do() {
        assert_eq!(CARDS.len(), 5);
        for (i, card) in CARDS.iter().enumerate() {
            let words: usize = card.text.iter().map(|l| l.split_whitespace().count()).sum();
            assert!(words <= 60, "card {i} has {words} words");
            assert!(!card.title.is_empty());
        }
        assert_eq!(window_title(1), "Tour: step 2 of 5");
    }
}
