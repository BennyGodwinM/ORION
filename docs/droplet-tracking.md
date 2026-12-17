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
carries: "Analytical ice shape: needs validation before it is used for compliance."

## The ice shape (FAA-11)

Add `"ice_patches": ["cylinder"]` (the wall patches the ice grows on; the field may be left out) to the
JSON file, or fill the Ice-shape wall patches field of the Study panel section. The droplet files then
also record every parcel that sticks on those patches (OpenFOAM's `particlePostProcessing` cloud
function, `iceHits`). After `uncoupledKinematicParcelFoam` has run in the case,

`orion ice-shape <case> --patch cylinder [--ice-density 880] --out ice/`

(or Export ice shape in the section, which writes `ice-shape/<patch>/` into the case folder) grows the
ice and writes `ice-shape.csv` (per face: centre, normal, area, parcels, water, thickness),
`ice-shape.stl` (the wall surface moved out by the ice) and `ice-shape.json` (totals). The model is
RIME ice: all the water that reaches a wall face freezes where it hits (no runback, splash, bounce or
heat balance), so the thickness is `water / (ice density x face area)` along the face normal; the
water of a parcel is its droplet count times the mass of one droplet. Each vertex of the iced surface
moves by the area-weighted mean thickness of the faces around it along their area-weighted normal.
Every file carries the mark above (the CSV in its first lines, the STL as the name of the solid, the JSON as
`ice_shape_mark`), and the CSV and JSON carry the 5 condition fields. The shape is not validated against a
tunnel or flight test: glaze ice, runback and the shape's effect on the flow (a second flow
solution on the iced surface) are not modelled.

Check on the real solver (opt-in test `real_faa_11_cylinder_ice_shape_follows_the_stuck_droplets`, St 2
cylinder): the 292 parcels the solver reports as stuck are the 292 hits read back, their water equals
the solver's stuck mass (1.168e-2 kg), the ice holds all of it, it is thickest at the stagnation point,
none grows behind the cylinder, and the three files carry the mark.

## Validation (ADV-32)

`crates/case-writer/tests/real_adv_32_cylinder.rs` (opt-in, real OpenFOAM v2406, case in
`validation/cylinder-case/` of the project files) runs ORION's own writer on a circular cylinder in
inviscid flow and compares the collection efficiency with the published values. At the Stokes
numbers 0.7, 2 and 5 it gave 0.284, 0.584 and 0.784 against 0.279 (numerical, arXiv:2301.01046),
0.560 and 0.761 (Langmuir and Blodgett, 1946): errors of 1.7, 4.3 and 3.0 percent. The droplet
Reynolds number of that case is 0.05, so the drag is Stokes drag as in the published curves. Real
icing droplets (Reynolds number 10 to 100, nonlinear drag) have no published reference in this
test, and compressibility and the viscous boundary layer are not part of it.

## Particles that start at rest (ADV-33)

The same files track dust, sand or spray drops: give the particle density in `droplet_density_kg_m3`
(sand about 2650), the diameter in `median_volume_diameter_um`, and `release_velocity_m_s` for
particles that enter the flow at rest (`null` starts them at the free-stream velocity, which is what
carried droplets have). `crates/case-writer/tests/real_adv_33_particle_relaxation.rs` (opt-in, real
OpenFOAM v2406) releases a particle at rest into a uniform flow and fits its relaxation time from
its velocity at 0.5, 1, 2 and 3 times the Stokes time `rho d^2 / (18 mu)`: 0.979, 0.983, 0.987 and
0.990 of it, errors of 2.1 to 1.0 percent against the 5 percent limit. The particle Reynolds number
there is at most 0.05 (scaled particle), so the drag is Stokes drag. Not covered: gravity settling
of sand, wall rebound (the walls stick), two-way coupling, and the dispersion by turbulence.

## The Study panel section

The Study panel has a Droplet tracking section under Study results. Its fields are the same as the
JSON file: the icing envelope and condition (5 fields), the free-stream speed, direction and static
pressure, the release window (origin, first side, count, optional second side for 3D, depth for 2D),
the time step, end time, gravity, droplet density and the release velocity (empty starts the
droplets at the free-stream velocity). Choose the case folder names the copy of the solved case; the
project's own case and a folder without `constant/polyMesh` are refused, because the files replace the
case's turbulence settings. Write droplet files writes the same files as the command. The section
lists the 5 condition fields and the analytical-ice mark above the button.
