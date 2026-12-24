# Hypersonic blunt body, real gas and carbuncle check (ADV-01, ADV-08)

`orion blunt-body CASE` writes a Mach 10 half cylinder (2D, inviscid, `rhoCentralFoam`, a 30 km
atmosphere: 1197 Pa, 226.5 K, radius 10 mm, 120 cells round the body and 80 outward). The
stagnation line is a symmetry plane and the shoulder plane is a supersonic outflow. Run
`blockMesh`, `rhoCentralFoam` and `postProcess -func writeCellCentres -latestTime` in CASE, then
`orion blunt-body CASE --report` reads the shock stand-off distance from the stagnation line and
prints it against Billig's perfect-gas correlation (`Delta/R = 0.386 exp(4.67/M^2)` for a
cylinder; F. S. Billig, J. Spacecraft and Rockets 4(6), 822-823, 1967), the density ratio across
the shock, and the number of carbuncles.

Options: `--gas perfect|variable-cp`, `--flux kurganov|tadmor`, `--mach`, `--round-cells`,
`--outward-cells` (give the same cell counts to `--report`). Code: `meshing::blunt_body`; real
test (opt-in, about 10 minutes): `crates/meshing/tests/real_adv_01_blunt_body.rs`.

## The real-gas model

`GasModel::air_janaf` is dry air as a calorically imperfect ideal gas: the mole-weighted mix of N2,
O2 and Ar with their NASA/GRI-Mech JANAF fits (200 to 5000 K). Cp rises from 1005 J/(kg K) at 300 K
to about 1250 at 3000 K as the molecular vibration switches on, so gamma falls from 1.4 to about
1.28. It does NOT dissociate (real air does above about 2500 K), so it is the "variable specific
heat" half of ADV-01 and a lower bound on the real effect. OpenFOAM v2406 builds JANAF thermo only
with Sutherland transport, so the inviscid case uses a Sutherland `As` of 1e-20.

A gas that packs more mass behind the shock has it stand closer to the body (J. D. Anderson,
Hypersonic and High Temperature Gas Dynamics, 2nd ed., AIAA 2006, ch. 14).

## Measured on OpenFOAM v2406 (ADV-01 Passing)

| Gas | Stand-off (radii) | Density ratio |
|---|---|---|
| perfect, gamma 1.4 | 0.4036 (Billig 0.4045, -0.2 %) | 5.74 |
| variable Cp (JANAF) | 0.3227 (-20.0 % against perfect) | 7.19 |

The direction matches the published one (smaller stand-off). A 240 x 160 mesh gives 0.4030. At Mach
20 (120 x 80) the perfect gas gives 0.3860 against Billig 0.3905 (-1.2 %).

## ADV-08 carbuncle: not reproduced (In progress)

`count_carbuncles` reads the shock front on every grid line round the body and counts forward
bulges on the stagnation line (the front falling back by more than 1.5 cells); `--report` prints
the count and, when it is above 0, a warning that names the flux to switch to (Kurganov to
Tadmor, the more dissipative one; Tadmor to the Minmod limiter).

FINDING: no carbuncle appeared in any real run. Kurganov, Tadmor, van Leer, SuperBee and
limitedLinear reconstruction, Mach 10 on 120 x 80 and 240 x 160, Mach 20 on 120 x 80: every front
is smooth (0 carbuncles; the largest dip was 0.4 cell). rhoCentralFoam's only fluxes are the
Kurganov and Tadmor central schemes, which are the carbuncle-resistant kind (Roe and HLLC are the
ones that carbuncle). So ADV-08.1 (a warning on a known case) has no known case here to test. What
is built is the detector, the warning and the advice; what is missing is a case that triggers it.

## ADV-07: the shock-fitting aid (Passing)

`orion blunt-body CASE --shock-fit-from SOLVED` reads the bow shock of a solved blunt-body case
(run `postProcess -func writeCellCentres -latestTime` in it first) and writes CASE as a mesh fitted
to that shock, with the same gas, Mach number and schemes. Run `blockMesh`, `rhoCentralFoam` and
`postProcess -func writeCellCentres -latestTime` in CASE as usual; `--report` reads it with its own
cell counts. `orion blunt-body CASE --report --compare REFINED` compares it with a case of the
same body refined both ways. Code: `meshing::shock_fit`; real test (opt-in, about 6 minutes):
`crates/meshing/tests/real_adv_07_shock_fit.rs`.

A captured shock is smeared over two or three cells across it, so its thickness is set by the cell
size across the shock. Splitting the cells near the shock both ways (what a uniform refinement,
`refineMesh` or `dynamicRefineFvMesh` do) also splits them along it, which does not make the
shock thinner. The aid instead:

1. reads the shock curve from the solved pressure: on each grid line round the body, the outermost
   point where the pressure is halfway between the freestream and the line's peak, with the solved
   cell size there;
2. writes three blocks whose faces follow that curve: body to the band, a band of four solved
   cells each side of the shock, and a margin of three solved cells to an outer boundary that is
   fitted to the shock too;
3. splits the solved cells in two across the band only, and keeps the tangential count.

The check (ADV-07.1) counts the cells whose centres lie within four solved cells of the solved
shock curve on both meshes. The shock thickness is the maximum-slope thickness on the stagnation
line: the normal-shock density jump over the steepest density slope. The cell count must fall by
at least 30 percent while the thickness grows by no more than 10 percent (both limits fixed
before the first run).

### Measured on OpenFOAM v2406 (perfect gas, Mach 10)

| Mesh | Cells | Cells in the shock region | Thickness (radii) | Stand-off (radii) |
|---|---|---|---|---|
| solved coarse case | 60 x 40 = 2400 | | | |
| refined both ways | 120 x 80 = 9600 | 1958 | 0.01553 | 0.4036 |
| fitted (aid) | 60 x (14 + 16 + 3) = 1980 | 960 (-51.0 %) | 0.01554 (+0.1 %) | 0.4031 |

Averaged over the grid lines within 60 degrees of the stagnation line, the fitted shock is thinner
(0.02159 against 0.02288 radii): the band follows the solved cells, and the fitted grid lines meet
the shock more squarely. FINDING from the first run: a band of fixed width (the stagnation-line
cell size all round) gave only 28.8 percent fewer cells, because the refined mesh's radial cells
grow to more than twice the stagnation-line size at the shoulder while the fixed band kept them
small; the band now follows the solved cell size.

Limits: the aid works on the blunt-body case ORION writes (one block, or a fitted case), perfect
gas for the check. It does not move the mesh while the solver runs (that is `dynamicRefineFvMesh`,
MSH-15).
