---
title: "Glossary"
---

# Glossary {#ch:glossary}

Terms are in alphabetical order. Symbols are defined where they first appear in the chapters, and repeated here. Units are SI.

Adverse pressure gradient
:   Pressure that rises in the flow direction. It slows the near-wall fluid and can cause separation. See Chapter 11.

Aspect ratio
:   Ratio of the longest to the shortest edge of a cell. The application's gate fails above 1000. See Chapter 12.

Asymptotic range
:   The range of mesh sizes in which the leading error term $C h^{p}$ dominates. The GCI is valid only there. The application tests it with the asymptotic ratio.

Atmosphere, standard
:   Reference air conditions: 1.225 kg/m^3^ and 288.15 K at sea level. The guide's examples use this density.

Background mesh
:   The regular hexahedral mesh that `blockMesh` builds around the body and that `snappyHexMesh` refines. See Chapter 12.

Blob
:   A large file, such as a geometry or mesh, stored once in the snapshot store under the SHA-256 hash of its content.

blockMesh
:   The OpenFOAM utility that fills a box with hexahedral cells from a dictionary.

Boundary condition
:   A statement of what a field does at the edge of the domain: a fixed value, a fixed gradient, or a mixture. See Chapter 10.

Boundary layer
:   The thin region next to a wall where velocity rises from zero to its outer value because of viscosity.

Boussinesq assumption
:   The assumption that the Reynolds stress is proportional to the mean strain rate, with the eddy viscosity as the factor.

Buckingham Pi theorem
:   A relation among $n$ variables with $k$ fundamental dimensions can be written with $n-k$ dimensionless groups.

Buffer layer
:   The region from $y^+\approx5$ to 30 between the viscous sublayer and the log layer. Neither wall treatment describes it well.

Castellated mesh
:   The first `snappyHexMesh` stage. It refines cells at the surface and removes cells inside the body.

Cell
:   One volume of the mesh. The solver stores one value of each field per cell.

Cell centre
:   The centroid of a cell, where the finite-volume method stores its values.

checkMesh
:   The OpenFOAM utility that measures mesh quality. The application parses its output for the quality gate.

Chord
:   The length of an airfoil or body along the flow direction. In the application, the extent of the geometry along $x$ in metres.

Closure problem
:   The averaged equations contain more unknowns than equations, because of the Reynolds stress. A turbulence model closes them.

Coefficient of drag $C_D$
:   Drag force divided by dynamic pressure times reference area. See Chapter 14.

Coefficient of lift $C_L$
:   Lift force divided by dynamic pressure times reference area.

Coefficient of moment $C_m$
:   Pitching moment divided by dynamic pressure times reference area times reference length.

Compressible flow
:   Flow in which density varies appreciably, normally above $\mathrm{Ma}=0.3$. Not offered by the application.

Continuity equation
:   Conservation of mass: $\nabla\cdot(\rho\mathbf{u})=-\partial\rho/\partial t$. For constant density, $\nabla\cdot\mathbf{u}=0$.

Continuum
:   The model in which a fluid has smooth fields of density, velocity and pressure, not molecules.

Control volume
:   A fixed region of space over which conservation laws are written.

Convection
:   Transport of a quantity by the flow. Also called advection.

Courant number
:   $\mathrm{Co}=U\Delta t/\Delta x$. The fraction of a cell that the flow crosses in one time step. It limits transient solvers.

Credibility record
:   The application's per-run list of four items: mesh convergence, iterative convergence, code verification basis and validation basis. See Chapter 15.

Decomposition
:   Splitting a mesh into subdomains, one per processor, for a parallel run. The application uses the `scotch` method.

Dirichlet condition
:   A boundary condition that fixes the value of a field.

Discretisation
:   Replacing a differential equation by algebraic equations on a mesh.

Discretisation error
:   The difference between the solution of the discretised equations and the exact solution of the model equations. It falls as the mesh is refined.

Drag
:   The component of the force on a body along the freestream direction.

Dynamic pressure
:   $q=\tfrac12\rho U^{2}$. The pressure scale of a moving flow, in Pa.

