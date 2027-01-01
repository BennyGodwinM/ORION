//! UIX-32: an audit of every button the app draws. The walk visits every screen state the other
//! audits visit (main screens with advanced options off and on, each Case Setup step, every
//! dialog, a running and a converged run). On each it lists every button egui produced and checks:
//! 32.1 no button is without a text label in the default mode, 32.4 no label has more than 3
//! words, 32.2/32.3 with the compact toolbar on, every button shows a tooltip within 500 ms.

use super::tooltip_audit::{controls, frame_at, walk_screens};
use crate::widgets::tool_button::{label_word_count, TOOLTIP_DELAY_SECONDS};

/// UIX-32.3: the tooltip delay is under 500 ms.
const _: () = assert!(TOOLTIP_DELAY_SECONDS < 0.5);

/// Words in a button's label; the "…" that marks a button opening a dialog is not a word.
fn words(label: &str) -> usize {
    label_word_count(label.trim_end_matches('…').trim_end_matches("...").trim())
}

/// A button whose visible mark is the Help icon and whose name, "Help on <option>", repeats the label of the
/// option it sits beside (UIX-04): the option's own label is the text label it has.
fn is_help_button(label: &str) -> bool {
    label.starts_with("Help on ")
}

/// Every button of every screen state, as `(screen, label)`.
fn all_buttons() -> (usize, Vec<(String, String)>) {
    let mut screens = 0;
    let mut buttons = Vec::new();
    walk_screens(&mut |name, _dialog, ctx, app, clock| {
        assert!(
            !app.compact_toolbar,
            "{name}: the walk uses the default mode"
        );
        for _ in 0..4 {
            *clock += 0.1;
            frame_at(ctx, app, vec![], *clock);
        }
        screens += 1;
        for c in controls(ctx) {
            if c.kind == "Button" {
                buttons.push((name.to_string(), c.label));
            }
        }
    });
    (screens, buttons)
}

/// UIX-32.1: in the default mode no button is without a text label (an icon alone, a symbol
/// alone). UIX-32.4: no label has more than 3 words.
#[test]
fn test_uix_32_every_button_has_a_label_of_three_words_or_fewer() {
    let (screens, buttons) = all_buttons();
    assert!(screens >= 30, "only {screens} screens were walked");
    assert!(
        buttons.len() >= 300,
        "only {} buttons were read",
        buttons.len()
    );
    let mut problems = std::collections::BTreeSet::new();
    for (screen, label) in &buttons {
        if is_help_button(label) {
            continue;
        }
        let has_text = label.chars().any(|c| c.is_alphanumeric());
        if !has_text {
            problems.insert(format!("{screen}: button with no text label ('{label}')"));
        } else if words(label) > 3 {
            problems.insert(format!("{screen}: label of more than 3 words '{label}'"));
        }
    }
    assert!(
        problems.is_empty(),
        "{} button labels: {problems:#?}",
        problems.len()
    );
}

/// UIX-32.2/32.3: with the compact toolbar on, on every screen state, each button the pointer can
/// reach shows a tooltip, and it shows in under 500 ms of the pointer resting on it.
#[test]
fn test_uix_32_every_button_shows_a_tooltip_in_compact_mode() {
    let mut screens = 0;
    let mut buttons = 0;
    let mut bad = Vec::new();
    walk_screens(&mut |name, dialog, ctx, app, clock| {
        app.compact_toolbar = true;
        for _ in 0..4 {
            *clock += 0.1;
            frame_at(ctx, app, vec![], *clock);
        }
        screens += 1;
        let list: Vec<_> = controls(ctx)
            .into_iter()
            .filter(|c| c.kind == "Button")
            .collect();
        for c in list {
            buttons += 1;
            *clock += 1.0;
            frame_at(ctx, app, vec![egui::Event::PointerGone], *clock);
            *clock += 0.05;
            frame_at(
                ctx,
                app,
                vec![egui::Event::PointerMoved(c.rect.center())],
                *clock,
            );
            let landed = ctx.viewport(|v| {
                v.hits.click.as_ref().is_some_and(|w| w.id == c.id)
                    || v.hits.drag.as_ref().is_some_and(|w| w.id == c.id)
            });
            if !landed {
                // Behind a dialog or clipped: not reachable, as in the hover audit.
                if !dialog {
                    bad.push(format!(
                        "{name}: '{}' is out of the pointer's reach",
                        c.label
                    ));
                }
                continue;
            }
            // The pointer rests; the tooltip must show within 0.5 s of the resting start.
            let mut shown_at = None;
            for step in 1..=5 {
                *clock += 0.1;
                frame_at(ctx, app, vec![], *clock);
                if ctx.memory(|m| {
                    m.areas()
                        .visible_layer_ids()
                        .iter()
                        .any(|l| l.order == egui::Order::Tooltip)
                }) {
                    shown_at = Some(step);
                    break;
                }
            }
            match shown_at {
                Some(step) if (step as f64) * 0.1 < 0.5 + 0.05 => {}
                _ => bad.push(format!("{name}: '{}' shows no tooltip in 500 ms", c.label)),
            }
        }
    });
    assert!(screens >= 30, "only {screens} screens were walked");
    assert!(buttons >= 300, "only {buttons} buttons were audited");
    assert!(bad.is_empty(), "{} buttons: {bad:#?}", bad.len());
}

