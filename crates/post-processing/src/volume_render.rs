//! PST-03: volume rendering. A cell field is sampled onto a regular grid of voxels, then each
//! screen pixel's ray is marched through the grid, adding up colour and opacity from a transfer
//! function (emission and absorption, front to back). The result is an RGBA image that the
//! Post-Processing 3D view draws over the viewport.
//!
//! A voxel takes the value of the mesh cell that contains its centre (the cell's faces are
//! treated as planes, which is exact for convex cells: hexahedra, tetrahedra, prisms and most
//! polyhedra). A voxel centre inside no cell (outside the domain, or inside a body) is empty and
//! lets the ray through. Rays use trilinear interpolation between voxel centres, leaving out
//! the empty ones. ParaView's GPU ray-caster interpolates and shades differently, so pixel values
//! differ slightly; the grid resolution (default 48 voxels on the longest side) sets the detail.

use crate::vtk_export::ExportMesh;

/// The default number of voxels along the grid's longest side.
pub const DEFAULT_RESOLUTION: usize = 48;
/// The most voxels along the longest side (a 96 x 96 x 96 grid is about 7 MB).
pub const MAX_RESOLUTION: usize = 96;
/// The opacity at full strength: a ray of the grid's reference length (`reference_length`)
/// through values of full opacity ends up with `1 - exp(-DENSITY_AT_UNIT)` of its colour taken
/// from the volume.
const DENSITY_AT_UNIT: f64 = 4.0;
/// A ray stops once this much of it is opaque.
const OPAQUE_ENOUGH: f64 = 0.99;
/// The default opacity strength.
pub const DEFAULT_STRENGTH: f64 = 1.0;
/// The range of the opacity strength.
pub const STRENGTH_RANGE: (f64, f64) = (0.05, 20.0);

/// Which values are opaque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OpacityMode {
    /// Low values clear, high values opaque.
    #[default]
    HighOpaque,
    /// High values clear, low values opaque.
    LowOpaque,
    /// Values near the middle of the range opaque, both ends clear.
    MiddleOpaque,
}

impl OpacityMode {
    pub const ALL: [OpacityMode; 3] = [
        OpacityMode::HighOpaque,
        OpacityMode::LowOpaque,
        OpacityMode::MiddleOpaque,
    ];

    pub fn label(self) -> &'static str {
        match self {
            OpacityMode::HighOpaque => {
                ui_text::tr!("post_processing.volume_render.high_values_opaque")
            }
            OpacityMode::LowOpaque => {
                ui_text::tr!("post_processing.volume_render.low_values_opaque")
            }
            OpacityMode::MiddleOpaque => {
                ui_text::tr!("post_processing.volume_render.middle_values_opaque")
            }
        }
    }

    /// The opacity (0 to 1) of a value at position `t` (0 to 1) in its range.
    pub fn opacity(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            OpacityMode::HighOpaque => t,
            OpacityMode::LowOpaque => 1.0 - t,
            OpacityMode::MiddleOpaque => 1.0 - (2.0 * t - 1.0).abs(),
        }
    }
}

/// A scalar field on a regular grid of voxels spanning the mesh's bounding box.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeGrid {
    pub origin: [f64; 3],
    pub size: [f64; 3],
    pub dims: [usize; 3],
    /// `NaN` where no cell contains the voxel centre; x runs fastest, then y, then z.
    pub values: Vec<f64>,
}