Dynamic viscosity
:   $\mu$, in Pa·s. The resistance of a fluid to shear.

Eddy viscosity
:   $\nu_t$. The viscosity-like quantity that stands for turbulent mixing in RANS models. Not a fluid property.

Expansion ratio
:   The ratio of the thickness of a boundary-layer cell to that of the cell below it.

Extrapolated value
:   The Richardson estimate of a result at zero cell size, $\phi_\text{ext}$.

Face
:   The surface that separates two cells, or a cell and the boundary.

Final residual
:   The residual after a linear solve. The application plots this one.

Finite-volume method
:   A discretisation that balances fluxes over each cell. It conserves exactly. See Chapter 13.

Flux
:   The amount of a quantity that crosses a face per unit time. The volumetric flux is $F=\mathbf{u}\cdot\mathbf{S}_f$.

Freestream
:   The undisturbed flow far from a body. Also the patch role for far-field boundaries.

Friction velocity
:   $u_\tau=\sqrt{\tau_w/\rho}$. The velocity scale of the near-wall region.

GAMG
:   Geometric-algebraic multigrid linear solver. The application uses it for pressure.

GCI
:   Grid Convergence Index. An uncertainty band on a result from three meshes, $F_s e_a/(r^p-1)$. See Chapter 15.

Gradient
:   The spatial derivative of a field, $\nabla\phi$.

Initial residual
:   The residual before a linear solve. It shows how far the non-linear iteration is from converged.

Inlet
:   A patch role. Fluid enters. The application fixes velocity and the turbulence values there.

Intensity, turbulence
:   $I=u'/U$. The root-mean-square velocity fluctuation as a fraction of the mean speed. Entered as a percentage.

Iterative error
:   The error that remains because the non-linear iteration has not fully converged.

k-epsilon
:   A two-equation turbulence model for $k$ and $\varepsilon$. The application's default.

k-omega SST
:   Menter's shear stress transport model. It blends k-omega near walls with k-epsilon away from them.

Kinematic pressure
:   $p/\rho$, in m^2^/s^2^. The pressure OpenFOAM's incompressible solvers use.

Kinematic viscosity
:   $\nu=\mu/\rho$, in m^2^/s. Air at 20 °C: $1.5\times10^{-5}$.

Kolmogorov scale
:   The smallest scale of turbulence, $\eta\sim L\,\mathrm{Re}^{-3/4}$, where viscosity dissipates energy.

Laminar flow
:   Smooth flow in layers, without turbulent mixing.

Large-eddy simulation (LES)
:   A method that resolves large eddies and models small ones. Not offered by the application.

Layer coverage
:   The share of wall faces that received boundary-layer cells, reported per patch after meshing.

Lift
:   The component of the force on a body perpendicular to the freestream direction.

Mach number
:   $\mathrm{Ma}=U/c$. The ratio of flow speed to the speed of sound.

Material point
:   A point placed in the fluid that tells `snappyHexMesh` which side of the surface to keep.

Mesh quality gate
:   The rule that locks Case Setup until `checkMesh` results pass or you record an override.

Moment centre
:   The point about which moments are taken. No default in the application.

Navier–Stokes equations
:   The momentum equations of a viscous fluid. See Chapter 10.

Neumann condition
:   A boundary condition that fixes the normal gradient of a field. Zero gradient is the common case.

Newtonian fluid
:   A fluid whose shear stress is proportional to the rate of shear.

No-slip condition
:   The fluid in contact with a wall has the wall's velocity.

Non-orthogonality
:   The angle between the line joining two cell centres and the normal of their shared face. The gate fails above 70°.

Numerical diffusion
:   Smearing of gradients caused by the discretisation. First-order upwind adds about $\tfrac12 U\Delta x$.

Observed order
:   The order of accuracy $p$ measured from three meshes.

Out-of-date mesh
:   A mesh that no longer matches the case inputs after a rollback or suppression. See Chapter 16.

Outlet
:   A patch role. Fluid leaves. The application fixes pressure to zero there.

