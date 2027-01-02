//! UIX-05: the searchable help page. The topics live in `help_topics.txt` (one block per topic:
//! a `# Title` line, a `module:` line, a `keywords:` line, then the text), one or more for each
//! module of the workflow, and a search finds the matching topics at once (the whole text is a few
//! tens of kilobytes, so there is no index to build).

/// The topics file, read at build time so it ships inside the program.
/// (NUM-14: holds a "Limits:" topic for every solver family and turbulence model.)
const TOPICS: &str = include_str!("../help_topics.txt");

/// One help topic.
#[derive(Clone, Debug, PartialEq)]
pub struct Topic {
    pub title: String,
    /// The part of the application the topic belongs to ("Geometry", "Run Control", ...).
    pub module: String,
    /// Words people look for that the text may not say.
    pub keywords: Vec<String>,
    /// Paragraphs, in order.
    pub paragraphs: Vec<String>,
}

/// Reads a topics file. Returns the first problem as a message naming the line.
pub fn parse(text: &str) -> Result<Vec<Topic>, String> {
    let mut topics: Vec<Topic> = Vec::new();
    let mut current: Option<Topic> = None;
    let mut paragraph = String::new();
    let flush = |topic: &mut Option<Topic>, paragraph: &mut String| {
        if let Some(t) = topic {
            let p = paragraph.trim();
            if !p.is_empty() {
                t.paragraphs.push(p.to_string());
            }
        }
        paragraph.clear();
    };
    for (n, line) in text.lines().enumerate() {
        if let Some(title) = line.strip_prefix("# ") {
            flush(&mut current, &mut paragraph);
            if let Some(done) = current.take() {
                topics.push(done);
            }
            current = Some(Topic {
                title: title.trim().to_string(),
                module: String::new(),
                keywords: Vec::new(),
                paragraphs: Vec::new(),
            });
        } else if let Some(t) = current.as_mut() {
            if let Some(module) = line.strip_prefix("module:") {
                t.module = module.trim().to_string();
            } else if let Some(words) = line.strip_prefix("keywords:") {
                t.keywords = words
                    .split(',')
                    .map(|w| w.trim().to_lowercase())
                    .filter(|w| !w.is_empty())
                    .collect();
            } else if line.trim().is_empty() {
                flush(&mut current, &mut paragraph);
            } else {
                if !paragraph.is_empty() {
                    paragraph.push(' ');
                }
                paragraph.push_str(line.trim());
            }
        } else if !line.trim().is_empty() {
            return Err(ui_text::tr!(
                "help_page.line_text_before_the_first_title",
                n = n + 1
            ));
        }
    }
    flush(&mut current, &mut paragraph);
    if let Some(done) = current.take() {
        topics.push(done);
    }
    for t in &topics {
        if t.module.is_empty() || t.paragraphs.is_empty() {
            return Err(ui_text::tr!(
                "help_page.topic_needs_a_module_line_and",
                title = t.title
            ));
        }
    }
    Ok(topics)
}

/// The topics the program ships with.
pub fn topics() -> &'static [Topic] {
    static ALL: std::sync::OnceLock<Vec<Topic>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| parse(TOPICS).expect("help_topics.txt is valid (checked by a test)"))
}

/// The indexes of the topics that match every word of `query`, best first. A word matches in the
/// title, the module, the keywords or the text; a title match counts most. An empty query matches
/// every topic, in file order.
pub fn search(topics: &[Topic], query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    let mut hits: Vec<(usize, usize)> = Vec::new();
    for (i, t) in topics.iter().enumerate() {
        let title = t.title.to_lowercase();
        let module = t.module.to_lowercase();
        let text = t.paragraphs.join(" ").to_lowercase();
        let mut score = 0;
        let mut all = true;
        for w in &words {
            let mut s = 0;
            if title.contains(w.as_str()) {
                s += 8;
            }
            if module.contains(w.as_str()) {
                s += 4;
            }
            if t.keywords.iter().any(|k| k.contains(w.as_str())) {
                s += 5;
            }
            if text.contains(w.as_str()) {
                s += 1;
            }
            if s == 0 {
                all = false;
                break;
            }
            score += s;
        }
        if all {
            hits.push((i, score));
        }
    }
    // Best score first; file order among equals.
    hits.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    hits.into_iter().map(|(i, _)| i).collect()
}

