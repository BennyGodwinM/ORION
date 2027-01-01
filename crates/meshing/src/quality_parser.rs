//! Parses real OpenFOAM `checkMesh` output (v2406 and OpenFOAM 11 print the same lines for the
//! checks read here) into the Mesh Check table's per-check pass/fail rows. TOR-02-O3QQncJ /
//! TOR-02-Yo3vqyT.
//!
//! Lines recognised (leading whitespace and `*`/`***` warning markers are ignored):
//!
//! | Row                 | OK form                                   | Failing form                                                       |
//! |---------------------|-------------------------------------------|--------------------------------------------------------------------|
//! | Non-orthogonality   | `Mesh non-orthogonality Max: 65.3 average: 10.2` (always printed)                                               ||
//! | Skewness            | `Max skewness = 0.53 OK.`                 | `***Max skewness = 5.2, 12 highly skew faces detected which ...`   |
//! | Aspect ratio        | `Max aspect ratio = 4.1 OK.`              | `***High aspect ratio cells found, Max aspect ratio: 1.2e+03, ...` |
//! | Min volume          | `Min volume = 1e-05. Max volume = ...`    | `***Zero or negative cell volume detected.  Minimum negative volume: -1e-05, ...` |
//! | Volume ratio        | `Face volume ratio : minimum: 0.03 average: 0.9` (`-allGeometry` only)                                         ||
//!
//! and the final summary, `Mesh OK.` or `Failed N mesh checks.`.
//!
//! The measured value is kept exactly as `checkMesh` printed it (`value_text`) so the table
//! never rounds it. Pass/fail is decided against OpenFOAM's own `checkMesh` thresholds (the
//! named constants below), not against checkMesh's own `***` markers — e.g. non-orthogonality
//! above 70 degrees is only a `*` warning to checkMesh, but fails this quality gate.
//!
//! Never a silent pass: missing any of the three required rows (non-orthogonality, skewness,
//! aspect ratio), an unreadable value, or a missing summary line is a `QualityParseError`, and
//! the screen shows it as an error — zero parsed checks can never be read as "all passed".
//!
//! MSH-31: the checkMesh report shown after each mesh generation is read here.

/// `primitiveMesh::nonOrthThreshold_` (primitiveMeshCheck.C): faces above 70 degrees are
/// "severely non-orthogonal" and written to the `nonOrthoFaces` set.
pub const NON_ORTHOGONALITY_LIMIT_DEG: f64 = 70.0;
/// `primitiveMesh::skewThreshold_` (primitiveMeshCheck.C): faces above 4 are "highly skew" and
/// written to the `skewFaces` set.
pub const SKEWNESS_LIMIT: f64 = 4.0;
/// MSH-03.2: the `maxBoundarySkewness` ORION writes to `meshQualityControls` (and the OpenFOAM
/// tutorials' `meshQualityDict` uses): snappyHexMesh itself accepts a boundary face up to this
/// skewness, where `checkMesh` flags every face above `SKEWNESS_LIMIT`. The OpenFOAM v2406
/// `motorBike` tutorial's own mesh has 14 such boundary faces (max 8.8) and "fails" plain
/// `checkMesh`, so the gate (`runner::accept_boundary_skewness`) holds a boundary face to this
/// limit and an internal face to `SKEWNESS_LIMIT`.
pub const BOUNDARY_SKEWNESS_LIMIT: f64 = 20.0;
/// The Limit column text of a skewness row that passed under the two limits.
pub const SKEWNESS_SPLIT_LIMIT_TEXT: ui_text::Text =
    ui_text::text!("meshing.quality_parser.skewness_split_limit_text");
/// `primitiveMesh::aspectThreshold_` (primitiveMeshCheck.C): cells above 1000 are written to
/// the `highAspectRatioCells` set.
pub const ASPECT_RATIO_LIMIT: f64 = 1000.0;
/// `polyMesh::checkVolRatio`'s warning ratio (polyMeshCheck.C): faces between cells whose
/// volume ratio is below 0.01 are written to the `lowVolRatioFaces` set.
pub const VOLUME_RATIO_MIN: f64 = 0.01;
/// `primitiveMesh::checkCellVolumes`: any cell volume at or below zero is an error, written to
/// the `zeroVolumeCells` set.
pub const MIN_CELL_VOLUME_EXCLUSIVE: f64 = 0.0;

