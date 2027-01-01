//! The project's length unit and its one conversion table to SI.
//!
//! Issue #38 introduced `LengthUnit` in `meshing::case_writer` to write the meshing case in
//! metres. Epic KkBQccl moves it here, to the lowest crate that needs it: the Case Setup Wizard
//! (this crate) takes the moment centre, reference length, and reference area in the project's
//! unit and writes them to OpenFOAM in metres. `meshing` depends on this crate and re-exports
//! the type, and `app::project::Units` converts into it — so every length the app writes goes
//! through the same table (the #38 review's single source of truth).

/// The length unit the geometry's coordinates and every length the user enters are in — the
/// project's unit (TOR-01-SSU1p1F). OpenFOAM reads every length in metres, so writers convert
/// each one with `to_metres`; nothing OpenFOAM reads is left in the geometry's own unit. There
/// is no default: the caller names the unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LengthUnit {
    Millimetre,
    /// GEO-04.
    Centimetre,
    Metre,
    Inch,
    /// GEO-04: 1 ft = 0.3048 m by definition.
    Foot,
}

impl LengthUnit {
    /// The exact metres per one of this unit (1 in = 0.0254 m by definition).
    pub fn metres_per_unit(self) -> f64 {
        match self {
            LengthUnit::Millimetre => 1e-3,
            LengthUnit::Centimetre => 1e-2,
            LengthUnit::Metre => 1.0,
            LengthUnit::Inch => 0.0254,
            LengthUnit::Foot => 0.3048,
        }
    }

    /// The unit's symbol as the app shows it next to a field and in messages.
    pub fn label(self) -> &'static str {
        match self {
            LengthUnit::Millimetre => "mm",
            LengthUnit::Centimetre => "cm",
            LengthUnit::Metre => "m",
            LengthUnit::Inch => "in",
            LengthUnit::Foot => "ft",
        }
    }

    /// `value` (in this unit) in metres. Millimetres divide by 1000 rather than multiply by
    /// 1e-3, so a whole number of millimetres converts to the correctly rounded metre value
    /// (1000 mm × 100 mm → exactly the `0.1` a metre project writes).
    pub fn to_metres(self, value: f64) -> f64 {
        match self {
            LengthUnit::Millimetre => value / 1000.0,
            LengthUnit::Centimetre => value / 100.0,
            LengthUnit::Metre => value,
            LengthUnit::Inch => value * 0.0254,
            LengthUnit::Foot => value * 0.3048,
        }
    }

    /// An area `value` in this unit squared, in square metres — the length conversion applied
    /// twice (200000 mm² → 0.2 m²), so it rounds exactly like two `to_metres` steps.
    pub fn area_to_square_metres(self, value: f64) -> f64 {
        self.to_metres(self.to_metres(value))
    }

    /// `value` (in this unit) as the metre value the meshing case files carry: converted in
    /// `f64`, then written at `f32` precision — the precision the geometry's coordinates are
    /// stored in (`TriangleMesh` is `f32`), so no digit past what the geometry holds is written.
    /// Same physical geometry ⇒ same case text in every unit (a 100 mm edge and a 0.1 m edge
    /// both write `0.1`).
    pub fn to_written_metres(self, value: f64) -> f32 {
        self.to_metres(value) as f32
    }

    /// `metres` converted back to this unit — how a coordinate read from the SI mesh
    /// (`constant/polyMesh/points`) is placed over the geometry, which stays in its own unit.
    pub fn from_metres(self, metres: f64) -> f64 {
        match self {
            LengthUnit::Millimetre => metres * 1000.0,
            LengthUnit::Centimetre => metres * 100.0,
            LengthUnit::Metre => metres,
            LengthUnit::Inch => metres / 0.0254,
            LengthUnit::Foot => metres / 0.3048,
        }
    }
}

