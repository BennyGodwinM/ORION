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
pub const FROM_SETUP_TAG: &str = "from setup";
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
                FROM_SETUP_TAG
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
            "Steady flow: the solution is a time-independent state; unsteady effects such as \
             vortex shedding or buffet are not resolved."
                .to_string(),
        ),
        Some(false) => texts.push(
            "Transient flow: results depend on the time step and on averaging only after the \
             start-up transient."
                .to_string(),
        ),
        None => {}
    }
    match facts.compressible {
        Some(false) => texts.push(
            "Incompressible flow: density is constant; valid where the Mach number stays below \
             about 0.3."
                .to_string(),
        ),
        Some(true) => texts.push("Compressible flow: air is treated as a perfect gas.".to_string()),
        None => {}
    }
    if facts.compressible == Some(false) {
        texts.push(
            "Isothermal: no energy equation is solved; heat transfer and temperature effects \
             are not modelled."
                .to_string(),
        );
    }
    if let Some(nu) = &facts.kinematic_viscosity {
        texts.push(format!(
            "Newtonian fluid with a constant kinematic viscosity of {nu} m^2/s."
        ));
    }
    if let Some(model) = &facts.turbulence_model {
        texts.push(format!(
            "RANS turbulence model {model}: turbulence is modelled, not resolved; separated and \
             strongly curved flows carry model error."
        ));
    }
    match facts.wall_functions {
        Some(true) => texts.push(
            "Wall functions: the near-wall flow follows the log law; the first cell must sit at \
             y+ of about 30 or more, and separation from smooth surfaces is less reliable."
                .to_string(),
        ),
        Some(false) => texts.push(
            "Resolved wall: the first cell must sit at y+ of about 1 on every wall.".to_string(),
        ),
        None => {}
    }
    if !facts.symmetry_patches.is_empty() {
        let n = facts.symmetry_patches.len();
        texts.push(format!(
            "Symmetry {} {}: the flow is taken as mirror-symmetric there, so sideslip and \
             asymmetric effects across {} are not captured.",
            plural(n, "plane", "planes"),
            names(&facts.symmetry_patches),
            plural(n, "it", "them"),
        ));
    }
    if !facts.empty_patches.is_empty() {
        texts.push(format!(
            "Two-dimensional: {} {} empty, so the flow has no variation normal to {}.",
            names(&facts.empty_patches),
            plural(facts.empty_patches.len(), "is", "are"),
            plural(facts.empty_patches.len(), "it", "them"),
        ));
    }
    if !facts.wedge_patches.is_empty() {
        texts.push(format!(
            "Axisymmetric: {} {} wedge patches, so the flow has no swirl or circumferential \
             variation.",
            names(&facts.wedge_patches),
            plural(facts.wedge_patches.len(), "is a", "are"),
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
pub const REGISTER_HEADING: &str = "Assumptions and limitations";

/// The register as report lines: the heading, then one line per entry (or a line saying there
/// are none).
pub fn report_lines(entries: &[Assumption]) -> Vec<String> {
    let mut lines = vec![format!("{REGISTER_HEADING}:")];
    if entries.is_empty() {
        lines.push("- None recorded: finish Case Setup, or add an entry.".to_string());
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
