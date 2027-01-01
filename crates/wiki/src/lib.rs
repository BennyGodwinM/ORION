//! The offline help wiki (UIX-19, UIX-20, UIX-22): static HTML pages built from the files the
//! application and the user guide already use, so there is one source for each text:
//!
//! - `docs/wiki/glossary.csv`: the term pages and their preview summaries (spec A.2),
//! - `crates/app/help_topics.txt`: the module pages (the same topics the in-app help shows),
//! - `crates/app/option_help.txt`: one page for each help button (UIX-04, UIX-22.4),
//! - the example pack manifests: one page for each example guide (UIX-22.5),
//! - `docs/user-guide/bibliography.bib`: the citations.
//!
//! Every page opens from `file://` with no network: the style, the script and the search index
//! are files inside the wiki, and there is no font, script or image from anywhere else.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const GLOSSARY: &str = include_str!("../../../docs/wiki/glossary.csv");
const TOPICS: &str = include_str!("../../app/help_topics.txt");
const OPTIONS: &str = include_str!("../../app/option_help.txt");
const BIBLIOGRAPHY: &str = include_str!("../../../docs/user-guide/bibliography.bib");
const STYLE: &str = include_str!("../assets/wiki.css");
const SCRIPT: &str = include_str!("../assets/wiki.js");

/// The longest summary a preview box shows (UIX-20).
pub const SUMMARY_WORDS: usize = 40;

/// The master list of modules (spec A.2): one for each of Sections 2 to 15.
pub struct Module {
    pub code: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    /// The `module:` names of the help topics that make up this page.
    pub topic_modules: &'static [&'static str],
    pub cites: &'static [&'static str],
}

macro_rules! module {
    ($code:literal, $title:literal, $summary:literal, $topics:expr, $cites:expr) => {
        Module {
            code: $code,
            title: $title,
            summary: $summary,
            topic_modules: &$topics,
            cites: &$cites,
        }
    };
}

#[rustfmt::skip]
pub const MODULES: [Module; 14] = [
    module!("ARC", "Architecture", "How ORION works with OpenFOAM: where the solver runs, what stays on your computer and what never leaves it.", ["Architecture"], ["weller1998"]),
    module!("BAS", "Basics", "Everyday behaviour: progress, cancelling, error messages, shortcuts and what is remembered between sessions.", ["Basics"], []),
    module!("REL", "Reliability", "Saving, autosave, recovery, change history, undo and rollback.", ["Reliability", "History"], []),
    module!("PRJ", "Projects", "Project files, cases and export of a case that runs without ORION.", ["Projects"], []),
    module!("GEO", "Geometry", "Importing, repairing, wrapping and naming the surfaces of a model.", ["Geometry"], []),
    module!("MSH", "Meshing", "Building a mesh with blockMesh and snappyHexMesh and checking its quality.", ["Meshing"], []),
    module!("PHY", "Case Setup", "Choosing the physics, the solver family, boundary conditions and the models, with the limits of each.", ["Case Setup"], ["menter1994", "launder1974", "spalart1992"]),
    module!("RUN", "Run Control", "Starting, stopping, resuming and queueing solver runs.", ["Run Control"], ["patankar1972", "issa1986"]),
    module!("MON", "Monitoring", "Watching residuals, forces, probes and the solver log while a run goes on.", ["Monitoring"], []),
    module!("PST", "Post-Processing", "Looking at fields, cut planes, iso-surfaces, streamlines, forces and reports.", ["Post-Processing"], []),
    module!("UIX", "User interface", "Getting started, the workflow bar, settings, themes and keyboard shortcuts.", ["Overview", "Settings"], []),
    module!("ADV", "Advanced physics", "Templates for rotors, porous media, conjugate heat transfer, hypersonic flow and more.", ["Advanced physics"], []),
    module!("NUM", "Numerical trust", "Mesh convergence, GCI, uncertainty, parameter studies and the credibility record.", ["Trust", "Study"], ["celik2008", "roache1994", "asme2009", "oberkampf2010"]),
    module!("INT", "Integration", "Exchanging data with other tools and running ORION without the window.", ["Integration", "Headless"], []),
];

/// One row of `glossary.csv`.
pub struct Term {
    pub name: String,
    pub summary: String,
    pub module: String,
    pub cites: Vec<String>,
}

