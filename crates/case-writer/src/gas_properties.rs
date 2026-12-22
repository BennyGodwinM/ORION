//! ADV-03: gas transport and caloric properties for compressible cases, and the
//! `constant/thermophysicalProperties` text OpenFOAM reads for them.
//!
//! Three viscosity laws are offered, each tied to the OpenFOAM thermo package that implements it
//! (so the value shown here is the value the solver computes):
//!
//! - constant viscosity and Prandtl number: `const` transport, `hConst` thermo, `perfectGas`;
//! - Sutherland's law: `sutherland` transport (conductivity from OpenFOAM's modified Eucken
//!   relation, `kappa = mu Cv (1.32 + 1.77 R / Cv)`), `hConst` thermo, `perfectGas`;
//! - polynomials in temperature for viscosity, conductivity and Cp: `polynomial` transport,
//!   `hPolynomial` thermo. OpenFOAM v2406's `hePsiThermo` (used by `rhoCentralFoam`) builds
//!   polynomial transport only with the `PengRobinsonGas` equation of state and the sensible
//!   enthalpy energy variable, so this law writes Peng-Robinson and refuses internal energy; for
//!   air near ambient pressure Peng-Robinson is within a fraction of a percent of the ideal gas.
//!
//! The air presets are fitted to Lemmon and Jacobsen (2004), "Viscosity and thermal conductivity
//! equations for nitrogen, oxygen, argon, and air", Int. J. Thermophys. 25(1), 21-69 (the
//! correlation NIST REFPROP uses), at 101 325 Pa between 200 K and 2000 K. The polynomial preset
//! is within 0.2 percent of it over that range; Sutherland's law with OpenFOAM's usual air
//! constants (`As 1.458e-6`, `Ts 110.4`) is 0.4 percent low at 300 K and 4 percent low at 1000 K.
//! The fitted Sutherland preset (`As 1.54716e-6`, `Ts 135.7`) is within 0.47 percent of it from
//! 300 K to 1000 K, for solvers and energy variables the polynomial law cannot be used with.

use serde::{Deserialize, Serialize};

const POLYNOMIAL_NEEDS_ENTHALPY: &str = "OpenFOAM builds polynomial viscosity only with the \
     sensible enthalpy energy variable. Choose sensible enthalpy as the energy variable, or \
     choose Sutherland's law.";

/// Universal gas constant, J/(kmol K) (OpenFOAM's `RR`).
pub const RR: f64 = 8_314.47;

/// How viscosity (and with it conductivity) depends on temperature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TransportLaw {
    /// Constant viscosity, Pa s, and Prandtl number (`kappa = Cp mu / Pr`).
    Constant { mu_pa_s: f64, prandtl: f64 },
    /// Sutherland's law `mu = As T^1.5 / (T + Ts)`; conductivity from the modified Eucken
    /// relation OpenFOAM uses.
    Sutherland { a_s: f64, t_s_k: f64 },
    /// Viscosity (Pa s) and conductivity (W/(m K)) as polynomials in T, lowest power first, at
    /// most 8 coefficients each.
    Polynomial {
        mu_coeffs: Vec<f64>,
        kappa_coeffs: Vec<f64>,
    },
}

/// Specific heat at constant pressure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum HeatCapacity {
    /// Constant Cp, J/(kg K).
    Constant(f64),
    /// Cp in J/(kg K) as a polynomial in T, lowest power first, at most 8 coefficients.
    Polynomial(Vec<f64>),
    /// NASA/JANAF 7-coefficient fits of `Cp/R`: two polynomials of `Cp/R = a1 + a2 T + a3 T^2 +
    /// a4 T^3 + a5 T^4` (a6 and a7 are the enthalpy and entropy constants), one below and one
    /// above `t_common_k`. This is a calorically imperfect gas: Cp rises with temperature as the
    /// molecular vibration switches on (ADV-01), valid from `t_low_k` to `t_high_k`.
    Janaf {
        t_low_k: f64,
        t_high_k: f64,
        t_common_k: f64,
        low: [f64; 7],
        high: [f64; 7],
    },
}

