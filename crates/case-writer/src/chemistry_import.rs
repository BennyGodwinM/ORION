//! ADV-34: a user's own chemistry for the reacting family (`reactingFoam`): an OpenFOAM
//! `reactions` file and its `thermo` file (the JANAF coefficients and Sutherland constants of
//! every species), checked on import and written into the case in place of the built-in one-step
//! methane chemistry. A CHEMKIN mechanism is first converted by OpenFOAM's `chemkinToFoam`
//! (the app runs it), which produces the same two files.
//!
//! The reacting inflow is a premixed fuel and air stream, so the mechanism must hold the
//! oxidiser `O2` and the inert `N2` (the air) and the chosen fuel; every other species starts
//! at zero.

use serde::{Deserialize, Serialize};

/// The oxidiser of the inflow's air.
pub const OXIDISER: &str = "O2";
/// The inert species of the inflow's air; its mass fraction is the remainder.
pub const INERT: &str = "N2";

/// Fuels tried, in order, when picking a default fuel from an imported mechanism.
const COMMON_FUELS: [&str; 8] = ["CH4", "H2", "C2H6", "C3H8", "C2H4", "C2H2", "CO", "NH3"];

/// A mechanism the user imported, as it is saved in the project and written to the case.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImportedChemistry {
    /// `constant/reactions` without its `FoamFile` header.
    pub reactions: String,
    /// `constant/thermo.compressibleGas` without its `FoamFile` header.
    pub thermo: String,
    /// The species, in the order the reactions file lists them.
    pub species: Vec<String>,
    /// The number of reactions.
    pub reaction_count: usize,
    /// The fuel the premixed inflow carries.
    pub fuel: String,
}

impl ImportedChemistry {
    /// The species the fuel can be chosen from: every one but the air's oxygen and nitrogen.
    pub fn fuel_candidates(&self) -> Vec<&str> {
        self.species
            .iter()
            .map(String::as_str)
            .filter(|s| *s != OXIDISER && *s != INERT)
            .collect()
    }

    /// One line for the screen: what was imported.
    pub fn summary(&self) -> String {
        format!(
            "Imported chemistry: {} species, {} reaction{}, fuel {}",
            self.species.len(),
            self.reaction_count,
            if self.reaction_count == 1 { "" } else { "s" },
            self.fuel
        )
    }
}

/// Why a chemistry could not be imported; every message names the fix.
#[derive(Clone, Debug, PartialEq)]
pub struct ChemistryError(pub String);

impl std::fmt::Display for ChemistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn err<T>(message: impl Into<String>) -> Result<T, ChemistryError> {
    Err(ChemistryError(message.into()))
}

/// The text without `//` and `/* */` comments and without the `FoamFile { ... }` header.
fn strip_header_and_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == '/' && bytes.get(i + 1) == Some(&'/') {
            while i < bytes.len() && bytes[i] != '\n' {
                i += 1;
            }
        } else if bytes[i] == '/' && bytes.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == '*' && bytes[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    drop_foam_file_block(&out)
}

/// Removes the `FoamFile { ... }` block when the text has one.
fn drop_foam_file_block(text: &str) -> String {
    let Some(start) = text.find("FoamFile") else {
        return text.to_string();
    };
    let Some(open) = text[start..].find('{') else {
        return text.to_string();
    };
    let mut depth = 0usize;
    for (offset, c) in text[start + open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let end = start + open + offset + 1;
                    return format!("{}{}", &text[..start], &text[end..]);
                }
            }
            _ => {}
        }
    }
    text.to_string()
}

/// The text after the header, as it is written back into the case (the leading banner comment
/// and the `FoamFile` block go; the writer adds its own header).
fn body_without_header(text: &str) -> String {
    let mut body = drop_foam_file_block(text);
    let trimmed = body.trim_start();
    if trimmed.starts_with("/*") {
        if let Some(end) = trimmed.find("*/") {
            body = trimmed[end + 2..].to_string();
        }
    }
    format!("{}\n", body.trim())
}

