//! MSH-41: a statistical analysis of mesh quality over the full mesh: per-cell
//! non-orthogonality, skewness, aspect ratio and volume ratio, each as a histogram (whose
//! counts add up to the cell count) and a percentile table.
//!
//! Each cell's value is computed as OpenFOAM v2406's `checkMesh -writeFields` computes it
//! (`polyMeshTools::faceOrthogonality`, `primitiveMeshTools::faceSkewness`,
//! `boundaryFaceSkewness` and `cellClosedness`), so the percentiles equal those of checkMesh's
//! own per-cell fields (MSH-41.2, checked on a real skewed mesh in `real_mesh_statistics`):
//! - non-orthogonality: the largest, over the cell's internal faces, angle between the face's
//!   area vector and the line joining the two cell centres (boundary faces count as 0);
//! - skewness: the largest, over all the cell's faces, distance from the face centre to where
//!   the centre-to-centre line crosses the face, over the face's extent in that direction (at
//!   least 0.2 of the line's length; for a boundary face the line is the owner centre's normal
//!   to the face and the floor 0.4 of it);
//! - aspect ratio: the larger of the ratio of the largest to the smallest component sum of the
//!   face areas over the mesh's geometric directions and, in 3D, `(1/6) Σ(|S_x|+|S_y|+|S_z|) /
//!   V^(2/3)` (1 for a cube);
//! - volume ratio: the largest ratio of the volumes on either side of one of its faces (1 for a
//!   cell with no neighbour; checkMesh writes the inverse, min over max).

use crate::poly_topology::PolyTopology;

/// The four measures, in the order the analysis lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    NonOrthogonality,
    Skewness,
    AspectRatio,
    VolumeRatio,
}

impl Measure {
    pub const ALL: [Measure; 4] = [
        Measure::NonOrthogonality,
        Measure::Skewness,
        Measure::AspectRatio,
        Measure::VolumeRatio,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Measure::NonOrthogonality => ui_text::tr!("meshing.quality_stats.non_orthogonality"),
            Measure::Skewness => ui_text::tr!("meshing.quality_stats.skewness"),
            Measure::AspectRatio => ui_text::tr!("meshing.quality_stats.aspect_ratio"),
            Measure::VolumeRatio => ui_text::tr!("meshing.quality_stats.volume_ratio"),
        }
    }
}

/// The percentiles the table lists.
pub const PERCENTILES: [f64; 5] = [50.0, 90.0, 95.0, 99.0, 100.0];
/// How many bins each histogram has.
pub const BINS: usize = 20;

/// One measure's statistics.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasureStats {
    pub measure: Measure,
    /// The lower edge of the first bin and the upper edge of the last.
    pub range: (f64, f64),
    /// Cells per bin; they add up to the cell count.
    pub counts: Vec<usize>,
    /// (percentile, value) for each of `PERCENTILES` (nearest rank).
    pub percentiles: Vec<(f64, f64)>,
    pub mean: f64,
}

/// The analysis of one mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct QualityStats {
    pub cells: usize,
    pub measures: Vec<MeasureStats>,
    /// MSH-11: the cells grouped by size, smallest first.
    pub size_groups: Vec<SizeGroup>,
}

/// One group of cells of about the same size (MSH-11): the cube root of a cell's volume.
#[derive(Clone, Debug, PartialEq)]
pub struct SizeGroup {
    /// The mean cell size in the group, in the mesh's units (metres).
    pub size: f64,
    pub cells: usize,
}

/// A cell belongs to the group of the smallest cell no more than this many times smaller. A
/// refinement level halves the edge, so two levels are always apart; the spread inside one
/// level (a snapped or stretched cell) stays in its group.
pub const SIZE_GROUP_RATIO: f64 = 1.4;