/// The equation of state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EquationOfState {
    PerfectGas,
    /// Critical temperature (K), pressure (Pa), molar volume (m^3/kmol) and acentric factor.
    PengRobinson {
        tc_k: f64,
        pc_pa: f64,
        vc_m3_kmol: f64,
        omega: f64,
    },
}

/// A single-species gas as OpenFOAM's `pureMixture` sees it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GasModel {
    pub name: String,
    /// Molar mass, kg/kmol.
    pub mol_weight: f64,
    pub heat_capacity: HeatCapacity,
    pub transport: TransportLaw,
    pub equation_of_state: EquationOfState,
}

/// The energy variable OpenFOAM solves for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Energy {
    SensibleInternalEnergy,
    SensibleEnthalpy,
}

impl Energy {
    pub fn keyword(self) -> &'static str {
        match self {
            Energy::SensibleInternalEnergy => "sensibleInternalEnergy",
            Energy::SensibleEnthalpy => "sensibleEnthalpy",
        }
    }
}

/// Molar mass of dry air, kg/kmol (Lemmon et al. 2000).
pub const AIR_MOL_WEIGHT: f64 = 28.965_86;

/// Air viscosity, Pa s, fitted to Lemmon and Jacobsen (2004) at 101 325 Pa, 200-2000 K.
pub const AIR_MU_COEFFS: [f64; 6] = [
    4.780_241_700_8e-7,
    7.499_995_530_7e-8,
    -6.069_618_232_6e-11,
    4.154_793_092_7e-14,
    -1.539_624_683_7e-17,
    2.324_978_715_5e-21,
];
/// Air conductivity, W/(m K), fitted to Lemmon and Jacobsen (2004) at 101 325 Pa, 200-2000 K.
pub const AIR_KAPPA_COEFFS: [f64; 6] = [
    -2.247_195_913_2e-4,
    1.065_302_873_5e-4,
    -7.318_889_932_2e-8,
    5.043_024_396_7e-11,
    -1.873_004_512_9e-14,
    2.835_379_048_4e-18,
];
/// Air Cp, J/(kg K), fitted to Lemmon et al. (2000) at 101 325 Pa, 200-2000 K.
pub const AIR_CP_COEFFS: [f64; 6] = [
    1.071_475_293_2e3,
    -5.662_850_268_1e-1,
    1.492_377_153_2e-3,
    -1.271_707_582_6e-6,
    4.853_227_416_6e-10,
    -7.031_836_295_6e-14,
];
/// The temperature range the air fits hold over, K.
pub const AIR_FIT_RANGE_K: (f64, f64) = (200.0, 2000.0);

/// Lemmon and Jacobsen (2004) air at 101 325 Pa: (T K, viscosity Pa s, conductivity W/(m K)),
/// evaluated with CoolProp 7 (which implements that correlation).
pub const AIR_REFERENCE: [(f64, f64, f64); 17] = [
    (200.0, 1.33335e-5, 1.85028e-2),
    (250.0, 1.60381e-5, 2.25644e-2),
    (300.0, 1.85373e-5, 2.63845e-2),
    (350.0, 2.08671e-5, 3.00033e-2),
    (400.0, 2.30554e-5, 3.34532e-2),
    (500.0, 2.70901e-5, 3.99446e-2),
    (600.0, 3.07687e-5, 4.60113e-2),
    (700.0, 3.41757e-5, 5.17555e-2),
    (800.0, 3.73700e-5, 5.72488e-2),
    (900.0, 4.03941e-5, 6.25432e-2),
    (1000.0, 4.32798e-5, 6.76771e-2),
    (1200.0, 4.87282e-5, 7.75756e-2),
    (1400.0, 5.38540e-5, 8.71128e-2),
    (1500.0, 5.63255e-5, 9.17816e-2),
    (1600.0, 5.87476e-5, 9.63977e-2),
    (1800.0, 6.34710e-5, 1.05505e-1),
    (2000.0, 6.80683e-5, 1.14486e-1),
];

