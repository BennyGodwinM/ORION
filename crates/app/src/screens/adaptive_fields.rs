//! MSH-16: the Mesh Workspace's adaptive refinement fields as typed, and their parse into
//! `meshing::adaptive::AdaptiveRefinement`.

use meshing::adaptive::AdaptiveRefinement;

pub const ADAPTIVE_HEADING: &str = "Adaptive refinement";
pub const ADAPTIVE_SWITCH_LABEL: &str = "Refine the mesh while the solver runs";
pub const UNREFINE_LABEL: &str = "Unrefine where the field is smooth";

/// The captions, in field order (`AdaptiveFields::parse` reports a problem by index). The last
/// one is the unrefine level, used only while the unrefine option is on.
pub const FIELD_LABELS: [&str; 8] = [
    "Refinement field",
    "Lower refine level",
    "Upper refine level",
    "Refine interval (steps)",
    "Maximum cell count",
    "Buffer layers",
    "Most refinement levels",
    "Unrefine below",
];

#[derive(Clone, Debug, PartialEq)]
pub struct AdaptiveFields {
    pub enabled: bool,
    /// In `FIELD_LABELS` order.
    pub text: [String; 8],
    pub unrefine: bool,
}

impl Default for AdaptiveFields {
    fn default() -> Self {
        Self::from_settings(&AdaptiveRefinement::default(), false)
    }
}

impl AdaptiveFields {
    pub fn from_settings(a: &AdaptiveRefinement, enabled: bool) -> Self {
        let n = |v: f64| format!("{v}");
        AdaptiveFields {
            enabled,
            text: [
                a.field.clone(),
                n(a.lower),
                n(a.upper),
                a.refine_interval.to_string(),
                a.max_cells.to_string(),
                a.buffer_layers.to_string(),
                a.max_levels.to_string(),
                n(a.unrefine_below.unwrap_or(0.0)),
            ],
            unrefine: a.unrefine_below.is_some(),
        }
    }

    /// The settings the fields describe (`None`: the switch is off), or the index of the first
    /// bad field and what to fix. `fluxes` are kept as they are (not typed here).
    pub fn parse(
        &self,
        fluxes: &[(String, String)],
    ) -> Result<Option<AdaptiveRefinement>, (usize, String)> {
        if !self.enabled {
            return Ok(None);
        }
        fn whole<T: std::str::FromStr>(text: &str, i: usize) -> Result<T, (usize, String)> {
            text.trim().parse::<T>().map_err(|_| {
                (
                    i,
                    format!(
                        "Enter {} as a whole number, such as 2.",
                        FIELD_LABELS[i].to_lowercase()
                    ),
                )
            })
        }
        let num = |i: usize| -> Result<f64, (usize, String)> {
            self.text[i]
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    (
                        i,
                        format!(
                            "Enter {} as a number, such as 0.5.",
                            FIELD_LABELS[i].to_lowercase()
                        ),
                    )
                })
        };
        let settings = AdaptiveRefinement {
            field: self.text[0].trim().to_string(),
            lower: num(1)?,
            upper: num(2)?,
            refine_interval: whole(&self.text[3], 3)?,
            max_cells: whole(&self.text[4], 4)?,
            buffer_layers: whole(&self.text[5], 5)?,
            max_levels: whole(&self.text[6], 6)?,
            unrefine_below: if self.unrefine { Some(num(7)?) } else { None },
            fluxes: fluxes.to_vec(),
        };
        settings.validate().map_err(|e| {
            let index = if e.contains("refinement field") {
                0
            } else if e.contains("refine level") {
                1
            } else if e.contains("refine interval") {
                3
            } else if e.contains("cell count") {
                4
            } else if e.contains("buffer") {
                5
            } else if e.contains("levels") {
                6
            } else if e.contains("unrefine") {
                7
            } else {
                0
            };
            (index, e)
        })?;
        Ok(Some(settings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flux() -> Vec<(String, String)> {
        vec![("phi".into(), "none".into())]
    }

    #[test]
    fn test_msh_16_fields_parse_to_settings_and_back() {
        let mut f = AdaptiveFields {
            enabled: true,
            ..Default::default()
        };
        f.text[4] = "50000".into();
        f.unrefine = true;
        f.text[7] = "0.01".into();
        let a = f.parse(&flux()).unwrap().unwrap();
        assert_eq!(a.max_cells, 50_000);
        assert_eq!(a.unrefine_below, Some(0.01));
        assert_eq!(AdaptiveFields::from_settings(&a, true), f);
        f.enabled = false;
        assert_eq!(f.parse(&flux()), Ok(None));
    }

    #[test]
    fn test_msh_16_a_bad_field_is_named_with_its_index() {
        let on = AdaptiveFields {
            enabled: true,
            ..Default::default()
        };
        for (i, bad) in [(1, "x"), (3, "0"), (4, "many"), (5, "0"), (6, "9")] {
            let mut f = on.clone();
            f.text[i] = bad.into();
            let (index, message) = f.parse(&flux()).unwrap_err();
            assert_eq!(index, i, "{message}");
        }
        let mut f = on.clone();
        f.text[1] = "2".into();
        f.text[2] = "1".into();
        assert_eq!(f.parse(&flux()).unwrap_err().0, 1);
    }
}
