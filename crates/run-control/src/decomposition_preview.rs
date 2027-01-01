//! RUN-06: the quality of a decomposition, before a parallel run starts: the cells on each
//! processor, the load imbalance, and the faces at processor boundaries.
//!
//! The numbers come from the decomposed mesh itself: each `processorN/constant/polyMesh/owner`
//! file names its cell count in its header, and each `procBoundary…` patch of
//! `processorN/constant/polyMesh/boundary` gives the faces it shares with a neighbour. The
//! load imbalance is how far the busiest processor is above the average, in percent
//! (`max cells / mean cells - 1`, the value `decomposePar` itself reports as "above average").
//!
//! A preview decomposes a scratch copy of the mesh (`preview`), so the case is not touched. The
//! independent check the requirement asks for is `constant/cellDecomposition`, the labelled list
//! `decomposePar -cellDist` writes: counting its labels gives the cells per processor without
//! reading the processor folders at all (`cells_from_cell_decomposition`).

use case_writer::dict_writer::{write_decompose_par_dict_with, DecompositionMethod};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use wsl2_bridge::Backend;

/// The longest a preview's `decomposePar` may take before it is stopped.
pub const PREVIEW_TIMEOUT: Duration = Duration::from_secs(600);

/// One processor's share of the mesh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessorStats {
    pub cells: u64,
    /// Faces this processor shares with others (the sum of its `procBoundary` patches).
    pub processor_faces: u64,
    /// How many neighbouring processors it shares faces with.
    pub neighbours: usize,
}

/// The decomposition of a mesh into processors, in processor order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecompositionStats {
    pub processors: Vec<ProcessorStats>,
}

impl DecompositionStats {
    pub fn total_cells(&self) -> u64 {
        self.processors.iter().map(|p| p.cells).sum()
    }

    pub fn max_cells(&self) -> u64 {
        self.processors.iter().map(|p| p.cells).max().unwrap_or(0)
    }

    pub fn mean_cells(&self) -> f64 {
        if self.processors.is_empty() {
            0.0
        } else {
            self.total_cells() as f64 / self.processors.len() as f64
        }
    }

    /// The load imbalance in percent: how far the busiest processor is above the average
    /// (0 for a perfect balance).
    pub fn imbalance_percent(&self) -> f64 {
        imbalance_percent(&self.cells())
    }

    /// The cells of each processor.
    pub fn cells(&self) -> Vec<u64> {
        self.processors.iter().map(|p| p.cells).collect()
    }

    /// The faces between processors, each counted once (every shared face is a patch face on
    /// both of its processors).
    pub fn shared_faces(&self) -> u64 {
        self.processors
            .iter()
            .map(|p| p.processor_faces)
            .sum::<u64>()
            / 2
    }

    /// The preview as report lines: the totals, then one line per processor.
    pub fn report_lines(&self) -> Vec<String> {
        let mut lines = vec![ui_text::tr!(
            "run_control.decomposition_preview.processors_cells_load_imbalance_busiest",
            processors = self.processors.len(),
            total_cells = self.total_cells(),
            imbalance_percent = format!("{:.2}", self.imbalance_percent()),
            mean_cells = format!("{:.1}", self.mean_cells()),
            shared_faces = self.shared_faces()
        )];
        for (i, p) in self.processors.iter().enumerate() {
            lines.push(ui_text::tr!(
                "run_control.decomposition_preview.processor_cells_processor_faces",
                i = i,
                cells = p.cells,
                processor_faces = p.processor_faces,
                neighbours = p.neighbours
            ));
        }
        lines
    }
}

/// `(max / mean - 1) * 100` of per-processor cell counts; 0 for none.
pub fn imbalance_percent(cells: &[u64]) -> f64 {
    let total: u64 = cells.iter().sum();
    if cells.is_empty() || total == 0 {
        return 0.0;
    }
    let mean = total as f64 / cells.len() as f64;
    let max = cells.iter().copied().max().unwrap_or(0) as f64;
    (max / mean - 1.0) * 100.0
}

