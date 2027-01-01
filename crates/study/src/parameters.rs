//! PHY-24: named parameters defined before meshing: flow conditions (velocity, Mach number,
//! altitude), angles (alpha, beta, gamma) and control surface deflections (aileron, flap,
//! elevator, rudder, gear). Each has a unit and a valid range, and may be set by an expression
//! over the others (PHY-27).

use crate::expr::{is_reserved, Expr};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a parameter is: fixes its unit and the widest range it may have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ParameterKind {
    Velocity,
    Mach,
    Altitude,
    Alpha,
    Beta,
    Gamma,
    Aileron,
    Flap,
    Elevator,
    Rudder,
    Gear,
    /// ADV-22: the collective pitch of a rotor's blades.
    BladePitch,
}

/// The three groups PHY-24 names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterGroup {
    FlowCondition,
    Angle,
    ControlSurface,
}

impl ParameterGroup {
    pub fn label(self) -> &'static str {
        match self {
            ParameterGroup::FlowCondition => ui_text::tr!("study.parameters.flow_condition"),
            ParameterGroup::Angle => ui_text::tr!("study.parameters.angle"),
            ParameterGroup::ControlSurface => {
                ui_text::tr!("study.parameters.control_surface_deflection")
            }
        }
    }
}

impl ParameterKind {
    pub const ALL: [ParameterKind; 12] = [
        ParameterKind::Velocity,
        ParameterKind::Mach,
        ParameterKind::Altitude,
        ParameterKind::Alpha,
        ParameterKind::Beta,
        ParameterKind::Gamma,
        ParameterKind::Aileron,
        ParameterKind::Flap,
        ParameterKind::Elevator,
        ParameterKind::Rudder,
        ParameterKind::Gear,
        ParameterKind::BladePitch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ParameterKind::Velocity => ui_text::tr!("study.parameters.velocity"),
            ParameterKind::Mach => ui_text::tr!("study.parameters.mach_number"),
            ParameterKind::Altitude => ui_text::tr!("study.parameters.altitude"),
            ParameterKind::Alpha => ui_text::tr!("study.parameters.angle_of_attack_alpha"),
            ParameterKind::Beta => ui_text::tr!("study.parameters.sideslip_beta"),
            ParameterKind::Gamma => ui_text::tr!("study.parameters.roll_gamma"),
            ParameterKind::Aileron => ui_text::tr!("study.parameters.aileron_deflection"),
            ParameterKind::Flap => ui_text::tr!("study.parameters.flap_deflection"),
            ParameterKind::Elevator => ui_text::tr!("study.parameters.elevator_deflection"),
            ParameterKind::Rudder => ui_text::tr!("study.parameters.rudder_deflection"),
            ParameterKind::Gear => ui_text::tr!("study.parameters.gear_deflection"),
            ParameterKind::BladePitch => ui_text::tr!("study.parameters.blade_pitch_collective"),
        }
    }

    pub fn group(self) -> ParameterGroup {
        match self {
            ParameterKind::Velocity | ParameterKind::Mach | ParameterKind::Altitude => {
                ParameterGroup::FlowCondition
            }
            ParameterKind::Alpha | ParameterKind::Beta | ParameterKind::Gamma => {
                ParameterGroup::Angle
            }
            _ => ParameterGroup::ControlSurface,
        }
    }

    /// The unit the value is in (SI; angles in degrees). Mach number has none.
    pub fn unit(self) -> &'static str {
        match self {
            ParameterKind::Velocity => "m/s",
            ParameterKind::Mach => "",
            ParameterKind::Altitude => "m",
            _ => "deg",
        }
    }

    /// The widest valid range, inclusive. Altitude is the 1976 standard atmosphere's (PHY-15);
    /// alpha and beta stay inside the case wizard's open +/-90 degrees.
    pub fn limits(self) -> (f64, f64) {
        match self {
            ParameterKind::Velocity => (0.0, 10_000.0),
            ParameterKind::Mach => (0.0, 30.0),
            ParameterKind::Altitude => (0.0, 86_000.0),
            ParameterKind::Alpha | ParameterKind::Beta => (-89.0, 89.0),
            ParameterKind::Gamma => (-180.0, 180.0),
            ParameterKind::Gear => (0.0, 120.0),
            _ => (-90.0, 90.0),
        }
    }

    /// The default range a new parameter of this kind gets.
    pub fn default_range(self) -> (f64, f64) {
        match self {
            ParameterKind::Velocity => (0.0, 340.0),
            ParameterKind::Mach => (0.0, 0.9),
            ParameterKind::Altitude => (0.0, 12_000.0),
            ParameterKind::Alpha => (-10.0, 20.0),
            ParameterKind::Beta => (-15.0, 15.0),
            ParameterKind::Gamma => (-180.0, 180.0),
            ParameterKind::Gear => (0.0, 90.0),
            _ => (-30.0, 30.0),
        }
    }

    /// A value with its unit, as shown on screen: `25 m/s`, `0.8`, `5 deg`.
    pub fn with_unit(self, value: f64) -> String {
        let v = format_number(value);
        match self.unit() {
            "" => v,
            unit => format!("{v} {unit}"),
        }
    }
}