/// The balanced `( ... )` or `{ ... }` group that opens at the first `open` at or after `from`:
/// its inside, and the index just after it.
fn group(text: &str, from: usize, open: char, close: char) -> Option<(&str, usize)> {
    let start = from + text[from..].find(open)?;
    let mut depth = 0usize;
    for (offset, c) in text[start..].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some((&text[start + 1..start + offset], start + offset + 1));
            }
        }
    }
    None
}

/// Finds the keyword `word` as a whole token at nesting depth 0 and returns the index after it.
fn keyword_at_top(text: &str, word: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut token_start: Option<usize> = None;
    let mut found = None;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        let delim = c.is_whitespace() || matches!(c, '{' | '}' | '(' | ')' | ';');
        if delim {
            if let Some(s) = token_start.take() {
                if depth == 0 && &text[s..i] == word {
                    found = Some(i);
                    break;
                }
            }
            match c {
                '{' | '(' => depth += 1,
                '}' | ')' => depth -= 1,
                _ => {}
            }
        } else if token_start.is_none() {
            token_start = Some(i);
        }
        let _ = k;
    }
    found
}

/// The species a `reactions` file lists (its `species ( ... );` entry).
pub fn reactions_species(reactions_text: &str) -> Result<Vec<String>, ChemistryError> {
    let text = strip_header_and_comments(reactions_text);
    let Some(at) = keyword_at_top(&text, "species") else {
        return err(
            "the reactions file has no `species ( ... );` list. Choose the reactions file \
             that OpenFOAM's chemkinToFoam wrote, or add the list.",
        );
    };
    let Some((inside, _)) = group(&text, at, '(', ')') else {
        return err("the species list in the reactions file is not closed with ')'. Add the missing ')' and import again.");
    };
    let species: Vec<String> = inside.split_whitespace().map(str::to_string).collect();
    if species.is_empty() {
        return err("the species list in the reactions file is empty. List the species the mechanism uses and import again.");
    }
    // Each species becomes a file name in the case's start-time folder.
    if let Some(bad) = species
        .iter()
        .find(|s| s.starts_with('.') || s.contains(['/', '\\', '"', ';', ':']))
    {
        return err(format!(
            "the species name `{bad}` is not a valid file name. Rename it in the reactions and thermo files and import again."
        ));
    }
    Ok(species)
}

/// How many reactions a `reactions` file defines (the entries of its `reactions { ... }`).
pub fn reactions_count(reactions_text: &str) -> Result<usize, ChemistryError> {
    let text = strip_header_and_comments(reactions_text);
    let Some(at) = keyword_at_top(&text, "reactions") else {
        return err(
            "the reactions file has no `reactions { ... }` entry. Choose the reactions file \
             that OpenFOAM's chemkinToFoam wrote, or add the entry.",
        );
    };
    let Some((inside, _)) = group(&text, at, '{', '}') else {
        return err(
            "the reactions entry is not closed with '}'. Add the missing '}' and import again.",
        );
    };
    let mut count = 0;
    let mut depth = 0i32;
    for c in inside.chars() {
        match c {
            '{' => {
                if depth == 0 {
                    count += 1;
                }
                depth += 1;
            }
            '}' => depth -= 1,
            _ => {}
        }
    }
    if count == 0 {
        return err(
            "the reactions entry holds no reaction. Add at least one reaction and import again.",
        );
    }
    Ok(count)
}