impl VolumeGrid {
    /// The smallest and largest value on the grid; `None` when every voxel is empty.
    pub fn range(&self) -> Option<(f64, f64)> {
        self.values
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(None, |r: Option<(f64, f64)>, v| {
                Some(r.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v))))
            })
    }

    /// The number of voxels that hold a value.
    pub fn filled(&self) -> usize {
        self.values.iter().filter(|v| v.is_finite()).count()
    }

    fn voxel(&self, i: usize, j: usize, k: usize) -> f64 {
        self.values[i + self.dims[0] * (j + self.dims[1] * k)]
    }

    fn voxel_size(&self) -> [f64; 3] {
        [
            self.size[0] / self.dims[0] as f64,
            self.size[1] / self.dims[1] as f64,
            self.size[2] / self.dims[2] as f64,
        ]
    }

    /// The length of the bounding box's diagonal.
    pub fn diagonal(&self) -> f64 {
        dot(self.size, self.size).sqrt()
    }

    /// The path length at which full-strength opacity reaches `1 - exp(-4)`: the diagonal, or
    /// for a flat box (a 2D case, thinnest side under a twentieth of the longest) the thin side,
    /// so a 2D case seen face on is not nearly transparent.
    pub fn reference_length(&self) -> f64 {
        let thin = self.size[0].min(self.size[1]).min(self.size[2]);
        let long = self.size[0].max(self.size[1]).max(self.size[2]);
        if thin < long / 20.0 {
            thin
        } else {
            self.diagonal()
        }
    }

    /// The value at world point `p`: trilinear between the voxel centres around it, leaving
    /// out empty voxels; `None` when `p` is outside the box or all eight neighbours are empty.
    pub fn sample(&self, p: [f64; 3]) -> Option<f64> {
        let h = self.voxel_size();
        let mut base = [0usize; 3];
        let mut frac = [0.0; 3];
        for a in 0..3 {
            let g = (p[a] - self.origin[a]) / h[a] - 0.5;
            let max = self.dims[a] as f64 - 1.0;
            if p[a] < self.origin[a] || p[a] > self.origin[a] + self.size[a] {
                return None;
            }
            let g = g.clamp(0.0, max);
            let i = g.floor().min((max - 1.0).max(0.0));
            base[a] = i as usize;
            frac[a] = g - i;
        }
        let (mut sum, mut weight) = (0.0, 0.0);
        for dk in 0..2usize {
            for dj in 0..2usize {
                for di in 0..2usize {
                    let (i, j, k) = (
                        (base[0] + di).min(self.dims[0] - 1),
                        (base[1] + dj).min(self.dims[1] - 1),
                        (base[2] + dk).min(self.dims[2] - 1),
                    );
                    let v = self.voxel(i, j, k);
                    if !v.is_finite() {
                        continue;
                    }
                    let w = (if di == 1 { frac[0] } else { 1.0 - frac[0] })
                        * (if dj == 1 { frac[1] } else { 1.0 - frac[1] })
                        * (if dk == 1 { frac[2] } else { 1.0 - frac[2] });
                    sum += w * v;
                    weight += w;
                }
            }
        }
        (weight > 1e-9).then_some(sum / weight)
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A face's centre (the mean of its points) and its area vector (Newell), which points the way
/// the face's point order faces: from the owner cell to the neighbour.
fn face_plane(mesh: &ExportMesh, face: &[usize]) -> ([f64; 3], [f64; 3]) {
    let n = face.len().max(1) as f64;
    let mut centre = [0.0; 3];
    let mut area = [0.0; 3];
    for (k, &p) in face.iter().enumerate() {
        let a = mesh.points[p];
        let b = mesh.points[face[(k + 1) % face.len()]];
        for c in 0..3 {
            centre[c] += a[c] / n;
        }
        area[0] += (a[1] - b[1]) * (a[2] + b[2]) * 0.5;
        area[1] += (a[2] - b[2]) * (a[0] + b[0]) * 0.5;
        area[2] += (a[0] - b[0]) * (a[1] + b[1]) * 0.5;
    }
    (centre, area)
}

/// Samples `cell_values` onto a grid with `resolution` voxels along the mesh's longest side
/// (and in proportion on the others, at least one). `Err` says what to change.
pub fn build_grid(
    mesh: &ExportMesh,
    cell_values: &[f64],
    resolution: usize,
) -> Result<VolumeGrid, String> {
    mesh.check()?;
    let cells = mesh.cell_count();
    if cells == 0 || mesh.points.is_empty() {
        return Err(
            ui_text::tr!("post_processing.volume_render.the_mesh_has_no_cells_mesh").to_string(),
        );
    }
    if cell_values.len() < cells {
        return Err(ui_text::tr!(
            "post_processing.volume_render.the_field_holds_values_but_the",
            cell_values = cell_values.len(),
            cells = cells
        ));
    }
    let resolution = resolution.clamp(2, MAX_RESOLUTION);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.points {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let extent = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let longest = extent[0].max(extent[1]).max(extent[2]);
    if longest <= 0.0 || !longest.is_finite() {
        return Err(
            ui_text::tr!("post_processing.volume_render.the_mesh_has_no_extent_check").to_string(),
        );
    }
    let h = longest / resolution as f64;
    let dims = [0, 1, 2].map(|a| ((extent[a] / h).round() as usize).clamp(1, resolution));
    // The box is never thinner than a thousandth of its longest side, so a flat 2D mesh still
    // has voxels to put its cells in.
    let size = [0, 1, 2].map(|a| extent[a].max(longest * 1e-3));
    let origin = [0, 1, 2].map(|a| lo[a] - 0.5 * (size[a] - extent[a]));
    let mut grid = VolumeGrid {
        origin,
        size,
        dims,
        values: vec![f64::NAN; dims[0] * dims[1] * dims[2]],
    };

    // Each cell's faces, with the sign that turns the face's area vector outward.
    let planes: Vec<([f64; 3], [f64; 3])> =
        mesh.faces.iter().map(|f| face_plane(mesh, f)).collect();
    let mut cell_faces: Vec<Vec<(usize, f64)>> = vec![Vec::new(); cells];
    for f in 0..mesh.faces.len() {
        cell_faces[mesh.owner[f]].push((f, 1.0));
        if let Some(&n) = mesh.neighbour.get(f) {
            cell_faces[n].push((f, -1.0));
        }
    }
    let voxel = grid.voxel_size();
    for (cell, faces) in cell_faces.iter().enumerate() {
        let value = cell_values[cell];
        if !value.is_finite() || faces.is_empty() {
            continue;
        }
        let (mut blo, mut bhi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for &(f, _) in faces {
            for &p in &mesh.faces[f] {
                for a in 0..3 {
                    blo[a] = blo[a].min(mesh.points[p][a]);
                    bhi[a] = bhi[a].max(mesh.points[p][a]);
                }
            }
        }
        // The voxels whose centres lie in the cell's bounding box.
        let mut range = [(0usize, 0usize); 3];
        let mut empty = false;
        for a in 0..3 {
            let first = ((blo[a] - origin[a]) / voxel[a] - 0.5).ceil().max(0.0);
            let last = ((bhi[a] - origin[a]) / voxel[a] - 0.5)
                .floor()
                .min(dims[a] as f64 - 1.0);
            if first > last {
                empty = true;
                break;
            }
            range[a] = (first as usize, last as usize);
        }
        if empty {
            continue;
        }
        for k in range[2].0..=range[2].1 {
            for j in range[1].0..=range[1].1 {
                for i in range[0].0..=range[0].1 {
                    let slot = i + dims[0] * (j + dims[1] * k);
                    if grid.values[slot].is_finite() {
                        continue;
                    }
                    let p = [
                        origin[0] + (i as f64 + 0.5) * voxel[0],
                        origin[1] + (j as f64 + 0.5) * voxel[1],
                        origin[2] + (k as f64 + 0.5) * voxel[2],
                    ];
                    let inside = faces.iter().all(|&(f, sign)| {
                        let (centre, area) = &planes[f];
                        sign * dot(sub(p, *centre), *area) <= 0.0
                    });
                    if inside {
                        grid.values[slot] = value;
                    }
                }
            }
        }
    }
    Ok(grid)
}

/// How to turn values into colour and opacity.
pub struct Transfer<'a> {
    /// The value mapped to the low end of the colour map and of the opacity ramp.
    pub low: f64,
    pub high: f64,
    pub mode: OpacityMode,
    /// 1 is the default; larger is denser.
    pub strength: f64,
    /// The colour at position 0 to 1 of the range.
    pub colour: &'a (dyn Fn(f32) -> [f32; 3] + Sync),
}

/// A rendered image: `pixels` are premultiplied RGBA, row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

impl VolumeImage {
    /// The number of pixels with any colour in them.
    pub fn covered(&self) -> usize {
        self.pixels.iter().filter(|p| p[3] > 0).count()
    }
}

/// The distances along a ray where it enters and leaves the grid's box, or `None` for a miss.
fn box_hit(grid: &VolumeGrid, origin: [f64; 3], dir: [f64; 3]) -> Option<(f64, f64)> {
    let (mut near, mut far) = (0.0_f64, f64::INFINITY);
    for a in 0..3 {
        let (lo, hi) = (grid.origin[a], grid.origin[a] + grid.size[a]);
        if dir[a].abs() < 1e-14 {
            if origin[a] < lo || origin[a] > hi {
                return None;
            }
        } else {
            let (t0, t1) = ((lo - origin[a]) / dir[a], (hi - origin[a]) / dir[a]);
            near = near.max(t0.min(t1));
            far = far.min(t0.max(t1));
        }
    }
    (far > near).then_some((near, far))
}

/// Marches one ray and returns its premultiplied colour and opacity.
fn march(
    grid: &VolumeGrid,
    transfer: &Transfer<'_>,
    lut: &[[f32; 3]],
    origin: [f64; 3],
    dir: [f64; 3],
) -> [f64; 4] {
    let Some((near, far)) = box_hit(grid, origin, dir) else {
        return [0.0; 4];
    };
    let h = grid.voxel_size();
    let step = 0.5 * h[0].min(h[1]).min(h[2]);
    let span = (transfer.high - transfer.low).max(f64::MIN_POSITIVE);
    let density =
        DENSITY_AT_UNIT * transfer.strength / grid.reference_length().max(f64::MIN_POSITIVE);
    let (mut rgb, mut alpha) = ([0.0_f64; 3], 0.0_f64);
    let mut t = near + 0.5 * step;
    while t < far && alpha < OPAQUE_ENOUGH {
        let p = [
            origin[0] + t * dir[0],
            origin[1] + t * dir[1],
            origin[2] + t * dir[2],
        ];
        if let Some(v) = grid.sample(p) {
            let position = ((v - transfer.low) / span).clamp(0.0, 1.0);
            let a = 1.0 - (-density * transfer.mode.opacity(position) * step).exp();
            if a > 0.0 {
                let c = lut[(position * (lut.len() - 1) as f64).round() as usize];
                let weight = (1.0 - alpha) * a;
                for k in 0..3 {
                    rgb[k] += weight * f64::from(c[k]);
                }
                alpha += weight;
            }
        }
        t += step;
    }
    [rgb[0], rgb[1], rgb[2], alpha]
}

/// Renders `width` x `height` pixels. `ray(x, y)` gives the world-space origin and direction of
/// the ray through the centre of pixel (x, y), counted from the top left.
pub fn render(
    grid: &VolumeGrid,
    transfer: &Transfer<'_>,
    width: usize,
    height: usize,
    ray: &(dyn Fn(usize, usize) -> ([f64; 3], [f64; 3]) + Sync),
) -> VolumeImage {
    let lut: Vec<[f32; 3]> = (0..256)
        .map(|i| (transfer.colour)(i as f32 / 255.0))
        .collect();
    let mut pixels = vec![[0u8; 4]; width * height];
    let rows_per_chunk = {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        height.div_ceil(threads).max(1)
    };
    std::thread::scope(|scope| {
        for (chunk, rows) in pixels.chunks_mut(rows_per_chunk * width.max(1)).enumerate() {
            let lut = &lut;
            scope.spawn(move || {
                for (r, row) in rows.chunks_mut(width.max(1)).enumerate() {
                    let y = chunk * rows_per_chunk + r;
                    for (x, out) in row.iter_mut().enumerate() {
                        let (origin, dir) = ray(x, y);
                        let c = march(grid, transfer, lut, origin, dir);
                        *out = [0, 1, 2, 3].map(|k| (c[k].clamp(0.0, 1.0) * 255.0).round() as u8);
                    }
                }
            });
        }
    });
    VolumeImage {
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `nx` x `ny` x `nz` hexahedral block mesh over `[0, size]` in each direction, with
    /// OpenFOAM's face ordering (internal faces first, owner < neighbour).
    fn block(n: [usize; 3], size: [f64; 3]) -> ExportMesh {
        let np = [n[0] + 1, n[1] + 1, n[2] + 1];
        let pid = |i: usize, j: usize, k: usize| i + np[0] * (j + np[1] * k);
        let mut points = Vec::new();
        for k in 0..np[2] {
            for j in 0..np[1] {
                for i in 0..np[0] {
                    points.push([
                        size[0] * i as f64 / n[0] as f64,
                        size[1] * j as f64 / n[1] as f64,
                        size[2] * k as f64 / n[2] as f64,
                    ]);
                }
            }
        }
        let cid = |i: usize, j: usize, k: usize| i + n[0] * (j + n[1] * k);
        let (mut faces, mut owner, mut neighbour) = (Vec::new(), Vec::new(), Vec::new());
        for k in 0..n[2] {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    if i + 1 < n[0] {
                        faces.push(vec![
                            pid(i + 1, j, k),
                            pid(i + 1, j + 1, k),
                            pid(i + 1, j + 1, k + 1),
                            pid(i + 1, j, k + 1),
                        ]);
                        owner.push(cid(i, j, k));
                        neighbour.push(cid(i + 1, j, k));
                    }
                    if j + 1 < n[1] {
                        faces.push(vec![
                            pid(i, j + 1, k),
                            pid(i, j + 1, k + 1),
                            pid(i + 1, j + 1, k + 1),
                            pid(i + 1, j + 1, k),
                        ]);
                        owner.push(cid(i, j, k));
                        neighbour.push(cid(i, j + 1, k));
                    }
                    if k + 1 < n[2] {
                        faces.push(vec![
                            pid(i, j, k + 1),
                            pid(i + 1, j, k + 1),
                            pid(i + 1, j + 1, k + 1),
                            pid(i, j + 1, k + 1),
                        ]);
                        owner.push(cid(i, j, k));
                        neighbour.push(cid(i, j, k + 1));
                    }
                }
            }
        }
        // Boundary faces: owned by one cell, pointing out of the box.
        for k in 0..n[2] {
            for j in 0..n[1] {
                faces.push(vec![
                    pid(0, j, k),
                    pid(0, j, k + 1),
                    pid(0, j + 1, k + 1),
                    pid(0, j + 1, k),
                ]);
                owner.push(cid(0, j, k));
                faces.push(vec![
                    pid(n[0], j, k),
                    pid(n[0], j + 1, k),
                    pid(n[0], j + 1, k + 1),
                    pid(n[0], j, k + 1),
                ]);
                owner.push(cid(n[0] - 1, j, k));
            }
        }
        for k in 0..n[2] {
            for i in 0..n[0] {
                faces.push(vec![
                    pid(i, 0, k),
                    pid(i + 1, 0, k),
                    pid(i + 1, 0, k + 1),
                    pid(i, 0, k + 1),
                ]);
                owner.push(cid(i, 0, k));
                faces.push(vec![
                    pid(i, n[1], k),
                    pid(i, n[1], k + 1),
                    pid(i + 1, n[1], k + 1),
                    pid(i + 1, n[1], k),
                ]);
                owner.push(cid(i, n[1] - 1, k));
            }
        }
        for j in 0..n[1] {
            for i in 0..n[0] {
                faces.push(vec![
                    pid(i, j, 0),
                    pid(i, j + 1, 0),
                    pid(i + 1, j + 1, 0),
                    pid(i + 1, j, 0),
                ]);
                owner.push(cid(i, j, 0));
                faces.push(vec![
                    pid(i, j, n[2]),
                    pid(i + 1, j, n[2]),
                    pid(i + 1, j + 1, n[2]),
                    pid(i, j + 1, n[2]),
                ]);
                owner.push(cid(i, j, n[2] - 1));
            }
        }
        ExportMesh {
            points,
            faces,
            owner,
            neighbour,
        }
    }

    fn cell_x(n: [usize; 3], size: [f64; 3]) -> Vec<f64> {
        // Each cell's value is its centre's x coordinate.
        let mut v = Vec::new();
        for _k in 0..n[2] {
            for _j in 0..n[1] {
                for i in 0..n[0] {
                    v.push(size[0] * (i as f64 + 0.5) / n[0] as f64);
                }
            }
        }
        v
    }

    fn grey(t: f32) -> [f32; 3] {
        [t, t, t]
    }

    /// Looks down the -z axis from above the box with an orthographic-style parallel ray.
    fn down(
        width: usize,
        height: usize,
        size: [f64; 3],
    ) -> impl Fn(usize, usize) -> ([f64; 3], [f64; 3]) {
        move |x, y| {
            (
                [
                    size[0] * (x as f64 + 0.5) / width as f64,
                    size[1] * (1.0 - (y as f64 + 0.5) / height as f64),
                    size[2] + 1.0,
                ],
                [0.0, 0.0, -1.0],
            )
        }
    }

    #[test]
    fn grid_takes_the_value_of_the_cell_that_contains_each_voxel() {
        let (n, size) = ([4, 2, 2], [4.0, 2.0, 2.0]);
        let mesh = block(n, size);
        let values = cell_x(n, size);
        let grid = build_grid(&mesh, &values, 8).unwrap();
        assert_eq!(grid.dims, [8, 4, 4]);
        assert_eq!(grid.filled(), 8 * 4 * 4);
        // Voxel column i has its centre at x = (i + 0.5) / 2, inside cell floor(x).
        for i in 0..8 {
            let expect = ((i as f64 + 0.5) / 2.0).floor() + 0.5;
            assert_eq!(grid.voxel(i, 1, 2), expect, "voxel column {i}");
        }
        assert_eq!(grid.range(), Some((0.5, 3.5)));
    }

    #[test]
    fn a_missing_cell_leaves_empty_voxels_and_the_ray_goes_through() {
        let (n, size) = ([2, 1, 1], [2.0, 1.0, 1.0]);
        let mesh = block(n, size);
        let grid = build_grid(&mesh, &[f64::NAN, 5.0], 4).unwrap();
        assert!(grid.values[..2].iter().all(|v| v.is_nan()));
        assert_eq!(grid.sample([0.25, 0.5, 0.5]), None);
        assert_eq!(grid.sample([1.75, 0.5, 0.5]), Some(5.0));
    }

    #[test]
    fn flat_two_dimensional_mesh_still_gets_voxels() {
        let (n, size) = ([4, 4, 1], [1.0, 1.0, 0.01]);
        let mesh = block(n, size);
        let grid = build_grid(&mesh, &[1.0; 16], 16).unwrap();
        assert_eq!(grid.dims[2], 1);
        assert_eq!(grid.filled(), grid.values.len());
    }

    #[test]
    fn short_value_list_and_empty_mesh_say_what_to_do() {
        let mesh = block([2, 1, 1], [2.0, 1.0, 1.0]);
        assert!(build_grid(&mesh, &[1.0], 8)
            .unwrap_err()
            .contains("Reload the results"));
        assert!(build_grid(&ExportMesh::default(), &[], 8)
            .unwrap_err()
            .contains("Mesh the case"));
    }

    #[test]
    fn opacity_modes_shape_the_ramp() {
        assert_eq!(OpacityMode::HighOpaque.opacity(0.25), 0.25);
        assert_eq!(OpacityMode::LowOpaque.opacity(0.25), 0.75);
        assert_eq!(OpacityMode::MiddleOpaque.opacity(0.5), 1.0);
        assert_eq!(OpacityMode::MiddleOpaque.opacity(0.0), 0.0);
        assert_eq!(OpacityMode::HighOpaque.opacity(7.0), 1.0);
    }

    #[test]
    fn uniform_slab_follows_beer_lambert_absorption() {
        // A uniform value at the top of the range, seen along its full height: the image's
        // opacity is 1 - exp(-4 * strength * height / diagonal).
        let (n, size) = ([2, 2, 2], [1.0, 1.0, 1.0]);
        let mesh = block(n, size);
        let grid = build_grid(&mesh, &[1.0; 8], 16).unwrap();
        let colour = grey;
        let transfer = Transfer {
            low: 0.0,
            high: 1.0,
            mode: OpacityMode::HighOpaque,
            strength: 1.0,
            colour: &colour,
        };
        let ray = down(8, 8, size);
        let image = render(&grid, &transfer, 8, 8, &ray);
        let expect = 1.0 - (-DENSITY_AT_UNIT / 3.0_f64.sqrt()).exp();
        let got = f64::from(image.pixels[3 * 8 + 3][3]) / 255.0;
        assert!((got - expect).abs() < 0.03, "opacity {got} vs {expect}");
        // Premultiplied white: colour equals alpha.
        let px = image.pixels[3 * 8 + 3];
        assert!((i32::from(px[0]) - i32::from(px[3])).abs() <= 1);
        assert_eq!(image.covered(), 64);
    }

    #[test]
    fn flat_case_seen_face_on_is_not_nearly_transparent() {
        let (n, size) = ([4, 4, 1], [1.0, 1.0, 0.01]);
        let mesh = block(n, size);
        let grid = build_grid(&mesh, &[1.0; 16], 16).unwrap();
        assert_eq!(grid.reference_length(), 0.01);
        let transfer = Transfer {
            low: 0.0,
            high: 1.0,
            mode: OpacityMode::HighOpaque,
            strength: 1.0,
            colour: &grey,
        };
        let image = render(&grid, &transfer, 2, 2, &down(2, 2, size));
        let got = f64::from(image.pixels[0][3]) / 255.0;
        assert!(
            (got - (1.0 - (-DENSITY_AT_UNIT).exp())).abs() < 0.02,
            "opacity {got}"
        );
    }

    #[test]
    fn clear_values_and_misses_leave_transparent_pixels() {
        let (n, size) = ([2, 2, 2], [1.0, 1.0, 1.0]);
        let mesh = block(n, size);
        let grid = build_grid(&mesh, &[0.0; 8], 8).unwrap();
        let colour = grey;
        let transfer = Transfer {
            low: 0.0,
            high: 1.0,
            mode: OpacityMode::HighOpaque,
            strength: 1.0,
            colour: &colour,
        };
        // A value at the bottom of the range is fully clear.
        let image = render(&grid, &transfer, 4, 4, &down(4, 4, size));
        assert_eq!(image.covered(), 0);
        // A ray off to the side of the box misses it.
        let off = |_x: usize, _y: usize| ([5.0, 5.0, 5.0], [0.0, 0.0, -1.0]);
        let missed = render(&grid, &transfer, 2, 2, &off);
        assert_eq!(missed.covered(), 0);
    }

    #[test]
    fn opaque_front_hides_what_is_behind_it() {
        // Two layers along z: the top (z in 0.5..1) is value 1 at high strength, the bottom 0.
        // With "low values opaque" the bottom shows through a clear top; with "high values
        // opaque" the top hides the bottom.
        let (n, size) = ([1, 1, 2], [1.0, 1.0, 1.0]);
        let mesh = block(n, size);
        let grid = build_grid(&mesh, &[0.0, 1.0], 8).unwrap();
        let red_blue = |t: f32| [t, 0.0, 1.0 - t];
        let render_with = |mode| {
            let transfer = Transfer {
                low: 0.0,
                high: 1.0,
                mode,
                strength: 3.0,
                colour: &red_blue,
            };
            render(&grid, &transfer, 2, 2, &down(2, 2, size)).pixels[0]
        };
        let high = render_with(OpacityMode::HighOpaque);
        assert!(high[0] > 4 * high[2], "top (red) hides bottom: {high:?}");
        let low = render_with(OpacityMode::LowOpaque);
        assert!(low[2] > 4 * low[0], "bottom (blue) is seen: {low:?}");
    }

    #[test]
    fn stronger_opacity_covers_more() {
        let (n, size) = ([2, 2, 2], [1.0, 1.0, 1.0]);
        let mesh = block(n, size);
        let grid = build_grid(&mesh, &[1.0; 8], 8).unwrap();
        let alpha = |strength| {
            let transfer = Transfer {
                low: 0.0,
                high: 1.0,
                mode: OpacityMode::HighOpaque,
                strength,
                colour: &grey,
            };
            render(&grid, &transfer, 2, 2, &down(2, 2, size)).pixels[0][3]
        };
        assert!(alpha(0.5) < alpha(1.0) && alpha(1.0) < alpha(4.0));
    }
}