/// A number without trailing zeros: 5, 0.25, 1e-6.
pub fn format_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.abs() >= 1e-4 && value.abs() < 1e9 {
        let s = format!("{value:.6}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    } else {
        format!("{value:e}")
    }
}

/// One named parameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    pub name: String,
    pub kind: ParameterKind,
    /// The value when no expression sets it.
    pub value: f64,
    /// The valid range, inclusive, inside the kind's limits.
    pub min: f64,
    pub max: f64,
    /// PHY-27: an expression over other parameters that sets the value (`2 * trim`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression: Option<String>,
    /// PHY-25: for a control surface deflection, the surface it turns and its hinge line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hinge: Option<Hinge>,
}

/// PHY-25: the geometry a control surface deflection turns: the patch (its surface) and the
/// hinge line, a point on it and its direction, in metres. A positive deflection turns the
/// surface right-handed about `axis`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hinge {
    pub patch: String,
    pub point_m: [f64; 3],
    pub axis: [f64; 3],
    /// ADV-22: for a blade pitch, how many blades the rotor has. The blades are the patches
    /// `<patch>1` to `<patch>N`; the first blade's pitch axis is `point_m` and `axis`, and
    /// blade k's is that axis turned by k x 360 / N degrees about the rotor axis. 0 or 1 is
    /// one surface named `patch`, as for every other deflection.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub blades: u32,
    /// ADV-22: a point on the rotor axis, in metres.
    #[serde(default, skip_serializing_if = "is_zero_vec")]
    pub rotor_point_m: [f64; 3],
    /// ADV-22: the rotor axis direction.
    #[serde(
        default = "default_rotor_axis",
        skip_serializing_if = "is_default_rotor_axis"
    )]
    pub rotor_axis: [f64; 3],
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_zero_vec(v: &[f64; 3]) -> bool {
    *v == [0.0; 3]
}

fn default_rotor_axis() -> [f64; 3] {
    [0.0, 0.0, 1.0]
}

fn is_default_rotor_axis(v: &[f64; 3]) -> bool {
    *v == default_rotor_axis()
}

impl Hinge {
    /// A new hinge on `patch`, through the origin along +y (the span).
    pub fn new(patch: &str) -> Hinge {
        Hinge {
            patch: patch.to_string(),
            point_m: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            blades: 0,
            rotor_point_m: [0.0; 3],
            rotor_axis: default_rotor_axis(),
        }
    }
}