/// The rows of a CSV file (quoted fields may hold commas and doubled quotes), header dropped.
fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for line in text.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        let mut row = vec![String::new()];
        let mut quoted = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            let field = row.last_mut().expect("a row has a field");
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => field.push(chars.next().unwrap()),
                '"' => quoted = !quoted,
                ',' if !quoted => row.push(String::new()),
                _ => field.push(c),
            }
        }
        rows.push(row);
    }
    rows
}

pub fn terms() -> Vec<Term> {
    csv_rows(GLOSSARY)
        .into_iter()
        .map(|r| {
            let get = |i: usize| r.get(i).cloned().unwrap_or_default();
            Term {
                name: get(0),
                summary: get(1),
                module: get(2),
                cites: get(3)
                    .split(';')
                    .filter(|c| !c.is_empty())
                    .map(str::to_string)
                    .collect(),
            }
        })
        .collect()
}

/// A page or anchor name: ASCII letters and digits, the rest as single dashes.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.replace('+', " plus ").chars() {
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// `text` cut to at most [`SUMMARY_WORDS`] words: whole sentences if the first one fits, else the
/// first words with an ellipsis.
pub fn summary(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= SUMMARY_WORDS {
        return words.join(" ");
    }
    let mut cut = words[..SUMMARY_WORDS].join(" ");
    match cut.rfind(". ") {
        Some(end) => cut.truncate(end + 1),
        None => cut.push('…'),
    }
    cut
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

struct Topic {
    title: String,
    module: String,
    paragraphs: Vec<String>,
}

fn topics() -> Vec<Topic> {
    let mut out: Vec<Topic> = Vec::new();
    let mut new_paragraph = true;
    for line in TOPICS.lines() {
        if let Some(title) = line.strip_prefix("# ") {
            out.push(Topic {
                title: title.trim().to_string(),
                module: String::new(),
                paragraphs: Vec::new(),
            });
            new_paragraph = true;
            continue;
        }
        let Some(topic) = out.last_mut() else {
            continue;
        };
        if let Some(module) = line.strip_prefix("module:") {
            topic.module = module.trim().to_string();
        } else if line.starts_with("keywords:") || line.trim().is_empty() {
            new_paragraph = true;
        } else if new_paragraph {
            topic.paragraphs.push(line.trim().to_string());
            new_paragraph = false;
        } else if let Some(last) = topic.paragraphs.last_mut() {
            last.push(' ');
            last.push_str(line.trim());
        }
    }
    out
}

struct OptionPage {
    id: String,
    label: String,
    parts: Vec<(&'static str, String)>,
}

fn options() -> Vec<OptionPage> {
    let mut out: Vec<OptionPage> = Vec::new();
    for line in OPTIONS.lines() {
        if let Some((id, label)) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
            out.push(OptionPage {
                id: id.to_string(),
                label: label.trim().to_string(),
                parts: Vec::new(),
            });
        } else if let (Some(option), Some((key, value))) = (out.last_mut(), line.split_once(':')) {
            let heading = match key {
                "what" => "What it is",
                "does" => "What it does",
                "normal" => "Normal values",
                "risk" => "Risk of a wrong value",
                _ => continue,
            };
            option.parts.push((heading, value.trim().to_string()));
        }
    }
    out
}

fn option_module(id: &str) -> &'static str {
    match id.split('.').next() {
        Some("geo") => "GEO",
        Some("mesh") => "MSH",
        Some("run") => "RUN",
        Some("post") => "PST",
        Some("study") => "NUM",
        _ => "PHY",
    }
}

