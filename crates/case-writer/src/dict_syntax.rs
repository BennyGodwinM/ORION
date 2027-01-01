//! PHY-22: a syntax check for OpenFOAM dictionary text, run before a raw edit is saved.
//!
//! It is not a full OpenFOAM parser. It catches the mistakes a hand edit makes and OpenFOAM
//! refuses at start-up: an unclosed or stray brace or bracket, an unterminated string or block
//! comment, a `}` or `)` closing the wrong kind of bracket, and an entry with no `;` (at a `}`,
//! at the end of the file, or before the next line's keyword). Each error names the line.

/// The first syntax error found, with its 1-based line number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictSyntaxError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for DictSyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            ui_text::tr!(
                "case_writer.dict_syntax.line",
                line = self.line,
                message = self.message
            )
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok {
    /// A word that can start an entry (a keyword), or a `$variable`.
    Word,
    /// A number (cannot start an entry, so may continue a value on a new line).
    Number,
    /// A `#include`-style directive, which ends at the end of its line with no `;`.
    Directive,
    Str,
    Open(char),
    Close(char),
    Semi,
}

fn tokens(text: &str) -> Result<Vec<(Tok, usize)>, DictSyntaxError> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut line = 1;
    let mut i = 0;
    let err = |line, message: &str| DictSyntaxError {
        line,
        message: message.to_string(),
    };
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            '\n' => {
                line += 1;
                i += 1;
            }
            c if c.is_whitespace() => i += 1,
            '/' if next == Some('/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if next == Some('*') => {
                let start = line;
                i += 2;
                loop {
                    match chars.get(i) {
                        None => {
                            return Err(err(
                                start,
                                ui_text::tr!(
                                    "case_writer.dict_syntax.this_comment_is_never_closed_add"
                                ),
                            ))
                        }
                        Some('*') if chars.get(i + 1) == Some(&'/') => {
                            i += 2;
                            break;
                        }
                        Some('\n') => line += 1,
                        _ => {}
                    }
                    i += 1;
                }
            }
            '#' if next == Some('{') => {
                // A code stream, kept verbatim up to `#}`.
                let start = line;
                i += 2;
                loop {
                    match chars.get(i) {
                        None => {
                            return Err(err(
                                start,
                                ui_text::tr!("case_writer.dict_syntax.this_where_it_ends"),
                            ))
                        }
                        Some('#') if chars.get(i + 1) == Some(&'}') => {
                            i += 2;
                            break;
                        }
                        Some('\n') => line += 1,
                        _ => {}
                    }
                    i += 1;
                }
                out.push((Tok::Str, start));
            }
            '"' => {
                let start = line;
                i += 1;
                loop {
                    match chars.get(i) {
                        None => {
                            return Err(err(
                                start,
                                ui_text::tr!(
                                    "case_writer.dict_syntax.this_quoted_text_is_never_closed"
                                ),
                            ))
                        }
                        Some('\\') => i += 1,
                        Some('"') => break,
                        Some('\n') => line += 1,
                        _ => {}
                    }
                    i += 1;
                }
                i += 1;
                out.push((Tok::Str, start));
            }
            '{' | '(' | '[' => {
                out.push((Tok::Open(c), line));
                i += 1;
            }
            '}' | ')' | ']' => {
                out.push((Tok::Close(c), line));
                i += 1;
            }
            ';' => {
                out.push((Tok::Semi, line));
                i += 1;
            }
            _ => {
                // A word runs to whitespace or punctuation. `<`/`>` stay inside it (List<scalar>).
                let first = c;
                while i < chars.len() {
                    let ch = chars[i];
                    if ch.is_whitespace() || "{}()[];\"".contains(ch) {
                        break;
                    }
                    if ch == '/' && matches!(chars.get(i + 1), Some('/') | Some('*')) {
                        break;
                    }
                    i += 1;
                }
                let tok = if first == '#' {
                    Tok::Directive
                } else if first.is_ascii_digit() || "+-.".contains(first) {
                    Tok::Number
                } else {
                    Tok::Word
                };
                out.push((tok, line));
            }
        }
    }
    Ok(out)
}

fn closer(open: char) -> char {
    match open {
        '{' => '}',
        '(' => ')',
        _ => ']',
    }
}

/// One dictionary level being read.
struct Level {
    open: char,
    line: usize,
    /// The line of the first token of the entry being read, if one is open.
    entry: Option<usize>,
    /// The line of the entry's last token.
    last: usize,
    /// Whether the open entry's last token closed a `( )` or `[ ]` list.
    after_list: bool,
    /// Whether the open entry is a `#directive` line.
    directive: bool,
    /// Whether the open top-level entry starts with a number or a list: the body of a list file
    /// (`polyMesh/boundary`, `points`, `faces`: `N ( ... )`), which has no `;`.
    list_file: bool,
}