impl Parameter {
    /// A new parameter of `kind` at `value`, with the kind's default range widened to hold
    /// `value` when needed (never past the kind's limits).
    pub fn new(name: &str, kind: ParameterKind, value: f64) -> Parameter {
        let (lo, hi) = kind.default_range();
        let (lim_lo, lim_hi) = kind.limits();
        Parameter {
            name: name.trim().to_string(),
            kind,
            value,
            min: lo.min(value).max(lim_lo),
            max: hi.max(value).min(lim_hi),
            expression: None,
            hinge: None,
        }
    }

    pub fn unit(&self) -> &'static str {
        self.kind.unit()
    }

    /// The valid range as shown on screen: `-10 to 20 deg`.
    pub fn range_text(&self) -> String {
        let unit = match self.unit() {
            "" => String::new(),
            u => format!(" {u}"),
        };
        ui_text::tr!(
            "study.parameters.to",
            format_number = format_number(self.min),
            format_number2 = format_number(self.max),
            unit = unit
        )
    }

    /// Why `value` is not valid for this parameter (with the fix), or `None`.
    pub fn value_problem(&self, value: f64) -> Option<String> {
        if !value.is_finite() {
            return Some(ui_text::tr!(
                "study.parameters.must_be_a_number",
                value = self.name
            ));
        }
        (value < self.min || value > self.max).then(|| {
            ui_text::tr!(
                "study.parameters.is_outside_its_range_of_enter",
                value = self.name,
                value2 = self.kind.with_unit(value),
                range_text = self.range_text()
            )
        })
    }
}

/// Why `name` cannot name a parameter, or `None`: a letter or `_` first, then letters, digits
/// or `_`, at most 40 characters, and not a function name.
pub fn name_problem(name: &str) -> Option<String> {
    let name = name.trim();
    let mut chars = name.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    if name.is_empty() {
        return Some(ui_text::tr!("study.parameters.enter_a_name_for_the_parameter").to_string());
    }
    if !first_ok || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Some(ui_text::tr!(
            "study.parameters.is_not_a_usable_parameter_name",
            name = name
        ));
    }
    if name.len() > 40 {
        return Some(ui_text::tr!("study.parameters.a_parameter_name_can_be_at").to_string());
    }
    if is_reserved(name) {
        return Some(ui_text::tr!(
            "study.parameters.is_the_name_of_a_function",
            name = name
        ));
    }
    None
}

/// The parameters of a project, in the order the user made them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParameterSet {
    pub parameters: Vec<Parameter>,
    /// PHY-33: start each study case from the nearest completed case (`mapFields`) instead of
    /// from the uniform inflow. Off by default, which is also what an older project loads as.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub warm_start: bool,
}

