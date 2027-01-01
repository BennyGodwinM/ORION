//! REL-05: the "Compare" choice of the Recover Project? prompt — what recovering would change
//! against the project's last save, as one plain line per changed setting.

use serde_json::Value;

/// At most this many lines are listed; a final line says how many more there are.
pub const MAX_LINES: usize = 40;

/// Lines naming every setting that differs between `saved` (the project's last save) and
/// `recovered` (what Recover restores), as `path: saved → recovered`. Lists are compared as a
/// whole and reported by their length, so a changed surface mesh is one line, not thousands.
/// Empty when the two are the same.
pub fn differences(saved: &Value, recovered: &Value) -> Vec<String> {
    let mut out = Vec::new();
    walk("", saved, recovered, &mut out);
    if out.len() > MAX_LINES {
        let more = out.len() - MAX_LINES;
        out.truncate(MAX_LINES);
        out.push(ui_text::tr!(
            "recover_compare.and_more_changed_settings",
            more = more
        ));
    }
    out
}

fn walk(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    if a == b {
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let child = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                walk(
                    &child,
                    x.get(key).unwrap_or(&Value::Null),
                    y.get(key).unwrap_or(&Value::Null),
                    out,
                );
            }
        }
        _ => out.push(format!("{}: {} → {}", label(path), show(a), show(b))),
    }
}

fn label(path: &str) -> String {
    if path.is_empty() {
        ui_text::tr!("recover_compare.project").to_string()
    } else {
        path.replace('_', " ")
    }
}

fn show(v: &Value) -> String {
    match v {
        Value::Null => "(none)".to_string(),
        Value::Array(items) => ui_text::tr!("recover_compare.list_of", items = items.len()),
        Value::Object(map) => ui_text::tr!("recover_compare.settings", value = map.len()),
        Value::String(s) if s.chars().count() > 60 => {
            let cut: String = s.chars().take(60).collect();
            format!("\"{cut}…\"")
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn same_state_has_no_differences() {
        let v = json!({"a": 1, "b": {"c": [1, 2]}});
        assert!(differences(&v, &v).is_empty());
    }

    #[test]
    fn nested_scalar_changes_are_named_by_path() {
        let saved =
            json!({"geometry": {"domain": {"downstream_chords": 10.0}}, "run": {"cores": 4}});
        let recovered =
            json!({"geometry": {"domain": {"downstream_chords": 25.0}}, "run": {"cores": 4}});
        assert_eq!(
            differences(&saved, &recovered),
            vec!["geometry.domain.downstream chords: 10.0 → 25.0".to_string()]
        );
    }

    #[test]
    fn lists_are_one_line_and_added_keys_show_none() {
        let saved = json!({"mesh": {"points": [1, 2, 3]}});
        let recovered = json!({"mesh": {"points": [1, 2, 3, 4]}, "project": "Wing"});
        assert_eq!(
            differences(&saved, &recovered),
            vec![
                "mesh.points: list of 3 → list of 4".to_string(),
                "project: (none) → \"Wing\"".to_string(),
            ]
        );
    }

    #[test]
    fn long_lists_of_changes_are_capped() {
        let saved = json!((0..100)
            .map(|i| (format!("k{i:03}"), json!(0)))
            .collect::<serde_json::Map<_, _>>());
        let recovered = json!((0..100)
            .map(|i| (format!("k{i:03}"), json!(1)))
            .collect::<serde_json::Map<_, _>>());
        let lines = differences(&saved, &recovered);
        assert_eq!(lines.len(), MAX_LINES + 1);
        assert_eq!(lines.last().unwrap(), "…and 60 more changed settings.");
    }
}
