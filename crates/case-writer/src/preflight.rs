//! PHY-23: the check run before every solver start. It reads the case as it is on disk —
//! including raw edits — and finds what OpenFOAM would refuse at start-up or run wrongly with:
//!
//! - a field the solver needs (`U`, `p` — `p_rgh` for the VoF solvers, `U` and `T` for
//!   `scalarTransportFoam` — and the turbulence model's fields) missing from the start time
//!   folder, or without an `internalField` (initial value);
//! - a mesh patch (from `constant/polyMesh/boundary`) with no `boundaryField` entry in a field
//!   (an entry may name the patch, a quoted regular expression, or the patch's `inGroups`
//!   group; `#includeEtc "caseDicts/setConstraintTypes"` covers constraint patches);
//! - `system/fvSchemes` without one of its six sections, a section with nothing in it, or —
//!   when `divSchemes` has `default none` — no entry for a convection term the solver needs.
//!
//! Each problem names the field and the patch (or the scheme section) and the next action.
//! The mesh-quality gate (MSH-36) is the fourth PHY-23 check and runs beside this one.

use std::path::Path;

/// One reason the case cannot run, in words a user acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreflightProblem {
    pub field: Option<String>,
    pub patch: Option<String>,
    pub message: String,
}

/// Patch types OpenFOAM's `setConstraintTypes` include gives a condition to.
const CONSTRAINT_TYPES: [&str; 9] = [
    "empty",
    "symmetry",
    "symmetryPlane",
    "wedge",
    "cyclic",
    "cyclicAMI",
    "cyclicACMI",
    "processor",
    "processorCyclic",
];

/// The six `fvSchemes` sections every solver reads.
pub const SCHEME_SECTIONS: [&str; 6] = [
    "ddtSchemes",
    "gradSchemes",
    "divSchemes",
    "laplacianSchemes",
    "interpolationSchemes",
    "snGradSchemes",
];

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Str(String),
    Open,
    Close,
    Semi,
    Other,
}

fn tokenize(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            c if c.is_whitespace() => i += 1,
            '/' if next == Some('/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if next == Some('*') => {
                i += 2;
                while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
            }
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 1;
                    }
                    s.push(chars[i]);
                    i += 1;
                }
                i += 1;
                out.push(Token::Str(s));
            }
            '{' => {
                out.push(Token::Open);
                i += 1;
            }
            '}' => {
                out.push(Token::Close);
                i += 1;
            }
            ';' => {
                out.push(Token::Semi);
                i += 1;
            }
            '(' | ')' | '[' | ']' => {
                out.push(Token::Other);
                i += 1;
            }
            _ => {
                // A word; parentheses opened inside it stay in it (`div(phi,U)`, `grad(U)`).
                let mut s = String::new();
                let mut depth = 0;
                while i < chars.len() {
                    let ch = chars[i];
                    if ch == '(' && !s.is_empty() {
                        depth += 1;
                    } else if ch == ')' && depth > 0 {
                        depth -= 1;
                    } else if ch.is_whitespace() || "{}()[];\"".contains(ch) {
                        break;
                    }
                    s.push(ch);
                    i += 1;
                }
                out.push(Token::Word(s));
            }
        }
    }
    out
}

/// An entry of a dictionary level: its keyword and, for a sub-dictionary, its tokens.
#[derive(Clone, Debug)]
struct Entry {
    key: String,
    quoted: bool,
    block: Option<Vec<Token>>,
    value: Vec<Token>,
}