/// BAS-09: the project's one unit system for the non-length physical quantities the user enters
/// (inflow velocity, turbulence length scale, viscosity, density, pressure). Geometry lengths
/// (moment centre, reference length and area, probe points) stay in the project's `LengthUnit`,
/// which already offers inches and feet. Whatever is shown, every value is written to OpenFOAM
/// in SI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UnitSystem {
    #[default]
    Si,
    Imperial,
}

/// BAS-09: a physical quantity whose unit follows the project's `UnitSystem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantity {
    Velocity,
    Length,
    KinematicViscosity,
    Density,
    Pressure,
}

impl Quantity {
    pub const ALL: [Quantity; 5] = [
        Quantity::Velocity,
        Quantity::Length,
        Quantity::KinematicViscosity,
        Quantity::Density,
        Quantity::Pressure,
    ];
}

/// 1 ft = 0.3048 m and 1 lb = 0.45359237 kg exactly (international yard and pound, 1959);
/// 1 lbf = 1 lb x 9.80665 m/s^2 (standard gravity).
const FOOT_M: f64 = 0.3048;
const POUND_KG: f64 = 0.453_592_37;
const STANDARD_GRAVITY: f64 = 9.806_65;
const INCH_M: f64 = 0.0254;

impl UnitSystem {
    pub const ALL: [UnitSystem; 2] = [UnitSystem::Si, UnitSystem::Imperial];

