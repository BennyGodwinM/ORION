# Atmospheric boundary layer inflow (ADV-17)

`case_writer::abl::AblSpec` is a neutral atmospheric boundary layer (Richards and Hoxey 1993):
reference speed `Uref` at height `Zref`, roughness length `z0`, displacement height `d`,
`kappa` 0.41, `Cmu` 0.09. It gives

- friction velocity `u* = kappa Uref / ln((Zref + z0) / z0)`,
- `U(z) = (u* / kappa) ln((z - d + z0) / z0)`, `k = u*^2 / sqrt(Cmu)`,
  `epsilon(z) = u*^3 / (kappa (z - d + z0))`,

and writes them as OpenFOAM's `atmBoundaryLayerInletVelocity`, `atmBoundaryLayerInletK` and
`atmBoundaryLayerInletEpsilon` (library `atmosphericModels`; heights are measured from the lowest
point of the inlet patch). The ground uses `atmNutkWallFunction` with the same `z0` (v2406 name;
the older `nutkAtmRoughWallFunction` no longer exists).

`orion abl-case CASE [--u-ref --z-ref --z0 --displacement]` writes a 2 km by 500 m 2D flat-terrain
case (100 x 50 cells, graded 20:1 toward the ground, slip top, `simpleFoam` k-epsilon, 300
iterations) and prints the profile.

## Real check

`cargo test -p case-writer --test real_adv_17_abl -- --ignored --nocapture` (OpenFOAM v2406):
the inlet speed at 10 face heights from 2.4 m to 399 m equals the log law to 0.0000 percent
(limit 1). Half-way down the domain after 300 iterations the profile is within 1.4 percent of the
log law (5.9 m +1.32, 19.5 m +1.39, 100 m +0.48, 399 m -0.47 percent); that horizontal
homogeneity is printed for information and is not part of ADV-17.

Not covered: stable or unstable stratification, a shear-driven top, terrain, the GUI.