// not-ui-text: check name saved in the project and matched by name
pub const NON_ORTHOGONALITY: &str = "Non-orthogonality";
// not-ui-text: check name saved in the project and matched by name
pub const SKEWNESS: &str = "Skewness";
// not-ui-text: check name saved in the project and matched by name
pub const ASPECT_RATIO: &str = "Aspect ratio";
// not-ui-text: check name saved in the project and matched by name
pub const VOLUME_RATIO: &str = "Volume ratio";
// not-ui-text: check name saved in the project and matched by name
pub const MIN_VOLUME: &str = "Min volume";
/// MSH-32: incorrectly oriented faces (`primitiveMesh::checkFacePyramids`) — a plain
/// `checkMesh` error, written to the `wrongOrientedFaces` set. Shown as its own gating row
/// (it used to be folded into "Other checkMesh checks").
// not-ui-text: check name saved in the project and matched by name
pub const FACE_PYRAMIDS: &str = "Face pyramids";
/// The row added when `checkMesh` itself reports failed checks but none of the named rows
/// above failed — so a checkMesh failure this table has no dedicated row for is never shown as
/// a fully passing mesh.
// not-ui-text: check name saved in the project and matched by name
pub const OTHER_CHECKMESH_FAILURES: &str = "Other checkMesh checks";

/// Issue #81: the `-allGeometry`-only checks that `checkMesh` counts in "Failed N mesh checks"
/// but plain `checkMesh` never runs (`checkGeometry.C`, the same in v2406 and OpenFOAM 11):
/// face tets, cell determinant, concave cells, and face interpolation weight. They are
/// advisory here. snappyHexMesh's split-hex cells at every refinement-level transition have
/// coplanar subdivided faces that the face-plane concavity test flags, so a good snappy mesh
/// always "fails" concave cells, while plain `checkMesh` reports `Mesh OK.` for the same mesh.
/// The gate passes or fails on what plain `checkMesh` treats as an error, plus the named rows
/// above (which include `-allGeometry`'s volume ratio, with its own limit). Each entry is the
/// start of the `***` line that check prints when it fails.
///
/// The four are still shown, as advisory rows (`QualityCheck::advisory`) with their measured
/// value and threshold (MSH-32, TOR-02-O3QQncJ): they never fail the gate, but a user can see
/// them. Face tets and cell determinant matter most, since they can affect solver stability.
/// Face tets fires both on low-quality and on negative-volume decomposition tets
/// (`polyMeshTetDecomposition::checkFaceTets`, "faces with low quality or negative volume
/// decomposition tets").
pub const ALL_GEOMETRY_ADVISORY_FAILURES: [&str; 4] = [
    // not-ui-text: matched against checkMesh output
    "Error in face tets:",
    // not-ui-text: matched against checkMesh output
    "Cells with small determinant (<",
    // not-ui-text: matched against checkMesh output
    "Concave cells (using face planes) found",
    // not-ui-text: matched against checkMesh output
    "Faces with small interpolation weight (<",
];

/// Advisory row names (issue #81 review), shown after the gating rows in this order.
// not-ui-text: check name saved in the project and matched by name
pub const FACE_TETS: &str = "Face tets";
// not-ui-text: check name saved in the project and matched by name
pub const CELL_DETERMINANT: &str = "Cell determinant";
// not-ui-text: check name saved in the project and matched by name
pub const CONCAVE_CELLS: &str = "Concave cells";
// not-ui-text: check name saved in the project and matched by name
pub const INTERPOLATION_WEIGHT: &str = "Interpolation weight";
/// `primitiveMesh::checkCellDeterminant`'s `warnDet` (printed as "(< 0.001)").
pub const CELL_DETERMINANT_MIN: f64 = 0.001;
/// The `minWeight` checkMesh passes to `checkFaceWeight` (`checkGeometry.C`).
pub const INTERPOLATION_WEIGHT_MIN: f64 = 0.05;

/// The text the Mesh Check table shows in an advisory row's Status column when its value is
/// outside its threshold.
pub const ADVISORY_OUTSIDE_LIMIT: ui_text::Text =
    ui_text::text!("meshing.quality_parser.advisory_outside_limit");
