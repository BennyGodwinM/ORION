# Flat plate transition (ADV-14)

`orion flat-plate CASE` writes the ERCOFTAC T3A flat plate (U 5.4 m/s, nu 1.5e-5, 3.3 percent
freestream turbulence, viscosity ratio 12, a 1.2 m plate, 35 712 cells, `simpleFoam` with the
Langtry-Menter `kOmegaSSTLM` transition model). Run `blockMesh`, `simpleFoam` (about a minute) and
`postProcess -func writeCellCentres -latestTime`, then `orion flat-plate CASE --report`.
Options: `--tu` (the freestream turbulence level in percent, 0.3 to 10), `--speed`, `--length`,
`--cell-x`. The inlet `k`, `omega` and `ReThetat` follow from the level. Code:
`meshing::flat_plate_transition`; real tests (opt-in): `crates/meshing/tests/real_adv_14_transition.rs`.

The transition point is the first minimum of the skin friction that is followed by a rise of 10
percent. It is compared with the empirical correlation of Mayle (1991) for bypass transition,
`Re_theta,s = 400 Tu^(-5/8)` (Tu in percent): the solution's own momentum-thickness Reynolds number
and local freestream turbulence level (from `k` above the layer) say where the layer reaches that
value. Mayle was chosen before the run because T3A is bypass transition at 1 to 3 percent; the
report also prints Langtry-Menter's own freestream correlation, Abu-Ghannam and Shaw (1980) and
the T3A experiment (skin-friction minimum at 0.395 m, Savill 1993).

## Measured on OpenFOAM v2406

Transition at 0.346 m (Re_theta 251, Tu 1.98 percent). Mayle puts it at 0.380 m (error -9 percent,
limit 15), Langtry-Menter at 0.403 m, the experiment at 0.395 m (-12 percent). Abu-Ghannam and
Shaw gives 0.555 m: it is a correlation for natural transition at low turbulence and does not fit
T3A. Doubling the streamwise cells and adding 25 percent more across the height moves the
transition point by +4.2 percent (limit 5).

## Not done

A choice of transition model in the GUI (v2406 has only `kOmegaSSTLM` among its RAS models), the
OpenFOAM 11 run, pressure gradients, and the Case Setup field for the freestream level.