    pub fn label(self) -> &'static str {
        match self {
            UnitSystem::Si => "SI",
            UnitSystem::Imperial => ui_text::tr!("case_writer.units.imperial"),
        }
    }

    /// The unit `quantity` is entered and shown in.
    // not-ui-text-block: unit symbols
    pub fn unit(self, quantity: Quantity) -> &'static str {
        match (self, quantity) {
            (UnitSystem::Si, Quantity::Velocity) => "m/s",
            (UnitSystem::Si, Quantity::Length) => "m",
            (UnitSystem::Si, Quantity::KinematicViscosity) => "m^2/s",
            (UnitSystem::Si, Quantity::Density) => "kg/m^3",
            (UnitSystem::Si, Quantity::Pressure) => "Pa",
            (UnitSystem::Imperial, Quantity::Velocity) => "ft/s",
            (UnitSystem::Imperial, Quantity::Length) => "ft",
            (UnitSystem::Imperial, Quantity::KinematicViscosity) => "ft^2/s",
            (UnitSystem::Imperial, Quantity::Density) => "lb/ft^3",
            (UnitSystem::Imperial, Quantity::Pressure) => "psi",
        }
    }

    /// The SI value of one of this system's unit of `quantity`.
    pub fn si_per_unit(self, quantity: Quantity) -> f64 {
        match self {
            UnitSystem::Si => 1.0,
            UnitSystem::Imperial => match quantity {
                Quantity::Velocity | Quantity::Length => FOOT_M,
                Quantity::KinematicViscosity => FOOT_M * FOOT_M,
                Quantity::Density => POUND_KG / (FOOT_M * FOOT_M * FOOT_M),
                Quantity::Pressure => POUND_KG * STANDARD_GRAVITY / (INCH_M * INCH_M),
            },
        }
    }

    /// `value` (in this system's unit) in SI.
    pub fn to_si(self, quantity: Quantity, value: f64) -> f64 {
        match self {
            UnitSystem::Si => value,
            UnitSystem::Imperial => value * self.si_per_unit(quantity),
        }
    }

    /// `value_si` in this system's unit.
    pub fn from_si(self, quantity: Quantity, value_si: f64) -> f64 {
        match self {
            UnitSystem::Si => value_si,
            UnitSystem::Imperial => value_si / self.si_per_unit(quantity),
        }
    }

    /// BAS-09: converts typed text from `from` into this system, in Rust's shortest round-trip
    /// form (no rounding, so the error is that of one f64 multiply). `None` when `text` is not a
    /// finite number, which the caller leaves as typed.
    pub fn convert_text(self, quantity: Quantity, text: &str, from: UnitSystem) -> Option<String> {
        let value: f64 = text.trim().parse().ok().filter(|v: &f64| v.is_finite())?;
        if from == self {
            return Some(text.to_string());
        }
        Some(
            self.from_si(quantity, from.to_si(quantity, value))
                .to_string(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GEO-04: centimetres and feet convert exactly like the other units.
    #[test]
    fn test_geo_04_centimetre_and_foot() {
        assert_eq!(LengthUnit::Centimetre.to_metres(150.0), 1.5);
        assert_eq!(LengthUnit::Foot.to_metres(10.0), 3.048);
        assert_eq!(LengthUnit::Centimetre.label(), "cm");
        assert_eq!(LengthUnit::Foot.label(), "ft");
        for unit in [LengthUnit::Centimetre, LengthUnit::Foot] {
            let back = unit.from_metres(unit.to_metres(1234.5));
            assert!((back - 1234.5).abs() < 1e-9, "{unit:?}");
        }
    }

    #[test]
    fn test_area_converts_through_the_length_table_twice() {
        assert_eq!(LengthUnit::Millimetre.area_to_square_metres(200000.0), 0.2);
        assert_eq!(LengthUnit::Metre.area_to_square_metres(0.2), 0.2);
        let a = LengthUnit::Inch.area_to_square_metres(1.0);
        assert!((a - 0.0254 * 0.0254).abs() <= 1e-18, "{a}");
    }

    #[test]
    fn test_labels() {
        assert_eq!(LengthUnit::Millimetre.label(), "mm");
        assert_eq!(LengthUnit::Metre.label(), "m");
        assert_eq!(LengthUnit::Inch.label(), "in");
    }

    /// BAS-09.2: SI to Imperial conversion error under 0.001 percent, against published
    /// reference values (NIST SP 811 Appendix B).
    #[test]
    fn test_bas_09_si_imperial_conversion_table() {
        let table = [
            (Quantity::Velocity, 1.0, 3.280_839_895), // m/s -> ft/s
            (Quantity::Length, 1.0, 3.280_839_895),   // m -> ft
            (Quantity::KinematicViscosity, 1.0, 10.763_910_42), // m^2/s -> ft^2/s
            (Quantity::Density, 1.0, 0.062_427_960_58), // kg/m^3 -> lb/ft^3
            (Quantity::Pressure, 6_894.757, 1.0),     // Pa -> psi
            (Quantity::Pressure, 101_325.0, 14.695_95), // 1 atm in psi
            (Quantity::Density, 1.225, 0.076_474_2),  // ISA sea-level air
        ];
        for (q, si, imperial) in table {
            let got = UnitSystem::Imperial.from_si(q, si);
            let error = ((got - imperial) / imperial).abs() * 100.0;
            assert!(
                error < 0.001,
                "{q:?}: {si} SI gave {got}, expected {imperial}"
            );
            let back = UnitSystem::Imperial.to_si(q, imperial);
            let error = ((back - si) / si).abs() * 100.0;
            assert!(error < 0.001, "{q:?}: {imperial} back to SI gave {back}");
        }
    }

    /// BAS-09.2: switching SI -> Imperial -> SI ten times returns the typed text's value.
    #[test]
    fn test_bas_09_repeated_switching_does_not_drift() {
        for q in Quantity::ALL {
            let mut text = "1.5e-5".to_string();
            let mut system = UnitSystem::Si;
            for _ in 0..10 {
                let next = if system == UnitSystem::Si {
                    UnitSystem::Imperial
                } else {
                    UnitSystem::Si
                };
                text = next.convert_text(q, &text, system).unwrap();
                system = next;
            }
            let v: f64 = text.parse().unwrap();
            assert!(
                ((v - 1.5e-5) / 1.5e-5).abs() < 1e-12,
                "{q:?} drifted to {text}"
            );
        }
        assert_eq!(
            UnitSystem::Imperial.convert_text(Quantity::Velocity, "abc", UnitSystem::Si),
            None
        );
    }
}
