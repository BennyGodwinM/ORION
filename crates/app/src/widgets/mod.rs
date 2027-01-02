pub mod a11y;
pub mod cad_link_notice;
pub mod core_count;
pub mod error_banner;
pub mod group;
pub mod modal;
pub mod out_of_date_notice;
pub mod selectable;
pub mod settings_nav;
pub mod shell;
pub mod skippable;
pub mod steady_label;
pub mod tool_button;
pub mod unconfirmed_banner;

/// UIX-06: the hover text of a box the user types into, from its label.
pub fn enter_hover(label: &str) -> String {
    ui_text::tr!("widgets.enter_the", label = mid_sentence(label))
}

/// UIX-06: the hover text of a list the user picks from, from its label.
pub fn choose_hover(label: &str) -> String {
    ui_text::tr!("widgets.choose_the", label = mid_sentence(label))
}

/// `label` as it reads inside a sentence: the first capital lowered, unless the first word is an
/// abbreviation.
fn mid_sentence(label: &str) -> String {
    let mut chars = label.chars();
    match (chars.next(), chars.clone().next()) {
        (Some(first), second) if !second.is_some_and(char::is_uppercase) => {
            first.to_lowercase().chain(chars).collect()
        }
        _ => label.to_string(),
    }
}