/// The reference of each bibliography entry as one line of plain text (no link leaves the wiki).
fn references() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for entry in BIBLIOGRAPHY.split("\n@") {
        let entry = entry.trim_start_matches('@');
        let Some((_, rest)) = entry.split_once('{') else {
            continue;
        };
        let Some((key, body)) = rest.split_once(',') else {
            continue;
        };
        let field = |name: &str| -> Option<String> {
            let line = body
                .lines()
                .find(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == name))?;
            let value = line.split_once('=')?.1.trim().trim_end_matches(',');
            Some(
                value
                    .replace("--", "–")
                    .replace("\\&", "&")
                    .replace(['{', '}', '\\', '"'], ""),
            )
        };
        let authors = field("author").or_else(|| field("editor"));
        let authors = authors.map(|a| {
            let names: Vec<&str> = a.split(" and ").collect();
            let surname = |n: &str| n.split(',').next().unwrap_or(n).trim().to_string();
            match names.as_slice() {
                [one] => surname(one),
                [one, two] => format!("{} and {}", surname(one), surname(two)),
                [first, ..] => format!("{} and others", surname(first)),
                [] => String::new(),
            }
        });
        let venue = ["journal", "booktitle", "publisher", "institution", "school"]
            .iter()
            .find_map(|n| field(n));
        let text = [authors, field("year"), field("title"), venue]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(". ")
            .replace("..", ".");
        out.insert(key.trim().to_string(), text);
    }
    out
}

/// Where a link goes (a wiki path, maybe with an anchor), its text and its preview summary.
#[derive(Clone)]
struct Target {
    path: String,
    title: String,
    summary: String,
}

/// One entry of the search index.
struct Entry {
    target: Target,
    kind: &'static str,
    body: String,
}

struct Site {
    files: BTreeMap<String, String>,
    index: Vec<Entry>,
    /// The words that become links to term pages, longest first: (word, exact case, target).
    words: Vec<(String, bool, Target)>,
}

impl Site {
    /// A link from the page at `from`, with its preview (UIX-20).
    fn link(from: &str, to: &Target, text: &str) -> String {
        let up = "../".repeat(from.matches('/').count());
        format!(
            "<a href=\"{up}{}\" data-tip=\"{}\">{}</a>",
            to.path,
            escape(&to.summary),
            escape(text)
        )
    }

    /// `text` as HTML, the first use of each term linked to its page.
    fn prose(&self, from: &str, text: &str, linked: &mut BTreeSet<String>) -> String {
        let lower = text.to_ascii_lowercase();
        let boundary = |at: usize, before: bool| {
            let c = if before {
                text[..at].chars().next_back()
            } else {
                text[at..].chars().next()
            };
            !c.is_some_and(char::is_alphanumeric)
        };
        let mut found: Vec<(usize, usize, &Target)> = Vec::new();
        for (word, exact, target) in &self.words {
            if target.path == from || linked.contains(&target.path) {
                continue;
            }
            let (hay, needle) = if *exact {
                (text, word.clone())
            } else {
                (lower.as_str(), word.to_ascii_lowercase())
            };
            let hit = hay.match_indices(&needle).map(|(i, _)| i).find(|&i| {
                let end = i + needle.len();
                boundary(i, true)
                    && boundary(end, false)
                    && !found.iter().any(|(s, e, _)| i < *e && end > *s)
            });
            if let Some(i) = hit {
                found.push((i, i + needle.len(), target));
                linked.insert(target.path.clone());
            }
        }
        found.sort_by_key(|f| f.0);
        let mut out = String::new();
        let mut at = 0;
        for (start, end, target) in found {
            out.push_str(&escape(&text[at..start]));
            out.push_str(&Site::link(from, target, &text[start..end]));
            at = end;
        }
        out.push_str(&escape(&text[at..]));
        out
    }

    fn page(&mut self, path: &str, title: &str, body: &str) {
        let up = "../".repeat(path.matches('/').count());
        let nav: String = [
            (
                "",
                "Home",
                "The list of every module, term, guide and help page of the wiki.",
            ),
            (
                "#modules",
                "Modules",
                "One page for each part of the application.",
            ),
            (
                "#terms",
                "Terms",
                "One page for each defined term, with a short definition.",
            ),
            (
                "#guides",
                "Example guides",
                "Step-by-step guides of the example cases, each with its expected result.",
            ),
            (
                "#options",
                "Options",
                "The help of each option that has a help button in the application.",
            ),
        ]
        .iter()
        .map(|(anchor, text, tip)| {
            format!("<a href=\"{up}index.html{anchor}\" data-tip=\"{tip}\">{text}</a>")
        })
        .collect();
        let html = format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self' file:; style-src 'self' file:; script-src 'self' file:\">\n\
             <title>{title} - ORION help</title>\n\
             <link rel=\"stylesheet\" href=\"{up}assets/wiki.css\">\n</head>\n\
             <body data-root=\"{up}\">\n<header><nav>{nav}</nav>\n\
             <div class=\"search\" role=\"search\"><label for=\"q\">Search help</label>\
             <input type=\"search\" id=\"q\" autocomplete=\"off\">\
             <ul id=\"results\" hidden></ul></div></header>\n\
             <main>\n<h1>{title}</h1>\n{body}</main>\n\
             <div id=\"preview\" role=\"tooltip\" hidden></div>\n\
             <script src=\"{up}assets/search-index.js\"></script>\n\
             <script src=\"{up}assets/wiki.js\"></script>\n</body>\n</html>\n",
            title = escape(title),
        );
        self.files.insert(path.to_string(), html);
    }
}

