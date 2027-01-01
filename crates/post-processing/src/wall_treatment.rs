//! NUM-04: the wall-treatment check. Each wall patch's wall model is the `nut` boundary
//! condition the case uses on it (`0/nut`, or the final time's `nut`), and each model needs its
//! first-cell y+ in a range: wall functions 30 to 300, a resolved wall (`nutLowReWallFunction`)
//! 1 or less, Spalding's law (`nutUSpaldingWallFunction`, valid through the buffer layer) 300 or
//! less. The check counts the wall faces whose y+ (`derived_fields`) is outside that range, per
//! patch and in total, as a percentage of the wall faces checked.
//!
//! A patch whose `nut` entry is found by exact name, by a quoted regular expression
//! (`"(lower|upper)Wall"`), or by one of the patch's groups (`inGroups` in
//! `constant/polyMesh/boundary`) is checked; a patch with no entry or a model with no known range
//! is listed as not checked, naming why.

use crate::derived_fields::WallFaceSample;
use crate::poly_mesh::strip_comments;
use std::collections::BTreeMap;
use std::path::Path;

/// The y+ range a wall model needs (inclusive).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YPlusRange {
    pub min: f64,
    pub max: f64,
    /// What the model is, in words (`wall functions`).
    pub label: &'static str,
}

/// NUM-04: the range a `nut` wall condition needs, or `None` for a type with no known range.
pub fn y_plus_range(nut_type: &str) -> Option<YPlusRange> {
    match nut_type {
        "nutkWallFunction"
        | "nutWallFunction"
        | "nutUWallFunction"
        | "nutkRoughWallFunction"
        | "nutURoughWallFunction"
        | "nutkAtmRoughWallFunction" => Some(YPlusRange {
            min: 30.0,
            max: 300.0,
            label: ui_text::tr!("post_processing.wall_treatment.wall_functions"),
        }),
        "nutLowReWallFunction" => Some(YPlusRange {
            min: 0.0,
            max: 1.0,
            label: ui_text::tr!("post_processing.wall_treatment.resolved_wall_low_re"),
        }),
        "nutUSpaldingWallFunction" => Some(YPlusRange {
            min: 0.0,
            max: 300.0,
            label: ui_text::tr!("post_processing.wall_treatment.spalding_s_law"),
        }),
        _ => None,
    }
}

/// One wall patch's result.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchCheck {
    pub patch: String,
    /// The patch's `nut` condition type, `None` when the case gives none for it.
    pub model: Option<String>,
    /// The range checked; `None`: the patch was not checked (see `model`).
    pub range: Option<YPlusRange>,
    pub faces: usize,
    pub out_of_range: usize,
    /// The patch's lowest and highest y+.
    pub y_plus_min: f64,
    pub y_plus_max: f64,
}

impl PatchCheck {
    pub fn percent(&self) -> f64 {
        if self.faces == 0 {
            0.0
        } else {
            100.0 * self.out_of_range as f64 / self.faces as f64
        }
    }
}

/// NUM-04: every wall patch's check and the total over the checked patches.
#[derive(Clone, Debug, PartialEq)]
pub struct WallTreatmentCheck {
    pub patches: Vec<PatchCheck>,
}

impl WallTreatmentCheck {
    /// Wall faces checked (on patches with a known range) and how many are out of range.
    pub fn totals(&self) -> (usize, usize) {
        self.patches
            .iter()
            .filter(|p| p.range.is_some())
            .fold((0, 0), |(f, o), p| (f + p.faces, o + p.out_of_range))
    }

    /// The percentage of checked wall faces out of range (0 with none checked).
    pub fn percent(&self) -> f64 {
        let (faces, out) = self.totals();
        if faces == 0 {
            0.0
        } else {
            100.0 * out as f64 / faces as f64
        }
    }
}

/// The entries of a dictionary block: each `key { body }` at the block's top level, in order.
/// `text` is the block's inside (comments stripped).
pub fn block_entries(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut key_start = 0usize;
    let mut body_start = 0usize;
    let mut key = String::new();
    for (i, c) in text.char_indices() {
        match c {
            '{' => {
                if depth == 0 {
                    // The key is the last word (or quoted string) before the brace.
                    let before = text[key_start..i].trim();
                    key = before
                        .rsplit([';', '\n'])
                        .next()
                        .unwrap_or(before)
                        .trim()
                        .to_string();
                    body_start = i + 1;
                }
                depth += 1;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    out.push((key.clone(), text[body_start..i].to_string()));
                    key_start = i + 1;
                }
            }
            ';' if depth == 0 => key_start = i + 1,
            _ => {}
        }
    }
    out
}