Owner
:   For each face, the cell with the lower index. OpenFOAM stores meshes as owner and neighbour lists.

Patch
:   A named set of boundary faces that share a boundary condition.

PIMPLE
:   A pressure–velocity algorithm that combines PISO and SIMPLE.

PISO
:   A transient pressure–velocity algorithm with several pressure corrections per time step.

Pitch axis
:   The unit vector $\hat{\mathbf{l}}\times\hat{\mathbf{d}}$ about which pitching moment is measured.

Pressure coefficient
:   $C_p=(p-p_\infty)/q$. Equal to 1 at a stagnation point.

Project
:   The folder that holds a ORION case, its history, snapshots and recovery files.

RANS
:   Reynolds-averaged Navier–Stokes equations. They solve for the mean flow and model the turbulence.

Reference area
:   The area that scales force coefficients, $A_\text{ref}$.

Reference length
:   The length that scales the moment coefficient, $l_\text{ref}$.

Refinement level
:   The number of times a cell has been halved in each direction. Cell edge $=\Delta_0/2^L$.

Refinement ratio
:   The ratio $r$ of cell sizes between meshes in a convergence study.

Relaxation factor
:   The fraction $\alpha$ of a computed change that is applied in an iteration.

Residual
:   A measure of how far the current fields are from satisfying an equation.

Reynolds number
:   $\mathrm{Re}=UL/\nu$. The ratio of inertial to viscous forces.

Reynolds stress
:   The averaged product of velocity fluctuations. It acts as an extra stress in RANS.

Richardson extrapolation
:   Estimating the zero-cell-size result from results on meshes of known ratio.

Rollback
:   Returning the case to the state after a chosen change. Later changes stay in the log as rolled back. See Chapter 16.

Safety factor
:   The factor $F_s$ in the GCI. 1.25 for three meshes.

Scotch
:   A graph-partitioning method that OpenFOAM uses to decompose a mesh.

Separation
:   The detachment of the boundary layer from the wall, which produces a wake.

SIMPLE
:   Semi-Implicit Method for Pressure-Linked Equations. The iteration used for steady incompressible flow.

simpleFoam
:   The OpenFOAM steady incompressible solver used by OpenFOAM v2406 cases.

Skewness
:   The offset of the point where the centre-to-centre line crosses a face, relative to the face centre. The gate fails above 4.

snappyHexMesh
:   The OpenFOAM utility that builds a mesh around an imported surface in three stages.

Snapshot
:   A plain-text copy of the case inputs after one recorded change.

Spalart–Allmaras
:   A one-equation turbulence model. In the specification, not offered by the application.

Specific dissipation rate
:   $\omega$, in 1/s. The second variable of k-omega models.

Steady state
:   A flow that does not change with time. The only mode in the application.

Stokes flow
:   Flow at very low Reynolds number where inertia is negligible and the equations are linear.

Strain rate
:   The rate of deformation of fluid elements, $\overline{S}_{ij}=\tfrac12(\partial u_i/\partial x_j+\partial u_j/\partial x_i)$.

Suppression
:   Removing one change from the case by replay, while keeping its entry in the log.

Turbulent kinetic energy
:   $k$, in m^2^/s^2^. The kinetic energy of velocity fluctuations per unit mass.

Upwind scheme
:   A first-order scheme that takes face values from the upstream cell. Stable and diffusive.

Validation
:   Showing that the model equations describe the real flow, by comparison with experiment.

Verification
:   Showing that the equations are solved correctly, for example by a mesh study.

Viscous sublayer
:   The region next to a wall, $y^+<5$, where viscous stress dominates and $u^+=y^+$.

Wall function
:   A formula that bridges the near-wall region, so the first cell can lie in the log layer.

Wall shear stress
:   $\tau_w$. The tangential stress the fluid exerts on a wall.

Wedge
:   A constraint patch for axisymmetric cases, a thin slice of the domain.

$y^+$
:   $y^+=y\,u_\tau/\nu$. The dimensionless distance from a wall. See Chapter 11.