impl GasModel {
    /// Air with temperature polynomials for viscosity, conductivity and Cp (Peng-Robinson
    /// equation of state, critical point from Lemmon et al. 2000). The default for ADV-03.
    pub fn air_polynomial() -> Self {
        GasModel {
            name: "air (polynomial, Lemmon-Jacobsen fit 200-2000 K)".into(),
            mol_weight: AIR_MOL_WEIGHT,
            heat_capacity: HeatCapacity::Polynomial(AIR_CP_COEFFS.to_vec()),
            transport: TransportLaw::Polynomial {
                mu_coeffs: AIR_MU_COEFFS.to_vec(),
                kappa_coeffs: AIR_KAPPA_COEFFS.to_vec(),
            },
            equation_of_state: EquationOfState::PengRobinson {
                tc_k: 132.5306,
                pc_pa: 3.786e6,
                vc_m3_kmol: 1.0 / 11.8308,
                omega: 0.0335,
            },
        }
    }

    /// Dry air as a calorically imperfect ideal gas (ADV-01): the mole-weighted mix of N2
    /// (78.08 percent), O2 (20.95 percent) and Ar (0.97 percent) with their NASA/GRI-Mech JANAF
    /// fits (200 to 5000 K), so Cp climbs from 1005 J/(kg K) at 300 K to about 1250 at 3000 K as
    /// the vibration of N2 and O2 switches on. There is no dissociation: above about 2500 K real
    /// air also dissociates, which this model leaves out. Constant `transport` is the usual use
    /// (inviscid, `mu` 0).
    pub fn air_janaf(transport: TransportLaw) -> Self {
        // (mole fraction, molar mass, low row, high row), GRI-Mech 3.0 thermo (N2, O2, AR).
        const SPECIES: [(f64, f64, [f64; 7], [f64; 7]); 3] = [
            (
                0.7808,
                28.0134,
                [
                    3.29868,
                    0.00140824,
                    -3.96322e-06,
                    5.64152e-09,
                    -2.44486e-12,
                    -1020.9,
                    3.95037,
                ],
                [
                    2.92664,
                    0.00148798,
                    -5.68476e-07,
                    1.0097e-10,
                    -6.75335e-15,
                    -922.798,
                    5.98053,
                ],
            ),
            (
                0.2095,
                31.9988,
                [
                    3.21294,
                    0.00112749,
                    -5.75615e-07,
                    1.31388e-09,
                    -8.76855e-13,
                    -1005.25,
                    6.03474,
                ],
                [
                    3.69758,
                    0.00061352,
                    -1.25884e-07,
                    1.77528e-11,
                    -1.13644e-15,
                    -1233.93,
                    3.18917,
                ],
            ),
            (
                0.0097,
                39.948,
                [2.5, 0.0, 0.0, 0.0, 0.0, -745.375, 4.366],
                [2.5, 0.0, 0.0, 0.0, 0.0, -745.375, 4.366],
            ),
        ];
        let total: f64 = SPECIES.iter().map(|s| s.0).sum();
        let mut mol_weight = 0.0;
        let (mut low, mut high) = ([0.0; 7], [0.0; 7]);
        for (x, w, l, h) in SPECIES {
            let x = x / total;
            mol_weight += x * w;
            for i in 0..7 {
                low[i] += x * l[i];
                high[i] += x * h[i];
            }
        }
        GasModel {
            name: "air (JANAF N2/O2/Ar, no dissociation, 200-5000 K)".into(),
            mol_weight,
            heat_capacity: HeatCapacity::Janaf {
                t_low_k: 200.0,
                t_high_k: 5000.0,
                t_common_k: 1000.0,
                low,
                high,
            },
            transport,
            equation_of_state: EquationOfState::PerfectGas,
        }
    }

