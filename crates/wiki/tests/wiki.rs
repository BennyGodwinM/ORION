//! UIX-19, UIX-20, UIX-22.5: static checks of the built wiki. The browser checks (opening times,
//! hover, crawl) are in `scripts/wiki_check.js`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use wiki::{slug, summary, terms, MODULES, SUMMARY_WORDS};

fn site() -> &'static BTreeMap<String, String> {
    static SITE: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    SITE.get_or_init(|| wiki::build(&wiki::repository_pack()).expect("the wiki builds"))
}

fn pages() -> impl Iterator<Item = (&'static String, &'static String)> {
    site().iter().filter(|(p, _)| p.ends_with(".html"))
}

/// The value of `name="..."` in an element's opening tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let rest = tag.split_once(&format!("{name}=\""))?.1;
    rest.split_once('"').map(|(value, _)| value)
}

/// The opening tags of every `<a>` element of a page.
fn anchors(html: &str) -> impl Iterator<Item = &str> {
    html.split("<a ")
        .skip(1)
        .map(|s| &s[..s.find('>').expect("a closed tag")])
}

/// The wiki path a link on `page` leads to, and its anchor.
fn resolve(page: &str, href: &str) -> (String, Option<String>) {
    let (path, anchor) = match href.split_once('#') {
        Some((p, a)) => (p, Some(a.to_string())),
        None => (href, None),
    };
    let mut parts: Vec<&str> = page.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        if part == ".." {
            parts.pop().expect("a link stays inside the wiki");
        } else {
            parts.push(part);
        }
    }
    (parts.join("/"), anchor)
}

#[test]
fn test_uix_19_every_module_and_term_of_the_master_list_has_a_page() {
    assert_eq!(MODULES.len(), 14);
    let mut expected: Vec<String> = MODULES
        .iter()
        .map(|m| format!("module-{}.html", m.code.to_ascii_lowercase()))
        .collect();
    expected.extend(
        terms()
            .iter()
            .map(|t| format!("terms/{}.html", slug(&t.name))),
    );
    let unique: BTreeSet<&String> = expected.iter().collect();
    assert_eq!(
        unique.len(),
        expected.len(),
        "two entries share a page name"
    );
    let missing: Vec<_> = expected
        .iter()
        .filter(|p| !site().contains_key(*p))
        .collect();
    assert!(missing.is_empty(), "no page for {missing:?}");
    // Every module page has text of its own.
    for m in &MODULES {
        let page = &site()[&format!("module-{}.html", m.code.to_ascii_lowercase())];
        assert!(page.contains("<section id="), "{} has no topic", m.code);
    }
}

#[test]
fn test_uix_19_glossary_csv_is_complete_and_follows_the_user_guide_glossary() {
    for t in terms() {
        assert!(!t.name.is_empty() && !t.summary.is_empty(), "{}", t.name);
        assert!(MODULES.iter().any(|m| m.code == t.module), "{}", t.name);
        assert!(
            t.summary.split_whitespace().count() <= SUMMARY_WORDS,
            "{}: the summary in glossary.csv has over {SUMMARY_WORDS} words",
            t.name
        );
    }
    let chapter = include_str!("../../../docs/user-guide/src/17-glossary.md").replace("\r\n", "\n");
    let lines: Vec<&str> = chapter.lines().collect();
    let in_guide = lines
        .windows(2)
        .filter(|w| w[1].starts_with(":   "))
        .count();
    assert_eq!(
        in_guide,
        terms().len(),
        "a term was added to or removed from one of 17-glossary.md and glossary.csv only"
    );
}

#[test]
fn test_uix_19_each_of_the_20_listed_terms_names_a_page() {
    let listed: Vec<&str> = include_str!("../../../docs/wiki/search-terms.txt")
        .lines()
        .collect();
    assert_eq!(listed.len(), 20);
    for name in listed {
        assert!(terms().iter().any(|t| t.name == name), "no term '{name}'");
    }
}

#[test]
fn test_uix_19_no_page_has_an_edit_control() {
    for (path, html) in pages() {
        for control in [
            "<textarea",
            "contenteditable",
            "<form",
            "<select",
            "<button",
        ] {
            assert!(!html.contains(control), "{path} has {control}");
        }
        // The one input is the search box.
        assert_eq!(html.matches("<input").count(), 1, "{path}");
        assert!(html.contains("<input type=\"search\""), "{path}");
    }
}

#[test]
fn test_uix_19_nothing_is_loaded_from_outside_the_wiki() {
    for (path, content) in site() {
        for outside in [
            "http://",
            "https://",
            "src=\"//",
            "href=\"//",
            "@import",
            "url(",
        ] {
            assert!(!content.contains(outside), "{path} contains {outside}");
        }
    }
}

#[test]
fn test_uix_20_every_link_has_a_summary_of_40_words_or_fewer_and_leads_somewhere() {
    let mut links = 0;
    for (path, html) in pages() {
        for tag in anchors(html) {
            links += 1;
            let tip = attribute(tag, "data-tip").unwrap_or("");
            let words = tip.split_whitespace().count();
            assert!(
                (1..=SUMMARY_WORDS).contains(&words),
                "{path}: {words} words in <a {tag}>"
            );
            let href = attribute(tag, "href").expect("a link has an href");
            let (to, anchor) = resolve(path, href);
            let page = site()
                .get(&to)
                .unwrap_or_else(|| panic!("{path}: {href} leads nowhere"));
            if let Some(anchor) = anchor {
                assert!(
                    page.contains(&format!("id=\"{anchor}\"")),
                    "{path}: no anchor in {href}"
                );
            }
        }
    }
    assert!(links > 1000, "{links} links");
}

#[test]
fn test_uix_20_a_long_summary_is_cut_to_40_words() {
    let long = "word ".repeat(100);
    assert_eq!(summary(&long).split_whitespace().count(), SUMMARY_WORDS);
    assert_eq!(summary("A short one."), "A short one.");
}

#[test]
fn test_uix_22_the_wiki_index_links_every_example_guide() {
    let examples = example_pack::load(&wiki::repository_pack()).unwrap();
    assert!(!examples.is_empty());
    let index = &site()["index.html"];
    let unlinked: Vec<_> = examples
        .iter()
        .filter(|(_, m)| !index.contains(&format!("href=\"guides/{}.html\"", m.id)))
        .map(|(_, m)| &m.id)
        .collect();
    assert!(unlinked.is_empty(), "guides with no link: {unlinked:?}");
    for (_, m) in &examples {
        let page = &site()[&format!("guides/{}.html", m.id)];
        assert!(page.contains("Expected result") && page.contains("percent"));
    }
}
