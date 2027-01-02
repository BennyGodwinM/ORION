---
title: "Example guides"
---

# Example guides {#ch:example-guides}

The example pack is a separate download from this guide. The installer offers it as the optional component **Example cases** and puts it in the `examples` folder of the installation. Each example is a small case with one goal. Copy the example's folder to a place of your own before you run it.

The quickest way in is **File > Open Example…**, also in the **Project** menu and on the Geometry step. It lists the installed examples by solver. It copies the one you pick to **Documents > ORION > Examples** and opens the copy on **Run & Monitor**. There, **Run** makes the mesh and solves.

To follow a guide by hand instead, open the example's case in ORION with **File > Import OpenFOAM Case…**. Then run the listed commands in order, in the case folder, in your OpenFOAM terminal (WSL2). No file needs editing.

## icoFoam

### Laminar flow in a channel (OpenFOAM v2406)

**Goal.** Find the largest velocity of a slow laminar flow in a channel.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `icofoam-channel/icofoam-channel.case`.
2. In `icofoam-channel.case`, run `blockMesh`.
3. In `icofoam-channel.case`, run `icoFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 0.1423 m/s, within 5 percent.

### Laminar flow over a backward-facing step (OpenFOAM v2406)

**Goal.** Find the largest velocity of a slow laminar flow over a backward-facing step.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `icofoam-step/icofoam-step.case`.
2. In `icofoam-step.case`, run `blockMesh`.
3. In `icofoam-step.case`, run `icoFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 0.1448 m/s, within 5 percent.

## simpleFoam

### Steady turbulent flow in a channel (OpenFOAM v2406)

**Goal.** Find the largest velocity of a steady turbulent flow in a channel.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `simplefoam-channel/simplefoam-channel.case`.
2. In `simplefoam-channel.case`, run `blockMesh`.
3. In `simplefoam-channel.case`, run `simpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 10.38 m/s, within 5 percent.

### Steady turbulent flow over a backward-facing step (OpenFOAM v2406)

**Goal.** Find the largest velocity of a steady turbulent flow over a backward-facing step.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `simplefoam-step/simplefoam-step.case`.
2. In `simplefoam-step.case`, run `blockMesh`.
3. In `simplefoam-step.case`, run `simpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 10.46 m/s, within 5 percent.

## pimpleFoam

### Turbulent flow marched in time in a channel (OpenFOAM v2406)

**Goal.** Find the largest velocity after three flow-through times in a channel.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `pimplefoam-channel/pimplefoam-channel.case`.
2. In `pimplefoam-channel.case`, run `blockMesh`.
3. In `pimplefoam-channel.case`, run `pimpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 10.38 m/s, within 5 percent.

### Turbulent flow marched in time over a backward-facing step (OpenFOAM v2406)

**Goal.** Find the largest velocity after three flow-through times over a backward-facing step.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `pimplefoam-step/pimplefoam-step.case`.
2. In `pimplefoam-step.case`, run `blockMesh`.
3. In `pimplefoam-step.case`, run `pimpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 10.48 m/s, within 5 percent.

## rhoPimpleFoam

### Compressible flow of air in a channel (OpenFOAM v2406)

**Goal.** Find the largest velocity of a compressible air flow in a channel.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `rhopimplefoam-channel/rhopimplefoam-channel.case`.
2. In `rhopimplefoam-channel.case`, run `blockMesh`.
3. In `rhopimplefoam-channel.case`, run `rhoPimpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 51.33 m/s, within 5 percent.

### Compressible flow of air over a backward-facing step (OpenFOAM v2406)

**Goal.** Find the largest velocity of a compressible air flow over a backward-facing step.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `rhopimplefoam-step/rhopimplefoam-step.case`.
2. In `rhopimplefoam-step.case`, run `blockMesh`.
3. In `rhopimplefoam-step.case`, run `rhoPimpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 62.96 m/s, within 5 percent.

## rhoCentralFoam

### Supersonic flow in a channel (OpenFOAM v2406)

**Goal.** Find the highest pressure of the weak waves in a supersonic channel flow.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `rhocentralfoam-channel/rhocentralfoam-channel.case`.
2. In `rhocentralfoam-channel.case`, run `blockMesh`.
3. In `rhocentralfoam-channel.case`, run `rhoCentralFoam`.
4. Look at the field `p` at the last time.

**Expected result.** The largest value of `p` is 103600 Pa, within 0.5 percent.

### Supersonic flow over a forward-facing step (OpenFOAM v2406)

