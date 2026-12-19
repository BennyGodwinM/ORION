# Gas properties for compressible cases (ADV-03)

`case_writer::gas_properties::GasModel` describes a single gas: molar mass, Cp, a viscosity law
with its conductivity, and the equation of state. It writes `constant/thermophysicalProperties`
for OpenFOAM's `hePsiThermo` (`rhoCentralFoam`, `sonicFoam`), choosing the thermo package that
implements the law, so the value ORION shows is the value the solver computes.

| Law | OpenFOAM packages | Conductivity | Energy variable |
| --- | --- | --- | --- |
| Constant | `const`, `hConst`, `perfectGas` | `Cp mu / Pr` | either |
| Sutherland `mu = As T^1.5 / (T + Ts)` | `sutherland`, `hConst`, `perfectGas` | modified Eucken, `mu Cv (1.32 + 1.77 R / Cv)` | either |
| Polynomial in T (up to 8 terms for mu, kappa and Cp) | `polynomial`, `hPolynomial`, `PengRobinsonGas` | polynomial | sensible enthalpy only |

OpenFOAM v2406 builds polynomial transport for `hePsiThermo` only with Peng-Robinson and sensible
enthalpy; ORION refuses other combinations with a message naming the fix.

## Air presets and the published values

Reference: Lemmon and Jacobsen (2004), Int. J. Thermophys. 25(1), 21-69, the air correlation NIST
REFPROP uses, at 101 325 Pa (values from CoolProp 7, in `AIR_REFERENCE`).

| Preset (`orion gas-properties --model`) | 300 K viscosity | 1000 K viscosity | Use |
| --- | --- | --- | --- |
| `air-polynomial` (default) | -0.10 percent | -0.05 percent | within 0.2 percent for mu and kappa from 200 to 2000 K |
| `air-sutherland-fitted` (As 1.54716e-6, Ts 135.7) | -0.46 percent | -0.46 percent | within 0.47 percent from 300 to 1000 K; internal energy |
| `air-sutherland` (As 1.458e-6, Ts 110.4) | -0.46 percent | -4.1 percent | OpenFOAM tutorials' constants |
| `air-constant` (1.8e-5 Pa s, Pr 0.71) | - | - | low-speed cases |

## Real check

`cargo test -p case-writer --test real_adv_03_gas_properties -- --ignored --nocapture` (OpenFOAM
v2406 sourced) writes each preset into a still 1D box at 300 K and 1000 K, runs `rhoCentralFoam`
for 2 steps, and reads `thermo:mu` and `thermo:alpha`. Result on v2406:

| Model | T | solver mu vs ORION | solver mu vs published | solver kappa vs ORION |
| --- | --- | --- | --- | --- |
| polynomial | 300 K | 0.0000 percent | -0.104 percent | -0.18 percent (Peng-Robinson Cp departure) |
| polynomial | 1000 K | 0.0000 percent | -0.049 percent | -0.008 percent |
| Sutherland fitted | 300 K | 0.0000 percent | -0.463 percent | 0.000 percent |
| Sutherland fitted | 1000 K | 0.0000 percent | -0.463 percent | 0.000 percent |

The forward-step case (`orion forward-step-case --gas ...`), the acoustic pulse and Case Setup's
compressible families all write their `thermophysicalProperties` through this module, so the
same gas gives the same text everywhere.

Not covered: a GUI for the gas model, species
other than air, and JANAF Cp.