    /// Air with Sutherland's law and OpenFOAM's usual constants, constant Cp 1005 J/(kg K).
    pub fn air_sutherland() -> Self {
        GasModel {
            name: "air (Sutherland, As 1.458e-6, Ts 110.4)".into(),
            mol_weight: AIR_MOL_WEIGHT,
            heat_capacity: HeatCapacity::Constant(1005.0),
            transport: TransportLaw::Sutherland {
                a_s: crate::atmosphere::SUTHERLAND_AS,
                t_s_k: crate::atmosphere::SUTHERLAND_TS_K,
            },
            equation_of_state: EquationOfState::PerfectGas,
        }
    }

    /// Air with Sutherland's law fitted to Lemmon and Jacobsen (2004) between 300 K and 1000 K
    /// (minimax: within 0.47 percent over that range), constant Cp 1005 J/(kg K).
    pub fn air_sutherland_fitted() -> Self {
        GasModel {
            name: "air (Sutherland fitted to Lemmon-Jacobsen 300-1000 K, As 1.54716e-6, Ts 135.7)"
                .into(),
            transport: TransportLaw::Sutherland {
                a_s: 1.547_16e-6,
                t_s_k: 135.7,
            },
            ..Self::air_sutherland()
        }
    }

    /// Air with constant viscosity 1.8e-5 Pa s, Pr 0.71, Cp 1005 J/(kg K).
    pub fn air_constant() -> Self {
        GasModel {
            name: "air (constant properties)".into(),
            mol_weight: AIR_MOL_WEIGHT,
            heat_capacity: HeatCapacity::Constant(1005.0),
            transport: TransportLaw::Constant {
                mu_pa_s: 1.8e-5,
                prandtl: 0.71,
            },
            equation_of_state: EquationOfState::PerfectGas,
        }
    }

    /// The specific gas constant, J/(kg K).
    pub fn gas_constant(&self) -> f64 {
        RR / self.mol_weight
    }

    /// A perfect gas with a constant Cp, J/(kg K), and the given transport law (constant or
    /// Sutherland; polynomial transport needs `air_polynomial`-style polynomial Cp).
    pub fn perfect_gas(name: &str, mol_weight: f64, cp: f64, transport: TransportLaw) -> Self {
        GasModel {
            name: name.into(),
            mol_weight,
            heat_capacity: HeatCapacity::Constant(cp),
            transport,
            equation_of_state: EquationOfState::PerfectGas,
        }
    }

    /// The ratio of specific heats at `t_k`, Cp / (Cp - R) (ideal-gas part).
    pub fn gamma(&self, t_k: f64) -> f64 {
        let cp = self.cp(t_k);
        cp / (cp - self.gas_constant())
    }

    /// The speed of sound at `t_k`, m/s (ideal-gas part).
    pub fn speed_of_sound(&self, t_k: f64) -> f64 {
        (self.gamma(t_k) * self.gas_constant() * t_k).sqrt()
    }

    /// `true` for a constant viscosity of zero: an Euler (inviscid) gas.
    pub fn is_inviscid(&self) -> bool {
        matches!(self.transport, TransportLaw::Constant { mu_pa_s, .. } if mu_pa_s == 0.0)
    }

    /// Cp at temperature `t_k`, J/(kg K) (the ideal-gas part; Peng-Robinson adds a departure
    /// that is negligible for air near ambient pressure).
    pub fn cp(&self, t_k: f64) -> f64 {
        match &self.heat_capacity {
            HeatCapacity::Constant(cp) => *cp,
            HeatCapacity::Polynomial(c) => poly(c, t_k),
            HeatCapacity::Janaf {
                t_common_k,
                low,
                high,
                ..
            } => {
                let a = if t_k >= *t_common_k { high } else { low };
                self.gas_constant() * poly(&a[..5], t_k)
            }
        }
    }

    /// Dynamic viscosity at `t_k`, Pa s.
    pub fn viscosity(&self, t_k: f64) -> f64 {
        match &self.transport {
            TransportLaw::Constant { mu_pa_s, .. } => *mu_pa_s,
            TransportLaw::Sutherland { a_s, t_s_k } => a_s * t_k.powf(1.5) / (t_k + t_s_k),
            TransportLaw::Polynomial { mu_coeffs, .. } => poly(mu_coeffs, t_k),
        }
    }

