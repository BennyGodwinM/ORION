//! Shared helper for the two `system/controlDict` function-object writers
//! (`forces_function_object` and `dict_writer::append_force_coeffs_function_object`): both need
//! to add one or more entries under the same top-level `functions { ... }` block, regardless of
//! which of them runs first. OpenFOAM does not merge two sibling `functions {}` dictionaries at
//! the same level — only one would ever be read — so whichever writer runs second must insert
//! into the block the first one created rather than appending a second one.

/// Finds an existing top-level `functions { ... }` block in `text` (dict syntax, not a general
/// parser — a bareword `functions` immediately followed, past whitespace, by `{`), returning the
/// byte offset of its matching closing `}` so a new entry can be inserted just before it. `None`
/// when no such block exists yet.
pub fn find_functions_block_close(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut search_from = 0;
    while let Some(rel) = text[search_from..].find("functions") {
        let start = search_from + rel;
        let end = start + "functions".len();
        let is_word_boundary = |i: usize, before: bool| -> bool {
            if before {
                i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_')
            } else {
                i >= bytes.len() || !(bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_')
            }
        };
        if is_word_boundary(start, true) && is_word_boundary(end, false) {
            let mut i = end;
            while i < bytes.len() && (bytes[i] as char).is_whitespace() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'{' {
                let mut depth = 1i32;
                let mut j = i + 1;
                while j < bytes.len() && depth > 0 {
                    match bytes[j] {
                        b'{' => depth += 1,
                        b'}' => depth -= 1,
                        _ => {}
                    }
                    j += 1;
                }
                if depth == 0 {
                    return Some(j - 1); // index of the matching closing brace
                }
            }
        }
        search_from = end;
    }
    None
}

/// A patch name becomes a bareword list entry in a generated function-object block — same
/// injection concern `meshing::case_writer::is_valid_openfoam_word` already guards against for
/// `snappyHexMeshDict` (duplicated here, not shared across the crate boundary, rather than
/// adding a dependency from `case-writer` back onto `meshing`). Both `forces_function_object`
/// and `dict_writer::append_force_coeffs_function_object` validate every patch name against this
/// before generating any text, so neither can be made to inject arbitrary dict content through
/// an attacker-controlled patch name.
pub fn is_valid_openfoam_word(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Inserts `entry` (the body of one or more function-object blocks, with no surrounding
/// `functions { }` of its own) into `existing`'s top-level `functions {}` block if one is
/// already present, or appends a new `functions { entry }` block if not. This is how both
/// controlDict function-object writers stay order-independent of each other.
pub fn insert_or_append_functions_entry(existing: String, entry: &str) -> String {
    match find_functions_block_close(&existing) {
        Some(close_brace_index) => {
            let mut s = existing;
            s.insert_str(close_brace_index, entry);
            s
        }
        None => format!("{existing}\nfunctions\n{{\n{entry}}}\n"),
    }
}

/// Removes the function-object entry `name` (a line holding only `name`, then its `{ ... }`
/// block) from `text`, if present — so a re-written entry replaces, never duplicates, an
/// earlier one.
pub fn remove_functions_entry(text: &str, name: &str) -> String {
    match entry_span(text, name) {
        Some((start, _, end)) => format!("{}{}", &text[..start], &text[end..]),
        None => text.to_string(),
    }
}

/// The `{ ... }` block (braces included) of the function-object entry `name`, if present — so a
/// caller can tell an entry ORION wrote (it carries a ORION marker comment) from one
/// the user wrote under a similar name.
pub fn functions_entry_body<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    entry_span(text, name).map(|(_, open, end)| text[open..end].trim_end_matches('\n'))
}

/// `(start of the name line, index of the opening brace, end of the block including one
/// trailing newline)` of the entry `name` (a line holding only `name`, then its `{ ... }`).
fn entry_span(text: &str, name: &str) -> Option<(usize, usize, usize)> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.trim() == name {
            let after = offset + line.len();
            let rest = &text[after..];
            let Some(open_rel) = rest.find('{') else {
                break;
            };
            if !rest[..open_rel].trim().is_empty() {
                break;
            }
            let bytes = text.as_bytes();
            let mut depth = 0i32;
            let mut i = after + open_rel;
            while i < bytes.len() {
                match bytes[i] {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            let mut end = (i + 1).min(text.len());
            if text[end..].starts_with('\n') {
                end += 1;
            }
            return Some((offset, after + open_rel, end));
        }
        offset += line.len();
    }
    None
}

/// The names of the entries directly inside `text`'s top-level `functions { ... }` block (each a
/// line holding only an OpenFOAM word, at the block's first nesting level), in file order —
/// empty when there is no such block. TOR-03-U7VCOFp uses it to remove every `<patch>_forces`
/// entry when force and moment monitoring is switched off, including ones for patches that are
/// no longer Wall patches.
pub fn functions_entry_names(text: &str) -> Vec<String> {
    let Some(close) = find_functions_block_close(text) else {
        return Vec::new();
    };
    // The block's opening brace: the nearest `{` after the `functions` keyword that owns `close`.
    let mut depth = 0i32;
    let mut open = None;
    for (i, b) in text.as_bytes()[..close].iter().enumerate().rev() {
        match b {
            b'}' => depth += 1,
            b'{' if depth == 0 => {
                open = Some(i);
                break;
            }
            b'{' => depth -= 1,
            _ => {}
        }
    }
    let Some(open) = open else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let mut depth = 0i32;
    for line in text[open + 1..close].lines() {
        let trimmed = line.trim();
        if depth == 0 && is_valid_openfoam_word(trimmed) {
            names.push(trimmed.to_string());
        }
        for c in line.chars() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_functions_entry_names_lists_top_level_entries_only() {
        let text = "application simpleFoam;\nfunctions\n{\n    wing_forces\n    {\n        type forces;\n        nested\n        {\n        }\n    }\n    forceCoeffs1\n    {\n        type forceCoeffs;\n    }\n}\n";
        assert_eq!(
            functions_entry_names(text),
            vec!["wing_forces", "forceCoeffs1"]
        );
        assert!(functions_entry_names("application simpleFoam;\n").is_empty());
    }

    #[test]
    fn test_functions_entry_body_returns_that_entrys_block_only() {
        let text = "functions\n{\n    a\n    {\n        x { y 1; }\n    }\n    b\n    {\n        // marker\n    }\n}\n";
        assert_eq!(
            functions_entry_body(text, "a"),
            Some("{\n        x { y 1; }\n    }")
        );
        assert_eq!(
            functions_entry_body(text, "b"),
            Some("{\n        // marker\n    }")
        );
        assert_eq!(functions_entry_body(text, "c"), None);
    }

    #[test]
    fn test_remove_functions_entry_removes_only_that_entry() {
        let text = "functions
{
    a
    {
        x { y 1; }
    }
    b
    {
        type z;
    }
}
";
        assert_eq!(
            remove_functions_entry(text, "a"),
            "functions
{
    b
    {
        type z;
    }
}
"
        );
        assert_eq!(remove_functions_entry(text, "c"), text);
    }

    #[test]
    fn test_find_functions_block_close_is_none_when_absent() {
        assert_eq!(
            find_functions_block_close("application simpleFoam;\n"),
            None
        );
    }

    #[test]
    fn test_find_functions_block_close_finds_matching_brace_with_nested_braces() {
        let text = "functions\n{\n    wing_forces\n    {\n        type forces;\n    }\n}\n";
        let close = find_functions_block_close(text).expect("block should be found");
        assert_eq!(&text[close..close + 1], "}");
        // Nothing after the found closing brace except the trailing newline.
        assert_eq!(&text[close + 1..], "\n");
    }

    #[test]
    fn test_insert_or_append_functions_entry_appends_new_block_when_absent() {
        let result = insert_or_append_functions_entry(
            "application simpleFoam;\n".to_string(),
            "    wing_forces\n    {\n        type forces;\n    }\n",
        );
        assert_eq!(result.matches("functions").count(), 1);
        assert!(result.contains("wing_forces"));
    }

    #[test]
    fn test_insert_or_append_functions_entry_merges_into_existing_block() {
        let existing =
            "functions\n{\n    wing_forces\n    {\n        type forces;\n    }\n}\n".to_string();
        let result = insert_or_append_functions_entry(
            existing,
            "    forceCoeffs1\n    {\n        type forceCoeffs;\n    }\n",
        );
        assert_eq!(
            result.matches("functions").count(),
            1,
            "exactly one functions block: {result}"
        );
        assert!(result.contains("wing_forces"));
        assert!(result.contains("forceCoeffs1"));
    }
}