/// The entries at the top level of `tokens` (keyword then a `{ … }` block or a value up to
/// `;`). Directives such as `#includeEtc "…"` are entries with the directive as key.
fn entries(tokens: &[Token]) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let (key, quoted) = match &tokens[i] {
            Token::Word(w) => (w.clone(), false),
            Token::Str(s) => (s.clone(), true),
            _ => {
                i += 1;
                continue;
            }
        };
        i += 1;
        if key.starts_with('#') {
            let value = tokens.get(i).cloned().into_iter().collect();
            i += 1;
            out.push(Entry {
                key,
                quoted,
                block: None,
                value,
            });
            continue;
        }
        if tokens.get(i) == Some(&Token::Open) {
            let mut depth = 1;
            let start = i + 1;
            i += 1;
            while i < tokens.len() && depth > 0 {
                match tokens[i] {
                    Token::Open => depth += 1,
                    Token::Close => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            out.push(Entry {
                key,
                quoted,
                block: Some(tokens[start..i.saturating_sub(1)].to_vec()),
                value: Vec::new(),
            });
        } else {
            let start = i;
            let mut depth = 0;
            while i < tokens.len() && !(tokens[i] == Token::Semi && depth == 0) {
                match tokens[i] {
                    Token::Open => depth += 1,
                    Token::Close => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            out.push(Entry {
                key,
                quoted,
                block: None,
                value: tokens[start..i.min(tokens.len())].to_vec(),
            });
            i += 1;
        }
    }
    out
}

fn word(tokens: &[Token]) -> Option<&str> {
    tokens.iter().find_map(|t| match t {
        Token::Word(w) => Some(w.as_str()),
        _ => None,
    })
}

/// A mesh patch: its name, type and groups.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshPatch {
    pub name: String,
    pub patch_type: String,
    pub groups: Vec<String>,
}

/// The patches in `constant/polyMesh/boundary` (`N ( name { type …; inGroups …; } … )`).
pub fn mesh_patches(boundary_text: &str) -> Vec<MeshPatch> {
    let tokens = tokenize(boundary_text);
    // The patches are the entries inside the `N ( … )` list, after the FoamFile header.
    let list_start = tokens
        .iter()
        .position(|t| *t == Token::Other)
        .map_or(0, |i| i + 1);
    entries(&tokens[list_start..])
        .into_iter()
        .filter(|e| e.key != "FoamFile")
        .filter_map(|e| {
            let block = e.block?;
            let inner = entries(&block);
            let patch_type = inner
                .iter()
                .find(|x| x.key == "type")
                .and_then(|x| word(&x.value))?
                .to_string();
            let groups = inner
                .iter()
                .find(|x| x.key == "inGroups")
                .map(|x| {
                    x.value
                        .iter()
                        .filter_map(|t| match t {
                            // `List<word> 2(wall movingWall)` → wall, movingWall.
                            Token::Word(w) if !w.contains('<') => {
                                let name = w
                                    .split_once('(')
                                    .map_or(w.as_str(), |(_, rest)| rest)
                                    .trim_end_matches(')');
                                (!name.is_empty() && !name.chars().all(|c| c.is_ascii_digit()))
                                    .then(|| name.to_string())
                            }
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(MeshPatch {
                name: e.key,
                patch_type,
                groups,
            })
        })
        .collect()
}

/// The solver the case names: `controlDict`'s `application`, or for OpenFOAM 11's `foamRun`
/// the v2406 solver that matches its `solver` module where the fields or schemes differ.
fn solver_name(case_dir: &Path) -> String {
    let control = std::fs::read_to_string(case_dir.join("system/controlDict")).unwrap_or_default();
    let top = entries(&tokenize(&control));
    let get = |k: &str| {
        top.iter()
            .find(|e| e.key == k)
            .and_then(|e| word(&e.value))
            .unwrap_or_default()
            .to_string()
    };
    match (get("application").as_str(), get("solver").as_str()) {
        ("foamRun", "incompressibleVoF") => "interFoam".to_string(),
        ("foamRun", "shockFluid") => "rhoCentralFoam".to_string(),
        (application, _) => application.to_string(),
    }
}

/// The fields the solver needs: `U` and `p`, and those of the turbulence model named in
/// `constant/momentumTransport` (or `turbulenceProperties`).
pub fn required_fields(case_dir: &Path) -> Vec<String> {
    let base: &[&str] = match solver_name(case_dir).as_str() {
        "interFoam" | "interIsoFoam" | "interPhaseChangeFoam" => &["U", "p_rgh"],
        "scalarTransportFoam" => return vec!["U".to_string(), "T".to_string()],
        "laplacianFoam" => return vec!["T".to_string()],
        _ => &["U", "p"],
    };
    let mut fields: Vec<String> = base.iter().map(|s| s.to_string()).collect();
    let transport = [
        "constant/momentumTransport",
        "constant/turbulenceProperties",
    ]
    .iter()
    .find_map(|f| std::fs::read_to_string(case_dir.join(f)).ok())
    .unwrap_or_default();
    let tokens = tokenize(&transport);
    let model = tokens.windows(2).find_map(|w| match (&w[0], &w[1]) {
        (Token::Word(k), Token::Word(v)) if k == "model" || k == "RASModel" => Some(v.clone()),
        _ => None,
    });
    let extra: &[&str] = match model.as_deref() {
        Some("kEpsilon") | Some("realizableKE") | Some("RNGkEpsilon") => &["k", "epsilon", "nut"],
        Some("kOmegaSST") | Some("kOmega") => &["k", "omega", "nut"],
        Some("SpalartAllmaras") => &["nuTilda", "nut"],
        _ => &[],
    };
    fields.extend(extra.iter().map(|s| s.to_string()));
    fields
}

/// The time folder the run starts from: `startTime` when `startFrom startTime`, otherwise
/// the latest written time; `0` when neither can be read.
fn start_time_dir(case_dir: &Path) -> String {
    let control = std::fs::read_to_string(case_dir.join("system/controlDict")).unwrap_or_default();
    let top = entries(&tokenize(&control));
    let get = |k: &str| {
        top.iter()
            .find(|e| e.key == k)
            .and_then(|e| word(&e.value))
            .map(str::to_string)
    };
    let mut times: Vec<(f64, String)> = std::fs::read_dir(case_dir)
        .map(|it| {
            it.flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let v = name.parse::<f64>().ok().filter(|v| v.is_finite())?;
                    Some((v, name))
                })
                .collect()
        })
        .unwrap_or_default();
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    match get("startFrom").as_deref() {
        Some("startTime") => {
            let wanted = get("startTime").unwrap_or_else(|| "0".into());
            let value = wanted.parse::<f64>().ok();
            times
                .iter()
                .find(|(v, n)| *n == wanted || Some(*v) == value)
                .map(|(_, n)| n.clone())
                .unwrap_or(wanted)
        }
        Some("firstTime") => times.first().map(|(_, n)| n.clone()).unwrap_or("0".into()),
        _ => times.last().map(|(_, n)| n.clone()).unwrap_or("0".into()),
    }
}

/// Whether `key` (a `boundaryField` keyword) covers `patch`.
fn covers(key: &str, quoted: bool, patch: &MeshPatch) -> bool {
    if key == patch.name || patch.groups.iter().any(|g| g == key) {
        return true;
    }
    quoted
        && regex::Regex::new(&format!("^(?:{key})$"))
            .is_ok_and(|re| re.is_match(&patch.name) || patch.groups.iter().any(|g| re.is_match(g)))
}

/// The regions of a multi-region case (`constant/regionProperties`): `(kind, name)` with
/// kind `fluid` or `solid`, in file order.
pub fn regions(case_dir: &Path) -> Vec<(String, String)> {
    let text =
        std::fs::read_to_string(case_dir.join("constant/regionProperties")).unwrap_or_default();
    let text = strip_comments(&text);
    let re = regex::Regex::new(r"\b(fluid|solid)\s*\(([^)]*)\)").expect("valid regex");
    re.captures_iter(&text)
        .flat_map(|c| {
            let kind = c[1].to_string();
            c[2].split_whitespace()
                .map(move |name| (kind.clone(), name.to_string()))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn strip_comments(text: &str) -> String {
    text.lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A multi-region case: each region's start-time folder holds the fields its solver reads
/// (a fluid region `U`, `p`, `p_rgh` and `T`; a solid region `T`), each with initial values.
fn check_regions(case_dir: &Path) -> Vec<PreflightProblem> {
    let time = start_time_dir(case_dir);
    let mut problems = Vec::new();
    for (kind, region) in regions(case_dir) {
        let fields: &[&str] = if kind == "fluid" {
            &["U", "p", "p_rgh", "T"]
        } else {
            &["T"]
        };
        for field in fields {
            let relative = format!("{time}/{region}/{field}");
            let text = std::fs::read_to_string(case_dir.join(&relative));
            let has_value = text.as_ref().is_ok_and(|t| {
                entries(&tokenize(t))
                    .iter()
                    .any(|e| e.key == "internalField" && !e.value.is_empty())
            });
            if !has_value {
                let message = if text.is_ok() {
                    ui_text::tr!(
                        "case_writer.preflight.field_has_no_initial_value_no",
                        field = field,
                        relative = relative
                    )
                } else {
                    ui_text::tr!(
                        "case_writer.preflight.field_has_no_initial_values_is",
                        field = field,
                        relative = relative
                    )
                };
                problems.push(PreflightProblem {
                    field: Some(format!("{region}/{field}")),
                    patch: None,
                    message,
                });
            }
        }
    }
    problems
}

/// PHY-23: every problem found, in the order fields, then schemes. Empty when the case is
/// ready to run.
pub fn check_case(case_dir: &Path) -> Vec<PreflightProblem> {
    if case_dir.join("constant/regionProperties").is_file() {
        return check_regions(case_dir);
    }
    let mut problems = Vec::new();
    let time = start_time_dir(case_dir);
    let patches = std::fs::read_to_string(case_dir.join("constant/polyMesh/boundary"))
        .map(|t| mesh_patches(&t))
        .unwrap_or_default();
    for field in required_fields(case_dir) {
        let relative = format!("{time}/{field}");
        let Ok(text) = std::fs::read_to_string(case_dir.join(&relative)) else {
            problems.push(PreflightProblem {
                field: Some(field.clone()),
                patch: None,
                message: ui_text::tr!(
                    "case_writer.preflight.field_has_no_initial_values_is",
                    field = field,
                    relative = relative
                ),
            });
            continue;
        };
        let top = entries(&expanded_tokens(case_dir, &relative, &text, 0));
        if !top
            .iter()
            .any(|e| e.key == "internalField" && !e.value.is_empty())
        {
            problems.push(PreflightProblem {
                field: Some(field.clone()),
                patch: None,
                message: ui_text::tr!(
                    "case_writer.preflight.field_has_no_initial_value_no",
                    field = field,
                    relative = relative
                ),
            });
        }
        let boundary = top
            .iter()
            .find(|e| e.key == "boundaryField")
            .and_then(|e| e.block.clone())
            .unwrap_or_default();
        let conditions = entries(&boundary);
        let constraint_include = conditions.iter().any(|e| {
            e.key.starts_with("#include")
                && e.value.iter().any(|t| {
                    matches!(t, Token::Str(s) | Token::Word(s) if s.contains("setConstraintTypes"))
                })
        });
        for patch in &patches {
            if constraint_include && CONSTRAINT_TYPES.contains(&patch.patch_type.as_str()) {
                continue;
            }
            let covered = conditions
                .iter()
                .filter(|e| e.block.is_some())
                .any(|e| covers(&e.key, e.quoted, patch));
            if !covered {
                problems.push(PreflightProblem {
                    field: Some(field.clone()),
                    patch: Some(patch.name.clone()),
                    message: ui_text::tr!(
                        "case_writer.preflight.patch_has_no_boundary_condition_for",
                        patch = patch.name,
                        field = field,
                        relative = relative
                    ),
                });
            }
        }
    }
    problems.extend(check_schemes(case_dir));
    problems
}

/// How deep `#include` files are followed.
const MAX_INCLUDE_DEPTH: usize = 5;

/// The tokens of a case file with each `#include "file"` (also `#sinclude` /
/// `#includeIfPresent`) replaced by the included file's tokens. Only files inside the case
/// folder are followed, relative to the including file; anything else (`#includeEtc`, a path
/// out of the case, a missing file) stays as the directive.
fn expanded_tokens(case_dir: &Path, relative: &str, text: &str, depth: usize) -> Vec<Token> {
    let tokens = tokenize(text);
    let mut out = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        let include = matches!(&tokens[i], Token::Word(w)
            if w == "#include" || w == "#sinclude" || w == "#includeIfPresent");
        if include && depth < MAX_INCLUDE_DEPTH {
            if let Some(Token::Str(file)) = tokens.get(i + 1) {
                let file = Path::new(file);
                let inside = file.components().all(|c| {
                    matches!(
                        c,
                        std::path::Component::Normal(_) | std::path::Component::CurDir
                    )
                });
                let target = Path::new(relative)
                    .parent()
                    .unwrap_or(Path::new(""))
                    .join(file);
                if let (true, Some(target)) = (inside, target.to_str()) {
                    if let Ok(included) = std::fs::read_to_string(case_dir.join(target)) {
                        out.extend(expanded_tokens(case_dir, target, &included, depth + 1));
                        i += 2;
                        continue;
                    }
                }
            }
        }
        out.push(tokens[i].clone());
        i += 1;
    }
    out
}

/// A case dictionary read for its values (PRJ-06, importing a case): `#include` files are
/// followed and `$name` is replaced by the top-level entry `name`. It does not evaluate
/// `#calc` or other code.
pub struct CaseDict {
    top: Vec<Entry>,
    variables: Vec<Entry>,
}

impl CaseDict {
    /// The dictionary at the case-relative path `relative`; `None` when it cannot be read.
    pub fn read(case_dir: &Path, relative: &str) -> Option<CaseDict> {
        let text = std::fs::read_to_string(case_dir.join(relative)).ok()?;
        let top = entries(&expanded_tokens(case_dir, relative, &text, 0));
        Some(CaseDict {
            variables: top.clone(),
            top,
        })
    }

    fn entry(&self, path: &[&str]) -> Option<Entry> {
        let mut level = self.top.clone();
        let (last, parents) = path.split_last()?;
        for key in parents {
            let block = level.iter().rev().find(|e| e.key == *key)?.block.clone()?;
            level = entries(&block);
        }
        level.into_iter().rev().find(|e| e.key == *last)
    }

    fn words_of(&self, value: &[Token], depth: usize) -> Vec<String> {
        let mut out = Vec::new();
        for token in value {
            let (Token::Word(w) | Token::Str(w)) = token else {
                continue;
            };
            match w.strip_prefix('$') {
                Some(name) if depth < MAX_INCLUDE_DEPTH => {
                    match self.variables.iter().rev().find(|e| e.key == name) {
                        Some(e) => out.extend(self.words_of(&e.value, depth + 1)),
                        None => out.push(w.clone()),
                    }
                }
                _ => out.push(w.clone()),
            }
        }
        out
    }

    /// The words of the entry at `path` (parentheses and brackets dropped), or `None`.
    pub fn words(&self, path: &[&str]) -> Option<Vec<String>> {
        let entry = self.entry(path)?;
        let words = self.words_of(&entry.value, 0);
        (!words.is_empty()).then_some(words)
    }

    /// The entry at `path` as one string, words separated by spaces.
    pub fn text(&self, path: &[&str]) -> Option<String> {
        self.words(path).map(|w| w.join(" "))
    }

    /// The `boundaryField` entry that applies to `patch`, as its `type` and the words of its
    /// `value`: the entry named after the patch, else the last group or pattern that covers it.
    pub fn boundary_condition(&self, patch: &MeshPatch) -> Option<(String, Vec<String>)> {
        let conditions = entries(&self.entry(&["boundaryField"])?.block?);
        let block = conditions
            .iter()
            .rev()
            .find(|e| e.block.is_some() && e.key == patch.name)
            .or_else(|| {
                conditions
                    .iter()
                    .rev()
                    .find(|e| e.block.is_some() && covers(&e.key, e.quoted, patch))
            })?
            .block
            .clone()?;
        let inner = entries(&block);
        let find = |key: &str| {
            inner
                .iter()
                .find(|e| e.key == key)
                .map(|e| self.words_of(&e.value, 0))
        };
        Some((
            find("type")?.first()?.clone(),
            find("value").unwrap_or_default(),
        ))
    }
}

/// PHY-23: `system/fvSchemes` has all six sections, none empty, and — with `divSchemes
/// { default none; }` — an entry for each convection term the solver needs.
fn check_schemes(case_dir: &Path) -> Vec<PreflightProblem> {
    let problem = |message: String| PreflightProblem {
        field: None,
        patch: None,
        message,
    };
    let Ok(text) = std::fs::read_to_string(case_dir.join("system/fvSchemes")) else {
        return vec![problem(
            ui_text::tr!("case_writer.preflight.the_case_has_no_system_fvschemes").to_string(),
        )];
    };
    let top = entries(&tokenize(&text));
    let mut problems = Vec::new();
    for section in SCHEME_SECTIONS {
        match top
            .iter()
            .find(|e| e.key == section)
            .and_then(|e| e.block.as_ref())
        {
            None => problems.push(problem(ui_text::tr!(
                "case_writer.preflight.system_fvschemes_has_no_section_add",
                section = section
            ))),
            Some(block) if entries(block).is_empty() => problems.push(problem(ui_text::tr!(
                "case_writer.preflight.system_fvschemes_has_an_empty_section",
                section = section
            ))),
            Some(_) => {}
        }
    }
    let div = top
        .iter()
        .find(|e| e.key == "divSchemes")
        .and_then(|e| e.block.as_ref())
        .map(|b| entries(b))
        .unwrap_or_default();
    let default_none = div
        .iter()
        .any(|e| e.key == "default" && word(&e.value) == Some("none"));
    let has_default = div.iter().any(|e| e.key == "default");
    if !div.is_empty() && (default_none || !has_default) {
        // The convection terms the case's solver asks for. `rhoCentralFoam` takes its fluxes
        // from `fluxScheme`, and `potentialFoam` and `laplacianFoam` convect nothing.
        let mut needed: Vec<String> = match solver_name(case_dir).as_str() {
            "rhoCentralFoam" | "potentialFoam" | "laplacianFoam" => Vec::new(),
            "interFoam" | "interIsoFoam" | "interPhaseChangeFoam" => {
                vec!["div(rhoPhi,U)".to_string()]
            }
            "scalarTransportFoam" => vec!["div(phi,T)".to_string()],
            _ => vec!["div(phi,U)".to_string()],
        };
        for field in required_fields(case_dir) {
            if !["U", "p", "p_rgh", "T", "nut"].contains(&field.as_str()) {
                needed.push(format!("div(phi,{field})"));
            }
        }
        for term in needed {
            let found = div.iter().any(|e| {
                let key: String = e.key.chars().filter(|c| !c.is_whitespace()).collect();
                key == term
            });
            if !found {
                let field = term
                    .trim_start_matches("div(rhoPhi,")
                    .trim_start_matches("div(phi,")
                    .trim_end_matches(')')
                    .to_string();
                problems.push(PreflightProblem {
                    field: Some(field.clone()),
                    patch: None,
                    message: ui_text::tr!(
                        "case_writer.preflight.system_fvschemes_has_no_divschemes_entry",
                        term = term,
                        field = field
                    ),
                });
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    /// Full-app test: a multi-region case is checked region by region (0/<region>/<field>),
    /// not for a root 0/U it never has.
    #[test]
    fn test_multi_region_case_is_checked_per_region() {
        let dir =
            std::env::temp_dir().join(format!("orion-preflight-regions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["constant", "system", "0/air", "0/plate"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(
            dir.join("constant/regionProperties"),
            "// regions\nregions\n(\n    fluid (air)\n    solid (plate)\n);\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "application chtMultiRegionSimpleFoam;\n",
        )
        .unwrap();
        assert_eq!(
            regions(&dir),
            [
                ("fluid".to_string(), "air".to_string()),
                ("solid".to_string(), "plate".to_string())
            ]
        );
        let field = "internalField uniform 300;\nboundaryField {}\n";
        for f in ["air/U", "air/p", "air/p_rgh", "air/T", "plate/T"] {
            std::fs::write(dir.join("0").join(f), field).unwrap();
        }
        assert_eq!(check_case(&dir), Vec::new());
        std::fs::remove_file(dir.join("0/plate/T")).unwrap();
        let problems = check_case(&dir);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].field.as_deref(), Some("plate/T"));
        assert!(
            problems[0].message.contains("0/plate/T"),
            "{}",
            problems[0].message
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    const BOUNDARY: &str = "FoamFile { version 2.0; class polyBoundaryMesh; object boundary; }\n\
        4\n(\n    inlet\n    {\n        type patch;\n        nFaces 10;\n    }\n    outlet\n    {\n        type patch;\n    }\n    wing\n    {\n        type wall;\n        inGroups 1(wall);\n    }\n    frontAndBack\n    {\n        type empty;\n    }\n)\n";

    fn field(boundary: &str) -> String {
        format!(
            "FoamFile {{ version 2.0; class volScalarField; object p; }}\n\
             dimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\n\
             boundaryField\n{{\n{boundary}}}\n"
        )
    }

    const ALL: &str = "    inlet { type zeroGradient; }\n    outlet { type fixedValue; value uniform 0; }\n    wing { type zeroGradient; }\n    frontAndBack { type empty; }\n";

    const SCHEMES: &str = "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
        divSchemes { default none; div(phi,U) bounded Gauss linearUpwind grad(U); div(phi,k) bounded Gauss upwind; div(phi,omega) bounded Gauss upwind; }\n\
        laplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n";

    fn case(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-preflight-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["0", "system", "constant/polyMesh"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("constant/polyMesh/boundary"), BOUNDARY).unwrap();
        std::fs::write(
            dir.join("constant/momentumTransport"),
            "simulationType RAS;\nRAS { model kOmegaSST; turbulence on; }\n",
        )
        .unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom latestTime;\n").unwrap();
        std::fs::write(dir.join("system/fvSchemes"), SCHEMES).unwrap();
        for f in ["U", "p", "k", "omega", "nut"] {
            std::fs::write(dir.join("0").join(f), field(ALL)).unwrap();
        }
        dir
    }

    /// PHY-23: a complete case passes.
    #[test]
    fn test_phy_23_complete_case_passes() {
        let dir = case("ok");
        assert_eq!(check_case(&dir), []);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-23.1 / PHY-23.2: one missing boundary condition fails, and the message gives the
    /// patch and the field.
    #[test]
    fn test_phy_23_missing_boundary_condition_names_patch_and_field() {
        let dir = case("missing-bc");
        std::fs::write(
            dir.join("0/k"),
            field(&ALL.replace("    outlet { type fixedValue; value uniform 0; }\n", "")),
        )
        .unwrap();
        let problems = check_case(&dir);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].patch.as_deref(), Some("outlet"));
        assert_eq!(problems[0].field.as_deref(), Some("k"));
        assert!(problems[0].message.contains("'outlet'") && problems[0].message.contains("'k'"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-23: a regular expression, a group name or the constraint-type include each count
    /// as a condition, as they do in OpenFOAM.
    #[test]
    fn test_phy_23_patterns_groups_and_constraint_include_cover_patches() {
        let dir = case("patterns");
        let text = field(
            "    #includeEtc \"caseDicts/setConstraintTypes\"\n    \"(inlet|outlet)\" { type zeroGradient; }\n    wall { type zeroGradient; }\n",
        );
        std::fs::write(dir.join("0/p"), text).unwrap();
        assert_eq!(check_case(&dir), []);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-23: a missing field file and a field with no internalField each fail with the field.
    #[test]
    fn test_phy_23_missing_initial_values() {
        let dir = case("initial");
        std::fs::remove_file(dir.join("0/omega")).unwrap();
        std::fs::write(
            dir.join("0/U"),
            field(ALL).replace("internalField uniform 0;\n", ""),
        )
        .unwrap();
        let problems = check_case(&dir);
        let fields: Vec<_> = problems.iter().map(|p| p.field.clone().unwrap()).collect();
        assert_eq!(fields, ["U", "omega"], "{problems:?}");
        assert!(problems[0].message.contains("no initial value"));
        assert!(problems[1].message.contains("0/omega is missing"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-23: incomplete schemes fail: a missing section, an empty one, and a convection
    /// term with no scheme under `default none`.
    #[test]
    fn test_phy_23_incomplete_schemes() {
        let dir = case("schemes");
        let text = SCHEMES
            .replace("snGradSchemes { default corrected; }\n", "")
            .replace(
                "interpolationSchemes { default linear; }",
                "interpolationSchemes { }",
            )
            .replace(" div(phi,omega) bounded Gauss upwind;", "");
        std::fs::write(dir.join("system/fvSchemes"), text).unwrap();
        let messages: Vec<String> = check_case(&dir).into_iter().map(|p| p.message).collect();
        assert_eq!(messages.len(), 3, "{messages:?}");
        assert!(messages[0].contains("empty interpolationSchemes"));
        assert!(messages[1].contains("no snGradSchemes section"));
        assert!(messages[2].contains("div(phi,omega)") && messages[2].contains("'omega'"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-23: the start folder follows controlDict (a restart from a chosen time checks that
    /// time's fields).
    #[test]
    fn test_phy_23_checks_the_start_time_folder() {
        let dir = case("start-time");
        std::fs::create_dir_all(dir.join("100")).unwrap();
        let problems = check_case(&dir);
        assert_eq!(
            problems.len(),
            5,
            "latest time 100 has no fields: {problems:?}"
        );
        assert!(problems[0].message.contains("100/U is missing"));
        std::fs::write(
            dir.join("system/controlDict"),
            "startFrom startTime;\nstartTime 0;\n",
        )
        .unwrap();
        assert_eq!(check_case(&dir), []);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// VER-01 — Given the fields and schemes of an interFoam, scalarTransportFoam or
    /// rhoCentralFoam case (no `p`, or no `div(phi,U)`), When it is checked before a run, Then
    /// it is not refused for what its solver never reads.
    #[test]
    fn test_ver_01_the_check_asks_for_what_the_case_solver_reads() {
        let dir =
            std::env::temp_dir().join(format!("orion-preflight-ver01-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::create_dir_all(dir.join("0")).unwrap();
        let write = |path: &str, text: &str| std::fs::write(dir.join(path), text).unwrap();
        let schemes = |div: &str| {
            let others: String = SCHEME_SECTIONS
                .iter()
                .filter(|s| **s != "divSchemes")
                .map(|s| format!("{s} {{ default x; }}\n"))
                .collect();
            write(
                "system/fvSchemes",
                &format!("{others}divSchemes {{ default none; {div} }}\n"),
            );
        };
        for (application, fields, div) in [
            ("interFoam", ["U", "p_rgh"], "div(rhoPhi,U) x;"),
            ("scalarTransportFoam", ["U", "T"], "div(phi,T) x;"),
            ("rhoCentralFoam", ["U", "p"], "div(tauMC) x;"),
        ] {
            write(
                "system/controlDict",
                &format!("application {application};\n"),
            );
            schemes(div);
            for field in ["p", "p_rgh", "T", "U"] {
                let _ = std::fs::remove_file(dir.join("0").join(field));
            }
            for field in fields {
                write(
                    &format!("0/{field}"),
                    "internalField uniform 0;\nboundaryField {}\n",
                );
            }
            assert_eq!(check_case(&dir), [], "{application}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