    /// Thermal conductivity at `t_k`, W/(m K), as OpenFOAM computes it for this law.
    pub fn conductivity(&self, t_k: f64) -> f64 {
        match &self.transport {
            TransportLaw::Constant { mu_pa_s, prandtl } => self.cp(t_k) * mu_pa_s / prandtl,
            TransportLaw::Sutherland { .. } => {
                let r = self.gas_constant();
                let cv = self.cp(t_k) - r;
                self.viscosity(t_k) * cv * (1.32 + 1.77 * r / cv)
            }
            TransportLaw::Polynomial { kappa_coeffs, .. } => poly(kappa_coeffs, t_k),
        }
    }

    /// Checks the model and that OpenFOAM v2406 has a thermo package for it. The error names
    /// the problem and the fix.
    pub fn validate(&self) -> Result<(), String> {
        if !(self.mol_weight > 0.0 && self.mol_weight.is_finite()) {
            return Err(format!(
                "Molar mass {} kg/kmol is not positive. Enter the gas's molar mass (air 28.97).",
                self.mol_weight
            ));
        }
        let poly_ok = |name: &str, c: &[f64]| -> Result<(), String> {
            if c.is_empty() || c.len() > 8 || c.iter().any(|v| !v.is_finite()) {
                Err(format!(
                    "The {name} polynomial needs 1 to 8 finite coefficients (it has {}). Enter \
                     them lowest power first.",
                    c.len()
                ))
            } else {
                Ok(())
            }
        };
        match &self.heat_capacity {
            HeatCapacity::Constant(cp) if cp.is_nan() || *cp <= self.gas_constant() => {
                return Err(format!(
                    "Cp {cp} J/(kg K) is not above the gas constant {:.1}. Enter Cp in J/(kg K) \
                     (air 1005).",
                    self.gas_constant()
                ))
            }
            HeatCapacity::Polynomial(c) => poly_ok("Cp", c)?,
            HeatCapacity::Janaf {
                t_low_k,
                t_high_k,
                t_common_k,
                low,
                high,
            } if !(t_low_k < t_common_k && t_common_k < t_high_k)
                || low.iter().chain(high.iter()).any(|v| !v.is_finite()) =>
            {
                return Err(
                    "The JANAF fit needs finite coefficients and Tlow < Tcommon < Thigh. \
                     Enter the two seven-number rows from the thermodynamic data file."
                        .into(),
                );
            }
            _ => {}
        }
        let polynomial_transport = match &self.transport {
            TransportLaw::Constant { mu_pa_s, prandtl } => {
                if !(mu_pa_s.is_finite() && *mu_pa_s >= 0.0 && *prandtl > 0.0) {
                    return Err(
                        "Viscosity must be 0 or more (0 is an inviscid gas) and the \
                                Prandtl number positive. Enter, for air, 1.8e-5 Pa s and 0.71."
                            .into(),
                    );
                }
                false
            }
            TransportLaw::Sutherland { a_s, t_s_k } => {
                if !(*a_s > 0.0 && *t_s_k >= 0.0) {
                    return Err(
                        "Sutherland's As must be positive and Ts not negative. Enter, \
                                for air, As 1.458e-6 and Ts 110.4."
                            .into(),
                    );
                }
                false
            }
            TransportLaw::Polynomial {
                mu_coeffs,
                kappa_coeffs,
            } => {
                poly_ok("viscosity", mu_coeffs)?;
                poly_ok("conductivity", kappa_coeffs)?;
                true
            }
        };
        let poly_cp = matches!(self.heat_capacity, HeatCapacity::Polynomial(_));
        let peng = matches!(self.equation_of_state, EquationOfState::PengRobinson { .. });
        if polynomial_transport && !(poly_cp && peng) {
            return Err(
                "OpenFOAM's compressible solvers build polynomial viscosity only with a \
                        polynomial Cp and the Peng-Robinson equation of state. Choose a \
                        polynomial Cp and Peng-Robinson, or choose Sutherland's law."
                    .into(),
            );
        }
        if !polynomial_transport && (poly_cp || peng) {
            return Err(
                "OpenFOAM builds constant and Sutherland viscosity with a constant Cp and \
                        the perfect gas law. Choose a constant Cp and the perfect gas, or choose \
                        polynomial viscosity."
                    .into(),
            );
        }
        Ok(())
    }