/// Checks `text` as an OpenFOAM dictionary file. `Ok` when no syntax error was found.
pub fn check(text: &str) -> Result<(), DictSyntaxError> {
    let toks = tokens(text)?;
    let mut stack: Vec<Level> = vec![Level {
        open: '\0',
        line: 1,
        entry: None,
        last: 1,
        after_list: false,
        directive: false,
        list_file: false,
    }];
    let missing_semi = |line: usize| DictSyntaxError {
        line,
        message: ui_text::tr!("case_writer.dict_syntax.this_entry_has_no_at_its").to_string(),
    };
    for &(tok, line) in &toks {
        let top = stack.last_mut().expect("never empty");
        let in_dict = top.open == '{' || top.open == '\0';
        // A `#include "file"` line ends at its line end, with no `;`.
        if in_dict && top.directive && line > top.last {
            top.entry = None;
            top.directive = false;
        }
        match tok {
            Tok::Word | Tok::Str | Tok::Number | Tok::Directive => {
                if in_dict {
                    match top.entry {
                        None => {
                            top.entry = Some(line);
                            top.directive = tok == Tok::Directive;
                            top.list_file = tok == Tok::Number && top.open == '\0';
                        }
                        Some(_) if line > top.last && tok == Tok::Word && !top.after_list => {
                            // A new keyword on a new line while the last entry is still open.
                            return Err(missing_semi(top.last));
                        }
                        Some(_) => {}
                    }
                    top.last = line;
                    top.after_list = false;
                }
            }
            Tok::Semi => {
                if in_dict {
                    top.entry = None;
                    top.after_list = false;
                }
            }
            Tok::Open(c) => {
                if in_dict {
                    if c == '{' {
                        // `keyword { ... }` — the sub-dictionary ends its entry.
                        top.entry = None;
                    } else if top.entry.is_none() {
                        top.entry = Some(line);
                        top.list_file = top.open == '\0';
                    }
                    top.last = line;
                }
                stack.push(Level {
                    open: c,
                    line,
                    entry: None,
                    last: line,
                    after_list: false,
                    directive: false,
                    list_file: false,
                });
            }
            Tok::Close(c) => {
                if stack.len() == 1 {
                    return Err(DictSyntaxError {
                        line,
                        message: ui_text::tr!(
                            "case_writer.dict_syntax.this_closes_nothing_remove_it_or",
                            c = c
                        ),
                    });
                }
                let level = stack.pop().expect("checked");
                if closer(level.open) != c {
                    return Err(DictSyntaxError {
                        line,
                        message: ui_text::tr!(
                            "case_writer.dict_syntax.this_does_not_match_the_opened",
                            c = c,
                            open = level.open,
                            line = level.line,
                            open2 = closer(level.open)
                        ),
                    });
                }
                if level.open == '{' && level.entry.is_some() && !level.directive {
                    return Err(missing_semi(level.last));
                }
                let parent = stack.last_mut().expect("never empty");
                if c != '}' {
                    parent.last = line;
                    parent.after_list = true;
                }
            }
        }
    }
    let top = stack.last().expect("never empty");
    if stack.len() == 1 && (top.directive || top.list_file) {
        return Ok(());
    }
    if stack.len() > 1 {
        return Err(DictSyntaxError {
            line: top.line,
            message: ui_text::tr!(
                "case_writer.dict_syntax.this_is_never_closed_add_where",
                open = top.open,
                open2 = closer(top.open)
            ),
        });
    }
    if top.entry.is_some() {
        return Err(missing_semi(top.last));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"/*--------------------------------*- C++ -*----------------------------------*\
  =========                 |
\*---------------------------------------------------------------------------*/
FoamFile
{
    version     2.0;
    format      ascii;
    class       volVectorField;
    object      U;
}
// * * * * * //

dimensions      [0 1 -1 0 0 0 0];
internalField   uniform (25 0 0);
#include "include/initialConditions"

boundaryField
{
    inlet
    {
        type            fixedValue;
        value           $internalField;
    }
    "(wall|wing).*"
    {
        type            noSlip;
    }
    points
    (
        (0 0 0)
        (1 0 0)
    );
    code
    #{
        Info << "hello;" << endl;
    #};
}
"#;

    #[test]
    fn test_valid_dictionary_passes() {
        assert_eq!(check(GOOD), Ok(()));
    }

    #[test]
    fn test_multiline_nonuniform_list_passes() {
        let text = "internalField nonuniform List<scalar>\n3\n(\n1\n2\n3\n)\n;\n";
        assert_eq!(check(text), Ok(()));
    }

    #[test]
    fn test_list_file_body_passes() {
        let text = "FoamFile\n{\n    class polyBoundaryMesh;\n}\n\n1\n(\n    walls\n    {\n        type wall;\n        inGroups List<word> 1(wall);\n    }\n)\n";
        assert_eq!(check(text), Ok(()));
    }

    #[test]
    fn test_missing_semicolon_before_next_keyword_names_its_line() {
        let text = "a 1;\nb 2\nc 3;\n";
        let e = check(text).unwrap_err();
        assert_eq!(e.line, 2);
        assert!(e.message.contains("no ';'"));
    }

    #[test]
    fn test_missing_semicolon_before_closing_brace() {
        let text = "inlet\n{\n    type fixedValue;\n    value uniform 0\n}\n";
        assert_eq!(check(text).unwrap_err().line, 4);
    }

    #[test]
    fn test_missing_semicolon_at_end_of_file() {
        assert_eq!(check("a 1;\n\nb 2\n").unwrap_err().line, 3);
    }

    #[test]
    fn test_unclosed_brace_names_where_it_opened() {
        let e = check("a 1;\nb\n{\n  c 2;\n").unwrap_err();
        assert_eq!(e.line, 3);
        assert!(e.message.contains("never closed"));
    }

    #[test]
    fn test_stray_and_mismatched_brackets() {
        assert_eq!(check("a 1;\n}\n").unwrap_err().line, 2);
        let e = check("a (1 2];\n").unwrap_err();
        assert_eq!(e.line, 1);
        assert!(e.message.contains("does not match"));
    }

    #[test]
    fn test_unterminated_string_and_comment() {
        assert_eq!(check("a 1;\nb \"x;\n").unwrap_err().line, 2);
        assert_eq!(check("a 1;\n/* open\n\nb 2;\n").unwrap_err().line, 2);
    }

    #[test]
    fn test_display_shows_line() {
        let e = check("a 1;\nb 2\nc 3;\n").unwrap_err();
        assert!(e.to_string().starts_with("Line 2: "));
    }
}