/// The inside of the top-level block `name { … }` of `text`.
pub fn named_block<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(at) = text[from..].find(name) {
        let start = from + at;
        let end = start + name.len();
        let boundary_before = start == 0
            || !text[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let rest = text[end..].trim_start();
        if boundary_before && rest.starts_with('{') {
            let open = end + (text[end..].len() - rest.len());
            let mut depth = 0usize;
            for (i, c) in text[open..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(&text[open + 1..open + i]);
                        }
                    }
                    _ => {}
                }
            }
            return None;
        }
        from = end;
    }
    None
}

/// The `type` of an entry body (`type nutkWallFunction;`).
fn entry_type(body: &str) -> Option<String> {
    body.split(';').find_map(|s| {
        let mut words = s.split_whitespace();
        (words.next()? == "type").then(|| words.next().map(str::to_string))?
    })
}

/// Each patch's groups from `constant/polyMesh/boundary` (`inGroups List<word> 1(wall);` or
/// `inGroups (wall);`).
pub fn patch_groups(boundary_text: &str) -> BTreeMap<String, Vec<String>> {
    let cleaned = strip_comments(boundary_text);
    let Some(open) = cleaned.find('(') else {
        return BTreeMap::new();
    };
    let inner = &cleaned[open + 1..cleaned.rfind(')').unwrap_or(cleaned.len())];
    block_entries(inner)
        .into_iter()
        .map(|(name, body)| {
            let groups = body
                .split(';')
                .find_map(|s| {
                    let s = s.trim();
                    s.strip_prefix("inGroups").map(|rest| {
                        let list = rest
                            .split_once('(')
                            .map_or("", |(_, r)| r.trim_end_matches(')'));
                        list.split_whitespace().map(str::to_string).collect()
                    })
                })
                .unwrap_or_default();
            (name, groups)
        })
        .collect()
}

/// The `nut` condition type of each patch named in `nut_text`'s boundaryField, resolved for
/// the given patches (exact name, then a quoted regular expression, then a group).
pub fn wall_models(
    nut_text: &str,
    patches: &[String],
    groups: &BTreeMap<String, Vec<String>>,
) -> BTreeMap<String, String> {
    let cleaned = strip_comments(nut_text);
    let Some(boundary) = named_block(&cleaned, "boundaryField") else {
        return BTreeMap::new();
    };
    let entries: Vec<(String, String)> = block_entries(boundary)
        .into_iter()
        .filter_map(|(k, body)| entry_type(&body).map(|t| (k, t)))
        .collect();
    let mut out = BTreeMap::new();
    for patch in patches {
        let exact = entries.iter().find(|(k, _)| k == patch);
        let pattern = || {
            entries.iter().find(|(k, _)| {
                k.len() >= 2
                    && k.starts_with('"')
                    && k.ends_with('"')
                    && regex::Regex::new(&format!("^(?:{})$", &k[1..k.len() - 1]))
                        .is_ok_and(|r| r.is_match(patch))
            })
        };
        let group = || {
            let gs = groups.get(patch)?;
            entries.iter().find(|(k, _)| gs.contains(k))
        };
        if let Some((_, t)) = exact.or_else(pattern).or_else(group) {
            out.insert(patch.clone(), t.clone());
        }
    }
    out
}

/// NUM-04: the check over `samples` (every wall face's y+) with each patch's `nut` model.
pub fn check(samples: &[WallFaceSample], models: &BTreeMap<String, String>) -> WallTreatmentCheck {
    let mut by_patch: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for s in samples {
        by_patch.entry(s.patch.as_str()).or_default().push(s.y_plus);
    }
    let patches = by_patch
        .into_iter()
        .map(|(patch, ys)| {
            let model = models.get(patch).cloned();
            let range = model.as_deref().and_then(y_plus_range);
            let out_of_range = range.map_or(0, |r| {
                ys.iter().filter(|y| **y < r.min || **y > r.max).count()
            });
            PatchCheck {
                patch: patch.to_string(),
                model,
                range,
                faces: ys.len(),
                out_of_range,
                y_plus_min: ys.iter().copied().fold(f64::INFINITY, f64::min),
                y_plus_max: ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            }
        })
        .collect();
    WallTreatmentCheck { patches }
}