    /// `constant/thermophysicalProperties` for `hePsiThermo` (rhoCentralFoam, sonicFoam).
    pub fn thermophysical_properties(&self, energy: Energy) -> Result<String, String> {
        Ok(format!(
            "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    object      thermophysicalProperties;\n}}\n\n{}",
            self.thermophysical_body(energy)?
        ))
    }

    /// The `thermophysicalProperties` entries without the `FoamFile` header, for writers that
    /// add their own header.
    pub fn thermophysical_body(&self, energy: Energy) -> Result<String, String> {
        self.validate()?;
        if matches!(self.transport, TransportLaw::Polynomial { .. })
            && energy == Energy::SensibleInternalEnergy
        {
            return Err(POLYNOMIAL_NEEDS_ENTHALPY.into());
        }
        let (transport, thermo, eos) = match &self.transport {
            TransportLaw::Constant { .. } | TransportLaw::Sutherland { .. }
                if matches!(self.heat_capacity, HeatCapacity::Janaf { .. }) =>
            {
                (
                    if matches!(self.transport, TransportLaw::Constant { .. }) {
                        "const"
                    } else {
                        "sutherland"
                    },
                    "janaf",
                    "perfectGas",
                )
            }
            TransportLaw::Constant { .. } => ("const", "hConst", "perfectGas"),
            TransportLaw::Sutherland { .. } => ("sutherland", "hConst", "perfectGas"),
            TransportLaw::Polynomial { .. } => ("polynomial", "hPolynomial", "PengRobinsonGas"),
        };
        let mut s = String::new();
        s.push_str(&format!("// ORION: {}\n", self.name.replace('\n', " ")));
        s.push_str(&format!(
            "thermoType\n{{\n    type            hePsiThermo;\n    mixture         pureMixture;\n    transport       {transport};\n    thermo          {thermo};\n    equationOfState {eos};\n    specie          specie;\n    energy          {};\n}}\n\n",
            energy.keyword()
        ));
        s.push_str("mixture\n{\n");
        s.push_str(&format!(
            "    specie\n    {{\n        molWeight   {};\n    }}\n",
            self.mol_weight
        ));
        if let EquationOfState::PengRobinson {
            tc_k,
            pc_pa,
            vc_m3_kmol,
            omega,
        } = &self.equation_of_state
        {
            s.push_str(&format!(
                "    equationOfState\n    {{\n        Tc          {tc_k};\n        Pc          {pc_pa};\n        Vc          {vc_m3_kmol};\n        omega       {omega};\n    }}\n"
            ));
        }
        match &self.heat_capacity {
            HeatCapacity::Constant(cp) => s.push_str(&format!(
                "    thermodynamics\n    {{\n        Cp          {cp};\n        Hf          0;\n    }}\n"
            )),
            HeatCapacity::Polynomial(c) => s.push_str(&format!(
                "    thermodynamics\n    {{\n        Hf          0;\n        Sf          0;\n        CpCoeffs<8> {};\n    }}\n",
                coeff_list(c)
            )),
            HeatCapacity::Janaf {
                t_low_k,
                t_high_k,
                t_common_k,
                low,
                high,
            } => {
                let row = |a: &[f64; 7]| {
                    format!(
                        "( {} )",
                        a.iter().map(|x| format!("{x:e}")).collect::<Vec<_>>().join(" ")
                    )
                };
                s.push_str(&format!(
                    "    thermodynamics\n    {{\n        Tlow            {t_low_k};\n        Thigh           {t_high_k};\n        Tcommon         {t_common_k};\n        highCpCoeffs    {};\n        lowCpCoeffs     {};\n    }}\n",
                    row(high),
                    row(low)
                ))
            }
        }
        match &self.transport {
            TransportLaw::Constant { mu_pa_s, prandtl } => s.push_str(&format!(
                "    transport\n    {{\n        mu          {mu_pa_s:e};\n        Pr          {prandtl};\n    }}\n"
            )),
            TransportLaw::Sutherland { a_s, t_s_k } => s.push_str(&format!(
                "    transport\n    {{\n        As          {a_s:e};\n        Ts          {t_s_k};\n    }}\n"
            )),
            TransportLaw::Polynomial {
                mu_coeffs,
                kappa_coeffs,
            } => s.push_str(&format!(
                "    transport\n    {{\n        muCoeffs<8> {};\n        kappaCoeffs<8> {};\n    }}\n",
                coeff_list(mu_coeffs),
                coeff_list(kappa_coeffs)
            )),
        }
        s.push_str("}\n");
        Ok(s)
    }
}