/// Groups cell sizes (cube roots of volumes): sorted, a new group starts at a size more than
/// `SIZE_GROUP_RATIO` times the smallest of the current group.
pub fn size_groups(volumes: &[f64]) -> Vec<SizeGroup> {
    let mut sizes: Vec<f64> = volumes
        .iter()
        .map(|v| v.cbrt())
        .filter(|s| s.is_finite() && *s > 0.0)
        .collect();
    sizes.sort_by(f64::total_cmp);
    let mut groups: Vec<SizeGroup> = Vec::new();
    let mut sum = 0.0;
    let mut smallest = 0.0;
    for s in sizes {
        match groups.last_mut() {
            Some(g) if s <= smallest * SIZE_GROUP_RATIO => {
                g.cells += 1;
                sum += s;
                g.size = sum / g.cells as f64;
            }
            _ => {
                smallest = s;
                sum = s;
                groups.push(SizeGroup { size: s, cells: 1 });
            }
        }
    }
    groups
}

/// The mesh's geometric directions, as OpenFOAM's `polyMesh::geometricD`: a direction is out
/// (`false`) when the faces of the `empty` patches have area in it (a 2D mesh's normal).
pub fn geometric_directions(
    topology: &PolyTopology,
    boundary: &[crate::patch_faces::BoundaryPatch],
) -> [bool; 3] {
    let mut sum = [0.0f64; 3];
    for patch in boundary.iter().filter(|p| p.patch_type == "empty") {
        for f in patch.start_face..(patch.start_face + patch.n_faces).min(topology.faces.len()) {
            let (_, s) = topology.face_centre_and_area(f);
            for a in 0..3 {
                sum[a] += s[a].abs();
            }
        }
    }
    let mag = norm(sum);
    if mag > 0.0 {
        sum.map(|v| v / mag <= 1e-6)
    } else {
        [true; 3]
    }
}

/// Every cell's centre (OpenFOAM's: pyramids from the mean of its face centres) and volume,
/// and the component sums of its faces' |area| (for the aspect ratio).
fn cell_geometry(topology: &PolyTopology) -> CellGeometry {
    let n_cells = topology.n_cells();
    let n_faces = topology.faces.len();
    // Recomputed in each pass rather than kept: a 10-million-cell mesh has some 30 million
    // faces, and keeping their centres and areas would take over a gigabyte.
    let faces = || (0..n_faces).map(|f| topology.face_centre_and_area(f));
    // Cell centres and volumes: pyramids from an inside point (the mean of the face centres).
    let mut inside = vec![[0.0f64; 3]; n_cells];
    let mut count = vec![0usize; n_cells];
    let mut area_sum = vec![[0.0f64; 3]; n_cells];
    // Each face's cells and the sign of its area vector seen from them (out of the owner).
    let sides = |f: usize| {
        std::iter::once((topology.owner[f], 1.0))
            .chain(topology.neighbour.get(f).map(|&n| (n, -1.0)))
    };
    for (f, (c, s)) in faces().enumerate() {
        for (cell, _) in sides(f) {
            for a in 0..3 {
                inside[cell][a] += c[a];
                area_sum[cell][a] += s[a].abs();
            }
            count[cell] += 1;
        }
    }
    for (p, n) in inside.iter_mut().zip(&count) {
        *p = p.map(|v| v / (*n).max(1) as f64);
    }
    let mut volume = vec![0.0f64; n_cells];
    let mut moment = vec![[0.0f64; 3]; n_cells];
    for (f, (c, s)) in faces().enumerate() {
        for (cell, sign) in sides(f) {
            let v = sign * dot(sub(c, inside[cell]), s) / 3.0;
            volume[cell] += v;
            for a in 0..3 {
                moment[cell][a] += v * (0.75 * c[a] + 0.25 * inside[cell][a]);
            }
        }
    }
    let centre: Vec<[f64; 3]> = (0..n_cells)
        .map(|i| {
            if volume[i].abs() > 0.0 {
                moment[i].map(|m| m / volume[i])
            } else {
                inside[i]
            }
        })
        .collect();
    let volume: Vec<f64> = volume.iter().map(|v| v.abs()).collect();
    CellGeometry {
        centre,
        volume,
        area_sum,
    }
}

