//! MSH-30: the refinement preset for rotor blades. Patches are recognised by name: a patch whose
//! name holds a rotating-machinery word (blade, rotor, propeller, fan, impeller, turbine) is a
//! blade surface and gets [`BLADE_LEVELS`]; one that also holds "tip" is a tip and gets the finer
//! [`TIP_LEVELS`], because the tip vortex and the thin tip section need the smallest cells. The
//! levels are snappyHexMesh surface levels (`level (min max)` in `refinementSurfaces`), counted
//! from the base cell size.

/// The surface levels of a blade surface.
pub const BLADE_LEVELS: (u32, u32) = (4, 5);
/// The surface levels of a blade tip.
pub const TIP_LEVELS: (u32, u32) = (5, 6);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BladeSurface {
    Blade,
    Tip,
}

const MACHINERY_WORDS: [&str; 6] = ["blade", "rotor", "propeller", "fan", "impeller", "turbine"];

/// What the patch called `name` is for the preset, if it is a blade surface.
pub fn classify(name: &str) -> Option<BladeSurface> {
    let lower = name.to_lowercase();
    if !MACHINERY_WORDS.iter().any(|w| lower.contains(w)) {
        return None;
    }
    Some(if lower.contains("tip") {
        BladeSurface::Tip
    } else {
        BladeSurface::Blade
    })
}

impl BladeSurface {
    pub fn levels(self) -> (u32, u32) {
        match self {
            BladeSurface::Blade => BLADE_LEVELS,
            BladeSurface::Tip => TIP_LEVELS,
        }
    }
}

/// The preset's surface levels for the patch called `name`, or `None` when it is not a blade.
pub fn levels_for(name: &str) -> Option<(u32, u32)> {
    classify(name).map(BladeSurface::levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_msh_30_blades_and_tips_are_told_apart_by_name() {
        assert_eq!(classify("blade1"), Some(BladeSurface::Blade));
        assert_eq!(classify("Rotor_Blade_tip"), Some(BladeSurface::Tip));
        assert_eq!(classify("propellerTip"), Some(BladeSurface::Tip));
        assert_eq!(classify("hub"), None);
        // A tip of something that is not a rotor is not a blade tip.
        assert_eq!(classify("wingtip"), None);
        assert_eq!(levels_for("blade2"), Some(BLADE_LEVELS));
        assert_eq!(levels_for("fan_tip"), Some(TIP_LEVELS));
        assert!(TIP_LEVELS.0 > BLADE_LEVELS.0 && TIP_LEVELS.1 > BLADE_LEVELS.1);
    }
}