fn module_target(m: &Module) -> Target {
    Target {
        path: format!("module-{}.html", m.code.to_ascii_lowercase()),
        title: m.title.to_string(),
        summary: m.summary.to_string(),
    }
}

fn term_target(t: &Term) -> Target {
    Target {
        path: format!("terms/{}.html", slug(&t.name)),
        title: t.name.clone(),
        summary: summary(&t.summary),
    }
}

/// The words in running text that mean the term: its name, without a trailing symbol or
/// abbreviation, and the abbreviation. An all-capitals word is matched with its case.
fn aliases(name: &str) -> Vec<(String, bool)> {
    let mut words = vec![name.to_string()];
    if let Some((base, short)) = name.split_once(" (") {
        words = vec![base.to_string(), short.trim_end_matches(')').to_string()];
    }
    for symbol in [" Cd", " Cl", " Cm"] {
        if let Some(base) = name.strip_suffix(symbol) {
            words = vec![base.to_string()];
        }
    }
    words
        .into_iter()
        .map(|w| {
            let exact = !w.chars().any(char::is_lowercase);
            (w, exact)
        })
        .collect()
}

/// The pages of the wiki, by path relative to the wiki folder. `pack` is the example pack folder.
pub fn build(pack: &Path) -> Result<BTreeMap<String, String>, String> {
    let terms = terms();
    let topics = topics();
    let options = options();
    let refs = references();
    let examples = example_pack::load(pack)?;

    let mut words: Vec<(String, bool, Target)> = terms
        .iter()
        .flat_map(|t| {
            aliases(&t.name)
                .into_iter()
                .map(|(w, exact)| (w, exact, term_target(t)))
        })
        .collect();
    words.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
    let mut site = Site {
        files: BTreeMap::new(),
        index: Vec::new(),
        words,
    };

    let cite_target = |key: &str| -> Result<Target, String> {
        let text = refs
            .get(key)
            .ok_or_else(|| format!("no bibliography entry '{key}'"))?;
        Ok(Target {
            path: format!("references.html#{key}"),
            title: key.to_string(),
            summary: summary(text),
        })
    };
    let citations = |from: &str, keys: &[&str]| -> Result<String, String> {
        if keys.is_empty() {
            return Ok(String::new());
        }
        let mut out = String::from("<h2>References</h2>\n<ul>\n");
        for key in keys {
            let target = cite_target(key)?;
            out.push_str(&format!(
                "<li>{}</li>\n",
                Site::link(from, &target, &target.summary)
            ));
        }
        out.push_str("</ul>\n");
        Ok(out)
    };
    let module = |code: &str| -> Result<&'static Module, String> {
        MODULES
            .iter()
            .find(|m| m.code == code)
            .ok_or_else(|| format!("no module '{code}'"))
    };

    for m in &MODULES {
        let target = module_target(m);
        let path = target.path.clone();
        let mut linked = BTreeSet::new();
        let mut body = format!(
            "<p class=\"lead\">{}</p>\n",
            site.prose(&path, m.summary, &mut linked)
        );
        let mut text = String::new();
        for topic in topics
            .iter()
            .filter(|t| m.topic_modules.contains(&t.module.as_str()))
        {
            body.push_str(&format!(
                "<section id=\"{}\">\n<h2>{}</h2>\n",
                slug(&topic.title),
                escape(&topic.title)
            ));
            for p in &topic.paragraphs {
                body.push_str(&format!("<p>{}</p>\n", site.prose(&path, p, &mut linked)));
                text.push_str(p);
                text.push(' ');
            }
            body.push_str("</section>\n");
            site.index.push(Entry {
                target: Target {
                    path: format!("{path}#{}", slug(&topic.title)),
                    title: topic.title.clone(),
                    summary: summary(topic.paragraphs.first().map_or("", String::as_str)),
                },
                kind: "topic",
                body: topic.paragraphs.join(" "),
            });
        }
        let own: Vec<&Term> = terms.iter().filter(|t| t.module == m.code).collect();
        if !own.is_empty() {
            body.push_str("<h2>Terms</h2>\n<ul class=\"columns\">\n");
            for t in own {
                body.push_str(&format!(
                    "<li>{}</li>\n",
                    Site::link(&path, &term_target(t), &t.name)
                ));
            }
            body.push_str("</ul>\n");
        }
        body.push_str(&citations(&path, m.cites)?);
        site.page(&path, m.title, &body);
        site.index.push(Entry {
            target,
            kind: "module",
            body: text,
        });
    }

    for t in &terms {
        let target = term_target(t);
        let path = target.path.clone();
        let m = module(&t.module)?;
        let mut linked = BTreeSet::new();
        let mut body = format!(
            "<p class=\"lead\">{}</p>\n<p>Module: {}</p>\n",
            site.prose(&path, &t.summary, &mut linked),
            Site::link(&path, &module_target(m), m.title)
        );
        let related: Vec<&Term> = terms
            .iter()
            .filter(|o| o.module == t.module && o.name != t.name)
            .collect();
        if !related.is_empty() {
            body.push_str("<h2>Related terms</h2>\n<ul class=\"columns\">\n");
            for o in related {
                body.push_str(&format!(
                    "<li>{}</li>\n",
                    Site::link(&path, &term_target(o), &o.name)
                ));
            }
            body.push_str("</ul>\n");
        }
        let cites: Vec<&str> = t.cites.iter().map(String::as_str).collect();
        body.push_str(&citations(&path, &cites)?);
        site.page(&path, &t.name, &body);
        site.index.push(Entry {
            target,
            kind: "term",
            body: String::new(),
        });
    }

    let mut guide_links: BTreeMap<&str, Vec<Target>> = BTreeMap::new();
    for (_, m) in &examples {
        let e = &m.expected;
        let how = match e.reduce {
            example_pack::Reduce::Max => "largest value",
            example_pack::Reduce::Min => "smallest value",
            example_pack::Reduce::Mean => "average over the cells",
            example_pack::Reduce::MaxMagnitude => "largest magnitude",
        };
        let target = Target {
            path: format!("guides/{}.html", m.id),
            title: m.title.clone(),
            summary: summary(&m.goal),
        };
        let path = target.path.clone();
        let mut body = format!(
            "<p class=\"lead\">{}</p>\n<p>The case is in the <code>examples</code> folder of the \
             installation when the Example cases component is installed. Copy its folder to a place \
             of your own before you run it. No file needs editing.</p>\n<ol>\n\
             <li>In ORION, choose <strong>File &gt; Import OpenFOAM Case…</strong> and pick the folder <code>{id}/{id}.case</code>.</li>\n",
            escape(&m.goal),
            id = escape(&m.id)
        );
        for command in &m.run {
            body.push_str(&format!(
                "<li>In <code>{}.case</code>, in your OpenFOAM terminal (WSL2), run <code>{}</code>.</li>\n",
                escape(&m.id),
                escape(&command.join(" "))
            ));
        }
        body.push_str(&format!(
            "<li>Look at the field <code>{field}</code> at the last time.</li>\n</ol>\n\
             <h2>Expected result</h2>\n<p>The {how} of <code>{field}</code> is {} {}, within {} percent.</p>\n",
            e.value,
            escape(&e.unit),
            e.tolerance_percent,
            field = escape(&e.field),
        ));
        site.page(&path, &m.title, &body);
        guide_links
            .entry(m.catalogue.as_str())
            .or_default()
            .push(target.clone());
        site.index.push(Entry {
            target,
            kind: "guide",
            body: format!("{} {}", m.id, m.catalogue),
        });
    }

    for o in &options {
        let m = module(option_module(&o.id))?;
        let path = format!("options/{}.html", o.id);
        let mut linked = BTreeSet::new();
        let mut body = String::new();
        for (heading, text) in &o.parts {
            body.push_str(&format!(
                "<h2>{heading}</h2>\n<p>{}</p>\n",
                site.prose(&path, text, &mut linked)
            ));
        }
        body.push_str(&format!(
            "<p>Module: {}</p>\n",
            Site::link(&path, &module_target(m), m.title)
        ));
        site.page(&path, &o.label, &body);
        site.index.push(Entry {
            target: Target {
                path,
                title: o.label.clone(),
                summary: summary(o.parts.first().map_or("", |p| p.1.as_str())),
            },
            kind: "option",
            body: o.id.clone(),
        });
    }

    let mut body =
        String::from("<p>The pages below are a list of the references the wiki cites.</p>\n<ul>\n");
    for (key, text) in &refs {
        body.push_str(&format!(
            "<li id=\"{}\">{}</li>\n",
            escape(key),
            escape(text)
        ));
    }
    body.push_str("</ul>\n");
    site.page("references.html", "References", &body);

    let mut home = String::from(
        "<p class=\"lead\">The help of ORION. It works with no network; rest the pointer on a link to preview it.</p>\n",
    );
    let list = |id: &str, title: &str, targets: Vec<Target>| {
        let items: String = targets
            .iter()
            .map(|t| format!("<li>{}</li>\n", Site::link("index.html", t, &t.title)))
            .collect();
        format!("<h2 id=\"{id}\">{title}</h2>\n<ul class=\"columns\">\n{items}</ul>\n")
    };
    home.push_str(&list(
        "modules",
        "Modules",
        MODULES.iter().map(module_target).collect(),
    ));
    let mut sorted: Vec<Target> = terms.iter().map(term_target).collect();
    sorted.sort_by_key(|t| t.title.to_lowercase());
    home.push_str(&list("terms", "Terms", sorted));
    home.push_str("<h2 id=\"guides\">Example guides</h2>\n");
    for (catalogue, targets) in guide_links {
        let items: String = targets
            .iter()
            .map(|t| format!("<li>{}</li>\n", Site::link("index.html", t, &t.title)))
            .collect();
        home.push_str(&format!(
            "<h3>{}</h3>\n<ul>\n{items}</ul>\n",
            escape(catalogue)
        ));
    }
    home.push_str(&list(
        "options",
        "Options",
        options
            .iter()
            .map(|o| Target {
                path: format!("options/{}.html", o.id),
                title: o.label.clone(),
                summary: summary(o.parts.first().map_or("", |p| p.1.as_str())),
            })
            .collect(),
    ));
    site.page("index.html", "ORION help wiki", &home);

    let index: Vec<serde_json::Value> = site
        .index
        .iter()
        .map(|e| {
            serde_json::json!({"u": e.target.path, "t": e.target.title, "k": e.kind,
                               "s": e.target.summary, "b": e.body})
        })
        .collect();
    site.files.insert(
        "assets/search-index.js".into(),
        format!("window.WIKI_INDEX = {};\n", serde_json::Value::Array(index)),
    );
    site.files.insert("assets/wiki.css".into(), STYLE.into());
    site.files.insert("assets/wiki.js".into(), SCRIPT.into());
    Ok(site.files)
}

/// The example pack of this repository.
pub fn repository_pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/pack")
}

/// Writes the wiki to `out` and returns the number of files.
pub fn write(out: &Path) -> Result<usize, String> {
    let files = build(&repository_pack())?;
    for (path, content) in &files {
        let file = out.join(path);
        let folder = file.parent().unwrap_or(out);
        std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(&file, content))
            .map_err(|e| format!("could not write {path} of the wiki: {e}"))?;
    }
    Ok(files.len())
}

#[cfg(test)]
mod theme_tests {
    /// UIX-30: the help wiki follows ORION's theme, which is always dark, whatever the browser
    /// or Windows prefers.
    #[test]
    fn test_uix_30_the_wiki_is_dark_whatever_the_system_prefers() {
        assert!(super::STYLE.contains("color-scheme: dark"));
        assert!(!super::STYLE.contains("prefers-color-scheme"));
    }
}