struct CellGeometry {
    centre: Vec<[f64; 3]>,
    volume: Vec<f64>,
    area_sum: Vec<[f64; 3]>,
}

/// Every cell's centre, as OpenFOAM computes it (MSH-20 uses it for the spacing across a
/// shock).
pub fn cell_centres(topology: &PolyTopology) -> Vec<[f64; 3]> {
    cell_geometry(topology).centre
}

/// Every cell's value of each measure (in `Measure::ALL` order), and every cell's volume, for
/// a 3D mesh.
pub fn per_cell(topology: &PolyTopology) -> ([Vec<f64>; 4], Vec<f64>) {
    per_cell_in(topology, [true; 3])
}

/// `per_cell` for a mesh whose geometric directions are `directions` (`geometric_directions`).
pub fn per_cell_in(topology: &PolyTopology, directions: [bool; 3]) -> ([Vec<f64>; 4], Vec<f64>) {
    let n_cells = topology.n_cells();
    let n_faces = topology.faces.len();
    let faces = || (0..n_faces).map(|f| topology.face_centre_and_area(f));
    let CellGeometry {
        centre,
        volume,
        area_sum,
    } = cell_geometry(topology);

    let mut non_orth = vec![0.0f64; n_cells];
    let mut skew = vec![0.0f64; n_cells];
    let mut ratio = vec![1.0f64; n_cells];
    for (f, (fc, s)) in faces().enumerate() {
        let o = topology.owner[f];
        let points = &topology.faces[f];
        // `primitiveMeshTools::faceSkewness`: the skewness vector over the face's extent in its
        // direction, at least `floor` times the length of `d`.
        let skewness_of = |d: [f64; 3], floor: f64| {
            let cpf = sub(fc, centre[o]);
            let k = dot(s, cpf) / (dot(s, d) + ROOT_VSMALL);
            let sv = [0, 1, 2].map(|a| cpf[a] - k * d[a]);
            let sv_mag = norm(sv);
            let sv_hat = sv.map(|v| v / (sv_mag + ROOT_VSMALL));
            let fd = points.iter().fold(floor * norm(d) + ROOT_VSMALL, |fd, &p| {
                fd.max(dot(sv_hat, sub(topology.points[p], fc)).abs())
            });
            sv_mag / fd
        };
        match topology.neighbour.get(f) {
            Some(&n) => {
                let d = sub(centre[n], centre[o]);
                let r = volume[o].max(volume[n]) / volume[o].min(volume[n]).max(f64::MIN_POSITIVE);
                ratio[o] = ratio[o].max(r);
                ratio[n] = ratio[n].max(r);
                let angle = angle_deg(d, s);
                let skewness = skewness_of(d, 0.2);
                for cell in [o, n] {
                    non_orth[cell] = non_orth[cell].max(angle);
                    skew[cell] = skew[cell].max(skewness);
                }
            }
            None => {
                let cpf = sub(fc, centre[o]);
                let unit = s.map(|v| v / norm(s).max(f64::MIN_POSITIVE));
                let d = unit.map(|v| v * dot(unit, cpf));
                skew[o] = skew[o].max(skewness_of(d, 0.4));
            }
        }
    }
    let n_dims = directions.iter().filter(|d| **d).count();
    let aspect: Vec<f64> = (0..n_cells)
        .map(|i| {
            let used = (0..3).filter(|&a| directions[a]).map(|a| area_sum[i][a]);
            let (lo, hi) = used.fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
            let mut ratio = if n_dims > 0 {
                hi / (lo + ROOT_VSMALL)
            } else {
                1.0
            };
            if n_dims == 3 {
                let v = volume[i].max(ROOT_VSMALL);
                let sum: f64 = area_sum[i].iter().sum();
                ratio = ratio.max(sum / 6.0 / v.powf(2.0 / 3.0));
            }
            ratio
        })
        .collect();
    ([non_orth, skew, aspect, ratio], volume)
}

