//! Compiles the English language files (`lang/en/*.toml`) into a sorted table, so a key used
//! in the code is checked when the code is compiled. The key of the entry `name` in the file
//! `<namespace>.toml` is `<namespace>.name`.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("lang/en");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut entries = BTreeMap::new();
    for file in std::fs::read_dir(&dir).expect("lang/en exists") {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
        let namespace = path.file_stem().unwrap().to_str().unwrap().to_string();
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        let table: toml::Table = text
            .parse()
            .unwrap_or_else(|e| panic!("{namespace}.toml: {e}"));
        for (name, value) in table {
            let Some(value) = value.as_str() else {
                panic!("{namespace}.toml: {name} is not a string");
            };
            entries.insert(format!("{namespace}.{name}"), value.to_string());
        }
    }
    let mut code = String::from(
        "/// Every key and its English text, sorted by key.\npub const ENGLISH: &[(&str, &str)] = &[\n",
    );
    for (key, value) in &entries {
        writeln!(code, "    ({key:?}, {value:?}),").unwrap();
    }
    code.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("english.rs"), code).unwrap();
}
