# Droplet tracking and ice accretion preparation (ADV-32, FAA-11)

`orion droplet-case <case> --conditions droplets.json` writes the files OpenFOAM's
`uncoupledKinematicParcelFoam` needs to track supercooled droplets through a flow field that is
already solved. `<case>` is a copy of the solved flow case (it keeps its mesh, `U`, `phi`, `p` and
`T`); the command adds `constant/kinematicCloudProperties`, `constant/kinematicCloudPositions`,
`constant/thermophysicalProperties`, `constant/turbulenceProperties`, `constant/momentumTransport`,
`constant/g`, and `icing-condition.json`. Run `uncoupledKinematicParcelFoam` in the case afterwards.
The droplets are one size (the median volume diameter) and stick where they touch a wall; the
solver log's "Parcel fate ... cylinder / stick" line gives the parcels and the water mass that
reached the wall.

## The JSON file

```json
{
  "condition": {
    "envelope": "AppendixCContinuousMaximum",
    "liquid_water_content_g_m3": 0.5,
    "median_volume_diameter_um": 20.0,
    "temperature_c": -10.0,
    "exposure_s": 60.0
  },
  "speed_m_s": 50.0,
  "flow_direction": [1, 0, 0],
  "pressure_pa": 101325.0,
  "droplet_density_kg_m3": 1000.0,
  "air_viscosity_pa_s": null,
  "window": {
    "origin": [-1, 0, 0], "u_extent": [0, 0.1, 0], "u_count": 100,
    "v_extent": [0, 0, 0], "v_count": 1, "depth_m": 0.2
  },
  "gravity_m_s2": [0, 0, 0],
  "delta_t_s": 0.0001,
  "end_time_s": 0.1
}
```

`envelope` is `AppendixCContinuousMaximum`, `AppendixCIntermittentMaximum`, `AppendixO` or
`OutsideEnvelopes`. The window is the plane upstream of the body the droplets start in: one parcel
per cell of `u_extent` by `v_extent` (a 2D case sets `v_count` to 1 and gives `depth_m`). The water
released is `LWC x speed x window area x exposure`; the command refuses a case whose parcels would
each hold less than one droplet, because the solver drops those without a message.
`air_viscosity_pa_s: null` takes Sutherland's law at the condition's temperature.

## What the 5 condition fields and the mark are for (FAA-11)

`icing-condition.json` records the envelope, liquid water content, median volume diameter,
temperature and exposure time of the case, and the sentence every ice shape made from the result
carries: "Analytical ice shape: needs validation before it is used for compliance." ORION does not
grow or export ice shapes yet; the mark is the text such an export must carry.

## Validation (ADV-32)

`crates/case-writer/tests/real_adv_32_cylinder.rs` (opt-in, real OpenFOAM v2406, case in
`validation/cylinder-case/` of the project files) runs ORION's own writer on a circular cylinder in
inviscid flow and compares the collection efficiency with the published values. At the Stokes
numbers 0.7, 2 and 5 it gave 0.284, 0.584 and 0.784 against 0.279 (numerical, arXiv:2301.01046),
0.560 and 0.761 (Langmuir and Blodgett, 1946): errors of 1.7, 4.3 and 3.0 percent. The droplet
Reynolds number of that case is 0.05, so the drag is Stokes drag as in the published curves. Real
icing droplets (Reynolds number 10 to 100, nonlinear drag) have no published reference in this
test, and compressibility and the viscous boundary layer are not part of it.
