//! Reads the `cellLevel` field that `snappyHexMesh -writeLevel` writes — each cell's refinement
//! level. The real-solver validation (TOR-02-lPT1Yub, TOR-02-uCWaKpo, TOR-02-MJCfHfs) measures
//! surface and zone cell sizes from it on the castellated mesh, before snapping moves any vertex
//! (`docs/requirements/fixtures/wing-box.md`).

use std::path::Path;

/// Parses a `volScalarField`'s `internalField` as whole-number levels: either
/// `uniform <v>` (every cell, `n_cells` of them) or `nonuniform List<scalar> <n> ( … )`.
pub fn parse_cell_level(text: &str, n_cells: usize) -> Result<Vec<u32>, String> {
    let start = text.find("internalField").ok_or(ui_text::tr!(
        "meshing.cell_level.the_field_has_no_internalfield"
    ))?;
    let rest = text[start + "internalField".len()..].trim_start();
    let level = |s: &str| -> Result<u32, String> {
        let v: f64 = s
            .trim()
            .parse()
            .map_err(|_| ui_text::tr!("meshing.cell_level.is_not_a_number", s = s))?;
        if v.is_finite() && v >= 0.0 && v.fract() == 0.0 && v <= f64::from(u32::MAX) {
            Ok(v as u32)
        } else {
            Err(ui_text::tr!(
                "meshing.cell_level.is_not_a_refinement_level",
                s = s
            ))
        }
    };
    if let Some(r) = rest.strip_prefix("uniform") {
        let end = r.find(';').ok_or(ui_text::tr!(
            "meshing.cell_level.the_uniform_value_is_not_terminated"
        ))?;
        return Ok(vec![level(&r[..end])?; n_cells]);
    }
    let r = rest.strip_prefix("nonuniform").ok_or(ui_text::tr!(
        "meshing.cell_level.internalfield_is_neither_uniform_nor"
    ))?;
    let open = r
        .find('(')
        .ok_or(ui_text::tr!("meshing.cell_level.the_cell_list_has_no"))?;
    let count: usize = r[..open]
        .split_whitespace()
        .last()
        .and_then(|s| s.parse().ok())
        .ok_or(ui_text::tr!(
            "meshing.cell_level.the_cell_list_has_no_length"
        ))?;
    let close = r[open..].find(')').ok_or(ui_text::tr!(
        "meshing.cell_level.the_cell_list_is_not_closed"
    ))? + open;
    let values = r[open + 1..close]
        .split_whitespace()
        .map(level)
        .collect::<Result<Vec<_>, _>>()?;
    if values.len() != count {
        return Err(ui_text::tr!(
            "meshing.cell_level.the_cell_list_says_cells_but",
            count = count,
            values = values.len()
        ));
    }
    Ok(values)
}

/// Reads `<case_dir>/<time>/cellLevel`.
pub fn read_cell_level(case_dir: &Path, time: &str, n_cells: usize) -> Result<Vec<u32>, String> {
    let path = case_dir.join(time).join("cellLevel");
    let text = crate::foam_files::read_case_text(&path)?;
    parse_cell_level(&text, n_cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_nonuniform_cell_level() {
        let text = "FoamFile\n{\n    class volScalarField;\n    object cellLevel;\n}\n\
                    dimensions [0 0 0 0 0 0 0];\n\n\
                    internalField   nonuniform List<scalar> \n4\n(\n0\n5\n5\n2\n)\n;\n\n\
                    boundaryField\n{\n    wing\n    {\n        type calculated;\n        value nonuniform List<scalar> 2(5 5);\n    }\n}\n";
        assert_eq!(parse_cell_level(text, 4).unwrap(), vec![0, 5, 5, 2]);
    }

    #[test]
    fn test_parse_uniform_cell_level() {
        let text = "internalField   uniform 0;\nboundaryField {}\n";
        assert_eq!(parse_cell_level(text, 3).unwrap(), vec![0, 0, 0]);
    }

    #[test]
    fn test_count_mismatch_is_an_error() {
        let text = "internalField nonuniform List<scalar> 3(0 1);";
        assert!(parse_cell_level(text, 3).is_err());
    }
}
