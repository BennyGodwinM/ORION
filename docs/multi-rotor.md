# Several rotors and blade pitch (ADV-21, ADV-22)

## `orion multi-rotor CASE` (ADV-21)

Writes a box of air with several rotors side by side. Each rotor is a turning zone (one `MRFn`
entry per rotor in `constant/MRFProperties`) holding flat pitched blades. The blades are thin closed
plates in one `constant/triSurface/blades.stl`, one solid per blade, named `rotor<name>_blade<k>`.
Each blade is its own wall patch with its own `<patch>_forces` output, so every rotor's thrust is
the sum over its own blades only.

Options: `--rpm 1200,-1800` (one rate per rotor, a negative rate turns the other way), `--radius`,
`--blades`, `--pitch`, `--inflow` (m/s along +x, default 0: static thrust), `--revolutions`
(default 1, of the slowest rotor). A rotor that turns the other way gets mirrored blades, so all
rotors push the air the same way (+x; thrust is along -x on the blades).

Run `blockMesh`, `snappyHexMesh -overwrite`, `topoSet` and `pimpleFoam` in the case. Then
`orion multi-rotor CASE --report` prints every rotor's thrust, torque, power, `CT`, `CP` and the
revolutions it made. Code: `meshing::multi_rotor`; several zones: `meshing::rotor_zone`
(`zones_mrf_properties`, `validate_zones` refuses zones that overlap).

Real check (opt-in, 2 minutes: `crates/meshing/tests/real_adv_21_two_rotors.rs`, OpenFOAM v2406,
80k cells): 1200 rpm and 1800 rpm the other way, 0.2 m radius, 2 blades at 10 degrees, still air.
One revolution of the slow rotor (0.05 s) is 1.5 of the fast one. Thrust 0.501 N and 1.222 N (ratio
2.44 against 2.25 for speed squared, +8 percent, test limit 10 percent), torque 0.0397 and 0.0955
N m, both resisting. The run is a transient march from rest: one revolution is not a settled flow,
so these are start-up values, not steady performance.

## Blade pitch parameter (ADV-22)

In Case Setup, Study, Parameters, add a parameter of type "Blade pitch (collective)" and press
Set hinge. The row asks for the blade patch name, the number of blades, the first blade's pitch
axis (hinge point and axis), the rotor centre and the rotor axis. Blades are the patches
`<name>1` to `<name>N`; blade k's pitch axis is the first one turned k x 360 / N degrees about the
rotor axis. One pitch value turns every blade by that angle about its own axis, right-handed
about its axis, before the mesh is made again (the same way as a flap deflection).
Code: `meshing::control_surface::blade_hinges`.

Check (`test_adv_22_pitch_change_turns_each_blade_about_its_own_axis`): a 3-blade rotor, +2 degrees,
each blade measured from its vertices turns 2.00 degrees (limit 0.01) about its own axis, in the
same sense, and points on the pitch axis stay where they were.
