---
title: "Meshing Theory"
---

# Meshing Theory {#ch:meshing-theory}

## What you will learn

- Why a mesh is needed and what limits its quality.
- The difference between [structured]{.idx} and unstructured meshes.
- What `blockMesh` builds and what the three stages of `snappyHexMesh` do.
- How refinement levels set cell size, and how distance shells and surface refinement place small cells.
- How boundary layers are specified, and how to choose the number of layers, the [expansion ratio]{.idx} and the final-layer thickness.
- What [non-orthogonality]{.idx}, skewness and aspect ratio measure, and what limits the application's quality gate applies.
- When and how to override the gate, and what the override records.

## Why a mesh

The finite-volume method of Chapter 13 replaces the continuous flow field by values stored in a finite number of **cells**. The mesh is the set of cells. It fixes where the solution has resolution, how well the discrete equations approximate the differential ones, and how well the iteration converges. Most of the effort in a CFD project goes into the mesh, and most unexplained errors trace back to it.

Three requirements pull against each other.

1. **Resolution.** Cells must be small where the flow changes quickly: boundary layers, shear layers, wakes, stagnation points.
2. **Quality.** Cells must be well shaped. Distorted cells degrade accuracy and slow or stop convergence.
3. **Cost.** Cell count sets memory and run time. The application caps the mesh at 50 000 000 cells.

## Structured and unstructured meshes

A **structured** mesh is addressed by indices $(i,j,k)$. Each interior cell has a fixed number of neighbours, and neighbour lookup is arithmetic. Structured meshes are efficient and give high quality for simple shapes. They are hard to fit to complex geometry.

An **unstructured** mesh stores connectivity explicitly: each cell lists its faces, and each face its two neighbouring cells. Cells can be any polyhedron. Unstructured meshes follow complex geometry and refine locally without propagating refinement to the far field. They need more memory per cell and give more variation in cell shape [@ferziger2002].

OpenFOAM stores every mesh in the unstructured form, with an **owner** and a **neighbour** cell for each internal face. Boundary faces have an owner only. A structured block is a special case of this format. The application uses two mesh generators.

| Tool | Produces | Used for |
|---|---|---|
| `blockMesh` | Hexahedral cells in one or more blocks | The background mesh, simple domains, 2D cases |
| `snappyHexMesh` | Hex-dominant mesh that fits an imported surface | Geometry from STL and similar files |

: Mesh generators in the application. {#tbl:generators}

## blockMesh and the background mesh

`blockMesh` fills a box with a regular grid of hexahedral cells. You give it the extent of the box and the number of cells along each axis. In the application the box is the **[background mesh]{.idx}**: the flow domain around the body, sized from the body's bounding box and the chord (the geometry's extent along $x$). The domain margins upstream and downstream are set in chords. Other axes take a flat margin of the upstream size.

For each axis the achieved cell size is

$$
\Delta = \frac{\ell}{\lceil \ell / \Delta_0 \rceil}
$$

where $\ell$ is the domain length along the axis, $\Delta_0$ the requested base cell size, and $\lceil\cdot\rceil$ rounds up to a whole number of cells. The achieved size is never larger than requested, and equals it only when the length is an exact multiple. The outer boundary is one patch, named `domain`, which takes the Freestream role (Chapter 10).

For a two-dimensional case, one axis has a single cell layer and its two faces form an `empty` patch. The solver does not solve in that direction.

## snappyHexMesh in three stages

`snappyHexMesh` builds a mesh around a surface in three steps (@fig:snappy-stages). The application runs all three: `castellatedMesh`, `snap` and `addLayers` are all on.