/// The species a thermo file describes: its top-level dictionaries, each with the molecular
/// weight and both JANAF coefficient sets.
fn thermo_species(thermo_text: &str) -> Result<Vec<String>, ChemistryError> {
    let text = strip_header_and_comments(thermo_text);
    let mut names = Vec::new();
    let mut at = 0;
    while let Some(open) = text[at..].find('{') {
        let open = at + open;
        let name = text[at..open]
            .split(|c: char| c.is_whitespace() || c == ';')
            .rfind(|t| !t.is_empty())
            .unwrap_or("")
            .to_string();
        let Some((inside, end)) = group(&text, open, '{', '}') else {
            return err(format!(
                "the thermo entry of `{name}` is not closed with '}}'. Add the missing '}}' and import again."
            ));
        };
        for needed in ["molWeight", "highCpCoeffs", "lowCpCoeffs"] {
            if !inside.contains(needed) {
                return err(format!(
                    "the thermo entry of `{name}` has no `{needed}`. Add it (OpenFOAM's \
                     chemkinToFoam writes it from the CHEMKIN thermo file) and import again."
                ));
            }
        }
        names.push(name);
        at = end;
    }
    if names.is_empty() {
        return err("the thermo file holds no species. Choose the thermo.compressibleGas file with the JANAF coefficients of every species.");
    }
    Ok(names)
}

/// Checks a `reactions` file and its thermo file and builds the import: every species has a
/// thermo entry, the air species `O2` and `N2` are present, and a fuel is chosen (`CH4` when
/// present, else the first common fuel, else the first other species).
pub fn import_chemistry(
    reactions_text: &str,
    thermo_text: &str,
) -> Result<ImportedChemistry, ChemistryError> {
    let species = reactions_species(reactions_text)?;
    let reaction_count = reactions_count(reactions_text)?;
    let thermo = thermo_species(thermo_text)?;
    for s in &species {
        if species.iter().filter(|o| *o == s).count() > 1 {
            return err(format!(
                "the species `{s}` is listed twice in the reactions file. Remove the duplicate and import again."
            ));
        }
        if !thermo.contains(s) {
            return err(format!(
                "the species `{s}` has no entry in the thermo file. Add its JANAF coefficients \
                 to the thermo file, or remove it from the reactions file, and import again."
            ));
        }
    }
    for needed in [OXIDISER, INERT] {
        if !species.iter().any(|s| s == needed) {
            return err(format!(
                "the mechanism has no `{needed}`. The inflow is fuel mixed with air, so the \
                 species list must include {OXIDISER} and {INERT}."
            ));
        }
    }
    let mut chemistry = ImportedChemistry {
        reactions: body_without_header(reactions_text),
        thermo: body_without_header(thermo_text),
        species,
        reaction_count,
        fuel: String::new(),
    };
    let fuel = COMMON_FUELS
        .iter()
        .find(|f| chemistry.species.iter().any(|s| s == **f))
        .map(|f| f.to_string())
        .or_else(|| chemistry.fuel_candidates().first().map(|s| s.to_string()));
    let Some(fuel) = fuel else {
        return err("the mechanism has no fuel species besides O2 and N2. Add the fuel to the species list and import again.");
    };
    chemistry.fuel = fuel;
    Ok(chemistry)
}

/// The reference flame's mechanism: the tutorial's one-step methane chemistry with its
/// pre-exponential factor set so that a stoichiometric methane/air flame at 300 K and 1 atm
/// burns at the published laminar flame speed (0.36 m/s, FFCM-1 target for CH4/air at
/// phi = 1.0, 298 K, 1 atm; see ADV-34.1 in the traceability table). The tutorial's own value
/// (5.2e16) is tuned for a strained counterflow flame and gives a flame about seven times too
/// fast.
pub const REFERENCE_FLAME_RATE: &str = "3e14";

