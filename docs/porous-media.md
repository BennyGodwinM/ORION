# Porous media and screens (ADV-30)

`case_writer::porous::PorousZone` writes an OpenFOAM `explicitPorositySource` fvOptions entry
with the Darcy-Forchheimer model for a `cellZone`. The momentum sink is
`S = -(mu d + rho |U| f / 2) U`, so uniform flow through a zone of length `L` loses
`dp = (mu d + rho |U| f / 2) U L`.

- Porous medium: `PorousZone::isotropic(zone, d, f)` (`d` in 1/m^2, `f` in 1/m), or per-axis
  `d`/`f` with the zone's axes `e1`, `e2`.
- Screen (wire mesh, perforated plate) of loss coefficient `K` (`dp = K rho U^2 / 2`):
  `PorousZone::screen(zone, K, t)`, a zone `t` thick with `f = K / t` along `e1` and 1000 times
  that across, so the flow goes through the screen.

The zone must span at least 3 cells along the flow (see below).

## Channel check

`orion porous-case CASE [--darcy --forchheimer --zone-length --screen-k --velocity]` writes a
1 m, 200-cell 1D channel of air (`simpleFoam`, laminar) with the zone in the middle and probes
before and after it; after `blockMesh` and `simpleFoam`, `--report` prints the measured drop
against the analytic value.

Real OpenFOAM v2406 (`cargo test -p case-writer --test real_adv_30_porous -- --ignored`):

| Case | measured | Darcy-Forchheimer | difference |
| --- | --- | --- | --- |
| zone, d 1e6, f 100, 0.2 m (40 cells), 1 m/s | 15.539 Pa | 15.600 Pa | -0.39 percent (limit 5) |
| screen K 2, 15 mm (3 cells), 3 m/s | 10.551 Pa | 10.800 Pa | -2.3 percent |
| screen K 2, 5 mm (1 cell), 3 m/s | 6.890 Pa | 10.800 Pa | -36 percent (refused now) |

Not covered: OpenFOAM's `porousBafflePressure` (a zero-thickness screen on a cyclic baffle),
multi-dimensional or anisotropic zones on the real solver, and the GUI.