/// The wiki section of a topic: the page of its module of the master list (spec A.2), at the
/// topic's heading.
pub fn wiki_page(topic: &Topic) -> String {
    let module = match topic.module.as_str() {
        "Architecture" => "arc",
        "Basics" => "bas",
        "Reliability" | "History" => "rel",
        "Projects" => "prj",
        "Geometry" => "geo",
        "Meshing" => "msh",
        "Case Setup" => "phy",
        "Run Control" => "run",
        "Monitoring" => "mon",
        "Post-Processing" => "pst",
        "Overview" | "Settings" => "uix",
        "Advanced physics" => "adv",
        "Trust" | "Study" => "num",
        _ => "int",
    };
    let mut anchor = String::new();
    for c in topic.title.replace('+', " plus ").chars() {
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            anchor.push(c.to_ascii_lowercase());
        } else if !anchor.ends_with('-') && !anchor.is_empty() {
            anchor.push('-');
        }
    }
    format!("module-{module}.html#{}", anchor.trim_end_matches('-'))
}

/// The state of the help window.
#[derive(Default)]
pub struct HelpWindow {
    pub open: bool,
    query: String,
    selected: usize,
    focus_search: bool,
}

/// The window's title and heading.
pub const HELP_TITLE: ui_text::Text = ui_text::text!("help_page.help_title");

impl HelpWindow {
    /// Opens the window with the cursor in the search box.
    pub fn open(&mut self) {
        self.open = true;
        self.focus_search = true;
    }