/// A polynomial, lowest power first, at `t`.
fn poly(c: &[f64], t: f64) -> f64 {
    c.iter().rev().fold(0.0, |acc, a| acc * t + a)
}

/// `( c0 c1 ... )` padded with zeros to 8 entries.
fn coeff_list(c: &[f64]) -> String {
    let mut v: Vec<String> = c.iter().map(|x| format!("{x:e}")).collect();
    while v.len() < 8 {
        v.push("0".into());
    }
    format!("( {} )", v.join(" "))
}

/// Percent difference of `value` from `reference`.
pub fn percent_difference(value: f64, reference: f64) -> f64 {
    (value - reference) / reference * 100.0
}

/// The Lemmon-Jacobsen air viscosity and conductivity at `t_k`, linear between the
/// [`AIR_REFERENCE`] points; `None` outside 200-2000 K.
pub fn air_reference(t_k: f64) -> Option<(f64, f64)> {
    AIR_REFERENCE.windows(2).find_map(|w| {
        let ((t0, m0, k0), (t1, m1, k1)) = (w[0], w[1]);
        (t_k >= t0 && t_k <= t1).then(|| {
            let f = (t_k - t0) / (t1 - t0);
            (m0 + f * (m1 - m0), k0 + f * (k1 - k0))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ADV-03: the polynomial air model is within 0.5 percent of the published (Lemmon and
    /// Jacobsen 2004) viscosity at 300 K and 1000 K, and within 0.25 percent of viscosity and
    /// conductivity at every tabulated point from 200 K to 2000 K.
    #[test]
    fn adv_03_polynomial_air_matches_published_viscosity_at_300_and_1000_k() {
        let air = GasModel::air_polynomial();
        for t in [300.0, 1000.0] {
            let (mu, _) = air_reference(t).unwrap();
            let d = percent_difference(air.viscosity(t), mu);
            assert!(d.abs() < 0.5, "{t} K: {d:.3} percent");
        }
        for (t, mu, k) in AIR_REFERENCE {
            let dm = percent_difference(air.viscosity(t), mu);
            let dk = percent_difference(air.conductivity(t), k);
            assert!(
                dm.abs() < 0.25 && dk.abs() < 0.25,
                "{t} K: mu {dm:.3}, kappa {dk:.3}"
            );
        }
        // Temperature-dependent conductivity: it rises with temperature.
        assert!(air.conductivity(1000.0) > 2.5 * air.conductivity(300.0));
        // Cp near the tabulated 1006.4 (300 K) and 1141.0 (1000 K) J/(kg K).
        assert!(percent_difference(air.cp(300.0), 1006.374).abs() < 0.2);
        assert!(percent_difference(air.cp(1000.0), 1141.0).abs() < 0.2);
    }

    /// Sutherland with OpenFOAM's constants: good at 300 K, 4 percent low at 1000 K (why the
    /// polynomial is the default for ADV-03). The Eucken conductivity is temperature dependent.
    #[test]
    fn adv_03_sutherland_differences_are_reported_honestly() {
        let air = GasModel::air_sutherland();
        let d300 = percent_difference(air.viscosity(300.0), air_reference(300.0).unwrap().0);
        let d1000 = percent_difference(air.viscosity(1000.0), air_reference(1000.0).unwrap().0);
        assert!(d300.abs() < 0.5, "{d300}");
        assert!((-4.5..-3.5).contains(&d1000), "{d1000}");
        let (k300, k1000) = (air.conductivity(300.0), air.conductivity(1000.0));
        assert!(percent_difference(k300, 0.0263845).abs() < 3.0, "{k300}");
        assert!(k1000 > 2.0 * k300);
        // The fitted preset is within 0.5 percent from 300 K to 1000 K.
        let fitted = GasModel::air_sutherland_fitted();
        for (t, mu, _) in AIR_REFERENCE
            .iter()
            .filter(|r| (300.0..=1000.0).contains(&r.0))
        {
            let d = percent_difference(fitted.viscosity(*t), *mu);
            assert!(d.abs() < 0.5, "{t} K: {d:.3}");
        }
        // Constant law: kappa = Cp mu / Pr.
        let c = GasModel::air_constant();
        assert!((c.conductivity(500.0) - 1005.0 * 1.8e-5 / 0.71).abs() < 1e-12);
    }

    #[test]
    fn thermophysical_properties_name_the_matching_openfoam_packages() {
        let p = GasModel::air_polynomial()
            .thermophysical_properties(Energy::SensibleEnthalpy)
            .unwrap();
        for k in [
            "transport       polynomial;",
            "thermo          hPolynomial;",
            "equationOfState PengRobinsonGas;",
            "energy          sensibleEnthalpy;",
            "muCoeffs<8> ( 4.7802417008e-7 ",
            "kappaCoeffs<8> (",
            "CpCoeffs<8> (",
            "Tc          132.5306;",
            "omega       0.0335;",
        ] {
            assert!(p.contains(k), "{k} missing:\n{p}");
        }
        let line = p.lines().find(|l| l.contains("muCoeffs")).unwrap();
        assert_eq!(line.split_whitespace().count(), 11, "{line}");
        let s = GasModel::air_sutherland()
            .thermophysical_properties(Energy::SensibleEnthalpy)
            .unwrap();
        for k in [
            "transport       sutherland;",
            "thermo          hConst;",
            "equationOfState perfectGas;",
            "As          1.458e-6;",
            "Ts          110.4;",
            "Cp          1005;",
            "energy          sensibleEnthalpy;",
        ] {
            assert!(s.contains(k), "{k} missing:\n{s}");
        }
        assert!(!s.contains("equationOfState\n"));
    }

    #[test]
    fn unsupported_combinations_are_refused_with_the_fix() {
        let mut g = GasModel::air_polynomial();
        g.equation_of_state = EquationOfState::PerfectGas;
        let e = g.validate().unwrap_err();
        assert!(
            e.contains("Peng-Robinson") && e.contains("Sutherland"),
            "{e}"
        );
        let e = GasModel::air_polynomial()
            .thermophysical_properties(Energy::SensibleInternalEnergy)
            .unwrap_err();
        assert!(e.contains("sensible enthalpy"), "{e}");
        let mut g = GasModel::air_sutherland();
        g.heat_capacity = HeatCapacity::Polynomial(vec![1000.0]);
        assert!(g.validate().unwrap_err().contains("constant Cp"));
        let mut g = GasModel::air_polynomial();
        g.transport = TransportLaw::Polynomial {
            mu_coeffs: vec![1.0; 9],
            kappa_coeffs: vec![1.0],
        };
        assert!(g.validate().unwrap_err().contains("1 to 8"));
        let mut g = GasModel::air_constant();
        g.heat_capacity = HeatCapacity::Constant(100.0);
        assert!(g.validate().unwrap_err().contains("gas constant"));
    }

    #[test]
    fn reference_interpolates_and_refuses_outside_its_range() {
        assert_eq!(air_reference(300.0).unwrap().0, 1.85373e-5);
        let (m, _) = air_reference(1100.0).unwrap();
        assert!((m - (4.32798e-5 + 4.87282e-5) / 2.0).abs() < 1e-12);
        assert!(air_reference(150.0).is_none() && air_reference(2500.0).is_none());
    }
}