/// UIX-32.4 over the source: the label of every button the walk may not reach (a button that
/// shows only with a result, a failed run, an open study) is read from the code. A literal given
/// to `.button(..)`, `.small_button(..)` or `Button::new(..)`, or a `const NAME: &str` given to
/// one, has 3 words or fewer.
#[test]
fn test_uix_32_button_labels_in_the_source_have_three_words_or_fewer() {
    fn rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    /// The text starting at `s` (after optional `&` and whitespace), if any: a string literal,
    /// or the English text of a `tr!("key")` or `text!("key")` with no values.
    fn literal(s: &str) -> Option<String> {
        let s = s.trim_start().trim_start_matches('&').trim_start();
        if let Some(call) = s
            .strip_prefix("ui_text::tr!(")
            .or_else(|| s.strip_prefix("ui_text::text!("))
        {
            let rest = call.trim_start().strip_prefix('"')?;
            let (key, after) = rest.split_once('"')?;
            if !after.trim_start().starts_with(')') {
                return None;
            }
            return ui_text::ENGLISH
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, text)| text.to_string());
        }
        let rest = s.strip_prefix('"')?;
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    }
    fn ident(s: &str) -> String {
        s.trim_start()
            .trim_start_matches('&')
            .trim_start()
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&root, &mut files);
    let mut texts = Vec::new();
    for f in files {
        let name = f
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if name.contains("tests") {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap();
        let shipped = text.split("#[cfg(test)]").next().unwrap().to_string();
        texts.push((name, shipped));
    }
    // const NAME: &str = "text";
    let mut consts = std::collections::HashMap::new();
    for (_, text) in &texts {
        let mut rest = text.as_str();
        while let Some(at) = rest.find("const ") {
            rest = &rest[at + 6..];
            let name = ident(rest);
            let after = &rest[name.len()..];
            let Some(after) = after.trim_start().strip_prefix(':') else {
                continue;
            };
            let after = after.trim_start();
            let Some(after) = after
                .strip_prefix("&str")
                .or_else(|| after.strip_prefix("&'static str"))
                .or_else(|| after.strip_prefix("ui_text::Text"))
            else {
                continue;
            };
            let Some(after) = after.trim_start().strip_prefix('=') else {
                continue;
            };
            if let Some(value) = literal(after) {
                consts.insert(name, value);
            }
        }
    }
    let mut problems = std::collections::BTreeSet::new();
    let mut checked = 0;
    // The helpers that draw an icon before the label take it as their third argument.
    let openers = [
        (".button(", 0),
        (".small_button(", 0),
        ("Button::new(", 0),
        ("action_button(", 2),
        ("with_icon(", 2),
        ("primary_action(", 2),
    ];
    for (name, text) in &texts {
        for (opener, skip) in openers {
            let mut rest = text.as_str();
            while let Some(at) = rest.find(opener) {
                rest = &rest[at + opener.len()..];
                let mut argument = rest;
                for _ in 0..skip {
                    argument = argument
                        .split_once(',')
                        .map_or("", |(_, after)| after.trim_start());
                }
                let label = literal(argument).or_else(|| consts.get(&ident(argument)).cloned());
                let Some(label) = label else { continue };
                checked += 1;
                if !is_help_button(&label) && words(&label) > 3 {
                    problems.insert(format!("{name}: '{label}'"));
                }
            }
        }
    }
    assert!(checked >= 150, "only {checked} button labels were read");
    assert!(
        problems.is_empty(),
        "{} button labels of more than 3 words: {problems:#?}",
        problems.len()
    );
}