/// A preview and its independent check.
#[derive(Clone, Debug, PartialEq)]
pub struct DecompositionPreview {
    pub stats: DecompositionStats,
    /// The load imbalance counted from `constant/cellDecomposition` (the labels `decomposePar
    /// -cellDist` wrote), when that file was there.
    pub independent_imbalance_percent: Option<f64>,
    /// The imbalance `decomposePar` printed itself ("Max number of cells = N (X% above average
    /// M)"), when its output had that line.
    pub reported_imbalance_percent: Option<f64>,
}

/// `X` of a `decomposePar` line `Max number of cells = N (X% above average M)`.
pub fn reported_imbalance(line: &str) -> Option<f64> {
    let rest = line.trim().strip_prefix("Max number of cells =")?;
    let open = rest.find('(')?;
    let pct = rest[open + 1..].split('%').next()?;
    pct.trim().parse().ok()
}

impl DecompositionPreview {
    /// The absolute difference between the two imbalance values, in percentage points.
    pub fn check_difference(&self) -> Option<f64> {
        self.independent_imbalance_percent
            .map(|i| (i - self.stats.imbalance_percent()).abs())
    }
}

/// The `nCells:N` value in an `owner` file's `note` header line.
pub fn cells_from_owner_header(text: &str) -> Option<u64> {
    let note = text
        .lines()
        .take(40)
        .find(|l| l.trim_start().starts_with("note"))?;
    let rest = note.split("nCells:").nth(1)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The processor patches of a `boundary` file: the `nFaces` of each patch whose type is
/// `processor`, one entry per neighbour.
pub fn processor_patch_faces(text: &str) -> Vec<u64> {
    let mut faces = Vec::new();
    let mut depth = 0usize;
    let mut block_is_processor = false;
    let mut block_faces: Option<u64> = None;
    for raw in text.lines() {
        let line = raw.split("//").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line == "{" {
            depth += 1;
            block_is_processor = false;
            block_faces = None;
            continue;
        }
        if line == "}" {
            if depth == 1 && block_is_processor {
                if let Some(n) = block_faces {
                    faces.push(n);
                }
            }
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth == 1 {
            let mut parts = line.trim_end_matches(';').split_whitespace();
            match (parts.next(), parts.next()) {
                (Some("type"), Some("processor")) => block_is_processor = true,
                (Some("nFaces"), Some(n)) => block_faces = n.parse().ok(),
                _ => {}
            }
        }
    }
    faces
}

/// Reads the `processorN` folders of `case_dir`, in processor order. An error names the problem
/// and the next action.
pub fn read_processor_dirs(case_dir: &Path) -> Result<DecompositionStats, String> {
    let mut numbered: Vec<(usize, PathBuf)> = std::fs::read_dir(case_dir)
        .map_err(|e| {
            ui_text::tr!(
                "run_control.decomposition_preview.the_case_folder_could_not_be",
                e = e
            )
        })?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n = name.strip_prefix("processor")?.parse::<usize>().ok()?;
            e.path().is_dir().then(|| (n, e.path()))
        })
        .collect();
    if numbered.is_empty() {
        return Err(ui_text::tr!(
            "run_control.decomposition_preview.the_case_has_no_processor_folders"
        )
        .to_string());
    }
    numbered.sort();
    let mut processors = Vec::new();
    for (expected, (n, dir)) in numbered.iter().enumerate() {
        if *n != expected {
            return Err(ui_text::tr!(
                "run_control.decomposition_preview.processor_is_missing_from_the_case",
                expected = expected
            ));
        }
        let mesh = dir.join("constant/polyMesh");
        let owner = read_header(&mesh.join("owner")).map_err(|e| {
            ui_text::tr!(
                "run_control.decomposition_preview.processor_the_owner_file_could_not",
                n = n,
                e = e
            )
        })?;
        let cells = cells_from_owner_header(&owner).ok_or_else(|| {
            ui_text::tr!(
                "run_control.decomposition_preview.processor_the_owner_file_names_no",
                n = n
            )
        })?;
        let boundary = std::fs::read_to_string(mesh.join("boundary")).map_err(|e| {
            ui_text::tr!(
                "run_control.decomposition_preview.processor_the_boundary_file_could_not",
                n = n,
                e = e
            )
        })?;
        let patches = processor_patch_faces(&boundary);
        processors.push(ProcessorStats {
            cells,
            processor_faces: patches.iter().sum(),
            neighbours: patches.len(),
        });
    }
    Ok(DecompositionStats { processors })
}