/// The full analysis of `topology`, a 3D mesh.
pub fn analyse(topology: &PolyTopology) -> QualityStats {
    analyse_in(topology, [true; 3])
}

/// The full analysis of the mesh of `case_dir`, in its geometric directions (a 2D mesh's
/// `empty` direction left out of the aspect ratio, as checkMesh does).
pub fn analyse_case(topology: &PolyTopology, case_dir: &std::path::Path) -> QualityStats {
    let directions = crate::patch_faces::read_boundary(case_dir)
        .map(|b| geometric_directions(topology, &b))
        .unwrap_or([true; 3]);
    analyse_in(topology, directions)
}

/// `analyse` in the geometric directions `directions`.
pub fn analyse_in(topology: &PolyTopology, directions: [bool; 3]) -> QualityStats {
    let (values, volume) = per_cell_in(topology, directions);
    let cells = topology.n_cells();
    let measures = Measure::ALL
        .iter()
        .zip(values)
        .map(|(&measure, v)| stats_of(measure, v))
        .collect();
    QualityStats {
        cells,
        measures,
        size_groups: size_groups(&volume),
    }
}

/// A measure's histogram, percentiles (nearest rank) and mean.
pub fn stats_of(measure: Measure, mut values: Vec<f64>) -> MeasureStats {
    values.retain(|v| v.is_finite());
    values.sort_by(f64::total_cmp);
    let n = values.len();
    let (lo, hi) = match (values.first(), values.last()) {
        (Some(&lo), Some(&hi)) => (lo, hi),
        _ => (0.0, 0.0),
    };
    let width = (hi - lo) / BINS as f64;
    let mut counts = vec![0usize; BINS];
    for v in &values {
        let bin = if width > 0.0 {
            (((v - lo) / width) as usize).min(BINS - 1)
        } else {
            0
        };
        counts[bin] += 1;
    }
    let percentiles = PERCENTILES
        .iter()
        .map(|&p| {
            let rank = ((p / 100.0) * n as f64).ceil() as usize;
            (
                p,
                values
                    .get(rank.clamp(1, n.max(1)) - 1)
                    .copied()
                    .unwrap_or(0.0),
            )
        })
        .collect();
    let mean = if n > 0 {
        values.iter().sum::<f64>() / n as f64
    } else {
        0.0
    };
    MeasureStats {
        measure,
        range: (lo, hi),
        counts,
        percentiles,
        mean,
    }
}

/// OpenFOAM's `ROOTVSMALL` (double precision).
const ROOT_VSMALL: f64 = 1e-150;