/// The Status text of an advisory row within its threshold.
pub const ADVISORY_WITHIN_LIMIT: ui_text::Text =
    ui_text::text!("meshing.quality_parser.advisory_within_limit");

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct QualityCheck {
    pub name: String,
    /// The measured value, parsed from `value_text`.
    pub value: f64,
    /// The measured value exactly as `checkMesh` printed it — what the table shows.
    #[serde(default)]
    pub value_text: String,
    /// The limit, as shown in the table (e.g. `"max 70"`, `"min 0.01"`, `"> 0"`).
    pub limit: String,
    pub passed: bool,
    /// Cell indices that failed this specific check, read from the set `checkMesh` writes for
    /// it under `constant/polyMesh/sets/` (face sets are mapped to the cells on either side of
    /// each flagged face). Filled in by the runner after parsing; empty when the check passed.
    pub failed_cells: Vec<usize>,
    /// Why `failed_cells` could not be read for a failed check (the set file was missing or
    /// unreadable), shown instead of silently highlighting nothing.
    #[serde(default)]
    pub failed_cells_problem: Option<String>,
    /// TOR-02-JUj2d4X: a failure of this check cannot be overridden — Case Setup stays locked
    /// and "Override…" is not offered until the mesh passes it (the "Named patches" check).
    #[serde(default)]
    pub overridable_blocked: bool,
    /// The failure's problem and next action, shown on the Mesh Workspace — set by
    /// checks ORION computes itself (TOR-02-EioUsOx).
    #[serde(default)]
    pub problem: Option<String>,
    /// Issue #81: `Some(outside_limit)` for an advisory `-allGeometry` row (face tets, cell
    /// determinant, concave cells, interpolation weight). An advisory row never fails the gate
    /// (`passed` is always `true`). `outside_limit` says whether its value is past its
    /// threshold, which the table shows as "Advisory, not a failure". `None` for a gating row.
    #[serde(default)]
    pub advisory: Option<bool>,
}

impl QualityCheck {
    /// The Mesh Check table's Status text for this row.
    pub fn status_text(&self) -> &'static str {
        match (self.advisory, self.passed) {
            (Some(true), _) => ADVISORY_OUTSIDE_LIMIT.get(),
            (Some(false), _) => ADVISORY_WITHIN_LIMIT.get(),
            (None, true) => ui_text::tr!("meshing.quality_parser.pass"),
            (None, false) => ui_text::tr!("meshing.quality_parser.fail"),
        }
    }
}

/// TOR-02-EioUsOx: the row added for patches named on the Geometry Workspace that the mesh
/// does not contain.
// not-ui-text: check name saved in the project and matched by name
pub const NAMED_PATCHES: &str = "Named patches";

/// Which `constant/polyMesh/sets/` set `checkMesh` writes a check's offending entities to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetKind {
    Face,
    Cell,
}

/// The set file a named check's failing entities are written to, or `None` for a row with no
/// set (the "Other checkMesh checks" summary row).
pub fn set_for_check(name: &str) -> Option<(&'static str, SetKind)> {
    match name {
        NON_ORTHOGONALITY => Some(("nonOrthoFaces", SetKind::Face)),
        SKEWNESS => Some(("skewFaces", SetKind::Face)),
        ASPECT_RATIO => Some(("highAspectRatioCells", SetKind::Cell)),
        VOLUME_RATIO => Some(("lowVolRatioFaces", SetKind::Face)),
        MIN_VOLUME => Some(("zeroVolumeCells", SetKind::Cell)),
        FACE_PYRAMIDS => Some(("wrongOrientedFaces", SetKind::Face)),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QualityParseError {
    /// A required row's line never appeared in the output.
    MissingCheck(&'static str),
    /// A recognised line's value could not be read as a finite number.
    UnreadableValue { check: &'static str, line: String },
    /// Neither `Mesh OK.` nor `Failed N mesh checks.` appeared — the output was cut short.
    MissingSummary,
}

impl std::fmt::Display for QualityParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QualityParseError::MissingCheck(name) => {
                write!(
                    f,
                    "{}",
                    ui_text::tr!(
                        "meshing.quality_parser.checkmesh_did_not_report_the_check",
                        name = name
                    )
                )
            }
            QualityParseError::UnreadableValue { check, line } => write!(
                f,
                "{}",
                ui_text::tr!(
                    "meshing.quality_parser.the_value_in_checkmesh_line_is",
                    check = check,
                    line = line.trim()
                )
            ),
            QualityParseError::MissingSummary => write!(
                f,
                "{}",
                ui_text::tr!("meshing.quality_parser.checkmesh_output_ended_before_its_mesh")
            ),
        }
    }
}

enum Limit {
    Max(f64),
    Min(f64),
    GreaterThan(f64),
}

impl Limit {
    fn passes(&self, value: f64) -> bool {
        match *self {
            Limit::Max(l) => value <= l,
            Limit::Min(l) => value >= l,
            Limit::GreaterThan(l) => value > l,
        }
    }

    fn text(&self) -> String {
        match *self {
            Limit::Max(l) => ui_text::tr!("meshing.quality_parser.max", l = l),
            Limit::Min(l) => ui_text::tr!("meshing.quality_parser.min", l = l),
            Limit::GreaterThan(l) => format!("> {l}"),
        }
    }
}

/// Reads the number token that follows `key` in `line` (up to whitespace or a comma, with a
/// sentence-ending `.` stripped). `Some(Err)` when `key` is present but its value isn't a finite
/// number.
fn value_after<'a>(line: &'a str, key: &str) -> Option<Result<(f64, &'a str), ()>> {
    let start = line.find(key)? + key.len();
    let rest = line[start..].trim_start();
    let token_end = rest
        .find(|c: char| c.is_whitespace() || c == ',')
        .unwrap_or(rest.len());
    let token = rest[..token_end]
        .strip_suffix('.')
        .unwrap_or(&rest[..token_end]);
    Some(match token.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok((v, token)),
        _ => Err(()),
    })
}