    /// Draws the window while it is open. Escape closes it.
    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let all = topics();
        // F14 (full-app test): the window fits the screen (the two lists give up height first)
        // and keeps Close at its foot in view.
        let screen = ctx.screen_rect();
        let list_height = (screen.height() - 330.0).clamp(140.0, 380.0);
        let text_height = (list_height - 60.0).max(100.0);
        let mut close = false;
        egui::Window::new(HELP_TITLE)
            .collapsible(false)
            .default_width(780.0)
            .default_pos(screen.center_top() + egui::vec2(-390.0, 60.0))
            .constrain(true)
            .show(ctx, |ui| {
                let label = ui.label(ui_text::tr!("help_page.search_help"));
                let field = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.query)
                            .hint_text(ui_text::tr!("help_page.a_word_such_as_residual_wrap"))
                            .desired_width(f32::INFINITY),
                    )
                    .labelled_by(label.id)
                    .on_hover_text(ui_text::tr!("help_page.type_words_to_list_the_matching"));
                if std::mem::take(&mut self.focus_search) {
                    field.request_focus();
                }
                let found = search(all, &self.query);
                if field.changed() {
                    self.selected = 0;
                }
                ui.add_space(4.0);
                if found.is_empty() {
                    ui.label(ui_text::tr!(
                        "help_page.no_topic_matches_try_one_word",
                        query = self.query.trim()
                    ));
                }
                let chosen = found.get(self.selected).copied();
                ui.horizontal_top(|ui| {
                    // The separator between the two columns takes all the height it is given,
                    // which pushed Close off the foot of the window.
                    ui.set_max_height(list_height + 20.0);
                    ui.vertical(|ui| {
                        ui.set_width(250.0);
                        egui::ScrollArea::vertical()
                            .id_source("help_topic_list")
                            .max_height(list_height)
                            .show(ui, |ui| {
                                for (row, &i) in found.iter().enumerate() {
                                    let t = &all[i];
                                    let r = crate::widgets::selectable::selectable_label(
                                        ui,
                                        row == self.selected,
                                        format!("{}: {}", t.module, t.title),
                                    )
                                    .on_hover_text(ui_text::tr!("help_page.show_this_topic"));
                                    if r.clicked() {
                                        self.selected = row;
                                    }
                                }
                            });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        if let Some(i) = chosen {
                            let t = &all[i];
                            ui.heading(&t.title);
                            ui.weak(&t.module);
                            crate::wiki_link::button(ui, &wiki_page(t));
                            egui::ScrollArea::vertical()
                                .id_source("help_topic_text")
                                .max_height(text_height)
                                .show(ui, |ui| {
                                    for p in &t.paragraphs {
                                        ui.add(egui::Label::new(p).wrap());
                                        ui.add_space(4.0);
                                    }
                                });
                        }
                    });
                });
                ui.separator();
                if ui
                    .button(ui_text::tr!("help_page.close"))
                    .on_hover_text(ui_text::tr!("help_page.close_the_help_escape"))
                    .clicked()
                {
                    close = true;
                }
            });
        self.open = !close && !escape;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UIX-05: the shipped topics file reads, and has a topic for each module of the workflow.
    #[test]
    fn test_uix_05_topics_file_has_a_topic_for_each_module() {
        let all = parse(TOPICS).expect("a valid topics file");
        assert!(all.len() >= 15, "{} topics", all.len());
        for module in [
            "Overview",
            "Geometry",
            "Meshing",
            "Case Setup",
            "Run Control",
            "Monitoring",
            "Post-Processing",
            "Study",
            "History",
            "Trust",
            "Reliability",
            "Settings",
            "Headless",
        ] {
            assert!(
                all.iter().any(|t| t.module == module),
                "no topic for the module {module}"
            );
        }
        // No two topics share a title.
        let mut titles: Vec<_> = all.iter().map(|t| t.title.as_str()).collect();
        titles.sort_unstable();
        titles.dedup();
        assert_eq!(titles.len(), all.len());
    }

    /// UIX-05: the master list of modules (spec A.2: Sections 2 to 15, 14 entries) each has a
    /// help topic, and a term from each topic finds that topic first in under 200 ms.
    #[test]
    fn test_uix_05_a_topic_for_each_of_the_14_spec_modules() {
        let all = topics();
        // (section code, the topic that covers it, a term that names it)
        let modules: [(&str, &str, &str); 14] = [
            ("ARC", "How ORION works with OpenFOAM", "telemetry"),
            ("BAS", "Everyday behaviour", "long operation"),
            ("REL", "Saving, autosave and recovery", "autosave"),
            ("PRJ", "Projects, cases and export", "allrun"),
            ("GEO", "Importing geometry", "stl"),
            ("MSH", "Meshing with snappyHexMesh", "snappyHexMesh"),
            ("PHY", "Setting up a case", "atmosphere"),
            ("RUN", "Starting, stopping and resuming a run", "resume"),
            ("MON", "Watching a run", "residual"),
            ("PST", "Looking at results", "iso-surface"),
            ("UIX", "Getting started", "workflow"),
            ("ADV", "Advanced physics templates", "venturi"),
            ("NUM", "Mesh convergence and GCI", "GCI"),
            ("INT", "Exchanging data with other tools", "polar"),
        ];
        for (code, title, term) in modules {
            assert!(
                all.iter().any(|t| t.title == title),
                "{code}: no topic '{title}'"
            );
            let start = std::time::Instant::now();
            let found = search(all, term);
            let took = start.elapsed();
            assert!(
                took < std::time::Duration::from_millis(200),
                "{code} {term}: {took:?}"
            );
            let first = found.first().map(|&i| all[i].title.as_str());
            assert_eq!(first, Some(title), "{code}: searching '{term}'");
        }
    }

    /// NUM-14: every turbulence model and every solver family the Case Setup offers has a help
    /// topic "Limits: <name>" whose text says where it is weak. A new model or family fails this
    /// test until its topic is written.
    #[test]
    fn test_num_14_every_solver_and_model_has_a_limits_topic() {
        use case_writer::wizard_state::{SolverFamily, TurbulenceModel};
        let all = parse(TOPICS).expect("a valid topics file");
        let names: Vec<String> = TurbulenceModel::ALL
            .iter()
            .map(|m| m.name().to_string())
            // PHY-03: the sub-grid-scale models of the LES family are turbulence models too.
            .chain(
                case_writer::les::SgsModel::ALL
                    .iter()
                    .map(|m| m.name().to_string()),
            )
            .chain(SolverFamily::ALL.iter().map(|f| f.label().to_string()))
            .collect();
        for name in &names {
            let topic = all
                .iter()
                .find(|t| t.title == format!("Limits: {name}"))
                .unwrap_or_else(|| {
                    panic!("no help topic 'Limits: {name}'. Add one to help_topics.txt")
                });
            assert_eq!(topic.module, "Case Setup", "{name}");
            assert!(
                topic
                    .paragraphs
                    .iter()
                    .any(|p| p.starts_with("Where it is weak:") && p.len() > 120),
                "'Limits: {name}' needs a 'Where it is weak:' paragraph"
            );
        }
        // And no topic for something that is not offered.
        let limits = all
            .iter()
            .filter(|t| t.title.starts_with("Limits: "))
            .count();
        assert_eq!(
            limits,
            names.len(),
            "a Limits topic names no model or solver"
        );
    }

    /// UIX-05: ten sample terms each find the right topic first, in under 200 ms each.
    #[test]
    fn test_uix_05_ten_sample_terms_find_their_topic_in_under_200_ms() {
        let all = topics();
        let cases = [
            ("watertight", "Repairing and wrapping a surface"),
            ("snappyHexMesh", "Meshing with snappyHexMesh"),
            ("checkMesh", "Mesh quality and the gate"),
            ("atmosphere", "Setting up a case"),
            ("moment centre", "Forces and moments"),
            ("resume", "Starting, stopping and resuming a run"),
            ("residual", "Watching a run"),
            ("iso-surface", "Looking at results"),
            ("GCI", "Mesh convergence and GCI"),
            ("autosave", "Saving, autosave and recovery"),
        ];
        for (term, title) in cases {
            let start = std::time::Instant::now();
            let found = search(all, term);
            let took = start.elapsed();
            assert!(
                took < std::time::Duration::from_millis(200),
                "{term}: {took:?}"
            );
            let first = found.first().map(|&i| all[i].title.as_str());
            assert_eq!(first, Some(title), "searching '{term}'");
        }
    }

    #[test]
    fn test_uix_05_search_needs_every_word_and_an_empty_search_lists_everything() {
        let all = topics();
        assert_eq!(search(all, "").len(), all.len());
        assert_eq!(search(all, "   ").len(), all.len());
        assert!(search(all, "residual zzzunknown").is_empty());
        assert!(!search(all, "RESIDUAL plot").is_empty());
    }

    #[test]
    fn test_uix_05_a_bad_topics_file_names_its_problem() {
        assert!(parse("text first\n# T\nmodule: M\nbody").is_err());
        let e = parse("# T\nbody only").unwrap_err();
        assert!(e.contains("'T'") && e.contains("module"), "{e}");
    }

    /// F14 (full-app test): on a 900 px tall screen, and at the 1024 x 768 minimum window, the
    /// whole help window (down to its Close button) is on screen.
    #[test]
    fn test_f14_help_fits_the_screen() {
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
        for (w, h) in [(1600.0, 900.0), (1024.0, 768.0)] {
            let ctx = egui::Context::default();
            let mut help = HelpWindow::default();
            help.open();
            let input = || egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, h),
                )),
                ..Default::default()
            };
            let mut output = ctx.run(input(), |ctx| help.show(ctx));
            for _ in 0..4 {
                output = ctx.run(input(), |ctx| help.show(ctx));
            }
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut texts);
            }
            let close = ui_text::tr!("help_page.close");
            let (_, rect) = texts
                .iter()
                .find(|(t, _)| t == close)
                .unwrap_or_else(|| panic!("no Close at {w}x{h}: {texts:?}"));
            assert!(
                rect.bottom() <= h,
                "Close at {rect:?} is below the {h} px screen"
            );
            assert!(help.open);
        }
    }
}