impl ParameterSet {
    pub fn get(&self, name: &str) -> Option<&Parameter> {
        self.parameters.iter().find(|p| p.name == name)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Parameter> {
        self.parameters.iter_mut().find(|p| p.name == name)
    }

    /// Adds `parameter` after checking it (name, range, value, expression syntax). The error
    /// names the problem and the fix; nothing is added on an error.
    pub fn add(&mut self, parameter: Parameter) -> Result<(), String> {
        let mut parameter = parameter;
        parameter.name = parameter.name.trim().to_string();
        if let Some(problem) = name_problem(&parameter.name) {
            return Err(problem);
        }
        if self
            .parameters
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&parameter.name))
        {
            return Err(ui_text::tr!(
                "study.parameters.a_parameter_named_already_exists_choose",
                parameter = parameter.name
            ));
        }
        check_one(&parameter)?;
        self.parameters.push(parameter);
        if let Err(e) = self.evaluate() {
            self.parameters.pop();
            return Err(e);
        }
        Ok(())
    }

    /// Removes the parameter named `name`. Refused while another parameter's expression reads
    /// it (the error names those parameters).
    pub fn remove(&mut self, name: &str) -> Result<Parameter, String> {
        let readers: Vec<&str> = self
            .parameters
            .iter()
            .filter(|p| {
                p.expression
                    .as_deref()
                    .and_then(|e| Expr::parse(e).ok())
                    .is_some_and(|e| e.names().contains(name))
            })
            .map(|p| p.name.as_str())
            .collect();
        if !readers.is_empty() {
            return Err(ui_text::tr!(
                "study.parameters.is_used_in_the_expression_of",
                name = name,
                readers = readers.join(", ")
            ));
        }
        let index = self
            .parameters
            .iter()
            .position(|p| p.name == name)
            .ok_or_else(|| {
                ui_text::tr!("study.parameters.there_is_no_parameter_named", name = name)
            })?;
        Ok(self.parameters.remove(index))
    }

    /// Every parameter's value, with expressions worked out in dependency order. Errors (with
    /// the fix): a circular reference, naming the loop (`a -> b -> a`); an unknown name; a bad
    /// expression; a result outside the parameter's range.
    pub fn evaluate(&self) -> Result<BTreeMap<String, f64>, String> {
        self.evaluate_with(&BTreeMap::new())
    }

    /// [`Self::evaluate`] with some parameters set to other values first (one case of a study):
    /// an override replaces the parameter's own value; a parameter with an expression cannot be
    /// overridden.
    pub fn evaluate_with(
        &self,
        overrides: &BTreeMap<String, f64>,
    ) -> Result<BTreeMap<String, f64>, String> {
        for name in overrides.keys() {
            let Some(p) = self.get(name) else {
                return Err(ui_text::tr!(
                    "study.parameters.there_is_no_parameter_named",
                    name = name
                ));
            };
            if p.expression.is_some() {
                return Err(ui_text::tr!(
                    "study.parameters.is_set_by_its_expression_so",
                    name = name
                ));
            }
        }
        let mut parsed: BTreeMap<&str, Expr> = BTreeMap::new();
        for p in &self.parameters {
            if let Some(text) = &p.expression {
                let expr = Expr::parse(text).map_err(|e| {
                    ui_text::tr!(
                        "study.parameters.the_expression_of_is_not_valid",
                        p = p.name,
                        e = e
                    )
                })?;
                parsed.insert(p.name.as_str(), expr);
            }
        }
        let mut values: BTreeMap<String, f64> = BTreeMap::new();
        // Depth-first, with the path kept so a loop can be named in order.
        fn visit(
            set: &ParameterSet,
            parsed: &BTreeMap<&str, Expr>,
            overrides: &BTreeMap<String, f64>,
            name: &str,
            path: &mut Vec<String>,
            values: &mut BTreeMap<String, f64>,
        ) -> Result<f64, String> {
            if let Some(v) = values.get(name) {
                return Ok(*v);
            }
            if let Some(start) = path.iter().position(|n| n == name) {
                let mut cycle: Vec<&str> = path[start..].iter().map(String::as_str).collect();
                cycle.push(name);
                return Err(ui_text::tr!(
                    "study.parameters.the_expressions_refer_to_each_other",
                    cycle = cycle.join(" -> ")
                ));
            }
            let Some(p) = set.get(name) else {
                return Err(ui_text::tr!(
                    "study.parameters.an_expression_uses_but_there_is",
                    name = name
                ));
            };
            let value = match parsed.get(name) {
                None => overrides.get(name).copied().unwrap_or(p.value),
                Some(expr) => {
                    path.push(name.to_string());
                    let mut inputs = BTreeMap::new();
                    for read in expr.names() {
                        let v = visit(set, parsed, overrides, &read, path, values)?;
                        inputs.insert(read, v);
                    }
                    path.pop();
                    expr.eval(&|n| inputs.get(n).copied()).map_err(|e| {
                        ui_text::tr!(
                            "study.parameters.the_expression_of_cannot_be_worked",
                            name = name,
                            e = e
                        )
                    })?
                }
            };
            if let Some(problem) = p.value_problem(value) {
                return Err(problem);
            }
            values.insert(name.to_string(), value);
            Ok(value)
        }
        for p in &self.parameters {
            visit(
                self,
                &parsed,
                overrides,
                &p.name,
                &mut Vec::new(),
                &mut values,
            )?;
        }
        Ok(values)
    }
}

