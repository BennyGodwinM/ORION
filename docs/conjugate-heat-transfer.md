# Conjugate heat transfer: heated plate (ADV-29)

`case_writer::heated_plate` writes a two-region case for `chtMultiRegionSimpleFoam`: a solid
plate (`heSolidThermo`, constant conductivity) under a layer of still air (`heRhoThermo`,
constant density, no gravity). One `blockMesh` with blocks named `solid` and `fluid` is split by
`splitMeshRegions -cellZones -overwrite`; the interface patches `solid_to_fluid` and
`fluid_to_solid` use `compressible::turbulentTemperatureCoupledBaffleMixed` (`kappaMethod
solidThermo` / `fluidThermo`). A uniform heat flux enters the plate's bottom
(`externalWallHeatFluxTemperature`, mode flux) and the top of the air is held at `Tc`.

With no flow the heat crosses both layers by conduction, so the analytic temperatures are
`T_surface = Tc + q tf / kf` (the plate's top, the interface) and
`T_heated = T_surface + q ts / ks`.

`orion heated-plate CASE [--heat-flux --solid-thickness --solid-conductivity --fluid-thickness]`
writes the case; after `blockMesh`, `splitMeshRegions -cellZones -overwrite` and
`chtMultiRegionSimpleFoam`, `--report` prints the solved temperatures against the analytic ones.

## Real check

`cargo test -p case-writer --test real_adv_29_heated_plate -- --ignored --nocapture` (OpenFOAM
v2406; 1000 W/m^2, 10 mm plate of 1 W/(m K), 2 mm of air, Tc 300 K, 20 cells per layer, 2000
iterations): surface 375.851 K against 376.046 K, -0.26 percent of the 76 K rise (-0.05 percent of
the absolute temperature; limit 3); heated face -0.24 percent of the rise. By hand with 500 W/m^2
and a 16 W/(m K) plate: -0.22 percent.

Not covered: a plate cooled by flowing air (convective heat transfer against a Nusselt
correlation), radiation, transient heating, more than one solid, the GUI. The writer's gotchas:
the top-level `system/fvSchemes` must list empty scheme sections, and `constant/g` sits at the case
level, not in the region folder.