/// NUM-04: reads the case's wall models (the final time's `nut`, else `0/nut`) and checks
/// `samples`. The error names why there is no check and what to do.
pub fn check_case(
    case_dir: &Path,
    time_name: &str,
    samples: &[WallFaceSample],
) -> Result<WallTreatmentCheck, String> {
    let text = [time_name, "0"]
        .iter()
        .find_map(|t| {
            crate::foam_files::read_boundary_field_text(&case_dir.join(t).join("nut")).ok()
        })
        .ok_or_else(|| {
            ui_text::tr!("post_processing.wall_treatment.no_wall_treatment_to_check_the")
                .to_string()
        })?;
    let groups = std::fs::read_to_string(case_dir.join("constant/polyMesh/boundary"))
        .map(|t| patch_groups(&t))
        .unwrap_or_default();
    let mut patches: Vec<String> = samples.iter().map(|s| s.patch.clone()).collect();
    patches.dedup();
    Ok(check(samples, &wall_models(&text, &patches, &groups)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(patch: &str, y_plus: f64) -> WallFaceSample {
        WallFaceSample {
            patch: patch.into(),
            index_in_patch: 0,
            centre: [0.0; 3],
            tau_w: 0.0,
            y_plus,
        }
    }

    const NUT: &str = r#"FoamFile { class volScalarField; object nut; }
dimensions [0 2 -1 0 0 0 0];
internalField uniform 0;
boundaryField
{
    inlet { type calculated; value uniform 0; }
    // lowerWall { type nutLowReWallFunction; }
    lowerWall
    {
        type            nutkWallFunction;
        value           uniform 0;
    }
    "(flap|slat)"  { type nutLowReWallFunction; value uniform 0; }
    bodyGroup { type nutUSpaldingWallFunction; value uniform 0; }
}
"#;

    /// NUM-04 pass criterion: a mesh with a known out-of-range region shows the correct
    /// percentage within 1 percent. 1 000 wall-function faces, 137 of them below y+ 30 (the
    /// known region) and 12 above 300: 14.9 % out of range.
    #[test]
    fn test_num_04_known_out_of_range_region_gives_its_percentage() {
        let mut samples = Vec::new();
        for i in 0..1000 {
            let y = if i < 137 {
                5.0 + i as f64 * 0.1 // 5 .. 18.6
            } else if i < 149 {
                350.0
            } else {
                30.0 + (i - 149) as f64 * 0.3 // 30 .. 285
            };
            samples.push(sample("lowerWall", y));
        }
        let models = wall_models(NUT, &["lowerWall".to_string()], &BTreeMap::new());
        assert_eq!(models["lowerWall"], "nutkWallFunction");
        let c = check(&samples, &models);
        assert_eq!(c.totals(), (1000, 149));
        assert!((c.percent() - 14.9).abs() < 1e-9);
        assert_eq!(c.patches[0].range.unwrap().label, "wall functions");
        assert_eq!(c.patches[0].y_plus_min, 5.0);
        assert_eq!(c.patches[0].y_plus_max, 350.0);
    }

    #[test]
    fn models_by_name_regex_and_group_and_unchecked_patches() {
        let groups = BTreeMap::from([("fuselage".to_string(), vec!["bodyGroup".to_string()])]);
        let patches: Vec<String> = ["lowerWall", "flap", "slat", "fuselage", "pylon"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let m = wall_models(NUT, &patches, &groups);
        assert_eq!(m["flap"], "nutLowReWallFunction");
        assert_eq!(m["slat"], "nutLowReWallFunction");
        assert_eq!(m["fuselage"], "nutUSpaldingWallFunction");
        assert!(!m.contains_key("pylon"));
        let samples = vec![
            sample("flap", 0.5),
            sample("flap", 2.0),
            sample("fuselage", 120.0),
            sample("pylon", 1000.0),
        ];
        let c = check(&samples, &m);
        let pylon = c.patches.iter().find(|p| p.patch == "pylon").unwrap();
        assert!(pylon.range.is_none() && pylon.model.is_none());
        // The unchecked pylon is not in the total: 3 faces checked, 1 (flap y+ 2) out.
        assert_eq!(c.totals(), (3, 1));
        assert!((c.percent() - 100.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn groups_from_a_boundary_file() {
        let b =
            "FoamFile { object boundary; }\n2\n(\n    wing\n    {\n        type wall;\n        \
                 inGroups List<word> 2(wall bodyGroup);\n        nFaces 10;\n    }\n    inlet\n    \
                 {\n        type patch;\n        nFaces 4;\n    }\n)\n";
        let g = patch_groups(b);
        assert_eq!(g["wing"], ["wall", "bodyGroup"]);
        assert!(g["inlet"].is_empty());
    }

    #[test]
    fn case_without_nut_says_why() {
        let dir = std::env::temp_dir().join(format!("orion-num04-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("0")).unwrap();
        let e = check_case(&dir, "100", &[]).unwrap_err();
        assert!(e.contains("no nut field"), "{e}");
        std::fs::write(dir.join("0/nut"), NUT).unwrap();
        let c = check_case(&dir, "100", &[sample("lowerWall", 40.0)]).unwrap();
        assert_eq!(c.totals(), (1, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