/// The reference flame's chemistry as an import (the tutorial species data, the tuned rate).
pub fn reference_flame() -> ImportedChemistry {
    use crate::reacting_chemistry::{REACTIONS_BODY, THERMO_BODY};
    let reactions = REACTIONS_BODY.replace(
        "A        5.2e16;",
        &format!("A        {REFERENCE_FLAME_RATE};"),
    );
    import_chemistry(&reactions, THERMO_BODY).expect("the built-in mechanism is valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reacting_chemistry::{REACTIONS_BODY, THERMO_BODY};

    fn with_header(object: &str, body: &str) -> String {
        format!(
            "/*--------------------------------*- C++ -*----------------------------------*\\\n  \
             =========                 |\n\\*---------------------------------------------------------------------------*/\n\
             FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object {object};\n}}\n\
             // * * * //\n{body}"
        )
    }

    /// ADV-34: the built-in methane chemistry is itself a valid import.
    #[test]
    fn test_adv_34_the_builtin_chemistry_imports() {
        let imported = import_chemistry(
            &with_header("reactions", REACTIONS_BODY),
            &with_header("thermo", THERMO_BODY),
        )
        .unwrap();
        assert_eq!(imported.species, ["O2", "H2O", "CH4", "CO2", "N2"]);
        assert_eq!(imported.reaction_count, 1);
        assert_eq!(imported.fuel, "CH4");
        assert!(!imported.reactions.contains("FoamFile"));
        assert!(imported.reactions.contains("methaneReaction"));
        assert!(imported.thermo.contains("molWeight"));
        assert_eq!(imported.fuel_candidates(), ["H2O", "CH4", "CO2"]);
    }

    /// ADV-34.1: the reference flame is the tutorial chemistry with the tuned rate.
    #[test]
    fn test_adv_34_reference_flame_has_the_tuned_rate() {
        let c = reference_flame();
        assert!(c.reactions.contains("A        3e14;"), "{}", c.reactions);
        assert!(!c.reactions.contains("5.2e16"));
        assert_eq!(c.fuel, "CH4");
        assert_eq!(c.reaction_count, 1);
    }

    /// ADV-34: a species without a thermo entry names the species and the fix.
    #[test]
    fn test_adv_34_missing_thermo_entry_is_named() {
        let thermo = THERMO_BODY.replace("\nCO2\n{", "\nXX\n{");
        let e = import_chemistry(&with_header("r", REACTIONS_BODY), &thermo).unwrap_err();
        assert!(e.0.contains("`CO2` has no entry in the thermo file"), "{e}");
        assert!(e.0.contains("import again"));
    }

    /// ADV-34: the air species are required.
    #[test]
    fn test_adv_34_air_species_are_required() {
        let reactions = REACTIONS_BODY.replace("N2\n)", "AR\n)");
        let thermo = THERMO_BODY.replace("\nN2\n{", "\nAR\n{");
        let e = import_chemistry(&reactions, &thermo).unwrap_err();
        assert!(e.0.contains("no `N2`"), "{e}");
    }

    /// ADV-34: unclosed or empty entries are reported rather than panicking.
    #[test]
    fn test_adv_34_malformed_files_are_reported() {
        assert!(import_chemistry("", "").is_err());
        assert!(reactions_species("species ( O2 N2 ;").is_err());
        assert!(reactions_species("species ( );").is_err());
        assert!(reactions_count("reactions { a { }").is_err());
        let e = import_chemistry(REACTIONS_BODY, "O2 { specie { molWeight 32; } }").unwrap_err();
        assert!(e.0.contains("highCpCoeffs"), "{e}");
    }

    /// ADV-34: a hydrogen mechanism picks hydrogen as the fuel.
    #[test]
    fn test_adv_34_fuel_default_prefers_known_fuels() {
        let reactions = "species ( O2 H2 H2O N2 );\nreactions { r { type irreversibleArrheniusReaction; reaction \"2H2 + O2 = 2H2O\"; A 1; beta 0; Ta 1; } }";
        let one = |n: &str| {
            format!("{n} {{ specie {{ molWeight 2; }} thermodynamics {{ highCpCoeffs (1); lowCpCoeffs (1); }} }}\n")
        };
        let thermo: String = ["O2", "H2", "H2O", "N2"].iter().map(|n| one(n)).collect();
        let imported = import_chemistry(reactions, &thermo).unwrap();
        assert_eq!(imported.fuel, "H2");
    }
}