/// Parses a `checkMesh` log (or the combined mesh-run log ending in one) into Mesh Check rows,
/// in table order: Non-orthogonality, Skewness, Aspect ratio, then Min volume / Volume ratio
/// when reported. `failed_cells` is left empty — the runner fills it from the set files.
pub fn parse_checkmesh_output(text: &str) -> Result<Vec<QualityCheck>, QualityParseError> {
    // (name, key, limit) — the first matching key on a line wins. Several keys per row cover
    // its OK and failing forms.
    let patterns: [(&'static str, &str, Limit); 7] = [
        (
            NON_ORTHOGONALITY,
            // not-ui-text: matched against checkMesh output
            "Mesh non-orthogonality Max:",
            Limit::Max(NON_ORTHOGONALITY_LIMIT_DEG),
        ),
        // not-ui-text: matched against checkMesh output
        (SKEWNESS, "Max skewness =", Limit::Max(SKEWNESS_LIMIT)),
        (
            ASPECT_RATIO,
            // not-ui-text: matched against checkMesh output
            "Max aspect ratio =",
            Limit::Max(ASPECT_RATIO_LIMIT),
        ),
        (
            ASPECT_RATIO,
            // not-ui-text: matched against checkMesh output
            "Max aspect ratio:",
            Limit::Max(ASPECT_RATIO_LIMIT),
        ),
        (
            MIN_VOLUME,
            // not-ui-text: matched against checkMesh output
            "Min volume =",
            Limit::GreaterThan(MIN_CELL_VOLUME_EXCLUSIVE),
        ),
        (
            MIN_VOLUME,
            // not-ui-text: matched against checkMesh output
            "Minimum negative volume:",
            Limit::GreaterThan(MIN_CELL_VOLUME_EXCLUSIVE),
        ),
        (
            VOLUME_RATIO,
            // not-ui-text: matched against checkMesh output
            "Face volume ratio : minimum:",
            Limit::Min(VOLUME_RATIO_MIN),
        ),
    ];

    let mut found: Vec<QualityCheck> = Vec::new();
    let mut summary_failed: Option<u32> = None;
    let mut summary_seen = false;
    let mut advisory_failures: u32 = 0;
    let mut advisory_rows: Vec<QualityCheck> = Vec::new();
    // (name, OK line, key of the measured value, threshold) for the advisory rows. A count row
    // reads 0 from its OK line and the count from its `***` line. A minimum row reads its value
    // from the line printed whether or not the check passed.
    let advisory_patterns: [(&'static str, Option<&str>, &str, Limit); 4] = [
        (
            FACE_TETS,
            // not-ui-text: matched against checkMesh output
            Some("Face tets OK."),
            // not-ui-text: matched against checkMesh output
            "Error in face tets:",
            Limit::Max(0.0),
        ),
        (
            CELL_DETERMINANT,
            None,
            // not-ui-text: matched against checkMesh output
            "Cell determinant (wellposedness) : minimum:",
            Limit::Min(CELL_DETERMINANT_MIN),
        ),
        (
            CONCAVE_CELLS,
            // not-ui-text: matched against checkMesh output
            Some("Concave cell check OK."),
            // not-ui-text: matched against checkMesh output
            "Concave cells (using face planes) found, number of cells:",
            Limit::Max(0.0),
        ),
        (
            INTERPOLATION_WEIGHT,
            None,
            // not-ui-text: matched against checkMesh output
            "Face interpolation weight : minimum:",
            Limit::Min(INTERPOLATION_WEIGHT_MIN),
        ),
    ];

    // Only the last checkMesh run in the text counts (the combined log could, in principle,
    // hold an earlier one).
    let start = text.rfind("Checking geometry...").unwrap_or(0);
    for line in text[start..].lines() {
        let trimmed = line.trim().trim_start_matches('*').trim();
        for (name, ok_line, key, limit) in &advisory_patterns {
            let (value, value_text) = if *ok_line == Some(trimmed) {
                (0.0, "0")
            } else if let Some(parsed) = value_after(trimmed, key) {
                parsed.map_err(|()| QualityParseError::UnreadableValue {
                    check: name,
                    line: line.to_string(),
                })?
            } else {
                continue;
            };
            advisory_rows.retain(|c| c.name != *name);
            advisory_rows.push(QualityCheck {
                name: name.to_string(),
                value,
                value_text: value_text.to_string(),
                limit: limit.text(),
                passed: true,
                advisory: Some(!limit.passes(value)),
                ..QualityCheck::default()
            });
            break;
        }
        if line.trim_start().starts_with("***")
            && ALL_GEOMETRY_ADVISORY_FAILURES
                .iter()
                .any(|prefix| trimmed.starts_with(prefix))
        {
            advisory_failures += 1;
            continue;
        }
        if trimmed == "Mesh OK." {
            summary_seen = true;
            summary_failed = Some(0);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Failed ") {
            if let Some(n) = rest
                .strip_suffix(" mesh checks.")
                .or_else(|| rest.strip_suffix(" mesh check."))
            {
                if let Ok(n) = n.trim().parse::<u32>() {
                    summary_seen = true;
                    summary_failed = Some(n);
                    continue;
                }
            }
        }
        // MSH-32: face pyramids — 0 from its OK line, else the count of wrongly oriented faces.
        let pyramids = if trimmed == "Face pyramids OK." {
            Some(Ok((0.0, "0")))
        } else {
            // not-ui-text: matched against checkMesh output
            value_after(trimmed, "Error in face pyramids:")
        };
        if let Some(parsed) = pyramids {
            let (value, value_text) = parsed.map_err(|()| QualityParseError::UnreadableValue {
                check: FACE_PYRAMIDS,
                line: line.to_string(),
            })?;
            let limit = Limit::Max(0.0);
            found.retain(|c| c.name != FACE_PYRAMIDS);
            found.push(QualityCheck {
                name: FACE_PYRAMIDS.to_string(),
                value,
                value_text: value_text.to_string(),
                limit: limit.text(),
                passed: limit.passes(value),
                ..QualityCheck::default()
            });
            continue;
        }
        for (name, key, limit) in &patterns {
            let Some(parsed) = value_after(trimmed, key) else {
                continue;
            };
            let (value, value_text) = parsed.map_err(|()| QualityParseError::UnreadableValue {
                check: name,
                line: line.to_string(),
            })?;
            found.retain(|c| c.name != *name);
            found.push(QualityCheck {
                name: name.to_string(),
                value,
                value_text: value_text.to_string(),
                limit: limit.text(),
                passed: limit.passes(value),
                failed_cells: Vec::new(),
                failed_cells_problem: None,
                overridable_blocked: false,
                problem: None,
                advisory: None,
            });
            break;
        }
    }

    let order = [
        NON_ORTHOGONALITY,
        SKEWNESS,
        ASPECT_RATIO,
        MIN_VOLUME,
        VOLUME_RATIO,
        FACE_PYRAMIDS,
    ];
    for required in [NON_ORTHOGONALITY, SKEWNESS, ASPECT_RATIO] {
        if !found.iter().any(|c| c.name == required) {
            return Err(QualityParseError::MissingCheck(required));
        }
    }
    if !summary_seen {
        return Err(QualityParseError::MissingSummary);
    }
    found.sort_by_key(|c| order.iter().position(|n| *n == c.name));

    // Issue #81: checkMesh's own count, less the advisory `-allGeometry` failures.
    let failed_count = summary_failed
        .unwrap_or(0)
        .saturating_sub(advisory_failures);
    if failed_count > 0 && found.iter().all(|c| c.passed) {
        found.push(QualityCheck {
            name: OTHER_CHECKMESH_FAILURES.to_string(),
            value: failed_count as f64,
            value_text: ui_text::tr!("meshing.quality_parser.failed", failed_count = failed_count),
            limit: ui_text::tr!("meshing.quality_parser.n_0_failed").to_string(),
            passed: false,
            failed_cells: Vec::new(),
            failed_cells_problem: None,
            overridable_blocked: false,
            problem: None,
            advisory: None,
        });
    }
    // Issue #81 review: the advisory rows follow the gating rows, in a fixed order.
    let advisory_order = [
        FACE_TETS,
        CELL_DETERMINANT,
        CONCAVE_CELLS,
        INTERPOLATION_WEIGHT,
    ];
    advisory_rows.sort_by_key(|c| advisory_order.iter().position(|n| *n == c.name));
    found.extend(advisory_rows);
    Ok(found)
}

/// Reads an OpenFOAM ascii label list (see `post_processing::foam_files::parse_label_list`, where
/// it lives so Post-Processing reads the same layouts).
pub use post_processing::foam_files::parse_label_list;

#[cfg(test)]
mod tests {
    use super::*;
    use stub_backend::fixtures::{
        CHECKMESH_ALLGEOMETRY_SHEARED_V2406, CHECKMESH_ALLGEOMETRY_SNAPPY_OF11,
        CHECKMESH_ALLGEOMETRY_SNAPPY_V2406, CHECKMESH_FAIL_3, CHECKMESH_PASS,
    };

    /// TOR-02-O3QQncJ: the real-format failing golden fixture produces one row per check with
    /// the exact value checkMesh printed and OpenFOAM's own limit, and each value above its limit
    /// is marked failed.
    #[test]
    fn test_parse_real_checkmesh_failing_output() {
        let checks = parse_checkmesh_output(CHECKMESH_FAIL_3).unwrap();
        let rows: Vec<(&str, &str, &str, bool)> = checks
            .iter()
            .filter(|c| c.advisory.is_none())
            .map(|c| {
                (
                    c.name.as_str(),
                    c.value_text.as_str(),
                    c.limit.as_str(),
                    c.passed,
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                ("Non-orthogonality", "82.4", "max 70", false),
                ("Skewness", "5.1", "max 4", false),
                ("Aspect ratio", "1.2e+03", "max 1000", false),
                ("Min volume", "1", "> 0", true),
                ("Volume ratio", "0.03", "min 0.01", true),
                ("Face pyramids", "0", "max 0", true),
            ]
        );
        assert_eq!(checks[2].value, 1200.0);
    }

    /// TOR-02-O3QQncJ: the passing golden fixture parses to all-pass rows with exact values.
    #[test]
    fn test_parse_real_checkmesh_passing_output() {
        let checks = parse_checkmesh_output(CHECKMESH_PASS).unwrap();
        // 6 gating rows (MSH-32: face pyramids), then the 4 advisory ones (issue #81).
        assert_eq!(checks.len(), 10);
        assert_eq!(checks.iter().filter(|c| c.advisory.is_some()).count(), 4);
        assert!(checks.iter().all(|c| c.passed));
        assert_eq!(checks[1].value_text, "1.2e-16");
    }

    /// Negative cell volumes are read from checkMesh's own error line and fail the Min volume
    /// row.
    #[test]
    fn test_negative_volume_line_fails_min_volume() {
        let text = "Checking geometry...\n    Mesh non-orthogonality Max: 10 average: 2\n    Max skewness = 0.5 OK.\n    Max aspect ratio = 3 OK.\n ***Zero or negative cell volume detected.  Minimum negative volume: -1e-05, Number of negative volume cells: 3\n  <<Writing 3 zero volume cells to set zeroVolumeCells\n\nFailed 1 mesh checks.\n";
        let checks = parse_checkmesh_output(text).unwrap();
        let min_volume = checks.iter().find(|c| c.name == MIN_VOLUME).unwrap();
        assert_eq!(min_volume.value_text, "-1e-05");
        assert!(!min_volume.passed);
    }

    /// H1: zero parsed checks is an error, never an all-pass empty table.
    #[test]
    fn test_empty_or_unrelated_output_is_an_error_not_a_pass() {
        assert_eq!(
            parse_checkmesh_output(""),
            Err(QualityParseError::MissingCheck(NON_ORTHOGONALITY))
        );
        assert!(parse_checkmesh_output("blockMesh finished\nEnd\n").is_err());
    }

    /// H1: an unreadable value is an error naming the check, not a silent pass.
    #[test]
    fn test_unreadable_value_is_an_error() {
        let text = CHECKMESH_PASS.replace("Max skewness = 1.2e-16 OK.", "Max skewness = nan OK.");
        assert_eq!(
            parse_checkmesh_output(&text),
            Err(QualityParseError::UnreadableValue {
                check: SKEWNESS,
                line: "    Max skewness = nan OK.".to_string()
            })
        );
    }

    /// H1: output cut short before checkMesh's summary is an error.
    #[test]
    fn test_missing_summary_is_an_error() {
        let text = CHECKMESH_PASS.replace("Mesh OK.", "");
        assert_eq!(
            parse_checkmesh_output(&text),
            Err(QualityParseError::MissingSummary)
        );
    }

    /// A checkMesh failure with no dedicated row still fails the table.
    #[test]
    fn test_checkmesh_failure_without_named_row_adds_failing_row() {
        let text = CHECKMESH_PASS.replace("Mesh OK.", "Failed 1 mesh checks.");
        let checks = parse_checkmesh_output(&text).unwrap();
        // The last gating row (advisory rows follow it).
        let last = checks.iter().rfind(|c| c.advisory.is_none()).unwrap();
        assert_eq!(last.name, OTHER_CHECKMESH_FAILURES);
        assert!(!last.passed);
    }

    /// Issue #81: a real snappyHexMesh mesh whose only checkMesh failure is an `-allGeometry`
    /// advisory check (concave cells at refinement transitions), on v2406 and OpenFOAM 11,
    /// passes the gate: every named row passes and no "Other checkMesh checks" row is added.
    #[test]
    fn test_issue_81_allgeometry_advisory_failures_do_not_fail_the_gate() {
        for (label, text) in [
            ("v2406", CHECKMESH_ALLGEOMETRY_SNAPPY_V2406),
            ("of11", CHECKMESH_ALLGEOMETRY_SNAPPY_OF11),
        ] {
            assert!(text.contains("***Concave cells (using face planes) found"));
            assert!(text.contains("Failed 1 mesh checks."));
            let checks = parse_checkmesh_output(text).unwrap();
            assert!(checks.iter().all(|c| c.passed), "{label}: {checks:?}");
            assert!(
                !checks.iter().any(|c| c.name == OTHER_CHECKMESH_FAILURES),
                "{label}: {checks:?}"
            );
        }
    }

    /// Issue #81 review (MSH-32, TOR-02-O3QQncJ): the four advisory checks are listed after
    /// the gating rows with their measured value and threshold, never gating: real v2406 and
    /// OF11 snappy output shows concave cells (237 / 243) outside its threshold and the other
    /// three within theirs.
    #[test]
    fn test_issue_81_advisory_rows_are_listed_with_value_and_threshold() {
        for (text, concave) in [
            (CHECKMESH_ALLGEOMETRY_SNAPPY_V2406, "237"),
            (CHECKMESH_ALLGEOMETRY_SNAPPY_OF11, "243"),
        ] {
            let checks = parse_checkmesh_output(text).unwrap();
            let advisory: Vec<(&str, &str, &str, Option<bool>, bool)> = checks
                .iter()
                .filter(|c| c.advisory.is_some())
                .map(|c| {
                    (
                        c.name.as_str(),
                        c.value_text.as_str(),
                        c.limit.as_str(),
                        c.advisory,
                        c.passed,
                    )
                })
                .collect();
            assert_eq!(advisory.len(), 4, "{advisory:?}");
            assert_eq!(
                advisory.iter().map(|r| r.0).collect::<Vec<_>>(),
                [
                    FACE_TETS,
                    CELL_DETERMINANT,
                    CONCAVE_CELLS,
                    INTERPOLATION_WEIGHT
                ]
            );
            assert_eq!(advisory[0], (FACE_TETS, "0", "max 0", Some(false), true));
            assert_eq!(advisory[1].2, "min 0.001");
            assert_eq!(advisory[1].3, Some(false));
            assert_eq!(
                advisory[2],
                (CONCAVE_CELLS, concave, "max 0", Some(true), true)
            );
            assert_eq!(advisory[3].2, "min 0.05");
            assert_eq!(advisory[3].3, Some(false));
            assert_eq!(checks[8].status_text(), ADVISORY_OUTSIDE_LIMIT);
            assert_eq!(checks[6].status_text(), ADVISORY_WITHIN_LIMIT);
            // The gating rows (MSH-32: with face pyramids) come first and are unchanged.
            assert!(checks[..6].iter().all(|c| c.advisory.is_none()));
        }
    }

    /// Issue #81 review: a real bad mesh (v2406's checkMesh -allGeometry of a sheared hex
    /// block) still fails the gate on its named rows, and its advisory determinant row (minimum
    /// 0) is shown outside its threshold but does not decide the verdict.
    #[test]
    fn test_issue_81_real_sheared_mesh_still_fails_the_gate() {
        let checks = parse_checkmesh_output(CHECKMESH_ALLGEOMETRY_SHEARED_V2406).unwrap();
        let row = |name: &str| checks.iter().find(|c| c.name == name).unwrap();
        assert!(!row(NON_ORTHOGONALITY).passed);
        assert_eq!(row(NON_ORTHOGONALITY).value_text, "80.5377");
        assert!(!row(SKEWNESS).passed);
        assert_eq!(row(SKEWNESS).value_text, "6");
        let det = row(CELL_DETERMINANT);
        assert_eq!((det.value_text.as_str(), det.advisory), ("0", Some(true)));
        assert!(det.passed);
        assert!(!checks.iter().any(|c| c.name == OTHER_CHECKMESH_FAILURES));
        assert!(checks.iter().any(|c| !c.passed), "the gate fails");
    }

    /// Issue #81: a failure plain `checkMesh` also counts still fails the gate next to an
    /// advisory one — here face pyramids (the real `***Error in face pyramids` line) added to
    /// the real snappy output, so checkMesh reports 2 failed checks and 1 of them counts.
    #[test]
    fn test_issue_81_plain_check_failure_still_fails_next_to_an_advisory_one() {
        for text in [
            CHECKMESH_ALLGEOMETRY_SNAPPY_V2406,
            CHECKMESH_ALLGEOMETRY_SNAPPY_OF11,
        ] {
            let text = text
                .replace(
                    "    Face pyramids OK.",
                    " ***Error in face pyramids: 4 faces are incorrectly oriented.\n  <<Writing 4 faces with incorrect orientation to set wrongOrientedFaces",
                )
                .replace("Failed 1 mesh checks.", "Failed 2 mesh checks.");
            let checks = parse_checkmesh_output(&text).unwrap();
            // MSH-32: the face pyramids failure has its own row, with checkMesh's count.
            let pyramids = checks
                .iter()
                .find(|c| c.name == FACE_PYRAMIDS)
                .expect("a Face pyramids row");
            assert!(!pyramids.passed);
            assert_eq!(pyramids.value_text, "4");
            assert!(!checks.iter().any(|c| c.name == OTHER_CHECKMESH_FAILURES));
        }
    }

    /// MSH-32: face pyramids is a row of its own, read exactly as checkMesh prints it: 0 from
    /// "Face pyramids OK." (both versions), and its failure set is `wrongOrientedFaces`.
    #[test]
    fn test_msh_32_face_pyramids_row() {
        for text in [
            CHECKMESH_ALLGEOMETRY_SNAPPY_V2406,
            CHECKMESH_ALLGEOMETRY_SNAPPY_OF11,
        ] {
            let checks = parse_checkmesh_output(text).unwrap();
            let row = checks.iter().find(|c| c.name == FACE_PYRAMIDS).unwrap();
            assert!(row.passed);
            assert_eq!(row.value_text, "0");
            assert_eq!(row.advisory, None);
        }
        assert_eq!(
            set_for_check(FACE_PYRAMIDS),
            Some(("wrongOrientedFaces", SetKind::Face))
        );
    }

    /// Issue #81: each of the four `-allGeometry`-only checks checkMesh counts (face tets, cell
    /// determinant, concave cells, interpolation weight) is advisory, with the line text both
    /// versions print (`polyMeshTetDecomposition.C`, `primitiveMeshCheck.C`,
    /// `polyMeshCheck.C`); four of them with "Failed 4 mesh checks." pass the gate.
    #[test]
    fn test_issue_81_every_allgeometry_advisory_line_is_recognised() {
        let text = CHECKMESH_ALLGEOMETRY_SNAPPY_V2406
            .replace(
                "    Face tets OK.",
                " ***Error in face tets: 12 faces with low quality or negative volume decomposition tets.",
            )
            .replace(
                "    Cell determinant check OK.",
                " ***Cells with small determinant (< 0.001) found, number of cells: 8",
            )
            .replace(
                "    Face interpolation weight check OK.",
                " ***Faces with small interpolation weight (< 0.05) found, number of faces: 3",
            )
            .replace("Failed 1 mesh checks.", "Failed 4 mesh checks.");
        let checks = parse_checkmesh_output(&text).unwrap();
        assert!(checks.iter().all(|c| c.passed), "{checks:?}");
    }

    #[test]
    fn test_parse_label_list_both_layouts() {
        let multi = "FoamFile\n{\n    class faceSet;\n}\n// comment\n3\n(\n4\n7\n9\n)\n";
        assert_eq!(parse_label_list(multi).unwrap(), vec![4, 7, 9]);
        let inline = "/* banner */\nFoamFile\n{\n    class labelList;\n}\n2(1 5)\n";
        assert_eq!(parse_label_list(inline).unwrap(), vec![1, 5]);
        assert!(parse_label_list("FoamFile\n{\n}\n3\n(\n1\n2\n)\n").is_err());
        assert!(parse_label_list("FoamFile\n{\n}\n3\n(\n1\n2\n").is_err());
    }
}
