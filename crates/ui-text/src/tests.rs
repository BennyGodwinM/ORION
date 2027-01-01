use super::*;

#[test]
fn test_a_key_reads_its_english_text() {
    assert_eq!(tr!("ui_text.plain"), "Generate mesh");
    const T: Text = text!("ui_text.plain");
    assert_eq!(T, "Generate mesh");
    assert_eq!(format!("{T}|{T:?}"), "Generate mesh|\"Generate mesh\"");
}

#[test]
fn test_values_and_braces_are_filled_in() {
    assert_eq!(
        tr!("ui_text.sample", count = 3, folder = "run"),
        "Wrote 3 files to run."
    );
    assert_eq!(
        tr!("ui_text.brace", value = "{count}"),
        "A {brace} and {count}."
    );
}

#[test]
fn test_uix_41_2_the_test_language_is_at_least_40_percent_longer() {
    for (key, english) in ENGLISH {
        let longer = stretch(english);
        assert_eq!(placeholders(english), placeholders(&longer), "{key}");
        let plain = |s: &str| {
            let mut depth = 0;
            s.chars()
                .filter(|c| match c {
                    '{' => {
                        depth += 1;
                        false
                    }
                    '}' => {
                        depth -= 1;
                        false
                    }
                    _ => depth <= 0,
                })
                .count()
        };
        if english.chars().any(char::is_alphabetic) && !english.contains(['{', '}']) {
            assert!(
                plain(&longer) * 5 >= plain(english) * 7,
                "{key}: {longer:?} is not 40 percent longer than {english:?}"
            );
        }
    }
    assert_eq!(stretch("1.5 / 2"), "1.5 / 2");
    with_language(longer_language(), || {
        assert!(tr!("ui_text.plain").len() >= "Generate mesh".len() * 7 / 5);
    });
    assert_eq!(tr!("ui_text.plain"), "Generate mesh");
}

#[test]
fn test_uix_41_a_language_folder_is_read_without_a_code_change() {
    let dir = std::env::temp_dir().join(format!("orion-lang-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("ui_text.toml"),
        "plain = \"Netz erzeugen\"\nsample = \"{count} nur\"\nnothing = \"x\"\n",
    )
    .unwrap();
    let (table, problems) = read_language(&dir).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    with_language(table, || {
        assert_eq!(tr!("ui_text.plain"), "Netz erzeugen");
        // Its names differ: English is shown.
        assert_eq!(
            tr!("ui_text.sample", count = 1, folder = "a"),
            "Wrote 1 files to a."
        );
    });
    assert_eq!(problems.len(), 2, "{problems:?}");
}

#[test]
fn a_shown_text_is_traced_back_to_its_english() {
    let (id, (_, english)) = ENGLISH
        .iter()
        .enumerate()
        .find(|(_, (_, text))| text.chars().filter(|c| c.is_alphabetic()).count() > 8)
        .unwrap();
    with_language(longer_language(), || {
        assert_eq!(english_of(get(id)), *english);
        assert_eq!(english_of("no such text"), "no such text");
    });
    assert_eq!(english_of(english), *english);
}
