# ORION design-point file (ORN-C-013, for ORN-C-002 and ORN-C-004)

A design-point file tells ORION, without retyping, what unit and axes an exported geometry is
in, the force reference values, and the flight condition. ORION defines and reads it; any tool
(AVIDES first) can write it. ORION never changes AVIDES: writing this file is AVIDES's own work
item (ORN-C-002, ORN-C-004).

## Where ORION looks

- **Geometry import (Geometry tab):** for `model.stl` ORION reads `model.design-point.json`
  in the same folder, if it is there. Its `geometry.length_unit` becomes the file unit (unless
  the user picked one under "File unit"), and its `geometry.axes` turn the mesh into ORION's
  axes. With no such file ORION assumes no axes and asks the user to check that x points
  downstream, y along the span and z up (Benny's decision, 2026-12-19: no default frame).
- **Case Setup:** "Import design point (JSON)…" fills the reference area, reference length
  (chord), moment centre, freestream density, inlet velocity, kinematic viscosity, angle of
  attack and sideslip. Each value is listed with the file key it came from, and the change
  history keeps that source as the edit's justification. Force monitoring is switched on when a
  reference value is set.

## Format `orion-design-point/1` (JSON, SI)

```json
{
  "schema": "orion-design-point/1",
  "producer": {"tool": "AVIDES", "tool_version": "0.9.0", "project_name": "Light twin"},
  "geometry": {"file": "model.stl", "length_unit": "m",
               "axes": {"x": "aft", "y": "right", "z": "up"}},
  "reference": {"area_m2": 16.2, "chord_m": 1.5, "span_m": 11.0,
                "moment_centre_m": [2.1, 0.0, 0.3]},
  "flight_condition": {"altitude_m": 2438.4, "speed_m_s": 66.9, "mach": 0.2,
                       "density_kg_m3": 0.9629, "alpha_deg": 2.0, "beta_deg": 0.0}
}
```

| Key | Required | Meaning |
| --- | --- | --- |
| `schema` | yes | exactly `orion-design-point/1` |
| `producer.tool` | yes | the tool that wrote the file; `tool_version`, `project_name` optional |
| `geometry.length_unit` | with `geometry` | `m`, `mm`, `cm`, `in` or `ft` |
| `geometry.axes.x/y/z` | with `geometry` | where each file axis points: `aft`, `forward`, `right`, `left`, `up`, `down`; must be a right-handed set |
| `geometry.file` | no | the geometry file it describes (informational) |
| `reference.area_m2` | no | reference area (`Aref`), m², > 0 |
| `reference.chord_m` | no | reference length (`lRef`), m, > 0 |
| `reference.span_m` | no | span, m (shown, not a Case Setup input) |
| `reference.moment_centre_m` | no | moment centre (`CofR`), m, in the file's `geometry.axes` |
| `flight_condition.altitude_m` | no | geometric altitude; a missing density, a missing speed (from `mach`) and the kinematic viscosity come from the 1976 US Standard Atmosphere, marked as derived |
| `flight_condition.speed_m_s` | no | freestream speed, m/s, > 0 (wins over `mach`) |
| `flight_condition.mach` | no | Mach number (shown; gives the speed when `speed_m_s` is missing and `altitude_m` is given) |
| `flight_condition.density_kg_m3` | no | freestream density, kg/m³, > 0 (wins over the atmosphere) |
| `flight_condition.alpha_deg`, `beta_deg` | no | angle of attack and sideslip, degrees, within ±90 |

ORION's own frame is x downstream (aft), y right (along the span), z up; OpenVSP's frame is
the same. Unknown keys are ignored, so a writer may add its own. A file with another `schema`
is refused with a message naming the expected one.

Reader: `crates/case-writer/src/design_point.rs` (unit tests there, plus
`test_orn_c_004_import_design_point_fills_references_with_sources` and
`design_point_frame_tests` in the app crate).