/// The first part of a file (a binary owner file is large; its header is plain text).
fn read_header(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut buf = vec![0u8; 4096];
    let n = std::fs::File::open(path)?.read(&mut buf)?;
    buf.truncate(n);
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// The cells per processor, counted from the labelled list of a `cellDecomposition` file (one
/// processor number per cell). An independent route to the same numbers as the processor
/// folders.
pub fn cells_from_cell_decomposition(text: &str, processors: usize) -> Result<Vec<u64>, String> {
    let mut lines = text.lines();
    // The list size, then `(`, then one label per line, then `)`.
    let count_at = lines
        .by_ref()
        .position(|l| l.trim().parse::<usize>().is_ok())
        .ok_or(ui_text::tr!(
            "run_control.decomposition_preview.the_cell_decomposition_has_no_cell"
        ))?;
    let _ = count_at;
    let mut cells = vec![0u64; processors];
    let mut seen = 0usize;
    for line in lines {
        let line = line.trim();
        if line == "(" || line.is_empty() {
            continue;
        }
        if line.starts_with(')') {
            break;
        }
        let label: usize = line.parse().map_err(|_| {
            ui_text::tr!(
                "run_control.decomposition_preview.the_cell_decomposition_has_a_bad",
                line = line
            )
        })?;
        *cells.get_mut(label).ok_or_else(|| {
            ui_text::tr!(
                "run_control.decomposition_preview.the_cell_decomposition_names_processor",
                label = label,
                processors = processors
            )
        })? += 1;
        seen += 1;
    }
    if seen == 0 {
        return Err(ui_text::tr!(
            "run_control.decomposition_preview.the_cell_decomposition_lists_no_cells"
        )
        .to_string());
    }
    Ok(cells)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

/// Decomposes a scratch copy of `case_dir`'s mesh into `cores` processors with `method` and
/// reports the quality, leaving the case itself untouched. `scratch_parent` is a local folder
/// the scratch copy goes in (it is removed afterwards).
pub fn preview(
    backend: &mut dyn Backend,
    distribution: &str,
    case_dir: &Path,
    scratch_parent: &Path,
    cores: u32,
    method: DecompositionMethod,
    cancel: &AtomicBool,
) -> Result<DecompositionPreview, String> {
    if cores < 2 {
        return Err(ui_text::tr!(
            "run_control.decomposition_preview.a_decomposition_needs_2_or_more"
        )
        .to_string());
    }
    let mesh = case_dir.join("constant/polyMesh");
    if !mesh.join("boundary").is_file() {
        return Err(
            ui_text::tr!("run_control.decomposition_preview.the_case_has_no_mesh_to").to_string(),
        );
    }
    let scratch = scratch_parent.join(format!(
        "orion-decomposition-preview-{}-{}",
        std::process::id(),
        SCRATCH_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&scratch);
    let result = preview_in(
        backend,
        distribution,
        case_dir,
        &scratch,
        cores,
        method,
        cancel,
    );
    let _ = std::fs::remove_dir_all(&scratch);
    result
}

static SCRATCH_COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn preview_in(
    backend: &mut dyn Backend,
    distribution: &str,
    case_dir: &Path,
    scratch: &Path,
    cores: u32,
    method: DecompositionMethod,
    cancel: &AtomicBool,
) -> Result<DecompositionPreview, String> {
    let io = |what: &str, e: std::io::Error| {
        ui_text::tr!(
            "run_control.decomposition_preview.check_the_project_folder_is_writable",
            what = what,
            e = e
        )
    };
    copy_dir(
        &case_dir.join("constant/polyMesh"),
        &scratch.join("constant/polyMesh"),
    )
    .map_err(|e| {
        io(
            ui_text::tr!("run_control.decomposition_preview.the_mesh_could_not_be_copied"),
            e,
        )
    })?;
    let system = scratch.join("system");
    std::fs::create_dir_all(&system).map_err(|e| {
        io(
            ui_text::tr!("run_control.decomposition_preview.the_preview_folder_could_not_be"),
            e,
        )
    })?;
    // decomposePar reads a controlDict and the decomposition dictionary, nothing else.
    for name in ["controlDict", "fvSchemes", "fvSolution"] {
        let from = case_dir.join("system").join(name);
        if from.is_file() {
            std::fs::copy(&from, system.join(name)).map_err(|e| {
                io(
                    ui_text::tr!(
                        "run_control.decomposition_preview.the_case_settings_could_not_be"
                    ),
                    e,
                )
            })?;
        }
    }
    write_decompose_par_dict_with(scratch, cores, method).map_err(|e| {
        io(
            ui_text::tr!(
                "run_control.decomposition_preview.the_decomposition_settings_could_not_be"
            ),
            e,
        )
    })?;
    let scratch_arg = wsl2_bridge::windows_to_wsl_path(scratch).map_err(|e| e.to_string())?;
    backend
        .start(
            distribution,
            "decomposePar",
            &[
                "-force".to_string(),
                "-cellDist".to_string(),
                "-case".to_string(),
                scratch_arg,
            ],
        )
        .map_err(|e| {
            ui_text::tr!(
                "run_control.decomposition_preview.decomposepar_could_not_start_check_the",
                describe = e.describe()
            )
        })?;
    let deadline = Instant::now() + PREVIEW_TIMEOUT;
    let mut tail: Vec<String> = Vec::new();
    let mut reported = None;
    loop {
        for line in backend.poll_output() {
            reported = reported.or_else(|| reported_imbalance(&line));
            tail.push(line);
            if tail.len() > 20 {
                tail.remove(0);
            }
        }
        if let Some(code) = backend.try_wait() {
            let code = code.map_err(|e| {
                ui_text::tr!(
                    "run_control.decomposition_preview.decomposepar_could_not_be_waited_for",
                    describe = e.describe()
                )
            })?;
            if code != 0 {
                return Err(ui_text::tr!(
                    "run_control.decomposition_preview.decomposepar_failed_with_exit_code_check",
                    code = code,
                    tail = tail.last().cloned().unwrap_or_default()
                ));
            }
            break;
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = backend.cancel();
            return Err(ui_text::tr!(
                "run_control.decomposition_preview.the_preview_was_cancelled"
            )
            .to_string());
        }
        if Instant::now() > deadline {
            let _ = backend.cancel();
            return Err(ui_text::tr!(
                "run_control.decomposition_preview.decomposepar_took_more_than_10_minutes"
            )
            .to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let stats = read_processor_dirs(scratch)?;
    let independent = std::fs::read_to_string(scratch.join("constant/cellDecomposition"))
        .ok()
        .and_then(|t| cells_from_cell_decomposition(&t, stats.processors.len()).ok())
        .map(|cells| imbalance_percent(&cells));
    Ok(DecompositionPreview {
        stats,
        independent_imbalance_percent: independent,
        reported_imbalance_percent: reported,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER_HEAD: &str = "FoamFile\n{\n    version     2.0;\n    format      binary;\n    arch        \"LSB;label=32;scalar=64\";\n    note        \"nPoints:6290  nCells:3033  nFaces:12243  nInternalFaces:5955\";\n    class       labelList;\n    object      owner;\n}\n";

    const BOUNDARY: &str = "FoamFile\n{\n    object boundary;\n}\n\n3\n(\n    upperWall\n    {\n        type            wall;\n        inGroups        1(wall);\n        nFaces          53;\n        startFace       5955;\n    }\n    procBoundary0to1\n    {\n        type            processor;\n        inGroups        1(processor);\n        nFaces          58;\n        startFace       12127;\n        myProcNo        0;\n        neighbProcNo    1;\n    }\n    procBoundary0to3\n    {\n        type            processor;\n        nFaces          60;\n        startFace       12185;\n    }\n)\n";

    #[test]
    fn test_owner_header_and_processor_patches_parse() {
        assert_eq!(cells_from_owner_header(OWNER_HEAD), Some(3033));
        assert_eq!(cells_from_owner_header("FoamFile\n{\n}\n"), None);
        // Only the processor patches count, not the wall's 53 faces.
        assert_eq!(processor_patch_faces(BOUNDARY), vec![58, 60]);
    }

    #[test]
    fn test_decompose_par_imbalance_line_parses() {
        assert_eq!(
            reported_imbalance("Max number of cells = 3086 (0.973415% above average 3056.25)"),
            Some(0.973415)
        );
        assert_eq!(
            reported_imbalance("Max number of processor patches = 2"),
            None
        );
    }

    #[test]
    fn test_imbalance_is_the_busiest_processor_above_the_mean() {
        assert_eq!(imbalance_percent(&[100, 100, 100, 100]), 0.0);
        // mean 100, max 110
        assert!((imbalance_percent(&[110, 90, 100, 100]) - 10.0).abs() < 1e-12);
        assert_eq!(imbalance_percent(&[]), 0.0);
    }

    fn write_processor(case: &Path, n: usize, cells: u64, patches: &[u64]) {
        let mesh = case.join(format!("processor{n}/constant/polyMesh"));
        std::fs::create_dir_all(&mesh).unwrap();
        std::fs::write(
            mesh.join("owner"),
            OWNER_HEAD.replace("nCells:3033", &format!("nCells:{cells}")),
        )
        .unwrap();
        let mut boundary = format!("FoamFile\n{{\n}}\n\n{}\n(\n", patches.len());
        for (i, f) in patches.iter().enumerate() {
            boundary.push_str(&format!(
                "    procBoundary{n}to{i}\n    {{\n        type processor;\n        nFaces {f};\n    }}\n"
            ));
        }
        boundary.push_str(")\n");
        std::fs::write(mesh.join("boundary"), boundary).unwrap();
    }

    fn temp(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-run06-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_read_processor_dirs_gives_cells_faces_and_the_imbalance() {
        let case = temp("read");
        write_processor(&case, 0, 110, &[10, 12]);
        write_processor(&case, 1, 90, &[10]);
        write_processor(&case, 2, 100, &[12, 5]);
        write_processor(&case, 3, 100, &[5]);
        let stats = read_processor_dirs(&case).unwrap();
        assert_eq!(stats.cells(), vec![110, 90, 100, 100]);
        assert_eq!(stats.total_cells(), 400);
        assert!((stats.imbalance_percent() - 10.0).abs() < 1e-12);
        // 22 + 10 + 17 + 5 = 54 patch faces, each shared face counted on both sides
        assert_eq!(stats.shared_faces(), 27);
        assert_eq!(stats.processors[0].neighbours, 2);
        let lines = stats.report_lines();
        assert!(lines[0].contains("4 processors, 400 cells, load imbalance 10.00 %"));
        assert_eq!(lines.len(), 5);
        let _ = std::fs::remove_dir_all(&case);
    }

    #[test]
    fn test_read_processor_dirs_errors_name_the_next_action() {
        let case = temp("none");
        let e = read_processor_dirs(&case).unwrap_err();
        assert!(e.contains("click Preview decomposition"), "{e}");
        write_processor(&case, 0, 10, &[1]);
        write_processor(&case, 2, 10, &[1]);
        let e = read_processor_dirs(&case).unwrap_err();
        assert!(e.contains("processor1 is missing"), "{e}");
        let _ = std::fs::remove_dir_all(&case);
    }

    #[test]
    fn test_cells_from_cell_decomposition_counts_the_labels() {
        let text =
            "FoamFile\n{\n    object cellDecomposition;\n}\n\n\n6\n(\n0\n1\n1\n2\n2\n2\n)\n\n\n";
        assert_eq!(
            cells_from_cell_decomposition(text, 3).unwrap(),
            vec![1, 2, 3]
        );
        let e = cells_from_cell_decomposition(text, 2).unwrap_err();
        assert!(e.contains("processor 2"), "{e}");
    }

    #[test]
    fn test_preview_needs_two_cores_and_a_mesh() {
        let case = temp("pre");
        let mut backend = stub_backend::StubBackend::new();
        let cancel = AtomicBool::new(false);
        let e = preview(
            &mut backend,
            "Ubuntu",
            &case,
            &case,
            1,
            DecompositionMethod::Scotch,
            &cancel,
        )
        .unwrap_err();
        assert!(e.contains("2 or more cores"), "{e}");
        let e = preview(
            &mut backend,
            "Ubuntu",
            &case,
            &case,
            4,
            DecompositionMethod::Scotch,
            &cancel,
        )
        .unwrap_err();
        assert!(e.contains("run the mesh first"), "{e}");
        let _ = std::fs::remove_dir_all(&case);
    }
}
