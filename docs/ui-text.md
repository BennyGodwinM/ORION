# On-screen text and languages (UIX-41)

Every text ORION shows a user is in `crates/ui-text/lang/en/`, one TOML file per source module.
English is compiled into the program. Code reads a text by its key, and a key that does not
exist does not compile.

```rust
ui.heading(ui_text::tr!("pipe_flow.heading"));
let line = ui_text::tr!("pipe_flow.wrote", files = n, folder = name); // "Wrote {files} files to {folder}."
pub const HEADING: ui_text::Text = ui_text::text!("pipe_flow.heading_2");
```

## Adding a language

1. Copy `crates/ui-text/lang/en` to a folder named after the language, for example `lang/de`,
   beside `orion.exe` (or in the folder named by `ORION_LANG_DIR`).
2. Translate the values. Keep the keys and the `{names}`.
3. Set `ORION_LANG=de` and start ORION.

No code change is needed. A text the folder does not have, or whose `{names}` differ, is shown
in English, and the problem is printed to stderr at startup.

`ORION_LANG=longer` is the built-in test language: the English text with every word stretched,
40 percent longer overall. Use it to find labels that get cut off (UIX-41.2).

## What is user-visible text

In the language files:

- everything on a window: titles, labels, buttons, tooltips, status lines, messages and errors;
- errors and messages from the library crates that reach a window or the terminal;
- command-line help (`cli_args.toml`, `cli_help.toml`) and messages;
- the text of reports ORION writes for a person to read.

Stays in the code:

- OpenFOAM and SU2 files, and every other file or command line another program reads (JSON,
  CSV, scripts, markup);
- names that are data: OpenFOAM keywords, field, solver and patch names, file names, keys of
  saved files, and text matched against any of these;
- names saved in project files and matched later (history field names, quality check names), so
  a project opens the same in any language. They are shown in English;
- the diagnostics log (`tracing`), panics and assertion messages, which only a developer reads;
- developer tools that are not the application (`spec-check`, `readme-status`, `stub-backend`,
  `example-pack`, `wiki`). The help wiki and the example cases are documentation with their own
  sources.

## Names that are also keys

Dock panels, option panels and their sections, commands and settings have English names that
saved layouts, `options.csv`, `shortcuts.txt` and `settings.txt` use as keys. The code keeps the English literal, and `names.toml` holds what the
window shows (`ui_text::name_shown`). A test fails when one of them has no entry.

Setting values (`on`, `mm`, `Cd`) are typed and saved as written, so they stay as they are.

A menu item or banner button picks its icon from the English words of its label
(`ui_text::english_of`), so it keeps the icon in any language.

## Not yet translatable

The help pages and option help (`crates/app/help_topics.txt`, `option_help.txt`, `options.csv`)
are resource files, but they are compiled in: a language folder does not replace them yet.
Names saved in project files (listed above) also show in English in every language.

## The scan (UIX-41.1)

`cargo test -p app --test uix_41_text_scan` reads every shipped source file and fails when one
gains a literal that reads as text. It counts a literal with words and a space, a single
capitalised word, or any word inside a call that puts text on screen.

`crates/app/tests/uix_41_allow_list.txt` holds the number still in the code per file. It only
shrinks: after moving text, run the test with `UIX41_UPDATE=1`. `UIX41_LIST=<part of a path>`
with `-- --nocapture` lists the literals of matching files.

A literal that is data but reads as text gets a comment that says why, on its line or just
above:

```rust
// not-ui-text: the scheme name OpenFOAM reads.
const LIMITED: &str = "Gauss linear";
```

`// not-ui-text-block: <reason>` covers the whole item or statement that follows (a table of
names, a function that writes a file). A file that only writes another program's input can say `//! not-ui-text-file: <reason>`.
