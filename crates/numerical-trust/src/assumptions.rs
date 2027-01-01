//! MIL-05: the register of a run's assumptions and limitations. Most of them follow from the
//! setup (steady or transient, incompressible or compressible, the turbulence model, the wall
//! treatment, symmetry planes, a two-dimensional mesh), so they are written from it with no user
//! input; the user adds the rest. The register goes into the credibility record and, through
//! "Attach to Report", into the exported report.

/// What the setup says, gathered by the application from Case Setup and the mesh's patches.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetupFacts {
    /// `Some(true)` steady, `Some(false)` transient, `None` not set up yet.
    pub steady: Option<bool>,
    /// `Some(false)` incompressible (constant density), `Some(true)` compressible.
    pub compressible: Option<bool>,
    /// The RANS model's display name (`k-omega SST`), when one is chosen.
    pub turbulence_model: Option<String>,
    /// `Some(true)` wall functions, `Some(false)` the wall is resolved.
    pub wall_functions: Option<bool>,
    /// Patches of type `symmetry` or `symmetryPlane`.
    pub symmetry_patches: Vec<String>,
    /// Patches of type `empty` (a two-dimensional case).
    pub empty_patches: Vec<String>,
    /// Patches of type `wedge` (an axisymmetric case).
    pub wedge_patches: Vec<String>,
    /// The constant kinematic viscosity as typed (m^2/s), when set.
    pub kinematic_viscosity: Option<String>,
}

/// One entry of the register.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assumption {
    pub text: String,
    /// `true` for an entry the user added; `false` for one written from the setup.
    pub added_by_user: bool,
}

/// How an entry is tagged on screen and in the report.
pub const FROM_SETUP_TAG: ui_text::Text =
    ui_text::text!("numerical_trust.assumptions.from_setup_tag");
pub const ADDED_TAG: &str = "added";

impl Assumption {
    /// "- <text> (from setup)" — the report line.
    pub fn line(&self) -> String {
        format!(
            "- {} ({})",
            self.text,
            if self.added_by_user {
                ADDED_TAG
            } else {
                FROM_SETUP_TAG.get()
            }
        )
    }
}