/// The checks on one parameter on its own: range inside the kind's limits, min below max,
/// value in range (when no expression sets it), expression syntax.
pub fn check_one(p: &Parameter) -> Result<(), String> {
    let (lo, hi) = p.kind.limits();
    if !(p.min.is_finite() && p.max.is_finite()) || p.min >= p.max {
        return Err(ui_text::tr!(
            "study.parameters.the_range_of_must_have_its",
            p = p.name
        ));
    }
    if p.min < lo || p.max > hi {
        return Err(ui_text::tr!(
            "study.parameters.the_range_of_goes_past_what",
            p = p.name,
            label = p.kind.label().to_lowercase(),
            lo = p.kind.with_unit(lo),
            hi = p.kind.with_unit(hi)
        ));
    }
    if let Some(h) = &p.hinge {
        let len = h.axis.iter().map(|c| c * c).sum::<f64>().sqrt();
        if !(len.is_finite() && len > 1e-12) || h.point_m.iter().any(|c| !c.is_finite()) {
            return Err(ui_text::tr!(
                "study.parameters.the_hinge_axis_of_has_no",
                p = p.name
            ));
        }
        if h.patch.trim().is_empty() {
            return Err(ui_text::tr!(
                "study.parameters.the_hinge_of_has_no_surface",
                p = p.name
            ));
        }
    }
    match &p.expression {
        Some(text) => {
            Expr::parse(text).map_err(|e| {
                ui_text::tr!(
                    "study.parameters.the_expression_of_is_not_valid",
                    p = p.name,
                    e = e
                )
            })?;
        }
        None => {
            if let Some(problem) = p.value_problem(p.value) {
                return Err(problem);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ten_mixed() -> ParameterSet {
        let mut set = ParameterSet::default();
        for (name, kind, value) in [
            ("V", ParameterKind::Velocity, 60.0),
            ("M", ParameterKind::Mach, 0.3),
            ("h", ParameterKind::Altitude, 3000.0),
            ("alpha", ParameterKind::Alpha, 4.0),
            ("beta", ParameterKind::Beta, 0.0),
            ("gamma", ParameterKind::Gamma, 0.0),
            ("aileron", ParameterKind::Aileron, 5.0),
            ("flap", ParameterKind::Flap, 20.0),
            ("elevator", ParameterKind::Elevator, -3.0),
            ("gear", ParameterKind::Gear, 90.0),
        ] {
            set.add(Parameter::new(name, kind, value)).unwrap();
        }
        set
    }

    /// PHY-24: 10 parameters of mixed types (flow conditions, angles, control surfaces) are
    /// stored (serialized and read back unchanged), and each shows its unit and its valid range.
    #[test]
    fn test_phy_24_ten_mixed_parameters_are_stored_with_unit_and_range() {
        let set = ten_mixed();
        assert_eq!(set.parameters.len(), 10);
        let groups: std::collections::BTreeSet<&str> = set
            .parameters
            .iter()
            .map(|p| p.kind.group().label())
            .collect();
        assert_eq!(groups.len(), 3, "all three groups are used");
        let json = serde_json::to_string(&set).unwrap();
        let back: ParameterSet = serde_json::from_str(&json).unwrap();
        assert_eq!(back, set);
        let expected = [
            ("V", "m/s", "0 to 340 m/s"),
            ("M", "", "0 to 0.9"),
            ("h", "m", "0 to 12000 m"),
            ("alpha", "deg", "-10 to 20 deg"),
            ("beta", "deg", "-15 to 15 deg"),
            ("gamma", "deg", "-180 to 180 deg"),
            ("aileron", "deg", "-30 to 30 deg"),
            ("flap", "deg", "-30 to 30 deg"),
            ("elevator", "deg", "-30 to 30 deg"),
            ("gear", "deg", "0 to 90 deg"),
        ];
        for (p, (name, unit, range)) in back.parameters.iter().zip(expected) {
            assert_eq!(p.name, name);
            assert_eq!(p.unit(), unit, "{name}");
            assert_eq!(p.range_text(), range, "{name}");
        }
    }

    /// PHY-24: a value outside the range, a range past the kind's limits, a bad or repeated
    /// name are refused with the fix; nothing is added.
    #[test]
    fn test_phy_24_invalid_parameters_are_refused() {
        let mut set = ten_mixed();
        let mut p = Parameter::new("alpha2", ParameterKind::Alpha, 4.0);
        p.value = 25.0;
        let e = set.add(p).unwrap_err();
        assert!(e.contains("outside its range of -10 to 20 deg"), "{e}");
        let mut p = Parameter::new("alpha2", ParameterKind::Alpha, 4.0);
        p.max = 120.0;
        assert!(set.add(p).unwrap_err().contains("Narrow the range"));
        for bad in ["", "2x", "a b", "sin", "pi"] {
            assert!(set
                .add(Parameter::new(bad, ParameterKind::Flap, 0.0))
                .is_err());
        }
        let e = set
            .add(Parameter::new("FLAP", ParameterKind::Flap, 0.0))
            .unwrap_err();
        assert!(e.contains("already exists"), "{e}");
        assert_eq!(set.parameters.len(), 10);
    }

    /// PHY-27: the spec's example, flap = 2 * trim, is worked out from trim; a circular
    /// reference is rejected with a message naming the loop, and is not added.
    #[test]
    fn test_phy_27_flap_is_twice_trim_and_circles_are_rejected() {
        let mut set = ParameterSet::default();
        set.add(Parameter::new("trim", ParameterKind::Elevator, 4.0))
            .unwrap();
        let mut flap = Parameter::new("flap", ParameterKind::Flap, 0.0);
        flap.expression = Some("2 * trim".to_string());
        set.add(flap).unwrap();
        assert_eq!(set.evaluate().unwrap()["flap"], 8.0);
        let overrides = BTreeMap::from([("trim".to_string(), -6.0)]);
        assert_eq!(set.evaluate_with(&overrides).unwrap()["flap"], -12.0);

        // trim2 = flap / 2 is fine; then flap's expression changed to read trim2 is a circle.
        let mut t2 = Parameter::new("trim2", ParameterKind::Elevator, 0.0);
        t2.expression = Some("flap / 2".to_string());
        set.add(t2).unwrap();
        set.get_mut("flap").unwrap().expression = Some("2 * trim2".to_string());
        let e = set.evaluate().unwrap_err();
        assert!(e.contains("circle (flap -> trim2 -> flap)"), "{e}");

        // A self-reference is refused on add.
        let mut set = ParameterSet::default();
        let mut x = Parameter::new("x", ParameterKind::Flap, 0.0);
        x.expression = Some("x + 1".to_string());
        let e = set.add(x).unwrap_err();
        assert!(e.contains("circle (x -> x)"), "{e}");
        assert!(set.parameters.is_empty());
    }

    /// An expression result outside the parameter's range is refused, and a parameter read by
    /// an expression cannot be removed.
    #[test]
    fn test_phy_27_expression_range_and_removal() {
        let mut set = ParameterSet::default();
        set.add(Parameter::new("trim", ParameterKind::Elevator, 4.0))
            .unwrap();
        let mut flap = Parameter::new("flap", ParameterKind::Flap, 0.0);
        flap.expression = Some("10 * trim".to_string());
        let e = set.add(flap).unwrap_err();
        assert!(e.contains("flap = 40 deg is outside its range"), "{e}");
        let mut flap = Parameter::new("flap", ParameterKind::Flap, 0.0);
        flap.expression = Some("2 * trim".to_string());
        set.add(flap).unwrap();
        let e = set.remove("trim").unwrap_err();
        assert!(e.contains("used in the expression of flap"), "{e}");
        set.remove("flap").unwrap();
        set.remove("trim").unwrap();
        assert!(set.parameters.is_empty());
    }
}