**Goal.** Find the highest pressure in a supersonic flow over a forward-facing step.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `rhocentralfoam-forward-step/rhocentralfoam-forward-step.case`.
2. In `rhocentralfoam-forward-step.case`, run `blockMesh`.
3. In `rhocentralfoam-forward-step.case`, run `rhoCentralFoam`.
4. Look at the field `p` at the last time.

**Expected result.** The largest value of `p` is 837400 Pa, within 5 percent.

## buoyantFoam

### Warm walls in a channel (OpenFOAM v2406)

**Goal.** Find the highest air temperature between warm walls in a channel.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `buoyantfoam-channel/buoyantfoam-channel.case`.
2. In `buoyantfoam-channel.case`, run `blockMesh`.
3. In `buoyantfoam-channel.case`, run `buoyantPimpleFoam`.
4. Look at the field `T` at the last time.

**Expected result.** The largest value of `T` is 305.5 K, within 1 percent.

### Warm walls over a backward-facing step (OpenFOAM v2406)

**Goal.** Find the highest air temperature between warm walls over a backward-facing step.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `buoyantfoam-step/buoyantfoam-step.case`.
2. In `buoyantfoam-step.case`, run `blockMesh`.
3. In `buoyantfoam-step.case`, run `buoyantPimpleFoam`.
4. Look at the field `T` at the last time.

**Expected result.** The largest value of `T` is 307.7 K, within 1 percent.

## interFoam

### Water flowing into air in a channel (OpenFOAM v2406)

**Goal.** Find how much of the domain holds water after 0.1 s in a channel.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `interfoam-channel/interfoam-channel.case`.
2. In `interfoam-channel.case`, run `blockMesh`.
3. In `interfoam-channel.case`, run `interFoam`.
4. Look at the field `alpha.water` at the last time.

**Expected result.** The average over the cells of `alpha.water` is 0.5 (fraction), within 2 percent.

### Water flowing into air over a backward-facing step (OpenFOAM v2406)

**Goal.** Find how much of the domain holds water after 0.1 s over a backward-facing step.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `interfoam-step/interfoam-step.case`.
2. In `interfoam-step.case`, run `blockMesh`.
3. In `interfoam-step.case`, run `interFoam`.
4. Look at the field `alpha.water` at the last time.

**Expected result.** The average over the cells of `alpha.water` is 0.2 (fraction), within 2 percent.

## reactingFoam

### Methane flame in a channel (OpenFOAM v2406)

**Goal.** Find the flame temperature of a lean methane flame in a channel.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `reactingfoam-channel/reactingfoam-channel.case`.
2. In `reactingfoam-channel.case`, run `blockMesh`.
3. In `reactingfoam-channel.case`, run `reactingFoam`.
4. Look at the field `T` at the last time.

**Expected result.** The largest value of `T` is 2167 K, within 2 percent.

### Methane flame over a backward-facing step (OpenFOAM v2406)

**Goal.** Find the flame temperature of a lean methane flame over a backward-facing step.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `reactingfoam-step/reactingfoam-step.case`.
2. In `reactingfoam-step.case`, run `blockMesh`.
3. In `reactingfoam-step.case`, run `reactingFoam`.
4. Look at the field `T` at the last time.

**Expected result.** The largest value of `T` is 2167 K, within 2 percent.

## Hypersonic and high-speed flow

### Bow shock on a blunt body (OpenFOAM v2406)

**Goal.** Find the highest pressure in front of a blunt body at Mach 10.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `blunt-body/blunt-body.case`.
2. In `blunt-body.case`, run `blockMesh`.
3. In `blunt-body.case`, run `rhoCentralFoam`.
4. Look at the field `p` at the last time.

**Expected result.** The largest value of `p` is 153900 Pa, within 5 percent.

### Oblique shock on a wedge (OpenFOAM v2406)

**Goal.** Find the highest pressure behind the shock of a Mach 3 wedge.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `wedge-shock/wedge-shock.case`.
2. In `wedge-shock.case`, run `blockMesh`.
3. In `wedge-shock.case`, run `rhoCentralFoam`.
4. Look at the field `p` at the last time.

**Expected result.** The largest value of `p` is 371600 Pa, within 5 percent.

## Subsonic, transonic, and low-speed flow

### Flow around a NACA 0012 airfoil (OpenFOAM v2406)

**Goal.** Find the largest velocity around a NACA 0012 airfoil at 4 degrees.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `airfoil/airfoil.case`.
2. In `airfoil.case`, run `blockMesh`.
3. In `airfoil.case`, run `simpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 74.36 m/s, within 5 percent.

### Boundary layer on a flat plate (OpenFOAM v2406)

**Goal.** Find the largest velocity of the flow over a flat plate with transition.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `flat-plate/flat-plate.case`.
2. In `flat-plate.case`, run `blockMesh`.
3. In `flat-plate.case`, run `simpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 5.735 m/s, within 5 percent.