![The three snappyHexMesh stages: castellate, snap, add layers.[^ss]](img/figures/snappy-stages.svg){#fig:snappy-stages width=80%}

[^ss]: Schematic in 2D. Real meshes are 3D and the cell counts shown are not to scale.

**Stage 1: [castellated]{.idx} mesh.** Starting from the background mesh, the tool splits every cell that intersects the surface into 8 (in 3D). It repeats until the requested **refinement level** is reached. It then removes cells inside the body, using a **material point** you place in the fluid to decide which side to keep. The result is a stair-stepped boundary. It follows the body to within one cell.

**Stage 2: snap.** Points on the stair-stepped boundary are moved onto the surface. Relaxation and smoothing passes move interior points with them, to keep cell shapes acceptable. The mesh now matches the geometry. Cells at sharp edges may be heavily distorted.

**Stage 3: add layers.** Thin prism cells are grown from the surface into the flow. The mesh next to the wall is made fine in the normal direction without refining it in the other two. This is where the first cell height of Chapter 11 is set. The mesh is moved away from the wall to make room.

::: note
Layer addition is the most failure-prone stage. It needs the surface mesh from stage 2 to be good, and gives up locally where there is not room, for example in narrow gaps and at sharp convex edges. The application parses the `snappyHexMesh` log and reports the **[layer coverage]{.idx}** per patch: number of faces, average layers, thickness in metres, and the percentage of faces that received layers. Read it. Full coverage is a goal, not a guarantee.
:::

### Settings the application fixes

The application writes these `snappyHexMesh` parameters without exposing them for editing:

| Parameter | Value |
|---|---|
| `maxLocalCells` / `maxGlobalCells` | $10^{7}$ / $5\times10^{7}$ |
| `minRefinementCells` | 10 |
| `maxLoadUnbalance` | 0.10 |
| `nCellsBetweenLevels` | 3 |
| `resolveFeatureAngle` | 30° |
| `snapControls`: `nSmoothPatch`, `tolerance`, `nSolveIter`, `nRelaxIter`, `nFeatureSnapIter` | 3, 2.0, 30, 5, 10 |
| `implicitFeatureSnap` | on |

: Fixed `snappyHexMesh` parameters. {#tbl:fixed}

`nCellsBetweenLevels` 3 means that at least three cells separate cells of different refinement level, which makes the size change gradual.

## Refinement levels

A background cell of edge $\Delta_0$ at **refinement level** $L$ is split $L$ times. Each split halves the edge:

$$
\Delta_L = \frac{\Delta_0}{2^{L}}
$$

In 3D one level multiplies the cell count in the refined region by 8, and in 2D by 4. Levels are expensive. @fig:refinement-levels shows both ideas.

![Left: nested shells around a body, with level falling outward. Right: cell edge halves at each level.[^rl]](img/figures/refinement-levels.svg){#fig:refinement-levels width=80%}

[^rl]: Schematic. Edge lengths on the right follow $\Delta_L=\Delta_0/2^L$ with $\Delta_0=500$ mm.

For a base cell of 500 mm (19.7 in):

| Level | Cell edge (mm) | Cell edge (in) |
|---|---|---|
| 0 | 500 | 19.7 |
| 1 | 250 | 9.84 |
| 2 | 125 | 4.92 |
| 3 | 62.5 | 2.46 |
| 4 | 31.25 | 1.23 |
| 5 | 15.62 | 0.615 |
| 6 | 7.812 | 0.308 |
| 7 | 3.906 | 0.154 |
| 8 | 1.953 | 0.077 |

: Cell edge by level for a 500 mm base cell. {#tbl:levels}

The application allows levels up to 10 and at most 5000 background cells per axis.

### Surface refinement

Each surface region carries a **level pair** `(min max)`. The minimum applies everywhere on the region. The maximum applies at sharp features, where the angle between neighbouring surface faces exceeds `resolveFeatureAngle` (30°). The application sets both from the default described next, so the pair is equal unless you edit them.

The default rule, which applies when you have not chosen a size:

1. The base cell is half of the largest extent of the geometry's bounding box.
2. Each region's target cell is a tenth of the smallest bounding-box extent of that region.
3. The level is the smallest $L$ with $\Delta_0/2^{L}\le$ target.

For a wing box measuring $1000\times100\times200$ mm:

Base cell:
$$\Delta_0 = 1000/2 = 500\ \mathrm{mm}$$
Target cell:
$$\Delta_t = 100/10 = 10\ \mathrm{mm}$$
Smallest level meeting the target:
$$500/2^{5} = 15.6\ \mathrm{mm} > 10,\qquad 500/2^{6} = 7.81\ \mathrm{mm} \le 10 \;\Rightarrow\; L=6$$

The surface mesh ends at level 6 with cells 7.8125 mm (0.308 in) wide. The application also adds automatic refinement near the surface: at level $k$ the refined region extends to a distance $\Delta_0/2^{k-1}$ from the surface.

Source: meshing crate, resolution defaults. The 1/10 rule is a starting point and not a result.

### Distance shells

Surface refinement alone leaves a sudden jump from fine cells at the wall to coarse cells a few cells away. **Refinement shells** add progressively coarser levels in bands around the body, and are the main way to resolve wakes and gradients away from the wall. They are off by default.

With $n$ shells (1 to 5), an inner distance $d_1$ and a growth ratio $g>1$, shell $k$ reaches

$$
d_k = d_1\,g^{\,k-1}
$$

from the surface at level $L_{max}-k$. Where a shell overlaps the near-surface refinement, the higher level wins. Before a run the application estimates the cell count and compares it against the 50 000 000 limit.

Other refinement zones: a box, sphere, cylinder or closed surface, each with a level. Default placement for the refinement box is a margin of 0.5 chord around the body and 1.5 chords downstream, to capture the wake.

### Choosing sizes in practice

| Region | Typical cell size relative to body length $L$ |
|---|---|
| Far field | $L/5$ to $L$ |
| Wake and shear layers | $L/50$ to $L/100$ |
| Surface, smooth regions | $L/100$ to $L/200$ |
| Surface, leading edges, sharp corners, small gaps | at least 3 cells across the feature |

: Starting cell sizes. These are rules of thumb. Validate with the mesh study of Chapter 15. {#tbl:sizes}

## Boundary layers

Chapter 11 described why the first cell matters. The layer settings define how the mesh grows from it. The application writes these `addLayers` parameters, which you can edit:

| Parameter | Default | Allowed range | Meaning |
|---|---|---|---|
| `nSurfaceLayers` | 3 | 1 to 50 | Number of prism layers |
| `expansionRatio` | 1.2 | 1 to 3 | Thickness of each layer divided by the one below it |
| `finalLayerThickness` | 0.3 | $(0,1]$ | Outer layer thickness, as a fraction of the local cell size |
| `minThickness` | 0.1 | $(0,\text{final}]$ | Layers thinner than this fraction are abandoned |

: Layer settings. All thicknesses are relative (`relativeSizes true`). {#tbl:layers}

The defaults are three layers with a 1.2 expansion ratio, the values used in the OpenFOAM `motorBike` tutorial. They suit a wall-function mesh. For a wall-resolved mesh they give too few layers.

### Layer geometry

If the first layer has thickness $t_1$ and each next layer is $r$ times thicker, layer $i$ has thickness

$$
t_i = t_1\,r^{\,i-1}
$$

and $N$ layers together span

$$
T = t_1\,\frac{r^{N}-1}{r-1}
$$

The final layer is $t_N=t_1 r^{N-1}$. The application takes $t_N$, not $t_1$, as a fraction $f$ of the local cell size $\Delta$ next to the layer region:

$$
t_N = f\,\Delta,\qquad t_1 = \frac{f\,\Delta}{r^{\,N-1}}
$$

The usual advice is to make $t_N$ comparable to the cell size just outside the layers, so that the transition from prism cells to the core mesh is smooth. $f$ near 0.3 to 1 does this.

::: tip
Keep the expansion ratio at or below 1.2 for a wall-resolved mesh and below 1.3 for a wall-function mesh. Table @tbl:expansion gives the ranges.
:::

| Expansion ratio $r$ | Effect |
|---|---|
| 1.0 to 1.1 | Smooth. Needs many layers to reach a given thickness. |
| 1.1 to 1.2 | Usual range for wall-resolved boundary layers. |
| 1.2 to 1.3 | Acceptable for wall functions and for gradual transitions. |
| above 1.3 | Large jump between neighbours. Reduces accuracy and layer-addition success. |

: Expansion ratio guidance. {#tbl:expansion}

### From a $y^+$ target to layer settings

You cannot type $t_1$ into the application. You choose $N$, $r$ and $f$, and $t_1$ follows. Work backwards from the $y^+$ target:

::: example
**Wall-resolved layers for the 50 m/s plate.** From Chapter 11, $y^+=1$ needs the first cell centre at $y_1=7.69\times10^{-6}$ m. Take the base cell $\Delta_0=500$ mm, surface level 6, so $\Delta=7.8125$ mm. Choose $f=0.3$ and $r=1.2$.

Final-layer thickness:
$$t_N = 0.3\times7.8125 = 2.344\ \mathrm{mm}$$
First-layer thickness. The first cell centre sits at half the thickness of the first layer, so $t_1 = 2y_1$:
$$t_1 = 2\times7.69\times10^{-6} = 1.54\times10^{-5}\ \mathrm{m}$$
Number of layers from $t_N = t_1 r^{N-1}$:
$$N = 1+\frac{\ln(t_N/t_1)}{\ln r} = 1+\frac{\ln(152.3)}{\ln 1.2} = 28.6$$
Round up to $N=29$. Then the first layer is:
$$t_1 = \frac{2.344\times10^{-3}}{1.2^{28}} = 1.42\times10^{-5}\ \mathrm{m}$$
First-centre $y^+$ with the new $t_1$:
$$y^+ = \frac{t_1/2}{y_1}\times1 = \frac{7.1\times10^{-6}}{7.69\times10^{-6}} = 0.92$$
Total thickness of the 29 layers:
$$T = 1.42\times10^{-5}\times\frac{1.2^{29}-1}{0.2} = 14.0\ \mathrm{mm}$$
Compare with the turbulent flat-plate boundary-layer thickness at the trailing edge, $\delta\approx0.37\,L\,\mathrm{Re}_L^{-1/5} = 18.3$ mm [@schlichting2017]. The layers span 76 % of it.
:::

Assumptions: the estimate of $t_1 = 2y_1$ treats the first cell centre as half the layer thickness. The thickness in a real mesh varies along the surface. The achieved $y^+$ must be read from the solved case.

A wall-function mesh for the same case needs far fewer layers. With $y^+=30$ ($y_1=0.23$ mm) and a final layer of 2.3 mm, $r=1.2$:

Layers:
$$N = 1+\frac{\ln(2.344/0.462)}{\ln1.2} = 1+\frac{1.624}{0.1823} = 9.9\approx 10$$

Compare this with the default of 3. The default does not span the boundary layer. It gives a modest wall refinement, which is acceptable for coarse screening only.

The total thickness of a stack with the first layer $7.69\times10^{-6}$ m and ratio 1.2 grows quickly with $N$. These totals show how many layers the thickness of a boundary layer needs.

| Layers $N$ | Last layer (m) | Total (m) |
|---|---|---|
| 10 | $3.97\times10^{-5}$ | $2.00\times10^{-4}$ |
| 15 | $9.87\times10^{-5}$ | $5.54\times10^{-4}$ |
| 20 | $2.46\times10^{-4}$ | $1.44\times10^{-3}$ |
| 25 | $6.1\times10^{-4}$ | $3.63\times10^{-3}$ |

: Layer stacks with $t_1 = 7.69\times10^{-6}$ m and $r=1.2$. {#tbl:stack}

### Other layer controls

The application also writes these `addLayers` parameters, with these values: `nGrow 0`, `featureAngle 60`, `slipFeatureAngle 30`, `nRelaxIter 3`, `nSmoothSurfaceNormals 1`, `nSmoothNormals 3`, `nSmoothThickness 10`, `maxFaceThicknessRatio 0.5`, `maxThicknessToMedialRatio 0.3`, `minMedialAxisAngle 90`, `nBufferCellsNoExtrude 0`, `nLayerIter 50`. `featureAngle 60` stops layer growth on edges sharper than 60° rather than distorting the mesh. `maxThicknessToMedialRatio 0.3` limits layer thickness to 0.3 of the local distance to the medial axis, which keeps layers from colliding in thin gaps.

## Mesh quality

A cell with perfect shape is a cube. Real cells are not. Three metrics, reported by `checkMesh`, describe the shape (@fig:quality-metrics).

![The geometry of non-orthogonality, skewness and aspect ratio.[^qm]](img/figures/quality-metrics.svg){#fig:quality-metrics width=80%}

[^qm]: Definitions as used by OpenFOAM `checkMesh` [@jasak1996].

**[Non-orthogonality]{.idx}.** For two cells sharing a face, let $\mathbf{d}$ join their centres and $\mathbf{n}$ be the unit normal of the shared face. Non-orthogonality is the angle

$$
\theta = \arccos\!\left(\frac{\mathbf{d}\cdot\mathbf{n}}{|\mathbf{d}|}\right)
$$

The diffusive flux is computed from the gradient along $\mathbf{d}$. When $\theta>0$ a correction is needed for the part of the gradient normal to the face. The larger $\theta$, the larger the correction, and the less stable and accurate the solution.

**[Skewness]{.idx}.** The line $\mathbf{d}$ between two cell centres should pass through the centre of the shared face. Skewness is the distance from where it does cross the face to the face centre, divided by $|\mathbf{d}|$. A skew mesh interpolates values to the face inaccurately, which creates numerical diffusion and error.

**Aspect ratio.** The ratio of the longest cell edge to the shortest. Boundary-layer cells are deliberately high-aspect-ratio. In a wall-resolved mesh, aspect ratios of several hundred are normal near the wall. The harm depends on whether the stretching is aligned with the flow.

| Metric | Good | Acceptable | Application gate |
|---|---|---|---|
| Max non-orthogonality | below 40° | 40° to 70° | fails above 70° |
| Max skewness | below 1 | 1 to 4 | fails above 4 |
| Max aspect ratio | below 100 (outside layers) | up to 1000 | fails above 1000 |
| Min volume ratio | at least 0.1 | at least 0.01 | fails below 0.01 |
| Min cell volume | positive | positive | fails if zero or negative |

: Mesh-quality limits. "Good" and "Acceptable" are rules of thumb. The last column is the check applied by the application. {#tbl:quality}

The gate limits follow what OpenFOAM's `checkMesh` uses. For non-orthogonality, `checkMesh` only warns above 70°, but the application treats that as a failure.

Three further checks are reported but never fail the gate. They come from the `-allGeometry` option of `checkMesh`: face tetrahedral quality, cell determinant (flagged below 0.001), concave cells and interpolation weight (flagged below 0.05). They give detail to read when a solve is unstable.

## The mesh-quality gate

The Mesh workspace runs `checkMesh` after meshing and parses its output. The **gate** is the rule that turns that output into permission to proceed. The **Case Setup** tab stays locked until the mesh passes the gate or you record an override.

A mesh passes the gate when no mesher stage failed, the check list is not empty, and every check passes. An empty list means `checkMesh` did not run, and that does not count as a pass. The "named patches" check, which confirms that every patch has a name the case needs, cannot be overridden: the case cannot be written without it.

If cells fail, the failed cells can be highlighted in the 3D view, taken from the `checkMesh` sets. For non-orthogonal cells that cluster at sharp features, the application suggests raising the surface level by one. That reduces the size mismatch at the feature and often removes the worst cells.

### Override

You may choose to continue with a failed check. A mesh with a handful of cells at 72° may give a perfectly good result, and you may know why. The **Override [mesh-quality gate]{.idx}?** dialog asks for a justification, and Cancel is its default button. The override is written to the change history as a `mesh_quality_override` entry with your text (Chapter 16), and the credibility record notes it. Do not use it to hide a mesh that is poor; use it when you have looked at where the bad cells are and judged the risk.

::: warning
Cells that fail the gate do not mean the run will fail. They mean the numerical error in their neighbourhood is larger and harder to estimate. Check the residual history and compare the results with a refined mesh (Chapter 15) before relying on them.
:::

### Parallel meshing

With one core the application runs `snappyHexMesh` in serial. With more it runs `decomposePar`, `snappyHexMesh -parallel` and `reconstructParMesh`. The default is the number of physical cores minus one. The mesh produced in parallel is not identical to the serial one, since the decomposition changes where cell splits happen. Treat the core count as a project setting: it appears in the change history.

## Key points

- The mesh sets resolution, quality and cost. The application caps the cell count at 50 000 000.
- `blockMesh` builds the hexahedral background mesh. `snappyHexMesh` castellates, snaps and adds layers. Layer addition fails locally. Read the coverage report.
- Refinement level $L$ gives cell size $\Delta_0/2^L$. A level costs a factor 8 (3D) or 4 (2D) in the refined region.
- Defaults: base is half the largest extent, target is a tenth of the smallest extent per region.
- Layers are set by $N$, $r$ and $f$. The first layer is $t_1 = f\Delta/r^{N-1}$. The defaults (3, 1.2, 0.3) suit wall functions only.
- Gate limits: non-orthogonality 70°, skewness 4, aspect ratio 1000, volume ratio 0.01.
- An override needs a justification and is recorded in the change history.

## Check your understanding

1. A base cell of 400 mm is refined to level 5. What is the cell edge, and by how much does one extra level increase the cell count in a refined 3D region?
2. A layer stack has $N=12$, $r=1.15$ and a final layer of 1.2 mm. What is $t_1$?
3. A `checkMesh` run reports maximum non-orthogonality 68° and maximum skewness 5.2. Does the mesh pass the gate?
4. Why does the application not let you type the first-layer thickness directly?
5. What does a refinement shell do that surface refinement does not?

::: note
**Answers.**

1. $400/2^{5} = 12.5$ mm. One level splits each cell into 8, so the count increases by a factor 8.
2. $t_1 = t_N/r^{N-1} = 1.2/1.15^{11} = 1.2/4.652 = 0.258$ mm.
3. No. Non-orthogonality 68° is below the 70° limit, but skewness 5.2 is above 4. The mesh fails and can proceed only with an override.
4. The mesher takes layer sizes relative to the local cell size. The application therefore asks for the number of layers, expansion ratio and final-layer fraction, and the first thickness follows.
5. It places finer cells in a volume around the body, not only on the surface. This keeps the size change gradual and resolves flow features, such as a wake, away from the wall.
:::