fn angle_deg(d: [f64; 3], s: [f64; 3]) -> f64 {
    let cos = dot(d, s) / (norm(d) * norm(s));
    if cos.is_finite() {
        cos.clamp(-1.0, 1.0).acos().to_degrees()
    } else {
        0.0
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(n: usize) -> PolyTopology {
        let (points, faces, owner, neighbour) = stub_backend::fixtures::block_row_topology(n);
        PolyTopology {
            points,
            faces,
            owner,
            neighbour,
        }
    }

    /// MSH-41: on unit cubes every measure is at its ideal value, and each histogram's counts
    /// add up to the cell count.
    #[test]
    fn test_msh_41_unit_cubes_are_ideal_and_counts_add_up() {
        let t = row(8);
        let stats = analyse(&t);
        assert_eq!(stats.cells, 8);
        for m in &stats.measures {
            assert_eq!(m.counts.iter().sum::<usize>(), 8, "{m:?}");
        }
        let max = |i: usize| stats.measures[i].percentiles.last().unwrap().1;
        assert!(max(0) < 1e-9, "non-orthogonality {}", max(0));
        assert!(max(1) < 1e-9, "skewness {}", max(1));
        assert!((max(2) - 1.0).abs() < 1e-9, "aspect ratio {}", max(2));
        assert!((max(3) - 1.0).abs() < 1e-9, "volume ratio {}", max(3));
    }

    /// MSH-11: three sizes of cell (edges 1, 2 and 4, as three refinement levels apart) make
    /// exactly three groups with the right counts and mean sizes; unit cubes make one group;
    /// a cell stretched to twice the volume (edge 1.26) stays in its group.
    #[test]
    fn test_msh_11_three_sizes_make_three_groups() {
        let mut volumes = vec![1.0; 5];
        volumes.extend(vec![8.0; 7]);
        volumes.extend(vec![64.0; 3]);
        volumes.push(2.0);
        let groups = size_groups(&volumes);
        assert_eq!(groups.len(), 3, "{groups:?}");
        assert_eq!(
            groups.iter().map(|g| g.cells).collect::<Vec<_>>(),
            [6, 7, 3]
        );
        assert!((groups[1].size - 2.0).abs() < 1e-9 && (groups[2].size - 4.0).abs() < 1e-9);
        assert_eq!(analyse(&row(8)).size_groups.len(), 1);
        assert!(size_groups(&[]).is_empty());
    }

    /// MSH-41: stretching one cell to twice the length changes exactly the measures it should:
    /// volume ratio 2 on it and its neighbours, a larger aspect ratio on it; counts still add up,
    /// and the percentiles equal an independent nearest-rank calculation.
    #[test]
    fn test_msh_41_stretched_cell_and_independent_percentiles() {
        let mut t = row(10);
        // Points are laid out 4 per x station; move every station from x = 5 on by +1, so cell 4
        // (x = 4..5 → 4..6) is twice as long.
        for p in &mut t.points {
            if p[0] >= 5.0 {
                p[0] += 1.0;
            }
        }
        let (values, volume) = per_cell(&t);
        assert_eq!(volume.len(), 10);
        assert!((volume[4] - 2.0).abs() < 1e-9, "{volume:?}");
        assert!((values[3][4] - 2.0).abs() < 1e-9, "{:?}", values[3]);
        assert!((values[3][3] - 2.0).abs() < 1e-9 && (values[3][5] - 2.0).abs() < 1e-9);
        assert!((values[3][0] - 1.0).abs() < 1e-9);
        // checkMesh's aspect ratio: the component sums of |S| are 2 (x), 4 (y), 4 (z), so the
        // component ratio 4 / 2 = 2 beats the hydraulic one, (2 + 4 + 4) / 6 / 2^(2/3) = 1.05.
        let expected_aspect = 2.0;
        assert!(
            (values[2][4] - expected_aspect).abs() < 1e-9,
            "{:?}",
            values[2]
        );

        let stats = analyse(&t);
        for (m, v) in stats.measures.iter().zip(values.iter()) {
            assert_eq!(m.counts.iter().sum::<usize>(), 10);
            let mut sorted = v.clone();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for &(p, got) in &m.percentiles {
                // Independent nearest rank: the smallest value with at least p % at or below it.
                let want = *sorted
                    .iter()
                    .find(|&&x| {
                        sorted.iter().filter(|&&y| y <= x).count() as f64 >= p / 100.0 * 10.0
                    })
                    .unwrap();
                let tolerance = 0.001 * want.abs().max(1e-12);
                assert!(
                    (got - want).abs() <= tolerance,
                    "{:?} p{p}: {got} vs {want}",
                    m.measure
                );
            }
        }
    }
}

#[cfg(test)]
mod timing {
    /// MSH-41 timing on a 2-million-cell row mesh (10 million faces). Run in release:
    /// `cargo test --release -p meshing --lib msh_41_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn test_msh_41_time_on_two_million_cells() {
        let (points, faces, owner, neighbour) =
            stub_backend::fixtures::block_row_topology(2_000_000);
        let t = crate::poly_topology::PolyTopology {
            points,
            faces,
            owner,
            neighbour,
        };
        let began = std::time::Instant::now();
        let stats = super::analyse(&t);
        println!("mesh statistics on 2M cells: {:?}", began.elapsed());
        assert_eq!(stats.cells, 2_000_000);
    }
}