fn names(patches: &[String]) -> String {
    patches
        .iter()
        .map(|p| format!("'{p}'"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        one.to_string()
    } else {
        many.to_string()
    }
}

/// MIL-05: the entries that follow from `facts`, in a fixed order.
pub fn from_setup(facts: &SetupFacts) -> Vec<Assumption> {
    let mut texts = Vec::new();
    match facts.steady {
        Some(true) => texts.push(
            ui_text::tr!("numerical_trust.assumptions.steady_flow_the_solution_is_a").to_string(),
        ),
        Some(false) => texts.push(
            ui_text::tr!("numerical_trust.assumptions.transient_flow_results_depend_on_the")
                .to_string(),
        ),
        None => {}
    }
    match facts.compressible {
        Some(false) => texts.push(
            ui_text::tr!("numerical_trust.assumptions.incompressible_flow_density_is_constant")
                .to_string(),
        ),
        Some(true) => texts.push(
            ui_text::tr!("numerical_trust.assumptions.compressible_flow_air_is_treated_as")
                .to_string(),
        ),
        None => {}
    }
    if facts.compressible == Some(false) {
        texts.push(
            ui_text::tr!("numerical_trust.assumptions.isothermal_no_energy_equation_is_solved")
                .to_string(),
        );
    }
    if let Some(nu) = &facts.kinematic_viscosity {
        texts.push(ui_text::tr!(
            "numerical_trust.assumptions.newtonian_fluid_with_a_constant_kinematic",
            nu = nu
        ));
    }
    if let Some(model) = &facts.turbulence_model {
        texts.push(ui_text::tr!(
            "numerical_trust.assumptions.rans_turbulence_model_turbulence_is",
            model = model
        ));
    }
    match facts.wall_functions {
        Some(true) => texts.push(
            ui_text::tr!("numerical_trust.assumptions.wall_functions_the_near_wall_flow")
                .to_string(),
        ),
        Some(false) => texts.push(
            ui_text::tr!("numerical_trust.assumptions.resolved_wall_the_first_cell_must")
                .to_string(),
        ),
        None => {}
    }
    if !facts.symmetry_patches.is_empty() {
        let n = facts.symmetry_patches.len();
        texts.push(ui_text::tr!(
            "numerical_trust.assumptions.symmetry_the_flow_is_taken_as",
            n = plural(n, "plane", "planes"),
            symmetry_patches = names(&facts.symmetry_patches),
            n2 = plural(n, "it", "them")
        ));
    }
    if !facts.empty_patches.is_empty() {
        texts.push(ui_text::tr!(
            "numerical_trust.assumptions.two_dimensional_empty_so_the_flow",
            empty_patches = names(&facts.empty_patches),
            empty_patches2 = plural(facts.empty_patches.len(), "is", "are"),
            empty_patches3 = plural(facts.empty_patches.len(), "it", "them")
        ));
    }
    if !facts.wedge_patches.is_empty() {
        texts.push(ui_text::tr!(
            "numerical_trust.assumptions.axisymmetric_wedge_patches_so_the_flow",
            wedge_patches = names(&facts.wedge_patches),
            tr = plural(
                facts.wedge_patches.len(),
                ui_text::tr!("numerical_trust.assumptions.is_a"),
                "are"
            )
        ));
    }
    texts
        .into_iter()
        .map(|text| Assumption {
            text,
            added_by_user: false,
        })
        .collect()
}

/// MIL-05: the whole register — the entries from the setup, then the user's own.
pub fn register(facts: &SetupFacts, user_entries: &[String]) -> Vec<Assumption> {
    let mut all = from_setup(facts);
    all.extend(user_entries.iter().map(|text| Assumption {
        text: text.clone(),
        added_by_user: true,
    }));
    all
}

/// The heading of the register in the credibility record and the report.
pub const REGISTER_HEADING: ui_text::Text =
    ui_text::text!("numerical_trust.assumptions.register_heading");

/// The register as report lines: the heading, then one line per entry (or a line saying there
/// are none).
pub fn report_lines(entries: &[Assumption]) -> Vec<String> {
    let mut lines = vec![format!("{REGISTER_HEADING}:")];
    if entries.is_empty() {
        lines.push(
            ui_text::tr!("numerical_trust.assumptions.none_recorded_finish_case_setup_or")
                .to_string(),
        );
    } else {
        lines.extend(entries.iter().map(Assumption::line));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MIL-05 acceptance: a steady incompressible RANS run with a symmetry plane lists at least
    /// those three assumptions with no user input.
    #[test]
    fn test_mil_05_steady_incompressible_rans_with_symmetry_lists_all_three() {
        let facts = SetupFacts {
            steady: Some(true),
            compressible: Some(false),
            turbulence_model: Some("k-omega SST".to_string()),
            wall_functions: Some(true),
            symmetry_patches: vec!["symmetryPlane".to_string()],
            ..Default::default()
        };
        let entries = register(&facts, &[]);
        let texts: Vec<&str> = entries.iter().map(|a| a.text.as_str()).collect();
        assert!(
            texts.iter().any(|t| t.starts_with("Steady flow")),
            "{texts:?}"
        );
        assert!(texts.iter().any(|t| t.starts_with("Incompressible flow")));
        assert!(texts
            .iter()
            .any(|t| t.starts_with("RANS turbulence model k-omega SST")));
        assert!(texts
            .iter()
            .any(|t| t.starts_with("Symmetry plane 'symmetryPlane'")));
        assert!(entries.iter().all(|a| !a.added_by_user));
    }

    #[test]
    fn test_mil_05_a_user_entry_follows_the_setup_entries_and_is_tagged() {
        let facts = SetupFacts {
            steady: Some(true),
            ..Default::default()
        };
        let entries = register(&facts, &["Landing gear omitted.".to_string()]);
        assert_eq!(entries.len(), 2);
        let lines = report_lines(&entries);
        assert_eq!(lines[0], "Assumptions and limitations:");
        assert!(lines[1].ends_with("(from setup)"));
        assert_eq!(lines[2], "- Landing gear omitted. (added)");
    }

    #[test]
    fn test_mil_05_two_dimensional_and_two_symmetry_planes_read_in_the_plural() {
        let facts = SetupFacts {
            symmetry_patches: vec!["left".to_string(), "right".to_string()],
            empty_patches: vec!["frontAndBack".to_string()],
            ..Default::default()
        };
        let texts: Vec<String> = from_setup(&facts).into_iter().map(|a| a.text).collect();
        assert!(
            texts[0].starts_with("Symmetry planes 'left', 'right':"),
            "{texts:?}"
        );
        assert!(texts[1].starts_with("Two-dimensional: 'frontAndBack' is empty"));
    }

    #[test]
    fn test_mil_05_nothing_set_up_says_so() {
        assert_eq!(
            report_lines(&register(&SetupFacts::default(), &[])),
            vec![
                "Assumptions and limitations:".to_string(),
                "- None recorded: finish Case Setup, or add an entry.".to_string()
            ]
        );
    }
}
