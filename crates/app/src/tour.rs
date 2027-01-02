//! UIX-07: the short guided tour shown on the first start. Five cards, each a few lines; Next and
//! Back move between them, "Skip tour" (or Escape) ends it at any card, and the last card's Done
//! ends it too. Once it has ended it never shows again: the state file keeps `tour_done`.

/// One card of the tour.
pub struct Card {
    pub title: ui_text::Text,
    pub text: &'static [ui_text::Text],
}

/// The cards, in order.
pub const CARDS: [Card; 5] = [
    Card {
        title: ui_text::text!("tour.welcome_to_orion"),
        text: &[
            ui_text::text!("tour.orion_takes_a_case_from_a"),
            ui_text::text!("tour.this_tour_takes_about_a_minute"),
        ],
    },
    Card {
        title: ui_text::text!("tour.six_steps_left_to_right"),
        text: &[
            ui_text::text!("tour.the_bar_at_the_top_has"),
            ui_text::text!("tour.under_it_a_line_in_words"),
        ],
    },
    Card {
        title: ui_text::text!("tour.start_a_project"),
        text: &[
            ui_text::text!("tour.choose_new_project_give_it_a"),
            ui_text::text!("tour.each_tab_says_what_it_needs"),
        ],
    },
    Card {
        title: ui_text::text!("tour.find_any_command"),
        text: &[
            ui_text::text!("tour.ctrl_shift_p_opens_the_command"),
            ui_text::text!("tour.right_click_in_the_3d_view"),
        ],
    },
    Card {
        title: ui_text::text!("tour.your_work_is_kept_safe"),
        text: &[
            ui_text::text!("tour.save_with_ctrl_s_orion_also"),
            ui_text::text!("tour.press_f1_for_the_help_that"),
        ],
    },
];

/// The window's title, with the card's place in it.
pub fn window_title(card: usize) -> String {
    ui_text::tr!("tour.tour_step_of", card = card + 1, value = CARDS.len())
}

/// F1: the width of every card, and the height its text takes at most (the longest card),
/// so the window and its buttons keep their place from card to card.
const CARD_WIDTH: f32 = 460.0;
const CARD_TEXT_HEIGHT: f32 = 170.0;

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
                // F1 (full-app test): every card is the same size and Next stays at the right
                // end of the one button row, so clicking Next twice never lands on Back.
                ui.set_width(CARD_WIDTH);
                ui.vertical(|ui| {
                    ui.set_min_height(CARD_TEXT_HEIGHT);
                    ui.heading(content.title);
                    for line in content.text {
                        ui.add(egui::Label::new(*line).wrap());
                        ui.add_space(2.0);
                    }
                });
                ui.add_space(6.0);
                let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(
                    row,
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let forward = ui
                            .button(if last {
                                ui_text::tr!("tour.done")
                            } else {
                                ui_text::tr!("tour.next")
                            })
                            .on_hover_text(if last {
                                ui_text::tr!("tour.end_the_tour")
                            } else {
                                ui_text::tr!("tour.show_the_next_card")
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
                        if card > 0
                            && ui
                                .button(ui_text::tr!("tour.back"))
                                .on_hover_text(ui_text::tr!("tour.show_the_previous_card"))
                                .clicked()
                        {
                            next = Some(card - 1);
                        }
                        if !last
                            && ui
                                .button(ui_text::tr!("tour.skip_tour"))
                                .on_hover_text(ui_text::tr!("tour.end_the_tour_now_escape_it"))
                                .clicked()
                        {
                            skip = true;
                        }
                    },
                );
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

    fn next_button_rect(card: usize) -> egui::Rect {
        fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Text(t) => out.push((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut tour = Tour::default();
        tour.show_card(card);
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1600.0, 900.0),
            )),
            ..Default::default()
        };
        // Windows settle their size over a couple of frames.
        let mut output = ctx.run(input(), |ctx| tour.show(ctx));
        for _ in 0..3 {
            output = ctx.run(input(), |ctx| tour.show(ctx));
        }
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut texts);
        }
        let label = if card + 1 == CARDS.len() {
            ui_text::tr!("tour.done")
        } else {
            ui_text::tr!("tour.next")
        };
        texts
            .into_iter()
            .find(|(t, _)| t == label)
            .map(|(_, r)| r)
            .unwrap_or_else(|| panic!("no {label} button on card {card}"))
    }

    /// F1 (full-app test): Next (and Done on the last card) stays in the same place on every
    /// card, so a second click on it goes on to the card after, never Back.
    #[test]
    fn test_f1_next_keeps_its_place_from_card_to_card() {
        let first = next_button_rect(0);
        for card in 1..CARDS.len() {
            let rect = next_button_rect(card);
            assert!(
                (rect.right() - first.right()).abs() < 1.0
                    && (rect.center().y - first.center().y).abs() < 1.0,
                "card {card}: {rect:?} vs card 0: {first:?}"
            );
        }
    }
}