## Rotors, propellers, wind turbines, and fans

### Rotor as an actuator disk (OpenFOAM v2406)

**Goal.** Find the largest velocity around a rotor modelled as a disk.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `actuator-disk/actuator-disk.case`.
2. In `actuator-disk.case`, run `blockMesh`.
3. In `actuator-disk.case`, run `simpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 10.54 m/s, within 5 percent.

### Wing as an actuator line (OpenFOAM v2406)

**Goal.** Find the largest velocity around a wing modelled as a line of forces.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `actuator-line/actuator-line.case`.
2. In `actuator-line.case`, run `blockMesh`.
3. In `actuator-line.case`, run `topoSet`.
4. In `actuator-line.case`, run `simpleFoam`.
5. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 12.07 m/s, within 5 percent.

## Moving bodies and coupled physics

### Heat through a plate into air (OpenFOAM v2406)

**Goal.** Find the highest plate temperature when heat crosses a plate into air.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `heated-plate/heated-plate.case`.
2. In `heated-plate.case`, run `blockMesh`.
3. In `heated-plate.case`, run `splitMeshRegions -cellZones -overwrite`.
4. In `heated-plate.case`, run `chtMultiRegionSimpleFoam`.
5. Look at the field `solid/T` at the last time.

**Expected result.** The largest value of `solid/T` is 385.6 K, within 1 percent.

### Heat through a conductive plate into air (OpenFOAM v2406)

**Goal.** Find how a plate that conducts heat well changes its highest temperature.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `heated-plate-conductive/heated-plate-conductive.case`.
2. In `heated-plate-conductive.case`, run `blockMesh`.
3. In `heated-plate-conductive.case`, run `splitMeshRegions -cellZones -overwrite`.
4. In `heated-plate-conductive.case`, run `chtMultiRegionSimpleFoam`.
5. Look at the field `solid/T` at the last time.

**Expected result.** The largest value of `solid/T` is 376.5 K, within 1 percent.

## Acoustics, icing, combustion, and particles

### Pressure pulse leaving an outlet (OpenFOAM v2406)

**Goal.** Find the highest pressure left after a pulse has left through the outlet.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `acoustic-pulse/acoustic-pulse.case`.
2. In `acoustic-pulse.case`, run `blockMesh`.
3. In `acoustic-pulse.case`, run `rhoCentralFoam`.
4. Look at the field `p` at the last time.

**Expected result.** The largest value of `p` is 101325.015 Pa, within 0.01 percent.

### Flow for icing on a cylinder (OpenFOAM v2406)

**Goal.** Find the largest velocity around a cylinder in icing conditions.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `icing-cylinder/icing-cylinder.case`.
2. In `icing-cylinder.case`, run `blockMesh`.
3. In `icing-cylinder.case`, run `simpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 72.71 m/s, within 5 percent.

**Note.** The mesh is the upper half of the cylinder with a symmetry plane on y = 0. On the full circle the flow at this Reynolds number (about 420,000) sheds vortices and has no steady solution; the answer changed with the number of cores. The symmetry plane holds the wake symmetric, so the steady solver converges and gives the same answer on one or three cores. It leaves out the unsteady vortex street and its swinging lift, and any asymmetric flow or ice shape; read the drag, not the lift of the half body. The droplets are released over the upper half of the stream and tracked through the converged flow, held fixed.

## Internal flow and pipes

### Cavitation in a venturi (OpenFOAM v2406)

**Goal.** Find the largest time-averaged velocity in the throat of a venturi.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `venturi/venturi.case`.
2. In `venturi.case`, run `blockMesh`.
3. In `venturi.case`, run `interPhaseChangeFoam`.
4. Look at the field `UMean` at the last time.

**Expected result.** The largest magnitude of `UMean` is 20.5 m/s, within 5 percent.

**Note.** The cavity at the throat grows and collapses, so the velocity changes all the time. Its largest value swings between about 21 and 40 m/s from one write to the next. The value at the end time changed with the number of cores. The case therefore averages the velocity in time from 0.05 s to the end (UMean), and the expected value is the largest time-averaged velocity. It agrees within 0.1 percent on one and three cores. The averaged field does not show the peaks of single instants.

### Water flow in a pipe (OpenFOAM v2406)

**Goal.** Find the largest velocity of water in a straight pipe.

1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `water-pipe/water-pipe.case`.
2. In `water-pipe.case`, run `blockMesh`.
3. In `water-pipe.case`, run `simpleFoam`.
4. Look at the field `U` at the last time.

**Expected result.** The largest magnitude of `U` is 1.232 m/s, within 5 percent.
