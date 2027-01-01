use clap::Parser;

/// ORION — a Windows-native OpenFOAM GUI with a headless automation mode.
///
/// Running with no subcommand launches the GUI. `--headless <SCRIPT>` is shorthand for
/// `run-script <SCRIPT> --headless`.
#[derive(Parser, Debug)]
#[command(
    name = "orion",
    version = concat!("v", env!("CARGO_PKG_VERSION")),
    disable_help_subcommand = true,
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
    /// Run a sweep script with no GUI — the same as `run-script <SCRIPT> --headless`.
    #[arg(long, value_name = "SCRIPT")]
    pub headless: Option<String>,
    /// With `--headless`: the OpenFOAM installation to run with, as `<distribution>:<version>`
    /// (e.g. `Ubuntu:v2406`, `Ubuntu:11`) — instead of the one chosen in Settings > OpenFOAM.
    #[arg(long, value_name = "DISTRIBUTION:VERSION", requires = "headless")]
    pub openfoam: Option<String>,
    /// Run the GUI with its saved state (`app-state.json`) in `DIR` instead of the per-user
    /// app-data folder, under a single-instance lock of its own: a second copy for a system
    /// check or an on-screen check while another is open. Not for normal use.
    #[arg(
        long,
        value_name = "DIR",
        conflicts_with = "headless",
        help_heading = "Advanced/testing"
    )]
    pub app_data: Option<std::path::PathBuf>,
    // ARC-06: the execution backend is a setting; the GUI code is the same for both.
    /// What the GUI runs OpenFOAM through: `wsl2` (the default) or `stub`, the test backend,
    /// which starts no process. Not for normal use.
    #[arg(
        long,
        value_enum,
        default_value_t = crate::gui::ExecutionBackend::Wsl2,
        conflicts_with = "headless",
        help_heading = "Advanced/testing"
    )]
    pub backend: crate::gui::ExecutionBackend,
}

#[derive(clap::Subcommand, Debug)]
pub enum Command {
    /// Run one or more cases with no GUI (automation mode). TOR-04-QSCqMYm / TOR-04-UKZ58Gn /
    /// TOR-04-dOtQK8Z / TOR-01-wCJb3Tc / TOR-01-3Vko3rn.
    ///
    /// A case that has no mesh yet but has a system/blockMeshDict is meshed before its solver
    /// runs: with snappyHexMesh when it also has a system/snappyHexMeshDict (a case the app
    /// wrote), otherwise with blockMesh alone. The mesh must pass checkMesh. Headless meshing
    /// uses system/blockMeshDict only: a case with no mesh and no system/blockMeshDict fails, and
    /// an OpenFOAM 11 tutorial whose Allrun runs 'blockMesh -dict
    /// $FOAM_TUTORIALS/resources/blockMesh/<name>' needs that file copied to
    /// system/blockMeshDict first. A case whose only mesh is decomposed (processor<N>
    /// folders, no constant/polyMesh) fails rather than being re-meshed; reconstruct it first.
    ///
    /// Cores: the machine's default meshing core count (physical cores − 1) is shared between
    /// the cases that run at once (the sweep's concurrency, or its number of cases if fewer):
    /// each snappyHexMesh gets that count divided by them, rounded down, and at least 1. A case
    /// left with 1 core meshes serially. The solver of every case runs on 1 core, or on
    /// `cores_per_case = <N>` cores when the sweep file sets it (RUN-01): the case is then
    /// decomposed, solved under `mpirun -np N` and reconstructed.
    ///
    /// Stopping: `case_timeout_minutes = <minutes>` in the sweep file is one budget for the
    /// whole case, meshing plus solving, counted from when the case started; a case still
    /// meshing or solving that long after it started is stopped (its OpenFOAM process too) and
    /// fails as timed out; the sweep moves on to the next case. Ctrl+C stops every running case
    /// and starts no more; a second Ctrl+C quits at once. Each case still prints its result
    /// line. Exit code: 0 when every case ran to completion (converged or not), 1 when any case
    /// failed (its mesh failed the quality gate, its solver crashed or could not start), timed
    /// out or was cancelled, 2 for an invalid invocation (a missing or invalid sweep file, a
    /// bad flag). stdout holds only the result lines; stderr names each failure.
    ///
    /// Meshing replaces the case's mesh: it deletes the case's `constant/polyMesh` folder and every
    /// `processor<N>` folder, including the results of a parallel run that were never
    /// reconstructed.
    RunScript {
        /// Path to a sweep/script file describing the cases to run.
        file: String,
        /// Run with no GUI, writing results to stdout and diagnostics to stderr.
        #[arg(long)]
        headless: bool,
        /// TOR-04-b7idm8a: the OpenFOAM installation to run with, as `<distribution>:<version>`
        /// (e.g. `Ubuntu:v2406`, `Ubuntu:11`) — instead of the one chosen in Settings > OpenFOAM.
        #[arg(long, value_name = "DISTRIBUTION:VERSION")]
        openfoam: Option<String>,
        /// Drive a fixed, deterministic stub backend instead of the real WSL2 bridge — used
        /// only by this epic's own CLI tests, which have no WSL2/OpenFOAM installation to run
        /// against. Debug builds only: a release build has no such flag.
        #[cfg(debug_assertions)]
        #[arg(long, hide = true)]
        stub_backend: bool,
        /// The installations the CLI tests' fixture probe reports instead of asking WSL2:
        /// `none`, `wsl-missing`, or `;`-separated `<distribution>` or `<distribution>|<version>|<folder>`
        /// entries. Debug builds only.
        #[cfg(debug_assertions)]
        #[arg(long, hide = true)]
        stub_installations: Option<String>,
        /// With `--stub-backend`: each case's fixed outcome, comma-separated in case order
        /// (`fail`, `complete` or `hang`; a case past the list completes) instead of the
        /// default (the first case fails, the rest complete). `hang` keeps running until the
        /// sweep's `case_timeout_minutes` stops it. Debug builds only.
        #[cfg(debug_assertions)]
        #[arg(long, hide = true, requires = "stub_backend")]
        stub_outcomes: Option<String>,
        /// The app state file to read the saved choice from instead of %APPDATA%. Debug
        /// builds only (the CLI tests).
        #[cfg(debug_assertions)]
        #[arg(long, hide = true)]
        app_state: Option<std::path::PathBuf>,
    },
    /// PRJ-07: export a clean, portable copy of a case folder — system/, constant/ (mesh
    /// included) and 0/, with no processor folders, later time folders, logs or
    /// postProcessing — plus an Allrun that runs it from a plain WSL terminal.
    ///
    /// DEST must not exist yet or be an empty folder. stdout gets the one-line outcome; exit
    /// code 0 on success, 1 when the case cannot be exported (no controlDict or mesh, a folder
    /// that is not empty or not writable).
    ExportCase {
        /// The case folder to export.
        case: std::path::PathBuf,
        /// The new folder to write the clean copy to.
        dest: std::path::PathBuf,
    },
    /// PRJ-03: branch a case — copy CASE to the new folder OUT with one parameter changed.
    ///
    /// The mesh (`constant/polyMesh`, `constant/triSurface`) is hard-linked to CASE's, so a
    /// large case branches in seconds; where links are not possible (another drive) it is
    /// copied. Everything else is copied. `--set name=value` changes one parameter in the
    /// branch only: `speed` (inlet speed, m/s), `alpha`, `beta` (degrees), or `end_time`,
    /// `delta_t`, `write_interval`, `kinematic_viscosity`. The branch keeps `branch_case.json`
    /// naming its parent case and the change. Re-meshing a branch first makes its mesh private,
    /// so the two cases never affect each other. OUT must not exist or be an empty folder.
    /// stdout gets one line (`branched case <name>: …`); exit code 0 on success, 1 when the
    /// case cannot be branched (no controlDict, no room, the change does not apply), 2 for an
    /// invalid invocation.
    BranchCase {
        /// The case folder to branch.
        case: std::path::PathBuf,
        /// The new case folder to write.
        #[arg(long)]
        out: std::path::PathBuf,
        /// The one change, as name=value (for example speed=40).
        #[arg(long = "set", value_name = "NAME=VALUE")]
        set: String,
    },
    /// MIL-06: read an evidence package (a folder exported from the credibility record), check
    /// the SHA-256 of every file against its manifest, and write its case to DEST, ready to run
    /// again with ./Allrun.
    ///
    /// DEST must not exist yet or be an empty folder. Nothing is written when a hash does not
    /// match (stderr names each file). stdout gets the one-line outcome; exit code 0 on success,
    /// 1 when the package is damaged or DEST cannot be written, 2 for an invalid invocation.
    ImportEvidence {
        /// The evidence package folder.
        package: std::path::PathBuf,
        /// The new folder to write the case to.
        dest: std::path::PathBuf,
    },
    /// MIL-14: write the software version description of this build — the version, build
    /// identifier (ORION_BUILD_ID), the delivered files and their sizes, this version's section
    /// of the release notes, the known problems, the build environment, and the SHA-256 of each
    /// delivered FILE — as Markdown to --out.
    ///
    /// Exit 0 when written, 1 when a file cannot be read or --out cannot be written (stderr
    /// names the next action), 2 for an invalid invocation.
    VersionDescription {
        /// The delivered files (the installer, the binary…).
        #[arg(required = true)]
        files: Vec<std::path::PathBuf>,
        /// The Markdown file to write.
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    /// VER-17: go back to the version of ORION that the last in-app update replaced. Restores
    /// the program files in the install folder; projects and settings are not touched.
    ///
    /// Exit 0 when the previous version is back, 1 when no previous version is kept or a file
    /// cannot be replaced (stderr names the next action), 2 for an invalid invocation.
    Rollback {
        /// The install folder (default: the folder of this program).
        #[arg(long, value_name = "DIR")]
        install_dir: Option<std::path::PathBuf>,
    },
    /// ORN-C-005: export the CFD drag polar of a set of finished cases (one per angle of attack)
    /// for AVIDES — `polar.csv`, `polar.json` (schema `orion-polar` 1.0) and `aero_cfd.toml`,
    /// the `[aero_cfd]` table AVIDES sizes with. Format: docs/contracts/polar-format.md.
    ///
    /// Each case gives the mean wind-axis CL, CD and Cm of its last 50 forceCoeffs samples, at
    /// the angle of attack of its 0/U freestream. A folder with no system/controlDict is taken
    /// as a folder of cases (a sweep's variants folder) and each sub-folder that is a case is
    /// read. Exit 0 when the files were written, 1 when a case cannot be read (nothing is
    /// written), 2 for an invalid invocation. stdout gets one line per file written; stderr
    /// gets warnings (unsettled cases, no fit).
    ExportPolar {
        /// The case folders, or one folder that holds them.
        #[arg(required = true)]
        cases: Vec<std::path::PathBuf>,
        /// The folder to write the polar files to (created when missing).
        #[arg(long, value_name = "DIR")]
        out: std::path::PathBuf,
    },
    /// PST-11: compare two runs on the same mesh as a difference field (SECOND minus FIRST, at
    /// each run's latest time). stdout gets one `<field> max_abs <m> rms <r>` line per field
    /// both runs wrote (a vector's magnitude); stderr names fields only one run wrote. With
    /// --out the differences are written as a VTK file (`<field>_diff` cell data; opens in
    /// ParaView). Two identical runs give zero everywhere.
    ///
    /// Exit 0 on success, 1 when a run cannot be loaded or the meshes differ (stderr names the
    /// reason; nothing is written), 2 for an invalid invocation.
    Compare {
        /// The first (reference) case folder.
        first: std::path::PathBuf,
        /// The second case folder.
        second: std::path::PathBuf,
        /// Write the difference fields to this `.vtu` file.
        #[arg(long, value_name = "FILE")]
        out: Option<std::path::PathBuf>,
    },
    /// PST-09: the time average and RMS (of the fluctuation about the mean) of a transient run
    /// from time FROM on. Without --field: the force coefficients CD, CL and Cm; with --field:
    /// probe PROBE's signal of that field (a vector's COMPONENT, or its magnitude). FROM
    /// defaults to the averaging start NUM-07 suggests from CD (or, for a probe, from its own
    /// signal). Uneven time steps are weighted by the time they cover.
    ///
    /// stdout gets `from <T>` and then one `<name> mean <m> rms <r>` line per signal. Exit 0 on
    /// success, 1 when the output is missing, too short, or has no suggested start (stderr names
    /// the next action, such as giving --from), 2 for an invalid invocation.
    Average {
        /// The case folder.
        case: std::path::PathBuf,
        /// Average from this time, seconds (default: the suggested averaging start).
        #[arg(long, value_name = "TIME")]
        from: Option<f64>,
        /// Average a probed field instead of the force coefficients.
        #[arg(long)]
        field: Option<String>,
        /// The probe, counting from 0 in the order of the probes output.
        #[arg(long, default_value_t = 0)]
        probe: usize,
        /// For a vector field: x, y, z or mag (the default).
        #[arg(long, value_parser = ["x", "y", "z", "mag"])]
        component: Option<String>,
    },
    /// PST-10: the frequency spectrum of a probe signal. Reads the case's probes output for
    /// FIELD (every start-time folder, in time order), takes probe PROBE's values (a vector's
    /// COMPONENT, or its magnitude), optionally from time FROM on (to leave out the start-up
    /// transient), and writes OUT as `frequency_hz,amplitude` rows (one-sided amplitude in the
    /// field's unit, Hann window, evenly resampled). stdout gets OUT's name, then
    /// `peak_hz <f>` and `peak_amplitude <a>`.
    ///
    /// Exit 0 when OUT was written, 1 when the probes output is missing or too short (stderr
    /// names the next action; nothing is written), 2 for an invalid invocation.
    Spectrum {
        /// The case folder.
        case: std::path::PathBuf,
        /// The probed field.
        #[arg(long, default_value = "p")]
        field: String,
        /// The probe, counting from 0 in the order of the probes output.
        #[arg(long, default_value_t = 0)]
        probe: usize,
        /// For a vector field: x, y, z or mag (the default).
        #[arg(long, value_parser = ["x", "y", "z", "mag"])]
        component: Option<String>,
        /// Leave out samples before this time, seconds.
        #[arg(long, value_name = "TIME")]
        from: Option<f64>,
        /// The CSV file to write.
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    /// MSH-02: write a structured multi-block O-grid around a cylinder on the z axis as
    /// CASE/system/blockMeshDict: SECTORS graded hex blocks around the ring, curved (arc)
    /// edges, patches `cylinder` (wall), `farfield` (patch) and `front`/`back` (empty when
    /// --span-cells is 1, so the mesh is 2D). Run `blockMesh` in CASE to build it.
    ///
    /// stdout gets the file written and `blocks <n> cells <m>`. Exit 0 when written, 1 when an
    /// input is out of range or a blockMeshDict already exists without --overwrite (stderr
    /// names the fix; nothing is written), 2 for an invalid invocation.
    OGrid {
        /// The case folder (made if missing).
        case: std::path::PathBuf,
        /// Cylinder radius, m.
        #[arg(long)]
        radius: f64,
        /// Outer boundary radius, m.
        #[arg(long)]
        outer_radius: f64,
        /// Span along z, m.
        #[arg(long, default_value_t = 0.1)]
        span: f64,
        /// Blocks around the cylinder (3 or more).
        #[arg(long, default_value_t = 4)]
        sectors: usize,
        /// Cells from the cylinder to the outer boundary.
        #[arg(long, default_value_t = 40)]
        radial_cells: u32,
        /// Cells around each block.
        #[arg(long, default_value_t = 20)]
        cells_per_sector: u32,
        /// Cells along z (1 = 2D mesh).
        #[arg(long, default_value_t = 1)]
        span_cells: u32,
        /// Outermost radial cell over the cell at the cylinder.
        #[arg(long, default_value_t = 10.0)]
        radial_grading: f64,
        /// Replace an existing system/blockMeshDict.
        #[arg(long)]
        overwrite: bool,
    },
    /// MSH-06: write a 2D O-grid around a symmetric NACA 4-digit airfoil (leading edge at the
    /// origin, chord along +x) as CASE/system/blockMeshDict: 4 blocks whose inner edges follow
    /// the airfoil, one cell thick, patches `airfoil` (wall), `farfield` (patch) and
    /// `front`/`back` (empty). Run `blockMesh` in CASE to build it.
    ///
    /// stdout gets the file written and `blocks 4 cells <m>`. Exit 0 when written, 1 when an
    /// input is out of range or a blockMeshDict already exists without --overwrite (stderr
    /// names the fix; nothing is written), 2 for an invalid invocation.
    AirfoilGrid {
        /// The case folder (made if missing).
        case: std::path::PathBuf,
        /// Chord, m.
        #[arg(long, default_value_t = 1.0)]
        chord: f64,
        /// Thickness over chord (0.12 = NACA 0012).
        #[arg(long, default_value_t = 0.12)]
        thickness: f64,
        /// Outer boundary radius about mid-chord, m (at least 2 chords).
        #[arg(long, default_value_t = 20.0)]
        outer_radius: f64,
        /// Thickness of the 2D mesh along z, m.
        #[arg(long, default_value_t = 0.1)]
        span: f64,
        /// Cells from the airfoil to the outer boundary.
        #[arg(long, default_value_t = 60)]
        radial_cells: u32,
        /// Cells along each quarter of the airfoil.
        #[arg(long, default_value_t = 40)]
        cells_per_sector: u32,
        /// Outermost radial cell over the cell at the airfoil.
        #[arg(long, default_value_t = 200.0)]
        radial_grading: f64,
        /// The plane the 2D mesh lies in: `xy` (empty direction z, the default) or `xz` (empty
        /// direction y). ORION turns the inflow by the angle of attack in the x-z plane, so an
        /// airfoil swept over alpha needs `xz`.
        #[arg(long, default_value = "xy", value_parser = ["xy", "xz"])]
        plane: String,
        /// Replace an existing system/blockMeshDict.
        #[arg(long)]
        overwrite: bool,
    },
    /// MSH-07: write an axisymmetric (wedge) mesh of a pipe along the x axis as
    /// CASE/system/blockMeshDict: one block one cell thick across a wedge of ANGLE degrees
    /// (under 5), patches `front`/`back` (wedge), `wall`, `inlet` and `outlet`. Run `blockMesh`
    /// in CASE to build it.
    ///
    /// stdout gets the file written and `blocks 1 cells <m>`. Exit 0 when written, 1 when an
    /// input is out of range or a blockMeshDict already exists without --overwrite (stderr
    /// names the fix; nothing is written), 2 for an invalid invocation.
    WedgePipe {
        /// The case folder (made if missing).
        case: std::path::PathBuf,
        /// Pipe radius, m.
        #[arg(long)]
        radius: f64,
        /// Pipe length along x, m.
        #[arg(long)]
        length: f64,
        /// Whole wedge angle, degrees (more than 0, less than 5).
        #[arg(long, default_value_t = 2.0)]
        angle: f64,
        /// Cells from the axis to the wall.
        #[arg(long, default_value_t = 20)]
        radial_cells: u32,
        /// Cells along the pipe.
        #[arg(long, default_value_t = 100)]
        axial_cells: u32,
        /// Cell at the wall over the cell at the axis (below 1 = finer at the wall).
        #[arg(long, default_value_t = 1.0)]
        radial_grading: f64,
        /// Replace an existing system/blockMeshDict.
        #[arg(long)]
        overwrite: bool,
    },
    /// ADV-27 / MIL-11: export a finished case's surface pressure loads for a structural tool:
    /// OUT gets one row per wall face (`face,patch,x,y,z,ax,ay,az,p,fx,fy,fz`, SI units in the
    /// header comments) and `<stem>-sections.csv` next to it the sectional loads (N equal strips
    /// along a span or body axis: force, moment, normal force per metre), both headed by the
    /// load-case label and the flight condition. Loads are pressure only unless the latest time
    /// holds a wallShearStress field (the header says which). Body axes are the case frame.
    /// Format: docs/contracts/alder-format.md.
    ///
    /// Exit 0 when both files were written (stdout gets their names), 1 when a value is missing
    /// (stderr names it and the next action; nothing is written), 2 for an invalid invocation.
    ExportLoads {
        /// The finished case folder.
        case: std::path::PathBuf,
        /// The face CSV to write.
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
        #[command(flatten)]
        loads: LoadArgs,
    },
    /// ORN-C-008: write the ALDER aero exchange (`orion-to-alder` schema 0.1) of a finished case:
    /// forces per wall patch and in total, CL/CD/Cm, the frame and references, the ORION and
    /// OpenFOAM identity, whether the run settled, the SHA-256 of each source file, and the
    /// sectional loads (ORN-C-009) along the span axis.
    /// Format: docs/contracts/alder-format.md. Import it with `alder import orion`.
    ///
    /// Exit 0 when OUT was written (stdout gets its name), 1 when a value is missing (stderr
    /// names it and the next action; nothing is written), 2 for an invalid invocation.
    ExportAlder {
        #[command(flatten)]
        loads: LoadArgs,
        /// The ALDER surface name the sectional loads are filed under (it must match a surface
        /// of the contract the importer adds them to); the patch names joined with `+` when
        /// omitted.
        #[arg(long, value_name = "NAME")]
        surface: Option<String>,
        /// The finished case folder.
        case: std::path::PathBuf,
        /// The TOML file to write.
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
        /// Which results to export; only the latest are supported.
        #[arg(long, value_name = "TIME", default_value = "latest", value_parser = ["latest"])]
        time: String,
    },
    /// INT-13: merge two studies' results tables (Study results' Export results (CSV)) into one
    /// table with no duplicate rows, written to OUT.
    ///
    /// The merged table has a `study` column first (each table's file name without `.csv`; a
    /// merged table keeps its rows' names, so it can be merged again), then every parameter and
    /// coefficient column of either table. Rows with the same value for every parameter are
    /// duplicates: one is kept, a finished row (`status` ok) over one without, otherwise
    /// SECOND's (taken as the newer study). Exit 0 when OUT was written, 1 when a table cannot
    /// be read or OUT cannot be written (nothing is written), 2 for an invalid invocation.
    /// stdout gets the one-line outcome.
    MergeStudies {
        /// The first (older) study's results CSV.
        first: std::path::PathBuf,
        /// The second (newer) study's results CSV.
        second: std::path::PathBuf,
        /// The merged table's file.
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    /// ADV-32 / FAA-11: write the droplet tracking files (cloud properties, release positions,
    /// carrier air, the icing condition record) into CASE, a copy of a solved flow case, from a
    /// JSON file that holds the icing condition and the release window
    /// (`docs/droplet-tracking.md`). Exit 0 when the files were written, 1 when the file cannot be
    /// read or holds an invalid case (stderr names each problem and the fix; nothing is written),
    /// 2 for an invalid invocation.
    DropletCase {
        /// The case folder to write into.
        case: std::path::PathBuf,
        /// The JSON file with the droplet case.
        #[arg(long, value_name = "FILE")]
        conditions: std::path::PathBuf,
    },
    /// FAA-11: grow the analytical rime ice shape of a solved droplet case (`orion droplet-case`
    /// with `ice_patches`, then `uncoupledKinematicParcelFoam`) on the wall patch PATCH and write
    /// `ice-shape.csv`, `ice-shape.stl` and `ice-shape.json` into OUT. Every file carries the
    /// analytical-ice-shape mark and the icing condition (`docs/droplet-tracking.md`). Exit 0
    /// when the files were written, 1 when the case has no droplet hits or the patch is wrong
    /// (stderr names the problem and the fix), 2 for an invalid invocation.
    IceShape {
        /// The solved droplet case folder.
        case: std::path::PathBuf,
        /// The wall patch the ice grows on (one of the case's `ice_patches`).
        #[arg(long)]
        patch: String,
        /// The ice density, kg/m3 (rime ice is 600 to 900).
        #[arg(long, value_name = "KG_M3", default_value_t = case_writer::ice_shape::RIME_DENSITY_KG_M3)]
        ice_density: f64,
        /// The folder the three files are written into.
        #[arg(long, value_name = "DIR")]
        out: std::path::PathBuf,
    },
    /// ADV-36: write the pipe flow template, an axisymmetric `simpleFoam` case of a straight pipe
    /// (`docs/pipe-flow.md`), into CASE from the diameter, the length, the flow rate or the
    /// pressure drop, and the fluid, and print the Reynolds number, the Moody chart friction
    /// factor and the pressure drop it predicts. Exit 0 when the files were written, 1 when an
    /// input is invalid (stderr names each problem and the fix; nothing is written), 2 for an
    /// invalid invocation.
    PipeCase {
        /// The case folder to write into.
        case: std::path::PathBuf,
        /// Pipe inner diameter, m.
        #[arg(long, value_name = "M")]
        diameter: f64,
        /// Pipe length, m.
        #[arg(long, value_name = "M")]
        length: f64,
        /// Volume flow rate, m3/s (give this or --pressure-drop).
        #[arg(long, value_name = "M3_S", conflicts_with = "pressure_drop")]
        flow_rate: Option<f64>,
        /// Pressure drop over the length, Pa (give this or --flow-rate).
        #[arg(long, value_name = "PA")]
        pressure_drop: Option<f64>,
        /// Fluid of the library: `water` (20 degC) or `air` (15 degC, sea level).
        #[arg(long, value_name = "NAME", conflicts_with_all = ["density", "viscosity"])]
        fluid: Option<String>,
        /// Fluid density, kg/m3 (with --viscosity, for a fluid not in the library).
        #[arg(long, value_name = "KG_M3", requires = "viscosity")]
        density: Option<f64>,
        /// Fluid dynamic viscosity, Pa s.
        #[arg(long, value_name = "PA_S", requires = "density")]
        viscosity: Option<f64>,
        /// Equivalent sand roughness of the wall, m (default 0, smooth).
        #[arg(long, value_name = "M", default_value_t = 0.0)]
        roughness: f64,
        /// ADV-38: a power-law fluid's consistency K, Pa s^n (with --power-law-index and
        /// --density; laminar flow only).
        #[arg(long, value_name = "PA_SN", requires_all = ["power_law_index", "density"], conflicts_with_all = ["fluid", "viscosity"])]
        power_law_consistency: Option<f64>,
        /// The power-law flow behaviour index n.
        #[arg(long, value_name = "N", requires = "power_law_consistency")]
        power_law_index: Option<f64>,
        /// ADV-39: a fully developed inlet profile as a mapped condition: the inlet copies the
        /// velocity (at the mean velocity) and the turbulence of the section at 90 percent of the
        /// pipe length. Needs a pipe of at least 4 diameters.
        #[arg(long)]
        developed_inlet: bool,
        /// ADV-35: add a passive scalar `tracer` released on the inner FRACTION (0 to 1) of the
        /// inlet radius (see `orion scalar-balance`).
        #[arg(long, value_name = "FRACTION")]
        tracer_core: Option<f64>,
    },
    /// ADV-40: write a venturi cavitation case, an axisymmetric `interPhaseChangeFoam` case
    /// (`docs/pipe-flow.md`), into CASE and print the throat velocity, the single-phase
    /// (Bernoulli) throat pressure and whether vapour is expected. Run `blockMesh` and
    /// `interPhaseChangeFoam` in the folder afterwards. Exit 0 when the files were written, 1 when
    /// an input is invalid (stderr names each problem and the fix; nothing is written).
    VenturiCase {
        /// The case folder to write into.
        case: std::path::PathBuf,
        /// Inlet (and outlet pipe) diameter, m.
        #[arg(long, value_name = "M", default_value_t = 0.05)]
        inlet_diameter: f64,
        /// Throat diameter, m.
        #[arg(long, value_name = "M", default_value_t = 0.025)]
        throat_diameter: f64,
        /// Length of the converging section, m.
        #[arg(long, value_name = "M", default_value_t = 0.1)]
        converging_length: f64,
        /// Length of the diverging section, m.
        #[arg(long, value_name = "M", default_value_t = 0.1)]
        diverging_length: f64,
        /// Inlet velocity, m/s.
        #[arg(long, value_name = "M_S", default_value_t = 4.5)]
        inlet_velocity: f64,
        /// Absolute outlet pressure, Pa.
        #[arg(long, value_name = "PA", default_value_t = 100000.0)]
        outlet_pressure: f64,
    },
    /// ADV-03: print a gas model's viscosity, conductivity and Cp at each temperature, with the
    /// published air values (Lemmon and Jacobsen 2004) and the difference in percent, and with
    /// `--write CASE` write its `constant/thermophysicalProperties` into CASE. Exit 0 on success,
    /// 1 when the model cannot be written for the energy variable (stderr names the fix).
    GasProperties {
        /// air-polynomial (default; sensible enthalpy only), air-sutherland-fitted,
        /// air-sutherland (OpenFOAM's usual constants) or air-constant.
        #[arg(long, default_value = "air-polynomial")]
        model: String,
        /// Temperatures to print, K (repeatable).
        #[arg(long = "temperature", value_name = "K", default_values_t = vec![300.0, 1000.0])]
        temperatures: Vec<f64>,
        /// The energy variable: enthalpy (sensibleEnthalpy) or internal (sensibleInternalEnergy).
        #[arg(long, default_value = "enthalpy")]
        energy: String,
        /// Write `constant/thermophysicalProperties` into this case folder.
        #[arg(long, value_name = "CASE")]
        write: Option<std::path::PathBuf>,
    },
    /// PHY-08 / PHY-06: write a compressible, transient `rhoCentralFoam` case of the
    /// forward-facing step (the OpenFOAM `forwardStep` geometry, scaled to the step height) into
    /// CASE with the gas, flux scheme, limiter and time controls given, and print the freestream
    /// speed and the first time step. Run `blockMesh` and `rhoCentralFoam` in the folder
    /// afterwards. Exit 0 when written, 1 when an input is invalid (stderr names each problem and
    /// the fix; nothing is written), 2 for an unknown scheme or limiter name.
    ForwardStepCase(ForwardStepArgs),
    /// NUM-20: reads the written definition of each reference case of a phase and prints one
    /// line per case with its open data source, quantity and tolerance. Exit 0 when all 5
    /// fields are filled for every case, 1 when a field is blank (stderr names it), 2 for an
    /// unknown phase. Without `--phase` it reads every case.
    CheckReferences {
        /// The phase to check: 0 to 9, with 8a and 8b.
        #[arg(long, value_name = "PHASE")]
        phase: Option<String>,
    },
    /// MSH-20: checks the shock zone of a solved compressible blunt-body case (its latest `p`)
    /// against the recommended cell size (Billig's standoff distance over 10) and prints the
    /// shock faces, the largest spacing across the shock and, when it is too coarse, the
    /// warning and the fix. Exit 0 when checked (warning or not), 1 when the case cannot be read
    /// or an input is invalid, 2 for an unknown body.
    ShockCheck {
        /// The solved case folder.
        case: std::path::PathBuf,
        /// Freestream Mach number (above 1).
        #[arg(long)]
        mach: f64,
        /// Nose radius of the body, m.
        #[arg(long, value_name = "M")]
        nose_radius: f64,
        /// Body shape: cylinder (2D, or a blunt leading edge) or sphere.
        #[arg(long, default_value = "cylinder")]
        body: String,
    },
    /// NUM-18: a symmetry check of a solved CASE: splits the wall faces by a mirror plane, adds up
    /// the pressure and viscous force on each half and compares them. Prints the two forces, the
    /// ratio of their magnitudes and the difference between one force and the mirror image of
    /// the other; a symmetric result has both within the tolerance. A symmetric setup that gives
    /// an asymmetric result is reported as such. Exit 0 when symmetric, 1 when asymmetric or the
    /// case cannot give the forces (stderr names the problem and the next action), 2 for an
    /// invalid input.
    SymmetryCheck {
        /// The solved case folder.
        case: std::path::PathBuf,
        /// The plane's normal: x, y, z or three numbers such as 0,1,0.
        #[arg(long, default_value = "y", value_name = "DIR")]
        normal: String,
        /// A point on the plane, as x,y,z (default 0,0,0).
        #[arg(long, value_name = "X,Y,Z")]
        point: Option<String>,
        /// The largest accepted difference from symmetry, percent.
        #[arg(long, default_value_t = post_processing::symmetry_check::DEFAULT_TOLERANCE_PERCENT)]
        tolerance: f64,
        /// Wall patches to include, comma-separated (default: every wall patch).
        #[arg(long, value_delimiter = ',')]
        patches: Vec<String>,
        /// Fluid density, kg/m3, for an incompressible solver's kinematic pressure.
        #[arg(long, value_name = "KG_M3", default_value_t = 1.0)]
        density: f64,
    },
    /// NUM-18: a periodicity check of a solved CASE: for each pair of cyclic patches compares the
    /// two sides (face count, area vectors, net flux, pressure force and momentum flux) and
    /// prints the mismatch in percent. A pair inside the tolerance is periodic; a periodic setup
    /// that gave a result that is not periodic is reported as such. Exit 0 when every pair is
    /// periodic (or the case has no cyclic pair), 1 when a pair is not periodic or the case
    /// cannot give the values (stderr names the problem and the next action), 2 for an invalid
    /// input.
    PeriodicityCheck {
        /// The solved case folder.
        case: std::path::PathBuf,
        /// The largest accepted mismatch between the two sides, percent.
        #[arg(long, default_value_t = post_processing::periodicity_check::DEFAULT_TOLERANCE_PERCENT)]
        tolerance: f64,
        /// Fluid density, kg/m3, for an incompressible solver's kinematic pressure and flux.
        #[arg(long, value_name = "KG_M3", default_value_t = 1.0)]
        density: f64,
    },
    /// INT-09 / INT-10: writes CASE's OpenFOAM mesh as a Gmsh 2.2 ASCII `.msh` file, one physical surface per
    /// patch (the patch names survive a read back with `gmshToFoam`) and one physical volume. Every
    /// cell must be a tetrahedron, hexahedron, prism or pyramid. Prints the cell and patch counts
    /// written to stdout. Exit 0 on success, 1 when the mesh is missing or has a cell Gmsh has no
    /// element for (stderr names the fix), 2 for an unknown format or an existing output file.
    /// With `--format vtk` the output is a new folder in the layout `foamToVTK` writes (one
    /// `internal.vtu` of the cells and one `boundary/<patch>.vtp` per patch) that ParaView opens
    /// and `import-mesh` reads back with its patch names. With `--format cgns` the output is a
    /// CGNS (HDF5) file of polyhedra with one boundary condition per patch; `--results` adds the
    /// case's newest time folder (or `--time NAME`) as cell-centred solution data.
    ExportMesh {
        /// The meshed case folder.
        case: std::path::PathBuf,
        /// The format: gmsh, vtk or cgns.
        #[arg(long, default_value = "gmsh")]
        format: String,
        /// The file (gmsh, cgns) or new folder (vtk) to write; an existing one is never
        /// overwritten.
        #[arg(long, value_name = "PATH")]
        out: std::path::PathBuf,
        /// CGNS: also write the fields of the newest time folder.
        #[arg(long)]
        results: bool,
        /// CGNS: the time folder to write the fields of (implies --results).
        #[arg(long, value_name = "NAME")]
        time: Option<String>,
    },
    /// PRJ-06: makes an ORION project from the OpenFOAM case folder CASE, in the folder
    /// given by --into: the case is copied verbatim, and its surfaces, mesh and settings are
    /// read into the project. Prints what was recognised and what was kept as it is. Exit 0 on
    /// success, 1 when the folder is not a case or the project cannot be written (stderr names
    /// the fix).
    ImportCase {
        /// The OpenFOAM case folder (the one that holds system and constant).
        case: std::path::PathBuf,
        /// The folder to put the new project in.
        #[arg(long, value_name = "DIR")]
        into: std::path::PathBuf,
        /// The project name; the case folder's name when omitted.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
    },
    /// INT-09: reads a VTK folder (`foamToVTK -ascii` output or ORION's VTK export: an
    /// `internal.vtu` and `boundary/*.vtp`) or a CGNS file of polyhedra (`--format cgns`, the
    /// NGON_n and NFACE_n sections) into CASE's `constant/polyMesh`, keeping the patch
    /// names. Faces that no patch file names go to the patch `defaultFaces`. Prints the cell and
    /// patch counts. Exit 0 on success, 1 when the files cannot be read or are not a valid mesh
    /// (stderr names the fix), 2 for an unknown format or a case that already has a mesh.
    ImportMesh {
        /// The case folder to put the mesh in.
        case: std::path::PathBuf,
        /// The format: vtk or cgns.
        #[arg(long, default_value = "vtk")]
        format: String,
        /// The VTK folder or CGNS file to read.
        #[arg(long, value_name = "PATH")]
        from: std::path::PathBuf,
    },
    /// INT-16: run CASE inside the container image of the OpenFOAM environment instead of in
    /// WSL2: `blockMesh` when the case has no mesh, `checkMesh`, then the solver named by
    /// `application` in system/controlDict, each in its own short-lived container with the case
    /// folder mounted, its output in `log.<step>` in the case. Build the image once with
    /// `docker build -t orion-openfoam:v2406 docker/openfoam-v2406`. stdout gets one `step` line
    /// per step; exit 0 when every step finished, 1 when one failed or the engine or image is
    /// missing (stderr names the fix), 2 for an invalid invocation.
    RunContainer {
        /// The case folder.
        case: std::path::PathBuf,
        /// The image to run in.
        #[arg(long, value_name = "IMAGE", default_value = run_control::container::DEFAULT_IMAGE)]
        image: String,
        /// The container engine: docker (default) or podman.
        #[arg(long, value_name = "ENGINE", default_value = run_control::container::DEFAULT_ENGINE)]
        engine: String,
    },
    /// INT-04: record the actions made in a project's GUI sessions as a script file. Every change
    /// the GUI makes is in the project's change history with a snapshot of the case after it;
    /// this writes them, in order, as one plain-text JSON file (the imported geometry goes in a
    /// folder named like the file with `.objects` added). The file is replayed with
    /// `replay-actions`. Exit 0 on success, 1 when the project has no recorded changes or one
    /// was made before snapshots were kept, 2 for an existing output file.
    RecordActions {
        /// The folder that holds the project.
        project_dir: std::path::PathBuf,
        /// The project's name.
        name: String,
        /// The script file to write; an existing file is never overwritten.
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    /// INT-04: replay an action script into a new project NAME in PROJECT_DIR: every recorded
    /// action is applied in order, each result is checked against the recorded one, and the same
    /// change history is recorded. With `--write-case CASE`, Case Setup's files are then written
    /// into the case folder CASE (which needs the system/controlDict meshing writes), exactly as
    /// the Solve button writes them. Exit 0 on success, 1 when an action does not give the
    /// recorded case or a file cannot be written, 2 for an unreadable script or a project name
    /// that is already used.
    ReplayActions {
        /// The script file written by `record-actions`.
        script: std::path::PathBuf,
        /// The folder to make the new project in.
        project_dir: std::path::PathBuf,
        /// The new project's name.
        name: String,
        /// Also write Case Setup's files into this case folder.
        #[arg(long, value_name = "CASE")]
        write_case: Option<std::path::PathBuf>,
    },
    /// RUN-06: a preview of how CASE's mesh splits across CORES processors with a METHOD
    /// (scotch, simple or hierarchical): decomposes a scratch copy of the mesh (the case is not
    /// touched) and prints, on stdout, the cells on each processor, the load imbalance (the
    /// busiest processor's cells above the average, in percent) and the faces at processor
    /// boundaries; the independent count from `cellDecomposition` and `decomposePar`'s own
    /// imbalance go to stderr. Exit 0 on success, 1 when the mesh is missing or decomposePar
    /// fails, 2 for an invalid input (fewer than 2 cores, an unknown method).
    DecompositionPreview {
        /// The meshed case folder.
        case: std::path::PathBuf,
        /// The number of processors (2 or more).
        #[arg(long)]
        cores: u32,
        /// The method: scotch, simple or hierarchical.
        #[arg(long, default_value = "scotch")]
        method: String,
        /// The OpenFOAM installation, as `<distribution>:<version>` (default: Settings >
        /// OpenFOAM).
        #[arg(long, value_name = "DISTRIBUTION:VERSION")]
        openfoam: Option<String>,
    },
    /// NUM-06: a time-step convergence study of a transient CASE (already meshed): three copies
    /// in a new `time-step-study-<n>` folder beside it, with time steps DT, RATIO x DT and
    /// RATIO^2 x DT (adjustTimeStep off, same end time), each solved in turn; then the chosen
    /// quantity at the end time gives the observed order of convergence, the extrapolated value
    /// and the time-step GCI, checked against the order of the case's time scheme. stdout holds
    /// the report; exit 0 when the study completes, 1 when a run fails or the quantity cannot
    /// be read, 2 for an invalid input (a step or ratio that is not valid, an end time that is
    /// not a whole number of the coarsest step, no quantity).
    TimeStepStudy {
        /// The transient case folder (with its mesh).
        case: std::path::PathBuf,
        /// The finest time step, s.
        #[arg(long, value_name = "S")]
        dt: f64,
        /// The ratio between consecutive time steps.
        #[arg(long, default_value_t = numerical_trust::time_step_study::DEFAULT_RATIO)]
        ratio: f64,
        /// The quantity: a probed field (`probes` function object), e.g. `--probe-field p`.
        #[arg(long, value_name = "FIELD", conflicts_with = "coefficient")]
        probe_field: Option<String>,
        /// Which probe of the probes object (from 0).
        #[arg(long, default_value_t = 0)]
        probe: usize,
        /// A vector field's component: x, y or z (default: its magnitude).
        #[arg(long)]
        component: Option<String>,
        /// The quantity: a force coefficient, cd, cl or cm (`forceCoeffs` function object).
        #[arg(long)]
        coefficient: Option<String>,
        /// The OpenFOAM installation, as `<distribution>:<version>` (default: Settings >
        /// OpenFOAM).
        #[arg(long, value_name = "DISTRIBUTION:VERSION")]
        openfoam: Option<String>,
    },
    /// NUM-13 / VER-03: run a case of the validation library and compare it with the published
    /// value in one step: writes the case, meshes it, solves it and prints a tab-separated
    /// table on stdout (measured, published, difference, tolerance, PASS or FAIL). Needs
    /// OpenFOAM v2406. Exit 0 when every case passes, 1 when a case fails or cannot run, 2 for
    /// an unknown case or no choice.
    Validate {
        /// The case id (see --list).
        #[arg(value_name = "CASE_ID", conflicts_with_all = ["all", "list"])]
        case_id: Option<String>,
        /// Run every case of the library.
        #[arg(long)]
        all: bool,
        /// List the cases with their published values and citations.
        #[arg(long, conflicts_with = "all")]
        list: bool,
        /// The folder for the case files (default: a new validation-run-<n> folder here).
        #[arg(long, value_name = "DIR")]
        into: Option<std::path::PathBuf>,
        /// The OpenFOAM installation, as `<distribution>:<version>` (default: Settings >
        /// OpenFOAM).
        #[arg(long, value_name = "DISTRIBUTION:VERSION")]
        openfoam: Option<String>,
    },
    /// ADV-12: write the reference transonic airfoil (inviscid NACA 0012, Mach 0.8, 1.25
    /// degrees, an O-grid of 24 576 cells, or 73 728 for the pressure-based choice) into CASE for the chosen solver. Run `blockMesh`, the
    /// solver and `postProcess -func writeCellCentres -latestTime` there, then the same command
    /// with `--report` prints the shock positions and the lift and drag against the reference.
    /// Exit 0 on success, 1 when the run is missing (stderr names the fix), 2 for an unknown
    /// solver name.
    TransonicAirfoil {
        /// The case folder.
        case: std::path::PathBuf,
        /// density-based: rhoCentralFoam, central fluxes made for shocks; explicit, so the
        /// smallest cell sets the time step. pressure-based: rhoPimpleFoam with transonic yes;
        /// implicit, larger time steps, for mostly subsonic flow with local shocks.
        #[arg(long, default_value = "density-based")]
        solver: String,
        /// Read the solved case and print the shock positions instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Freestream Mach number (default 0.8).
        #[arg(long)]
        mach: Option<f64>,
        /// Angle of attack, degrees (default 1.25).
        #[arg(long)]
        alpha: Option<f64>,
        /// Run length in chord transit times (default 40).
        #[arg(long)]
        transits: Option<f64>,
        /// Cells along each of the four airfoil sectors (default 96, or 192 pressure-based).
        #[arg(long)]
        sector_cells: Option<u32>,
        /// Cells from the airfoil to the outer boundary (default 64, or 96 pressure-based).
        #[arg(long)]
        radial_cells: Option<u32>,
        /// Outer boundary radius, chords (default 20).
        #[arg(long)]
        outer_radius: Option<f64>,
    },
    /// ADV-04: write a laminar hypersonic flat plate (Mach 6 at 20 km, isothermal wall, a
    /// 0.1 m plate, rhoCentralFoam) into CASE. Run `blockMesh`, `rhoCentralFoam` and
    /// `postProcess -func writeCellCentres -latestTime` there, then the same command with
    /// `--report` prints the wall heat flux and Stanton number along the plate against Eckert's
    /// reference-temperature method. Exit 0 on success, 1 when an input is invalid or the run is
    /// missing (stderr names the fix).
    HypersonicPlate {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the heat flux instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Freestream Mach number (default 6).
        #[arg(long)]
        mach: Option<f64>,
        /// Wall temperature, K (default 300).
        #[arg(long, value_name = "K")]
        wall_temperature: Option<f64>,
        /// Run length in plate transits at the freestream speed (default 10).
        #[arg(long)]
        transits: Option<f64>,
        /// Cells along the plate (default 150).
        #[arg(long)]
        plate_cells: Option<u32>,
        /// Cells across the height (default 100).
        #[arg(long)]
        height_cells: Option<u32>,
        /// Air with constant viscosity (1.8e-5 Pa s) and Prandtl number 0.71 instead of
        /// Sutherland's law, the same physics SU2 solves with a constant-viscosity model
        /// (INT-11). Allows a Mach number down to 1.5.
        #[arg(long)]
        constant_properties: bool,
    },
    /// RUN-15: say whether a GPU solver option is available.
    ///
    /// It is available when a GPU answers `nvidia-smi` and the OpenFOAM installation has
    /// an AmgX library (`libamgx*.so`). On a machine with no GPU the answer is "none" and the
    /// application shows no GPU option. Exit 0.
    GpuOptions {
        /// The WSL2 distribution to look in (Windows); omit to look on this machine.
        #[arg(long, value_name = "NAME")]
        distribution: Option<String>,
        /// The OpenFOAM installation folder to search for the library.
        #[arg(long, value_name = "FOLDER", default_value = "/opt/openfoam2406")]
        prefix: String,
    },
    /// INT-11: write an SU2 mesh and configuration from a meshed 2D OpenFOAM CASE into
    /// `CASE/su2`, so the same project runs in SU2 (an interface to another open-source solver).
    /// The case must use a perfect gas with constant viscosity (`transport const`), laminar flow,
    /// and the patch types wall, symmetryPlane and patch. Prints the solver that will be used.
    /// Exit 0 on success, 1 when the case cannot be read or converted (stderr names the fix).
    Su2Case {
        /// The meshed OpenFOAM case folder.
        case: std::path::PathBuf,
        /// First-order Roe fluxes (no reconstruction): converges to residual 1e-11 where the
        /// default second-order limited scheme stalls.
        #[arg(long)]
        first_order: bool,
    },
    /// INT-11: run SU2 (`SU2_CFD`, found on the PATH or in ORION_SU2) on the files written by
    /// `su2-case`, log to `CASE/log.SU2_CFD` and print the drag and lift coefficients.
    /// Exit 0 on success, 1 when SU2 is missing or stops with an error.
    Su2Run {
        /// The case folder.
        case: std::path::PathBuf,
    },
    /// INT-11: print the drag coefficient of the OpenFOAM run and of the SU2 run of CASE side by
    /// side, with the difference as a percentage. Exit 0 when they agree within `--limit`
    /// percent (default 5), 1 when they differ more or a run is missing.
    Su2Compare {
        /// The case folder.
        case: std::path::PathBuf,
        /// The largest accepted difference, percent.
        #[arg(long, value_name = "PERCENT", default_value_t = 5.0)]
        limit: f64,
    },
    /// NUM-08 / NUM-10: a comparison study of a written, meshed CASE over one setting: `--vary
    /// schemes` (first-order upwind, second-order linearUpwind and limited limitedLinear: the
    /// Case Setup presets) or `--vary turbulence` (kEpsilon, kOmegaSST, SpalartAllmaras). SETUP
    /// is the case's Case Setup file (Case Setup > Export setup). One case per option is made
    /// in a new `compare-<setting>-<n>.study` folder beside CASE (the mesh is kept, each case
    /// rewritten from SETUP with that one setting changed) and solved; then stdout holds the
    /// comparison table as CSV (each case's final force coefficients, then the max-min and
    /// percent-of-mean spread rows) and the study folder holds comparison-table.csv and
    /// comparison-plot.pdf. Exit 0 when the study completes, 1 when a run fails or has no
    /// coefficients, 2 for an invalid input (unknown --vary, unreadable setup).
    CompareStudy {
        /// The written and meshed case folder.
        case: std::path::PathBuf,
        /// The case's Case Setup file (TOML).
        #[arg(long, value_name = "FILE")]
        setup: std::path::PathBuf,
        /// What to vary: `schemes` or `turbulence`.
        #[arg(long, value_name = "WHAT")]
        vary: String,
        /// The length unit the setup's lengths are in: mm, cm, m, in or ft.
        #[arg(long, default_value = "m")]
        length_unit: String,
        /// How many cases to solve at once.
        #[arg(long, default_value_t = 1)]
        parallel: usize,
        /// The OpenFOAM installation, as `<distribution>:<version>` (default: Settings >
        /// OpenFOAM).
        #[arg(long, value_name = "DISTRIBUTION:VERSION")]
        openfoam: Option<String>,
    },
    /// ADV-06: write a Mach 3 wedge (a 15 degree ramp, inviscid rhoCentralFoam) into CASE. Run
    /// `blockMesh`, `rhoCentralFoam` and `postProcess -func writeCellCentres -latestTime` there,
    /// then the same command with `--report` detects the oblique shock in the pressure field
    /// and prints its angle and strength against oblique shock theory. Exit 0 on success, 1
    /// when an input is invalid or the run is missing (stderr names the fix).
    WedgeShock {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the shock instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Freestream Mach number (default 3).
        #[arg(long)]
        mach: Option<f64>,
        /// Ramp angle, degrees (default 15).
        #[arg(long)]
        theta: Option<f64>,
        /// Cell size, m (default 0.0005).
        #[arg(long)]
        cell: Option<f64>,
    },
    /// ADV-01: write a Mach 10 blunt body case.
    ///
    /// A half cylinder in a hypersonic stream (inviscid rhoCentralFoam) is written into CASE, in a
    /// perfect gas or in air with a specific heat that rises with temperature. Run `blockMesh`, `rhoCentralFoam` and `postProcess -func writeCellCentres
    /// -latestTime` there, then the same command with `--report` reads the shock stand-off distance
    /// on the stagnation line and prints it against Billig's perfect-gas correlation. Exit 0 on
    /// success, 1 when an input is invalid or the run is missing (stderr names the fix).
    BluntBody {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the stand-off instead of writing the case.
        #[arg(long)]
        report: bool,
        /// The gas: `perfect` (gamma 1.4, default) or `variable-cp` (JANAF air, no dissociation).
        #[arg(long, default_value = "perfect")]
        gas: String,
        /// The flux: `kurganov` (default) or `tadmor`.
        #[arg(long, default_value = "kurganov")]
        flux: String,
        /// Freestream Mach number (default 10).
        #[arg(long)]
        mach: Option<f64>,
        /// Cells round the body (default 120).
        #[arg(long)]
        round_cells: Option<u32>,
        /// Cells outward from the body (default 80).
        #[arg(long)]
        outward_cells: Option<u32>,
        /// ADV-07, the shock-fitting aid: read the bow shock of this solved blunt-body case (run
        /// `postProcess -func writeCellCentres -latestTime` there first) and write CASE as a mesh
        /// fitted to it, with fine cells only across the shock.
        #[arg(long, value_name = "SOLVED_CASE")]
        shock_fit_from: Option<std::path::PathBuf>,
        /// With `--report` on a fitted case: compare its shock region with this solved case of
        /// the same body refined both ways (cell count and shock thickness, ADV-07).
        #[arg(long, value_name = "REFINED_CASE", requires = "report")]
        compare: Option<std::path::PathBuf>,
    },
    /// ADV-31: write the pulsating sphere far-field noise case.
    ///
    /// A sphere in still air pulses its surface in and out (inviscid rhoPimpleFoam, 3D), and
    /// OpenFOAM's surfaces function object writes the pressure, velocity and density on the
    /// sphere every time step. Run `blockMesh` and `rhoPimpleFoam` in CASE, then the same command
    /// with `--report` carries the surface data to a far observer with the Ffowcs Williams-Hawkings
    /// integral and prints the pressure against the analytic result. Exit 0 on success, 1 when an
    /// input is invalid or the run is missing (stderr names the fix).
    #[command(hide = true)]
    PulsatingSphere {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the far-field pressure instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Helmholtz number k a, which sets the frequency (default 1).
        #[arg(long)]
        ka: Option<f64>,
        /// Run length in periods (default 8; the first 3 are left out of the comparison).
        #[arg(long)]
        periods: Option<f64>,
        /// Observer distance from the centre, in sphere radii (default 100).
        #[arg(long, value_name = "RADII")]
        observer: Option<f64>,
    },
    /// ADV-28: write the flexible flap fluid-structure interaction case (preCICE).
    ///
    /// Writes the coupled case into CASE: `precice-config.xml`, an OpenFOAM pimpleFoam moving-mesh
    /// case in `fluid/` and a CalculiX model of the flap in `solid/`. Run `blockMesh` then
    /// `pimpleFoam` in `fluid/` and, at the same time, `ccx_preCICE -i flap
    /// -precice-participant Solid` in `solid/` (preCICE, the OpenFOAM adapter and the CalculiX
    /// adapter must be installed), then the same command with `--report` prints the flap tip's
    /// swing against the published reference. Exit 0 on success, 1 when an input is invalid or the
    /// run is missing (stderr names the fix).
    #[command(hide = true)]
    FsiFlap {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the coupled run's flap-tip watch point instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Run length, s (default 5).
        #[arg(long, value_name = "S")]
        end_time: Option<f64>,
    },
    /// ADV-26: write the Eglin wing, pylon and finned store release case.
    ///
    /// Writes the settling stage into CASE: the wing, pylon and store surfaces (the store at its
    /// published position at the end of the ejector stroke), meshing dictionaries and a held store.
    /// Run `blockMesh`, `snappyHexMesh -overwrite`, `createPatch -overwrite` and `rhoPimpleFoam`
    /// there. Then `--release` switches the case to second-order settling; run `rhoPimpleFoam`
    /// again. Then `--release` again releases the store on a moving mesh; run `rhoPimpleFoam` again.
    /// Then `--report` compares the store path with the published one. Exit
    /// 0 on success, 1 when an input is invalid or a stage is missing (stderr names the fix).
    #[command(hide = true)]
    StoreSeparation {
        /// The case folder.
        case: std::path::PathBuf,
        /// Move a settled case on: to second-order settling, then to the released store.
        #[arg(long, conflicts_with = "report")]
        release: bool,
        /// Compare the released run's store path with the published path.
        #[arg(long)]
        report: bool,
        /// Release time, s: a published time (default 0.06, the end of the ejector stroke).
        #[arg(long, value_name = "S")]
        start_time: Option<f64>,
        /// End time, s (default 0.33, the end of the published path).
        #[arg(long, value_name = "S")]
        end_time: Option<f64>,
        /// Coarsen every refinement level by this many steps, for a quick trial (default 0).
        #[arg(long, value_name = "N")]
        coarsen: Option<u32>,
    },
    /// ADV-21: write a case with several rotors at their own speeds.
    ///
    /// Writes a box of air with flat pitched blades on each rotor, a rotating zone per rotor in
    /// `MRFProperties` and a forces output per blade into CASE. Run `blockMesh`, `snappyHexMesh
    /// -overwrite`, `topoSet` and `pimpleFoam` there (one revolution of the slowest rotor), then
    /// the same command with `--report` prints each rotor's own thrust, torque and power. Exit 0
    /// on success, 1 when an input is invalid or the run is missing (stderr names the fix).
    MultiRotor {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print each rotor's thrust instead of writing the case.
        #[arg(long)]
        report: bool,
        /// One rotation rate per rotor, rpm (negative turns the other way). Default 1200,-1800.
        #[arg(
            long,
            value_name = "A,B",
            value_delimiter = ',',
            allow_negative_numbers = true
        )]
        rpm: Option<Vec<f64>>,
        /// The blade tip radius, m (default 0.2).
        #[arg(long)]
        radius: Option<f64>,
        /// Blades per rotor (default 2).
        #[arg(long)]
        blades: Option<u32>,
        /// The blade pitch, degrees (default 10).
        #[arg(long, allow_negative_numbers = true)]
        pitch: Option<f64>,
        /// The air speed at the inlet along +x, m/s (default 0: static thrust).
        #[arg(long)]
        inflow: Option<f64>,
        /// How long to run, in revolutions of the slowest rotor (default 1).
        #[arg(long)]
        revolutions: Option<f64>,
        /// Make the box a duct and run it steady for this many iterations (a fan curve case).
        #[arg(long)]
        duct_iterations: Option<u32>,
    },
    /// ADV-24: print a fan curve from solved cases.
    ///
    /// Each CASE is one flow rate of a sweep. Gives the volume flow and the pressure rise
    /// (total, static and total-to-static) between the inlet and outlet patches, writes
    /// `fan-curve.csv` and `fan-curve.svg` into the output folder and, with `--reference fan-01`
    /// (or a CSV file), the deviation from the published curve. The cases need the
    /// `surfaceAverage_<patch>` outputs. Exit 0 on success, 1 when a case lacks them or no point
    /// is inside the reference, 2 for a bad value.
    FanCurve {
        /// The solved case folders, one per flow rate.
        #[arg(required = true)]
        cases: Vec<std::path::PathBuf>,
        /// The inlet patch (default `inlet`).
        #[arg(long, default_value = "inlet")]
        inlet: String,
        /// The outlet patch (default `outlet`).
        #[arg(long, default_value = "outlet")]
        outlet: String,
        /// The fluid density, kg/m3, for a solver whose pressure is kinematic (default 1.2).
        #[arg(long, default_value_t = 1.2)]
        density: f64,
        /// The reference curve: `fan-01` (the benchmark fan) or a CSV file of flow and rise.
        #[arg(long)]
        reference: Option<String>,
        /// Where `fan-curve.csv` and `fan-curve.svg` go (default: the first case's parent).
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
    /// ADV-18: print a rotor's performance.
    ///
    /// Gives thrust, torque, power, thrust coefficient, power coefficient and figure of merit from
    /// the forces on its blade patches in a solved CASE. The case must carry `<patch>_forces` function objects (Case Setup writes them). Exit 0 on
    /// success, 1 when the forces are missing, 2 for a bad value.
    RotorPerformance {
        /// The solved case folder.
        case: std::path::PathBuf,
        /// The blade wall patches (comma separated).
        #[arg(long, value_name = "A,B", value_delimiter = ',', required = true)]
        patches: Vec<String>,
        /// The rotor radius, m.
        #[arg(long)]
        radius: f64,
        /// The rotation rate in revolutions per minute (negative turns the other way).
        #[arg(long)]
        rpm: f64,
        /// The rotation axis, thrust is measured along it (default 0,0,1).
        #[arg(long, value_name = "X,Y,Z", value_delimiter = ',', num_args = 3)]
        axis: Option<Vec<f64>>,
        /// A point on the axis the moments are taken about (default 0,0,0).
        #[arg(long, value_name = "X,Y,Z", value_delimiter = ',', num_args = 3)]
        origin: Option<Vec<f64>>,
        /// The freestream speed along the axis, m/s (default 0: hover).
        #[arg(long, default_value_t = 0.0)]
        speed: f64,
        /// The air density the forces are in, kg/m3 (default 1.225).
        #[arg(long, default_value_t = 1.225)]
        density: f64,
    },
    /// ADV-23: make the cases of a rotor sweep, or plot their curve.
    ///
    /// Without `--report`, makes one case per value in OUT/case-NNNN from the BASE case (a rotor in a rotating zone: `constant/MRFProperties` with one `omega`),
    /// each with its rotation rate and, for a stream, its freestream speed. Run the cases, then
    /// the same command with `--report` and the blade patches writes `rotor-curve.csv` and the
    /// power coefficient plot `rotor-curve.svg` into OUT. Exit 0 on success, 1 when the base case
    /// or a forces output is missing, 2 for a bad value.
    RotorSweep {
        /// The base case folder.
        base: std::path::PathBuf,
        /// The folder the cases are written to (must not exist yet), and the report goes into.
        #[arg(long)]
        out: std::path::PathBuf,
        /// What the values are: `tip-speed-ratio`, `advance-ratio` or `rotation-rate` (rpm).
        #[arg(long, value_parser = ["tip-speed-ratio", "advance-ratio", "rotation-rate"])]
        kind: String,
        /// The swept values (comma separated), for example 2,3,4,5,6,7,8,9.
        #[arg(long, value_delimiter = ',', required = true)]
        values: Vec<f64>,
        /// The rotor radius, m.
        #[arg(long)]
        radius: f64,
        /// Held fixed: the freestream speed (m/s) for a tip speed ratio sweep, the rotation
        /// rate (rpm) for an advance ratio sweep.
        #[arg(long, default_value_t = 0.0)]
        fixed: f64,
        /// Read the run cases and write the curve instead of making the cases.
        #[arg(long)]
        report: bool,
        /// The blade wall patches (comma separated), needed with `--report`.
        #[arg(long, value_delimiter = ',')]
        patches: Vec<String>,
        /// The rotation axis (default 0,0,1).
        #[arg(long, value_name = "X,Y,Z", value_delimiter = ',', num_args = 3)]
        axis: Option<Vec<f64>>,
        /// A point on the axis the moments are taken about (default 0,0,0).
        #[arg(long, value_name = "X,Y,Z", value_delimiter = ',', num_args = 3)]
        origin: Option<Vec<f64>>,
        /// The density the forces are in, kg/m3 (default 1.225).
        #[arg(long, default_value_t = 1.225)]
        density: f64,
    },
    /// ADV-14: write a flat plate with boundary-layer transition (the ERCOFTAC T3A case,
    /// `simpleFoam` with the kOmegaSSTLM transition model) into CASE from the freestream
    /// turbulence level. Run `blockMesh` and `simpleFoam` there, then `postProcess -func
    /// writeCellCentres -latestTime`; the same command with `--report` prints the transition
    /// point (skin-friction minimum) against the empirical correlations. Exit 0 on success, 1
    /// when an input is invalid or the run is missing (stderr names the fix).
    FlatPlate {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the transition point instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Freestream turbulence intensity, percent (default 3.3).
        #[arg(long, value_name = "PERCENT")]
        tu: Option<f64>,
        /// Freestream speed, m/s (default 5.4).
        #[arg(long, value_name = "M_S")]
        speed: Option<f64>,
        /// Plate length, m (default 1.2).
        #[arg(long, value_name = "M")]
        length: Option<f64>,
        /// Streamwise cell size, m (default 0.0025).
        #[arg(long, value_name = "M")]
        cell_x: Option<f64>,
    },
    /// ADV-19: write an actuator disk (OpenFOAM's actuationDiskSource in an axisymmetric wedge,
    /// `simpleFoam`) into CASE from the thrust coefficient. Run `blockMesh` and `simpleFoam`
    /// there, then `postProcess -func writeCellCentres -latestTime` and `postProcess -func
    /// writeCellVolumes -latestTime`; the same command with `--report` prints the thrust the
    /// solution delivers (a momentum balance around the disk) against the set value, and the
    /// velocity through the disk against momentum theory. Exit 0 on success, 1 when an input is
    /// invalid or the run is missing (stderr names the fix).
    ActuatorDisk {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the thrust instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Thrust coefficient, above 0 and below 1 (default 0.75).
        #[arg(long)]
        ct: Option<f64>,
        /// Freestream speed, m/s (default 10).
        #[arg(long, value_name = "M_S")]
        speed: Option<f64>,
        /// Disk radius, m (default 1).
        #[arg(long, value_name = "M")]
        radius: Option<f64>,
        /// The NTNU model wind turbine in its wind tunnel instead (ADV-20): a 0.894 m disk at
        /// Ct 0.87 in 10 m/s with 13 percent blockage and 0.23 percent turbulence, `kOmegaSST`;
        /// `--report` compares the wake 6 diameters behind it with the laser measurements.
        #[arg(long)]
        wind_tunnel: bool,
        /// Multiply the radial and downstream cell counts by this whole number (default 1), for
        /// a mesh check.
        #[arg(long, value_name = "N")]
        refine: Option<u32>,
        /// With `--wind-tunnel`: the rotor as blade elements (the real NTNU blade, chord and
        /// twist, with its airfoil's lift and drag) in the tunnel's own box instead of an
        /// actuator disk; the pitch is trimmed to the measured thrust.
        #[arg(long)]
        blade_element: bool,
        /// With `--blade-element`: the cell size around the rotor and wake, m (default 0.036).
        #[arg(long, value_name = "M")]
        cell_size: Option<f64>,
        /// With `--blade-element`: a fixed collective pitch in degrees instead of the trim.
        #[arg(long, value_name = "DEG")]
        pitch: Option<f64>,
    },
    #[command(hide = true)]
    /// ADV-19: write an actuator line (a straight lifting line of body force with an elliptic
    /// lift distribution across a uniform stream, laminar `simpleFoam`) into CASE. Run `blockMesh`,
    /// `topoSet` and `simpleFoam` there and `postProcess -func writeCellCentres -latestTime`; the same command with `--report` prints the downwash at the line
    /// against lifting-line theory. Exit 0 on success, 1 when an input is
    /// invalid or the run is missing (stderr names the fix).
    ActuatorLine {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the downwash instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Lift divided by the density, m4/s2 (default 31.4).
        #[arg(long, value_name = "M4_S2")]
        lift: Option<f64>,
    },
    #[command(hide = true)]
    /// ADV-10: write a two-ramp external compression inlet (planar, inviscid `rhoCentralFoam`)
    /// into CASE. Run `blockMesh` and `rhoCentralFoam` there and `postProcess -func
    /// writeCellCentres -func writeCellVolumes -latestTime`; the same command with `--report`
    /// reads the inlet face (the plane at the second ramp's end) with the inlet analysis tool and
    /// compares the total pressure recovery with the published oblique shock relations. Exit 0
    /// on success, 1 when an input is invalid or the run is missing (stderr names the fix).
    RampInlet {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the recovery instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Free stream Mach number (default 3).
        #[arg(long, value_name = "MACH")]
        mach: Option<f64>,
        /// Turn at the first ramp, degrees (default 10).
        #[arg(long, value_name = "DEG")]
        turn1: Option<f64>,
        /// Further turn at the second ramp, degrees (default 14).
        #[arg(long, value_name = "DEG")]
        turn2: Option<f64>,
        /// Cell size, m (default 0.0004).
        #[arg(long, value_name = "M")]
        cell: Option<f64>,
    },
    #[command(hide = true)]
    /// ADV-10: the supersonic inlet analysis tool. Reads a solved compressible CASE (after
    /// `postProcess -func writeCellCentres -func writeCellVolumes -latestTime`) at a plane and
    /// prints the total pressure recovery, the distortion and the mass flow ratio. The plane is the
    /// layer of cells across `--axis` nearest `--position`, cut to `--range LO,HI` along
    /// `--cut-axis`. The free stream is `--pressure`, `--temperature` and `--mach` (air).
    InletAnalysis {
        /// The case folder.
        case: std::path::PathBuf,
        /// Axis the plane is across: x, y or z (default x).
        #[arg(long, value_name = "AXIS", default_value = "x")]
        axis: String,
        /// Position of the plane along that axis, m.
        #[arg(long, value_name = "M", allow_hyphen_values = true)]
        position: f64,
        /// Axis the cut range is on (default y).
        #[arg(long, value_name = "AXIS", default_value = "y")]
        cut_axis: String,
        /// The part of the plane to read, lower and upper bound on the cut axis, m.
        #[arg(long, value_name = "LO,HI", allow_hyphen_values = true)]
        range: String,
        /// Free stream static pressure, Pa.
        #[arg(long, value_name = "PA")]
        pressure: f64,
        /// Free stream static temperature, K.
        #[arg(long, value_name = "K")]
        temperature: f64,
        /// Free stream Mach number.
        #[arg(long, value_name = "MACH")]
        mach: f64,
        /// Capture area for the mass flow ratio, m2 (including the case's depth).
        #[arg(long, value_name = "M2")]
        capture_area: Option<f64>,
    },
    /// ADV-25: write a sphere falling in still air (axisymmetric wedge, `pimpleFoam` with
    /// OpenFOAM's six-degree-of-freedom rigid body motion, held on the axis) into CASE. Run
    /// `blockMesh` and `pimpleFoam` there (about 8 minutes); the same command with `--report`
    /// prints the terminal speed the sphere reaches against the drag balance. Exit 0 on success,
    /// 1 when an input is invalid or the run is missing (stderr names the fix).
    FallingSphere {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the terminal speed instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Sphere diameter, m (default 0.0001).
        #[arg(long, value_name = "M")]
        diameter: Option<f64>,
        /// Sphere density, kg/m3 (default 120).
        #[arg(long, value_name = "KG_M3")]
        density: Option<f64>,
        /// Prescribed motion instead of free motion from the forces: the sphere moves along the
        /// axis at this speed, m/s (the mesh translates by the `solidBody` motion solver), and
        /// `--report` prints its steady drag against the Schiller-Naumann law.
        #[arg(long, value_name = "M_S")]
        prescribed_speed: Option<f64>,
        /// A 3D sphere spinning down in still air instead (OpenFOAM's rigid body motion turns
        /// the mesh; the spin decays under Stokes's viscous torque, default density 2500
        /// kg/m3), and `--report` compares the fitted decay time with Stokes's.
        #[arg(long)]
        spin: bool,
    },
    /// ADV-18: write the Caradonna-Tung model rotor in hover (two untwisted NACA 0012 blades, 8
    /// degrees collective, 1250 rpm; NASA TM 81232) into CASE as a steady multiple-reference-frame
    /// `simpleFoam` run with `snappyHexMesh`. Run `blockMesh`, `surfaceFeatureExtract`,
    /// `snappyHexMesh -overwrite`, `topoSet` and `simpleFoam` there; the same command with
    /// `--report` prints the thrust, torque, power and coefficients and the thrust coefficient
    /// against the published value. Exit 0 on success, 1 when an input is invalid or the run is
    /// missing (stderr names the fix).
    HoverRotor {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the performance instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Collective pitch, degrees (default 8).
        #[arg(long, value_name = "DEG")]
        collective: Option<f64>,
        /// Rotation rate, rpm (default 1250).
        #[arg(long, value_name = "RPM")]
        rpm: Option<f64>,
        /// Blade surface refinement level, 3 to 6 (default 5, about 24 cells over the chord).
        #[arg(long, value_name = "N")]
        level: Option<u32>,
        /// Prism layers on the blade walls, 0 to 12 (default 0: wall functions on the surface
        /// mesh). 6 gives a first cell centre at y+ near 60.
        #[arg(long, value_name = "N")]
        layers: Option<u32>,
        /// Extra refinement levels on the blade's leading and trailing edges, 0 to 3 (default 0;
        /// 2 makes the trailing edge about 2 mm thick).
        #[arg(long, value_name = "N")]
        edge_levels: Option<u32>,
        /// Solver iterations (default 2500).
        #[arg(long, value_name = "N")]
        iterations: Option<u32>,
        /// First-order upwind momentum scheme (default is second-order `linearUpwind`).
        #[arg(long)]
        first_order: bool,
        /// The Althoff baseline rotor instead (NASA TP-2832: four tapered, twisted NACA 0012 blades,
        /// radius 0.8255 m, 2000 rpm): `--report` compares its torque coefficient with the
        /// measured one at the same thrust coefficient. `--collective` is the pitch at 0.75 R.
        #[arg(long)]
        althoff: bool,
    },
    /// ADV-11: write a converging-diverging nozzle (planar half-nozzle, inviscid rhoCentralFoam,
    /// total-pressure inlet, supersonic exit) into CASE from the nozzle pressure ratio and the
    /// ambient conditions. Run `blockMesh` and `rhoCentralFoam` there, then the same command with
    /// `--report` prints the exit-plane thrust and mass flow against the isentropic calculation.
    /// Exit 0 on success, 1 when an input is invalid or the run is missing (stderr names the fix).
    NozzleCase {
        /// The case folder.
        case: std::path::PathBuf,
        /// Read the solved case and print the thrust instead of writing the case.
        #[arg(long)]
        report: bool,
        /// Total pressure over ambient pressure (default: the design ratio of the area ratio).
        #[arg(long)]
        pressure_ratio: Option<f64>,
        /// Ambient pressure, Pa (default 101325).
        #[arg(long, value_name = "PA")]
        ambient_pressure: Option<f64>,
        /// Exit over throat area ratio (default 2).
        #[arg(long)]
        area_ratio: Option<f64>,
        /// Add the free jet: its length beyond the exit, in exit half-heights (default 0: none).
        #[arg(long, value_name = "HEIGHTS")]
        plume_length: Option<f64>,
        /// With a plume, the half-height of the ambient region, in exit half-heights (default 4).
        #[arg(long, value_name = "HEIGHTS")]
        plume_height: Option<f64>,
    },
    /// ADV-09: write a 1D acoustic pulse case (`rhoCentralFoam`, still air, a 100 Pa pulse
    /// running toward the outlet) into CASE with the outlet condition under test. Run `blockMesh`
    /// and `rhoCentralFoam` in the folder, then `orion pulse-case CASE --report` (same options)
    /// prints the outgoing and reflected amplitudes. Exit 0 on success, 1 when an input is
    /// invalid or the run is missing (stderr names the fix), 2 for an unknown outlet name.
    PulseCase {
        /// The case folder.
        case: std::path::PathBuf,
        /// non-reflecting (waveTransmissive on p, U and T), fixed-pressure or supersonic.
        #[arg(long, default_value = "non-reflecting")]
        outlet: String,
        /// Relaxation length of the non-reflecting outlet, m.
        #[arg(long, value_name = "M", default_value_t = 1.0)]
        relaxation_length: f64,
        /// Read the solved case's probe and print the reflection instead of writing the case.
        #[arg(long)]
        report: bool,
    },
    /// ADV-30: write a 1D channel (`simpleFoam`, laminar air) with a Darcy-Forchheimer porous
    /// zone, or with `--screen-k` a screen of that loss coefficient, into CASE and print the
    /// analytic pressure drop. After `blockMesh` and `simpleFoam`, the same command with
    /// `--report` prints the measured drop and its difference. Exit 0 on success, 1 when an input
    /// is invalid or the run is missing (stderr names the fix).
    PorousCase {
        /// The case folder.
        case: std::path::PathBuf,
        /// Darcy coefficient d, 1/m^2.
        #[arg(long, value_name = "PER_M2", default_value_t = 1.0e6)]
        darcy: f64,
        /// Forchheimer coefficient f, 1/m.
        #[arg(long, value_name = "PER_M", default_value_t = 100.0)]
        forchheimer: f64,
        /// Zone length along the flow, m (at least 3 cells of 5 mm).
        #[arg(long, value_name = "M", default_value_t = 0.2)]
        zone_length: f64,
        /// Model a screen of this loss coefficient K instead (d 0, f K / zone length).
        #[arg(long, value_name = "K")]
        screen_k: Option<f64>,
        /// Velocity through the channel, m/s.
        #[arg(long, value_name = "M_S", default_value_t = 1.0)]
        velocity: f64,
        /// Read the solved case's probes and print the measured drop.
        #[arg(long)]
        report: bool,
    },
    /// ADV-17: write a 2D flat-terrain case (`simpleFoam`, k-epsilon, rough ground) with an
    /// atmospheric boundary layer (log-law) inlet into CASE, and print the friction velocity and
    /// the log-law speed at 10 heights. Run `blockMesh` and `simpleFoam` in the folder afterwards.
    /// Exit 0 when written, 1 when an input is invalid (stderr names each problem and the fix).
    AblCase {
        /// The case folder.
        case: std::path::PathBuf,
        /// Reference speed, m/s.
        #[arg(long, value_name = "M_S", default_value_t = 10.0)]
        u_ref: f64,
        /// Height of the reference speed, m.
        #[arg(long, value_name = "M", default_value_t = 20.0)]
        z_ref: f64,
        /// Aerodynamic roughness length, m (open grass 0.03, farmland 0.1, suburbs 0.5).
        #[arg(long, value_name = "M", default_value_t = 0.1)]
        z0: f64,
        /// Displacement height, m.
        #[arg(long, value_name = "M", default_value_t = 0.0)]
        displacement: f64,
    },
    /// ADV-29: write a conjugate heat transfer case, a heated plate (solid) under a layer of
    /// still air, into CASE and print the analytic surface and heated-face temperatures. Run
    /// `blockMesh`, `splitMeshRegions -cellZones -overwrite` and `chtMultiRegionSimpleFoam`,
    /// then the same command with `--report` prints the solved temperatures against them. Exit 0
    /// on success, 1 when an input is invalid or the run is missing (stderr names the fix).
    HeatedPlate {
        /// The case folder.
        case: std::path::PathBuf,
        /// Heat flux into the plate's bottom, W/m^2.
        #[arg(long, value_name = "W_M2", default_value_t = 1000.0)]
        heat_flux: f64,
        /// Plate thickness, m.
        #[arg(long, value_name = "M", default_value_t = 0.01)]
        solid_thickness: f64,
        /// Plate conductivity, W/(m K).
        #[arg(long, value_name = "W_MK", default_value_t = 1.0)]
        solid_conductivity: f64,
        /// Air layer thickness, m.
        #[arg(long, value_name = "M", default_value_t = 0.002)]
        fluid_thickness: f64,
        /// Read the solved case and print the temperatures.
        #[arg(long)]
        report: bool,
    },
    /// ADV-35: the scalar flow into and out of a solved pipe case with a passive scalar
    /// (`orion pipe-case --tracer-core`): both flows and their balance error in percent. Exit 0
    /// when it can be read, 1 when the case has no solved scalar (stderr names the next step).
    ScalarBalance {
        /// The solved case folder.
        case: std::path::PathBuf,
        /// The scalar's field name.
        #[arg(long, default_value = "tracer")]
        name: String,
    },
    /// ADV-37: write a 90 degree pipe bend with straight pipes before and after it (an O-grid
    /// `blockMesh` case, `docs/pipe-flow.md`) into CASE, for turbulent water or air flow; prints
    /// the Reynolds number and the straight pipe's Moody friction factor. Exit 0 when the files
    /// were written, 1 when an input is invalid (stderr names each problem and the fix), 2 for an
    /// invalid invocation.
    BendCase {
        /// The case folder to write into.
        case: std::path::PathBuf,
        /// Pipe inner diameter, m.
        #[arg(long, value_name = "M")]
        diameter: f64,
        /// Centre-line radius of the bend, m (at least the diameter).
        #[arg(long, value_name = "M")]
        bend_radius: f64,
        /// Length of the straight pipe before the bend, m.
        #[arg(long, value_name = "M")]
        inlet_length: f64,
        /// Length of the straight pipe after the bend, m.
        #[arg(long, value_name = "M")]
        outlet_length: f64,
        /// Volume flow rate, m3/s.
        #[arg(long, value_name = "M3_S")]
        flow_rate: f64,
        /// Fluid of the library: `water` (default) or `air`.
        #[arg(long, value_name = "NAME")]
        fluid: Option<String>,
    },
    /// ADV-37 / NUM-03: read a solved case and print the mass flow of each inlet and outlet patch,
    /// the mass flow balance error, the momentum balance (and, with `--compressible`, the energy
    /// balance) with its imbalance in percent and, with `--from` and `--to`, the static and total pressure drop
    /// and the loss coefficient between two patches (needs the `surfaceAverage_<patch>` outputs of
    /// the run). Exit 0 when printed, 1 when the case cannot give them (stderr names the problem
    /// and the next action), 2 for an invalid invocation.
    FlowBalance {
        /// The solved case folder.
        case: std::path::PathBuf,
        /// Fluid density, kg/m3 (for the incompressible solvers' kinematic flux and pressure).
        #[arg(long, value_name = "KG_M3", default_value_t = 1.0)]
        density: f64,
        /// The case is from a compressible solver (its flux is kg/s and its pressure Pa, so keep
        /// the default density of 1): the energy balance is computed too.
        #[arg(long)]
        compressible: bool,
        /// The patch the flow enters through, for the pressure drop.
        #[arg(long, requires = "to")]
        from: Option<String>,
        /// The patch the flow leaves through.
        #[arg(long, requires = "from")]
        to: Option<String>,
        /// NUM-16: also compare the force on the walls along this direction (x, y, z or three
        /// numbers such as 1,0,0): its pressure part, viscous part and total by the surface
        /// integral, the total by the momentum balance, and how far apart the two are.
        #[arg(long, value_name = "DIR")]
        force_direction: Option<String>,
        /// NUM-16: the method whose total is reported as the selected one: `surface` (default)
        /// or `momentum`.
        #[arg(long, value_name = "METHOD", default_value = "surface")]
        force_method: String,
    },
    /// MIL-08: compute the static stability and control derivatives of a finished study (a
    /// sweep over angle of attack, sideslip or a control deflection) and write them with their
    /// axis systems, sign convention and reference values. Exit 0 when OUT was written, 1 when
    /// the study cannot give them (stderr names the problem and the next action; nothing is
    /// written), 2 for an invalid invocation.
    StudyDerivatives {
        /// The study folder (`<project name>.study`).
        study: std::path::PathBuf,
        /// The CSV to write.
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
        /// The swept parameter: `alpha`, `beta`, or a control surface's name.
        #[arg(long, value_name = "PARAMETER", default_value = "alpha")]
        sweep: String,
        /// The study parameter holding each case's angle of attack (degrees).
        #[arg(long, value_name = "PARAMETER", default_value = "alpha")]
        alpha_param: String,
        /// The study parameter holding each case's sideslip (degrees).
        #[arg(long, value_name = "PARAMETER", default_value = "beta")]
        beta_param: String,
        /// The reference angle of attack the stability and wind axes are fixed at, degrees.
        #[arg(
            long,
            value_name = "DEG",
            default_value_t = 0.0,
            allow_negative_numbers = true
        )]
        alpha0: f64,
        /// The reference sideslip the wind axes are fixed at, degrees.
        #[arg(
            long,
            value_name = "DEG",
            default_value_t = 0.0,
            allow_negative_numbers = true
        )]
        beta0: f64,
        /// The axis systems to report (comma separated).
        #[arg(long, value_name = "A,B", value_delimiter = ',', default_value = "stability,body", value_parser = ["body", "stability", "wind"])]
        axes: Vec<String>,
    },
    /// NUM-11: write a Latin hypercube design (a simple uncertainty-propagation sample) over the
    /// parameters given with `--var`, as a CSV of `--samples` rows, one column per parameter.
    ///
    /// `--var alpha=-2:8` is uniform between the two limits; `--var speed=normal:40:2` is normal
    /// with that mean and standard deviation. Each parameter's range is cut into `--samples`
    /// equally likely strata, each used once, and the columns are paired so they are nearly
    /// uncorrelated; the same `--seed` gives the same design. The sample has exactly each
    /// parameter's mean and variance. Run the rows as an explicit-list study, then
    /// `orion propagate-uncertainty` gives the output's mean and variance. Exit 0 when OUT was
    /// written, 1 when the design is invalid or OUT cannot be written, 2 for an invalid
    /// invocation.
    LhsDesign {
        /// A sampled parameter: NAME=LOW:HIGH or NAME=normal:MEAN:STDDEV (repeat for each).
        #[arg(long = "var", value_name = "SPEC", required = true)]
        vars: Vec<String>,
        /// The number of samples (cases).
        #[arg(long, value_name = "N", default_value_t = 100)]
        samples: usize,
        /// The random seed.
        #[arg(long, value_name = "N", default_value_t = 1)]
        seed: u64,
        /// The CSV to write.
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    /// NUM-11: the mean and variance of one coefficient over the finished cases of a study that
    /// ran a Latin hypercube design. stdout gets one line. Exit 0 on success, 1 when the study
    /// cannot be read or has fewer than 2 results, 2 for an invalid invocation.
    PropagateUncertainty {
        /// The study folder (`<project name>.study`).
        study: std::path::PathBuf,
        /// The coefficient column, for example `Cd`.
        #[arg(long, value_name = "NAME")]
        coefficient: String,
    },
    /// INT-12: optimize parameters against an objective, with a fixed number of evaluations.
    ///
    /// `--var alpha=-2:8` gives each parameter's bounds. Every evaluation runs the program given
    /// with `--evaluator` (plus each `--evaluator-arg`), which receives the parameters as
    /// `NAME=VALUE` arguments and writes the objective to minimize as the last line of its
    /// output (it can run a solver case: see `orion branch-case`). The search is ORION's
    /// built-in Nelder-Mead simplex, or, with `--tool`, an open-source optimizer or
    /// design-of-experiments program that talks to ORION in JSON lines on its standard input and
    /// output (the protocol is in the study crate's `optimize` module documentation). stdout gets
    /// every evaluation and the best one as CSV; `--out` also writes it. Exit 0 on success, 1
    /// when an evaluation or the tool fails, 2 for an invalid invocation.
    Optimize {
        /// A parameter and its bounds: NAME=LOW:HIGH (repeat for each).
        #[arg(long = "var", value_name = "SPEC", required = true)]
        vars: Vec<String>,
        /// The evaluator program.
        #[arg(long, value_name = "PROGRAM")]
        evaluator: String,
        /// An argument for the evaluator, before the parameters (repeatable).
        #[arg(long = "evaluator-arg", value_name = "ARG", allow_hyphen_values = true)]
        evaluator_args: Vec<String>,
        /// The number of evaluations.
        #[arg(long, value_name = "N", default_value_t = 20)]
        evals: usize,
        /// Stop early when every simplex vertex is within this of the best, in every parameter's
        /// own unit (built-in optimizer only; 0 uses all evaluations).
        #[arg(long, value_name = "TOL", default_value_t = 0.0)]
        tolerance: f64,
        /// An external optimizer program to search instead of the built-in one.
        #[arg(long, value_name = "PROGRAM")]
        tool: Option<String>,
        /// An argument for the external optimizer (repeatable).
        #[arg(long = "tool-arg", value_name = "ARG", allow_hyphen_values = true)]
        tool_args: Vec<String>,
        /// Also write the evaluations to this CSV.
        #[arg(long, value_name = "FILE")]
        out: Option<std::path::PathBuf>,
    },
    /// INT-14: build a surrogate table of one coefficient from a finished study (cubic radial
    /// basis interpolation with a linear trend over the study's varied parameters) and print its
    /// model error: each case predicted from all the others (leave one out), as a percent of the
    /// coefficient's range and of its own value. With `--at alpha=3,flap=7` it also prints the
    /// surrogate's value there (and says when that is outside the study's range). `--table`
    /// writes the cases with their leave-one-out errors. Exit 0 on success, 1 when the study
    /// cannot give a surrogate, 2 for an invalid invocation.
    Surrogate {
        /// The study folder (`<project name>.study`).
        study: std::path::PathBuf,
        /// The coefficient column, for example `Cl`.
        #[arg(long, value_name = "NAME")]
        coefficient: String,
        /// The parameters to interpolate over, comma separated (default: every varied one).
        #[arg(long, value_name = "A,B", value_delimiter = ',')]
        params: Vec<String>,
        /// A point to predict: NAME=VALUE,NAME=VALUE.
        #[arg(long, value_name = "POINT", allow_hyphen_values = true)]
        at: Option<String>,
        /// Write the cases and their leave-one-out errors to this CSV.
        #[arg(long, value_name = "FILE")]
        table: Option<std::path::PathBuf>,
    },
    /// PRJ-02: write a ready-made case template into CASE (made if missing): `external-aero`
    /// (a NACA 0012 at 4 degrees, kOmegaSST), `internal-flow` (a straight water pipe) or
    /// `icing-prep` (a cylinder in a 50 m/s stream, with `droplets.json` for the droplet
    /// tracking). Each runs with `blockMesh` and `simpleFoam` and no edit. `--list` prints the
    /// templates. stdout gets `template`, `cells` and each `step`; exit 0 when written, 1 when the
    /// folder holds another case (stderr names the fix; nothing is overwritten), 2 for an invalid
    /// invocation (an unknown template).
    NewCase {
        /// The case folder to write into.
        #[arg(required_unless_present = "list")]
        case: Option<std::path::PathBuf>,
        /// `external-aero`, `internal-flow` or `icing-prep`, or `plugin:<plugin>/<template>`
        /// for a solver template a plugin adds (see `orion plugins`).
        #[arg(long, value_name = "NAME", required_unless_present = "list")]
        template: Option<String>,
        /// Print the templates, those of installed plugins too, and exit.
        #[arg(long)]
        list: bool,
        /// The plugins folder, instead of `%APPDATA%\ORION\plugins` (or `ORION_PLUGINS`).
        #[arg(long, value_name = "DIR")]
        plugins: Option<std::path::PathBuf>,
    },
    /// INT-05: list the plugins installed in the plugins folder and what each adds (solver
    /// templates for `orion new-case`, mesh recipes for `orion apply-mesh-recipe`), then the
    /// problems found: a plugin folder that cannot be read, a part that did not load, or a kind
    /// this version does not read. A plugin is a folder of plain files with a `plugin.toml`; it
    /// holds no code. stdout gets one line per plugin part. Exit 0 always (a problem is a line on
    /// stderr, not a failure).
    Plugins {
        /// The plugins folder, instead of `%APPDATA%\ORION\plugins` (or `ORION_PLUGINS`).
        #[arg(long, value_name = "DIR")]
        plugins: Option<std::path::PathBuf>,
    },
    /// INT-05: apply a mesh recipe that a plugin adds to CASE: the recipe's files are copied into
    /// the case's system folder (a blockMeshDict, for one). A file already there is never
    /// replaced unless `--replace` is given. stdout gets `recipe` and each `step`. Exit 0 on
    /// success, 1 when the case cannot take it (stderr names the fix), 2 for an unknown recipe.
    ApplyMeshRecipe {
        /// The case folder.
        case: std::path::PathBuf,
        /// The recipe, as `<plugin>/<recipe>` (see `orion plugins`).
        recipe: String,
        /// Replace files the case already has.
        #[arg(long)]
        replace: bool,
        /// The plugins folder, instead of `%APPDATA%\ORION\plugins` (or `ORION_PLUGINS`).
        #[arg(long, value_name = "DIR")]
        plugins: Option<std::path::PathBuf>,
    },
    /// PRJ-10: add a note or tags to a project, one of its study cases or one of its runs, or show
    /// them. They are kept in `NAME.notes.json` beside the project file and found by `orion
    /// search`. `--on project` (the default), `--on case:case-004` or `--on run:run-1`; `--text`
    /// replaces the note (an empty text clears it); `--add-tag` and `--remove-tag` can be
    /// repeated. With none of the three, the note and tags are printed. Exit 0 on success, 1 when
    /// the project has no project file in DIR, a tag or note is invalid, or the file cannot be
    /// written (stderr names the fix; nothing is written), 2 for an invalid invocation.
    Note {
        /// The folder holding the project file (`NAME.orion.json`).
        dir: std::path::PathBuf,
        /// The project's name.
        name: String,
        /// What the note is on: `project`, `case:<folder>` or `run:<id>`.
        #[arg(long, value_name = "WHAT", default_value = "project")]
        on: String,
        /// The note text (replaces any note; empty clears it).
        #[arg(long, value_name = "TEXT")]
        text: Option<String>,
        /// A tag to add (repeatable).
        #[arg(long = "add-tag", value_name = "TAG")]
        add_tags: Vec<String>,
        /// A tag to remove (repeatable).
        #[arg(long = "remove-tag", value_name = "TAG")]
        remove_tags: Vec<String>,
    },
    /// PRJ-11: search the projects in DIR, their study cases and their runs by name, tag, date or
    /// solver; the notes (PRJ-10) are searched too. Every option given must match. stdout gets
    /// one tab-separated line per match (kind, project, id, date, solver, tags, label or first
    /// line of the note) and then the count. Exit 0 (also for no match), 1 when DIR cannot be
    /// read or a date is invalid, 2 for an invalid invocation.
    Search {
        /// The folder holding the projects.
        dir: std::path::PathBuf,
        /// Words that must all appear (any case) in the name, label, id, tags or notes.
        #[arg(long, value_name = "WORDS", default_value = "")]
        text: String,
        /// A tag the item must carry (repeatable; all must match).
        #[arg(long = "tag", value_name = "TAG")]
        tags: Vec<String>,
        /// The solver the item's controlDict names, for example `simpleFoam`.
        #[arg(long, value_name = "SOLVER")]
        solver: Option<String>,
        /// Only items dated on or after this day (YYYY-MM-DD).
        #[arg(long, value_name = "DATE")]
        since: Option<String>,
        /// Only items dated on or before this day (YYYY-MM-DD).
        #[arg(long, value_name = "DATE")]
        until: Option<String>,
        /// Only this kind: `project`, `case` or `run`.
        #[arg(long, value_name = "KIND", value_parser = ["project", "case", "run"])]
        kind: Option<String>,
    },
    /// INT-18: compress the stored time folders of a case (gzip, the form OpenFOAM reads), or
    /// with `--restore` expand them again. The first and the latest time and small files stay
    /// as they are. Without `--apply` nothing is changed: the command says what it would do.
    /// A file is replaced only after the compressed copy reads back to the same bytes. Exit 0,
    /// 1 when the folder is not a case or a file cannot be replaced.
    CompressCase {
        /// The case folder.
        case: std::path::PathBuf,
        /// Do it (your consent); without it, only report.
        #[arg(long)]
        apply: bool,
        /// Expand compressed files instead of compressing.
        #[arg(long)]
        restore: bool,
    },
    /// INT-17: make a case write only the data you choose: cutting planes of the named fields
    /// every `--every` steps (VTK in `postProcessing/inSituSlices`), and the full fields once at
    /// the end of the run (or every `--full-every` steps), so a large case does not fill the
    /// disk. `--off` removes the slices and puts the earlier write settings back. Exit 0, 1
    /// when the case cannot be changed, 2 for an invalid invocation.
    InSituCase {
        /// The case folder.
        case: std::path::PathBuf,
        /// A cutting plane: `NAME=PX,PY,PZ:NX,NY,NZ` (a point on it, then its normal). Repeat.
        #[arg(long = "slice", value_name = "NAME=P:N")]
        slices: Vec<String>,
        /// A field to sample on every slice (repeat, or comma separated).
        #[arg(long = "field", value_name = "FIELD", value_delimiter = ',')]
        fields: Vec<String>,
        /// Write the slices every this many time steps.
        #[arg(long, value_name = "STEPS", default_value_t = 50)]
        every: u32,
        /// Write the full fields every this many steps instead of once, at the end.
        #[arg(long, value_name = "STEPS")]
        full_every: Option<u32>,
        /// Remove the slices and put the earlier write settings back.
        #[arg(long)]
        off: bool,
    },
    /// INT-15: write a Slurm or PBS job script (`job.slurm`, `job.pbs`) into a case: decompose,
    /// run the solver under `mpirun`, reconstruct. Every value is checked; nothing is run.
    /// Exit 0, 1 when the script cannot be written, 2 for an invalid value.
    ClusterJob {
        /// The case folder.
        case: std::path::PathBuf,
        /// `slurm` or `pbs`.
        #[arg(long, value_name = "SCHEDULER", value_parser = ["slurm", "pbs"])]
        scheduler: String,
        /// MPI ranks in all (the case's `decomposeParDict` must name the same number).
        #[arg(long, value_name = "N", default_value_t = 1)]
        ranks: u32,
        /// Nodes the ranks are spread over.
        #[arg(long, value_name = "N", default_value_t = 1)]
        nodes: u32,
        /// Wall time, `HH:MM:SS`.
        #[arg(long, value_name = "HH:MM:SS", default_value = "01:00:00")]
        wall_time: String,
        /// The queue (Slurm: partition).
        #[arg(long, value_name = "NAME")]
        queue: Option<String>,
        /// The account to charge.
        #[arg(long, value_name = "NAME")]
        account: Option<String>,
        /// The solver application.
        #[arg(long, value_name = "APP", default_value = "simpleFoam")]
        solver: String,
        /// OpenFOAM's `etc/bashrc` on the cluster.
        #[arg(
            long,
            value_name = "PATH",
            default_value = "/opt/openfoam2406/etc/bashrc"
        )]
        bashrc: String,
        /// The job's name; the case folder's name when omitted.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
    },
    /// RUN-14: run a case on a Slurm or PBS cluster over SSH: write the job script, copy the case
    /// to `HOST:FOLDER`, submit it, follow the job and print one `residual ...` line per
    /// iteration as the solver log grows on the cluster (the log is mirrored to the case's
    /// `log.<solver>`), then copy the case back. Exit 0 when the job completes, 1 when the
    /// cluster or the job fails, 2 for an invalid value.
    ClusterRun {
        /// The case folder.
        case: std::path::PathBuf,
        /// The cluster folder the case goes into: `USER@HOST:FOLDER`.
        #[arg(long, value_name = "HOST:FOLDER")]
        to: String,
        /// `slurm` or `pbs`.
        #[arg(long, value_name = "SCHEDULER", value_parser = ["slurm", "pbs"])]
        scheduler: String,
        /// MPI ranks in all (the case's `decomposeParDict` must name the same number).
        #[arg(long, value_name = "N", default_value_t = 1)]
        ranks: u32,
        /// Nodes the ranks are spread over.
        #[arg(long, value_name = "N", default_value_t = 1)]
        nodes: u32,
        /// Wall time, `HH:MM:SS`.
        #[arg(long, value_name = "HH:MM:SS", default_value = "01:00:00")]
        wall_time: String,
        /// The queue (Slurm: partition).
        #[arg(long, value_name = "NAME")]
        queue: Option<String>,
        /// The account to charge.
        #[arg(long, value_name = "NAME")]
        account: Option<String>,
        /// The solver application; the case's `application` when omitted.
        #[arg(long, value_name = "APP")]
        solver: Option<String>,
        /// OpenFOAM's `etc/bashrc` on the cluster.
        #[arg(
            long,
            value_name = "PATH",
            default_value = "/opt/openfoam2406/etc/bashrc"
        )]
        bashrc: String,
        /// Seconds between looks at the cluster.
        #[arg(long, value_name = "SECONDS", default_value_t = 2)]
        poll_seconds: u64,
    },
    /// INT-15: copy a case folder to a cluster folder (`HOST:FOLDER`, with `scp`). Exit 0, 1
    /// when the copy fails, 2 for an invalid place.
    ClusterPush {
        /// The case folder.
        case: std::path::PathBuf,
        /// The cluster folder the case goes into: `USER@HOST:FOLDER`.
        #[arg(long, value_name = "HOST:FOLDER")]
        to: String,
    },
    /// INT-15: copy a case folder back from a cluster (`HOST:FOLDER/case`, with `scp`) into a
    /// local folder. Exit 0, 1 when the copy fails, 2 for an invalid place.
    ClusterPull {
        /// The cluster case folder: `USER@HOST:FOLDER/case`.
        from: String,
        /// The local folder it is copied into.
        #[arg(long, value_name = "FOLDER")]
        into: std::path::PathBuf,
    },
    /// INT-15: submit the job script in a cluster case folder (`ssh HOST`, then `sbatch` or
    /// `qsub`). Exit 0 with the scheduler's answer, 1 when it fails, 2 for an invalid place.
    ClusterSubmit {
        /// The cluster case folder: `USER@HOST:FOLDER/case`.
        case: String,
        /// `slurm` or `pbs`.
        #[arg(long, value_name = "SCHEDULER", value_parser = ["slurm", "pbs"])]
        scheduler: String,
    },
    /// INT-24: print the last lines of the access log (`access.log` beside the settings): one
    /// line per start and per cluster command, allowed or refused. Exit 0.
    AccessLog {
        /// How many lines to print.
        #[arg(long, value_name = "N", default_value_t = 50)]
        lines: usize,
    },
    /// Initialize logging and exit — used by this epic's own tests to observe the startup
    /// log line and level formatting without launching the GUI or depending on run-script.
    #[command(hide = true)]
    SelfCheckLogging,
}
impl Command {
    /// The headless options a `run-script` invocation gave (`None` for other commands).
    pub fn headless_options(&self) -> Option<HeadlessOptions> {
        match self {
            Command::RunScript { openfoam, .. } => {
                #[allow(unused_mut)]
                let mut options = HeadlessOptions {
                    openfoam: openfoam.clone(),
                    ..HeadlessOptions::default()
                };
                #[cfg(debug_assertions)]
                if let Command::RunScript {
                    stub_backend,
                    stub_installations,
                    stub_outcomes,
                    app_state,
                    ..
                } = self
                {
                    options.stub_backend = *stub_backend;
                    options.stub_outcomes = stub_outcomes.clone();
                    options.stub_installations = stub_installations.clone();
                    options.app_state = app_state.clone();
                }
                Some(options)
            }
            _ => None,
        }
    }
}

/// How a headless run finds its OpenFOAM installation and backend.
#[derive(Clone, Debug, Default)]
pub struct HeadlessOptions {
    /// `--openfoam <distribution>:<version>`.
    pub openfoam: Option<String>,
    /// Debug builds only: the deterministic stub sweep.
    pub stub_backend: bool,
    /// Debug builds only: each stub case's fixed outcome (see `--stub-outcomes`).
    pub stub_outcomes: Option<String>,
    /// Debug builds only: the fixture probe's installations (see `fixture_probe`).
    pub stub_installations: Option<String>,
    /// Debug builds only: the app state file holding the saved choice.
    pub app_state: Option<std::path::PathBuf>,
}

/// The installation `Settings > OpenFOAM` saved, from the GUI's own state file (TOR-04-WjjeUwT).
/// Every other field of that file is ignored here.
#[derive(serde::Deserialize, Default)]
struct SavedState {
    #[serde(default)]
    openfoam: crate::screens::openfoam_settings::OpenFoamChoice,
}

/// The fixture probe the CLI tests describe with `--stub-installations`: `none` (no WSL2
/// distribution), or `;`-separated `<distribution>` / `<distribution>|<version>|<folder>`
/// entries.
pub fn fixture_probe(spec: &str) -> stub_backend::FixtureProbe {
    let probe = stub_backend::FixtureProbe::new();
    if spec.trim() == "wsl-missing" {
        probe.set_wsl_missing(true);
        return probe;
    }
    for entry in spec
        .split(';')
        .map(str::trim)
        .filter(|e| !e.is_empty() && *e != "none")
    {
        let mut parts = entry.split('|');
        let distribution = parts.next().unwrap_or_default();
        match (parts.next(), parts.next()) {
            (Some(version), Some(folder)) => probe.install(distribution, folder, version),
            _ => probe.add_distribution(distribution),
        }
    }
    probe
}

/// Why a headless run has no installation to use: the exit code and the stderr text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoInstallation {
    pub exit_code: i32,
    pub message: String,
}

/// TOR-04-b7idm8a / TOR-04-MVwrYN1 / TOR-04-bUeOlDv / TOR-04-xubz6h0 / TOR-04-LbVVre3 /
/// TOR-04-8860YfY / TOR-04-uNb7Htu: the installation a headless run uses — the `--openfoam`
/// option, else the one chosen in Settings > OpenFOAM, else the single one detected — checked
/// against what is really installed. Nothing has started when this refuses.
pub fn resolve_installation(
    option: Option<&str>,
    saved: &crate::screens::openfoam_settings::OpenFoamChoice,
    probe: &dyn wsl2_bridge::installation::InstallationProbe,
) -> Result<wsl2_bridge::OpenFoamInstallation, NoInstallation> {
    let mut extra = saved.added.clone();
    extra.extend(saved.chosen.iter().cloned());
    let refuse = |exit_code, message: String| NoInstallation { exit_code, message };
    // Review fix: a missing or unreachable WSL is named as itself, never as "no installation".
    let found =
        match crate::screens::openfoam_settings::scan(probe, &extra) {
            Ok(listing) => listing.installations(),
            Err(wsl2_bridge::installation::ProbeError::WslMissing) => return Err(refuse(
                EXIT_OPERATIONAL_FAILURE,
                "Error: WSL is not installed on this computer, so no OpenFOAM installation can \
                 be found. Install WSL2 with OpenFOAM v2406 or OpenFOAM 11 in a distribution, \
                 then run again."
                    .to_string(),
            )),
            Err(e) => {
                return Err(refuse(
                    EXIT_OPERATIONAL_FAILURE,
                    format!(
                        "Error: the WSL2 distributions could not be listed ({e}). Check that WSL2 \
                     works with 'wsl --list --verbose' in a terminal, then run again."
                    ),
                ))
            }
        };
    if let Some(option) = option {
        if let Some(found) = option.split_once(':').and_then(|(distribution, version)| {
            found
                .iter()
                .find(|i| i.distribution == distribution && i.version.label() == version)
        }) {
            return Ok(found.clone());
        }
        if found.is_empty() {
            return Err(refuse(EXIT_OPERATIONAL_FAILURE, none_found_message()));
        }
        let keys: Vec<String> = found.iter().map(|i| i.key()).collect();
        return Err(refuse(
            EXIT_INVALID_INVOCATION,
            format!(
                "Error: OpenFOAM installation '{option}' was not found. Use one of: {}.",
                keys.join(", ")
            ),
        ));
    }
    if let Some(chosen) = &saved.chosen {
        return found
            .iter()
            .find(|i| i.same_place(chosen) && i.version == chosen.version)
            .cloned()
            .ok_or_else(|| {
                refuse(
                    EXIT_OPERATIONAL_FAILURE,
                    format!(
                        "Error: the chosen OpenFOAM installation '{}' at {} no longer exists. \
                         Choose another in Settings > OpenFOAM, or pass --openfoam \
                         <distribution>:<version>.",
                        chosen.key(),
                        chosen.path
                    ),
                )
            });
    }
    match found.as_slice() {
        [] => Err(refuse(EXIT_OPERATIONAL_FAILURE, none_found_message())),
        [only] => Ok(only.clone()),
        _ => Err(refuse(
            EXIT_OPERATIONAL_FAILURE,
            "Error: no OpenFOAM installation is chosen. Pass --openfoam \
             <distribution>:<version>, or choose one in Settings > OpenFOAM."
                .to_string(),
        )),
    }
}

/// TOR-04-8860YfY.
fn none_found_message() -> String {
    "Error: no OpenFOAM installation was found in any WSL2 distribution. Install OpenFOAM v2406 \
     or OpenFOAM 11 in WSL2, then run again."
        .to_string()
}

/// Exit codes per TOR-01-WdZJz4m: 0 success, 1 operational failure, 2 invalid invocation.
pub const EXIT_SUCCESS: i32 = 0;
pub const EXIT_OPERATIONAL_FAILURE: i32 = 1;
pub const EXIT_INVALID_INVOCATION: i32 = 2;

/// PRJ-07: `orion export-case <CASE> <DEST>`. Returns the exit code.
pub fn export_case(case: &std::path::Path, dest: &std::path::Path) -> i32 {
    // MIL-07: a project's case carries the project's handling marking into the export. A marking
    // that cannot be read stops the export, so marked data never leaves unmarked.
    let marking = match project_store::marking::HandlingMarking::for_case_dir(case) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{}", marking_unreadable(&e));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let wsl = wsl2_bridge::windows_to_wsl_path(case).ok();
    match crate::case_export::export_case(case, dest, wsl.as_deref(), &marking) {
        Ok(report) => {
            let name = dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned()) // path-ok: the folder name only
                .unwrap_or_default();
            tracing::info!("export-case: exported {} files", report.files_copied);
            println!("{}", report.summary(&name));
            EXIT_SUCCESS
        }
        Err(e) => {
            tracing::error!("export-case: {e}");
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// PRJ-03: `orion branch-case <CASE> --out <DIR> --set name=value`. Returns the exit code.
pub fn branch_case(case: &std::path::Path, out: &std::path::Path, set: &str) -> i32 {
    if let Err(e) = crate::branch_case::parse_change(set) {
        eprintln!("Error: {e}");
        return EXIT_INVALID_INVOCATION;
    }
    match crate::branch_case::branch_case(case, out, set) {
        Ok(report) => {
            let name = out
                .file_name()
                .map(|n| n.to_string_lossy().into_owned()) // path-ok: the folder name only
                .unwrap_or_default();
            tracing::info!(
                "branch-case: {} linked, {} copied",
                report.copy.linked_files,
                report.copy.copied_files
            );
            println!("{}", report.summary(&name));
            EXIT_SUCCESS
        }
        Err(e) => {
            tracing::error!("branch-case: {e}");
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// MIL-06: `orion import-evidence <PACKAGE> <DEST>`. Returns the exit code.
pub fn import_evidence(package: &std::path::Path, dest: &std::path::Path) -> i32 {
    match crate::evidence_package::import_package(package, dest) {
        Ok(report) => {
            let name = dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned()) // path-ok: the folder name only
                .unwrap_or_default();
            tracing::info!("import-evidence: {} files verified", report.files_verified);
            println!("{}", report.summary(&name));
            EXIT_SUCCESS
        }
        Err(e) => {
            tracing::error!("import-evidence: {e}");
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// VER-17: `orion rollback` — see `Command::Rollback`.
pub fn rollback(install_dir: Option<&std::path::Path>) -> i32 {
    let program = std::env::current_exe().ok();
    let folder = install_dir.map(std::path::Path::to_path_buf).or_else(|| {
        program
            .as_deref()?
            .parent()
            .map(std::path::Path::to_path_buf)
    });
    let Some(folder) = folder else {
        eprintln!(
            "Error: ORION could not find its own install folder. Give it with --install-dir."
        );
        return 1;
    };
    if release_update::previous_version(&folder).is_none() {
        eprintln!("Error: {}", release_update::UpdateError::NothingToRollBack);
        return 1;
    }
    // The program being replaced may be this one.
    let running = program.filter(|p| p.parent() == Some(folder.as_path()));
    if let Some(program) = running {
        if let Err(e) = release_update::free_running_program(&program) {
            eprintln!(
                "Error: ORION's program file could not be replaced ({e}). Close every ORION \
                 window, then run 'orion rollback' again."
            );
            return 1;
        }
    }
    match release_update::roll_back(&folder) {
        Ok(version) => {
            println!("restored v{version}");
            0
        }
        Err(e) => {
            eprintln!("Error: {e}");
            1
        }
    }
}

/// MIL-14: `orion version-description` — see `Command::VersionDescription`.
pub fn version_description(files: &[std::path::PathBuf], out: &std::path::Path) -> i32 {
    match crate::version_description::write(files, out, &change_history::now_rfc3339()) {
        Ok(line) => {
            println!("{line}");
            EXIT_SUCCESS
        }
        Err(e) => {
            tracing::error!("version-description: {e}");
            eprintln!("Error: {e}. Check the file names, then run the command again.");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// MIL-07: the error when a project's marking file cannot be read.
/// MIL-03 / MIL-07: the identity and the project's marking for a file `orion` writes from
/// `case`. The WSL2 distribution is the one chosen in Settings > OpenFOAM, when saved. A marking
/// that cannot be read stops the export (`Err` holds the message), so marked data never leaves
/// unmarked.
pub fn cli_export_stamp(
    case: &std::path::Path,
) -> Result<crate::export_stamp::ExportStamp, String> {
    let marking = project_store::marking::HandlingMarking::for_case_dir(case)
        .map_err(|e| marking_unreadable(&e))?;
    let saved: Option<SavedState> =
        crate::state_file::StateFile::in_app_data().and_then(|f| f.load());
    let chosen = saved.and_then(|s| s.openfoam.chosen);
    Ok(crate::export_stamp::ExportStamp::new(
        Some(crate::config_identity(case, chosen.as_ref())),
        marking,
    ))
}

fn marking_unreadable(e: &std::io::Error) -> String {
    format!(
        "Error: the project's handling marking (<project>.marking.json) could not be read \
         ({e}). Nothing was exported. Open the project in ORION and set the marking again under \
         History & Trust > Handling marking."
    )
}

/// The case folders `paths` name: each path that is a case (has system/controlDict) itself, and
/// for any other folder, its sub-folders that are cases, in name order.
pub fn polar_case_dirs(paths: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
    let is_case = |p: &std::path::Path| p.join("system").join("controlDict").is_file();
    let mut out = Vec::new();
    for path in paths {
        if is_case(path) {
            out.push(path.clone());
            continue;
        }
        let mut subs: Vec<_> = std::fs::read_dir(path)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| is_case(p))
                    .collect()
            })
            .unwrap_or_default();
        subs.sort();
        if subs.is_empty() {
            // Keep it so reading it reports what is missing.
            out.push(path.clone());
        }
        out.extend(subs);
    }
    out
}

/// INT-13: `orion merge-studies` — see `Command::MergeStudies`.
pub fn merge_studies(
    first: &std::path::Path,
    second: &std::path::Path,
    out: &std::path::Path,
) -> i32 {
    let merged = match crate::study_merge::merge_files(first, second) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("Error: {e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let csv = crate::study_merge::table_csv(&merged.table);
    if let Err(e) = project_store::atomic_write::atomic_write(out, csv.as_bytes()) {
        eprintln!("Error: could not write {name} ({e}). Choose a folder you can write to.");
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!("{}", crate::study_merge::outcome_text(&merged, &name));
    EXIT_SUCCESS
}

/// ADV-32 / FAA-11: `orion droplet-case` — see `Command::DropletCase`.
pub fn droplet_case(case: &std::path::Path, conditions: &std::path::Path) -> i32 {
    let name = conditions
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = match std::fs::read_to_string(conditions) {
        Ok(t) => t,
        Err(e) => {
            eprintln!(
                "Error: could not read {name} ({}). Check the path of the --conditions file.",
                e.kind()
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let droplets: case_writer::icing::DropletCase = match serde_json::from_str(&text) {
        Ok(d) => d,
        Err(e) => {
            eprintln!(
                "Error: {name} is not a droplet case ({e}). See docs/droplet-tracking.md for the fields."
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    match case_writer::icing::write_cloud_files(case, &droplets) {
        Ok(()) => {
            println!(
                "droplet-case: wrote the droplet files ({} parcels, {:.3e} kg)",
                droplets.window.positions().len(),
                droplets.released_mass_kg()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-35: `orion scalar-balance` — see `Command::ScalarBalance`.
pub fn scalar_balance(case: &std::path::Path, name: &str) -> i32 {
    match case_writer::passive_scalar::tracer_balance(case, name) {
        Ok(b) => {
            println!(
                "scalar-balance: {name} in {:.6e}, out {:.6e}, balance error {:.5} percent",
                b.inflow, b.outflow, b.error_percent
            );
            EXIT_SUCCESS
        }
        Err(problem) => {
            eprintln!("Error: {problem}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// FAA-11: `orion ice-shape` — see `Command::IceShape`.
pub fn ice_shape(
    case: &std::path::Path,
    patch: &str,
    ice_density: f64,
    out: &std::path::Path,
) -> i32 {
    match case_writer::ice_shape::accrete(case, patch, ice_density)
        .and_then(|shape| shape.write_files(out).map(|()| shape))
    {
        Ok(shape) => {
            println!(
                "ice-shape: {} parcels stuck on {patch}, {:.4e} kg of water, largest rime thickness {:.4e} m; wrote ice-shape.csv, ice-shape.stl and ice-shape.json",
                shape.hits(),
                shape.water_mass_kg(),
                shape.max_thickness_m()
            );
            EXIT_SUCCESS
        }
        Err(problem) => {
            eprintln!("Error: {problem}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-37: `orion bend-case` — see `Command::BendCase`.
pub fn bend_case(
    case: &std::path::Path,
    diameter: f64,
    bend_radius: f64,
    inlet_length: f64,
    outlet_length: f64,
    flow_rate: f64,
    fluid: Option<&str>,
) -> i32 {
    use case_writer::pipe::{Fluid, PipeDrive, PipeSpec};
    let fluid = match fluid {
        Some("water") | None => Fluid::water_20c(),
        Some("air") => Fluid::air_isa(),
        Some(other) => {
            eprintln!("Error: the fluid '{other}' is not in the library. Use water or air.");
            return EXIT_INVALID_INVOCATION;
        }
    };
    let spec = case_writer::pipe_bend::BendSpec {
        pipe: PipeSpec {
            diameter_m: diameter,
            length_m: inlet_length + outlet_length,
            roughness_m: 0.0,
            developed_inlet: false,
            fluid,
            drive: PipeDrive::FlowRate(flow_rate),
        },
        bend_radius_m: bend_radius,
        inlet_length_m: inlet_length,
        outlet_length_m: outlet_length,
    };
    match case_writer::pipe_bend::write_bend_case(case, &spec) {
        Ok(s) => {
            println!(
                "bend-case: Re {:.0}, mean velocity {:.4} m/s, Moody friction factor {:.5}; run blockMesh and simpleFoam, then orion flow-balance",
                s.reynolds, s.mean_velocity_m_s, s.friction_factor
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-16: `x`, `y`, `z` or three comma-separated numbers (not all zero) as a direction.
pub fn parse_force_direction(text: &str) -> Result<[f64; 3], String> {
    let bad = || {
        format!(
            "the force direction '{text}' is not x, y, z or three numbers such as 1,0,0 \
             (not all zero)"
        )
    };
    let v = match text.trim().to_ascii_lowercase().as_str() {
        "x" => [1.0, 0.0, 0.0],
        "y" => [0.0, 1.0, 0.0],
        "z" => [0.0, 0.0, 1.0],
        other => {
            let parts: Vec<f64> = other
                .split(',')
                .map(|t| t.trim().parse::<f64>())
                .collect::<Result<_, _>>()
                .map_err(|_| bad())?;
            let [a, b, c] = parts[..] else {
                return Err(bad());
            };
            [a, b, c]
        }
    };
    if v.iter().all(|c| c.is_finite()) && v.iter().any(|c| *c != 0.0) {
        Ok(v)
    } else {
        Err(bad())
    }
}

/// ADV-37: `orion flow-balance` — see `Command::FlowBalance`.
pub fn flow_balance(
    case: &std::path::Path,
    density: f64,
    compressible: bool,
    from: Option<&str>,
    to: Option<&str>,
    force: Option<(&str, &str)>,
) -> i32 {
    use post_processing::flow_balance::{flow_balance, pressure_loss};
    // NUM-16: the force options are checked before any file is read.
    let force = match force.map(|(direction, method)| {
        let direction = parse_force_direction(direction)?;
        let method =
            post_processing::domain_balance::ForceMethod::parse(method).ok_or_else(|| {
                format!("unknown force method '{method}'. Use --force-method surface or momentum")
            })?;
        Ok::<_, String>((direction, method))
    }) {
        None => None,
        Some(Ok(f)) => Some(f),
        Some(Err(why)) => {
            eprintln!("Error: {why}.");
            return EXIT_INVALID_INVOCATION;
        }
    };
    if !density.is_finite() || density <= 0.0 {
        eprintln!("Error: --density must be above 0 kg/m3.");
        return EXIT_INVALID_INVOCATION;
    }
    let balance = match flow_balance(case, density) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Error: {e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    print!("{}", balance.report());
    // NUM-03: the momentum balance, and the energy balance of a compressible case.
    match post_processing::domain_balance::domain_balance(case, density, compressible) {
        Ok(domain) => {
            print!("{}", domain.report());
            if let Some((direction, method)) = force {
                match domain.momentum.force_comparison(direction) {
                    Ok(c) => print!("{}", c.report(method)),
                    Err(e) => {
                        eprintln!("Error: {e}");
                        return EXIT_INVALID_INVOCATION;
                    }
                }
            }
        }
        Err(e) => {
            eprintln!("Error: the momentum balance could not be made: {e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    if let (Some(from), Some(to)) = (from, to) {
        match pressure_loss(case, &balance, from, to, density, true) {
            Ok(l) => println!(
                "Pressure drop {} to {}: static {:.6e} Pa, total {:.6e} Pa; bulk velocity {:.6e} m/s; loss coefficient {:.6}",
                l.from, l.to, l.static_drop_pa, l.total_drop_pa, l.reference_velocity_m_s, l.loss_coefficient
            ),
            Err(e) => {
                eprintln!("Error: {e}");
                return EXIT_OPERATIONAL_FAILURE;
            }
        }
    }
    EXIT_SUCCESS
}

/// PRJ-02: `orion new-case` — see `Command::NewCase`.
pub fn new_case(
    case: Option<&std::path::Path>,
    template: Option<&str>,
    list: bool,
    plugins: Option<&std::path::Path>,
) -> i32 {
    use crate::case_templates::CaseTemplate;
    if list {
        for t in CaseTemplate::ALL {
            println!("{}\t{}", t.slug(), t.label());
        }
        let loaded = load_plugins(plugins);
        for t in loaded.templates() {
            println!("plugin:{}\t{}", t.name(), t.title);
        }
        return EXIT_SUCCESS;
    }
    let (Some(case), Some(name)) = (case, template) else {
        eprintln!(
            "Error: give a case folder and --template. Run 'orion new-case --list' for the names."
        );
        return EXIT_INVALID_INVOCATION;
    };
    if let Some(plugin_name) = name.strip_prefix("plugin:") {
        return new_plugin_case(case, plugin_name, plugins);
    }
    let Some(template) = CaseTemplate::from_slug(name) else {
        eprintln!("Error: '{name}' is not a template. Run 'orion new-case --list' for the names.");
        return EXIT_INVALID_INVOCATION;
    };
    match crate::case_templates::write_template(case, template) {
        Ok(w) => {
            println!("template {}", template.slug());
            if w.cells > 0 {
                println!("cells {}", w.cells);
            }
            for step in &w.steps {
                println!("step {step}");
            }
            for note in &w.notes {
                eprintln!("{note}");
            }
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

fn load_plugins(folder: Option<&std::path::Path>) -> crate::plugins::Loaded {
    match folder {
        Some(dir) => crate::plugins::load_all(dir),
        None => crate::plugins::load_installed(),
    }
}

/// INT-05: `orion new-case --template plugin:<plugin>/<template>`.
fn new_plugin_case(case: &std::path::Path, name: &str, plugins: Option<&std::path::Path>) -> i32 {
    let loaded = load_plugins(plugins);
    let Some(template) = loaded.template(name) else {
        eprintln!(
            "Error: no installed plugin adds a solver template '{name}'. Run 'orion plugins' to \
             see what is installed."
        );
        return EXIT_INVALID_INVOCATION;
    };
    match crate::plugins::write_template(case, &template) {
        Ok(w) => {
            println!("template plugin:{}", w.name);
            println!("files {}", w.files);
            for step in &w.steps {
                println!("step {step}");
            }
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-05: `orion plugins` — see `Command::Plugins`.
pub fn plugins(folder: Option<&std::path::Path>) -> i32 {
    let loaded = load_plugins(folder);
    if loaded.plugins.is_empty() && loaded.problems.is_empty() {
        eprintln!(
            "No plugins are installed. Put a plugin folder in the plugins folder; \
             docs/examples/sample-plugin is a sample."
        );
    }
    for plugin in &loaded.plugins {
        println!("plugin\t{}\t{}\t{}", plugin.id, plugin.version, plugin.name);
        for t in &plugin.solver_templates {
            println!("solver-template\t{}\t{}", t.name(), t.title);
        }
        for r in &plugin.mesh_recipes {
            println!("mesh-recipe\t{}\t{}", r.name(), r.title);
        }
        for problem in &plugin.problems {
            eprintln!("Problem: {problem}");
        }
    }
    for problem in &loaded.problems {
        eprintln!("Problem: {problem}");
    }
    EXIT_SUCCESS
}

/// INT-05: `orion apply-mesh-recipe` — see `Command::ApplyMeshRecipe`.
pub fn apply_mesh_recipe(
    case: &std::path::Path,
    recipe: &str,
    replace: bool,
    plugins: Option<&std::path::Path>,
) -> i32 {
    let loaded = load_plugins(plugins);
    let Some(found) = loaded.recipe(recipe) else {
        eprintln!(
            "Error: no installed plugin adds a mesh recipe '{recipe}'. Run 'orion plugins' to \
             see what is installed."
        );
        return EXIT_INVALID_INVOCATION;
    };
    match crate::plugins::apply_recipe(case, &found, replace) {
        Ok(w) => {
            println!("recipe {}", w.name);
            for step in &w.steps {
                println!("step {step}");
            }
            EXIT_SUCCESS
        }
        Err(why) => {
            eprintln!("Error: {why}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-36: `orion pipe-case` — see `Command::PipeCase`.
#[allow(clippy::too_many_arguments)]
pub fn pipe_case(
    case: &std::path::Path,
    diameter: f64,
    length: f64,
    flow_rate: Option<f64>,
    pressure_drop: Option<f64>,
    fluid: Option<&str>,
    density: Option<f64>,
    viscosity: Option<f64>,
    roughness: f64,
    power_law: Option<(f64, f64)>,
    developed_inlet: bool,
    tracer_core: Option<f64>,
) -> i32 {
    use case_writer::pipe::{Fluid, PipeDrive, PipeSpec};
    let fluid = match (fluid, density, viscosity) {
        (_, Some(density_kg_m3), None) if power_law.is_some() => {
            let (k, n) = power_law.unwrap_or_default();
            Fluid::power_law("User power-law fluid", density_kg_m3, k, n)
        }
        (_, Some(density_kg_m3), Some(viscosity_pa_s)) => Fluid {
            name: "User fluid".into(),
            density_kg_m3,
            viscosity_pa_s,
            power_law: None,
        },
        (Some("water") | None, _, _) => Fluid::water_20c(),
        (Some("air"), _, _) => Fluid::air_isa(),
        (Some(other), _, _) => {
            eprintln!(
                "Error: the fluid '{other}' is not in the library. Use water or air, or give --density and --viscosity."
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let drive = match (flow_rate, pressure_drop) {
        (Some(q), _) => PipeDrive::FlowRate(q),
        (None, Some(dp)) => PipeDrive::PressureDrop(dp),
        (None, None) => {
            eprintln!("Error: give --flow-rate or --pressure-drop.");
            return EXIT_INVALID_INVOCATION;
        }
    };
    let spec = PipeSpec {
        diameter_m: diameter,
        length_m: length,
        roughness_m: roughness,
        developed_inlet,
        fluid,
        drive,
    };
    let written = case_writer::pipe::write_pipe_case(case, &spec).and_then(|s| {
        if let Some(core_fraction) = tracer_core {
            let tracer = case_writer::passive_scalar::Tracer {
                core_fraction,
                ..Default::default()
            };
            case_writer::passive_scalar::add_tracer(case, &spec, &tracer)?;
        }
        Ok(s)
    });
    match written {
        Ok(s) => {
            println!(
                "pipe-case: Re {:.0} ({}), mean velocity {:.4} m/s, Moody friction factor {:.5}, pressure drop {:.4} Pa; mesh {} x {} cells",
                s.reynolds,
                s.regime.label(),
                s.mean_velocity_m_s,
                s.friction_factor,
                s.pressure_drop_pa,
                s.mesh.axial_cells,
                s.mesh.radial_cells
            );
            for w in &s.warnings {
                eprintln!("Warning: {w}");
            }
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-03: `orion gas-properties` — see `Command::GasProperties`.
pub fn gas_properties(
    model: &str,
    temperatures: &[f64],
    energy: &str,
    write: Option<&std::path::Path>,
) -> i32 {
    use case_writer::gas_properties::{air_reference, percent_difference, Energy, GasModel};
    let gas = match model {
        "air-polynomial" => GasModel::air_polynomial(),
        "air-sutherland-fitted" => GasModel::air_sutherland_fitted(),
        "air-sutherland" => GasModel::air_sutherland(),
        "air-constant" => GasModel::air_constant(),
        other => {
            eprintln!(
                "Error: unknown gas model '{other}'. Use air-polynomial, air-sutherland-fitted, \
                 air-sutherland or air-constant."
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let energy = match energy {
        "enthalpy" => Energy::SensibleEnthalpy,
        "internal" => Energy::SensibleInternalEnergy,
        other => {
            eprintln!("Error: unknown energy variable '{other}'. Use enthalpy or internal.");
            return EXIT_INVALID_INVOCATION;
        }
    };
    println!("model: {}", gas.name);
    println!("T_K,mu_Pa_s,kappa_W_mK,cp_J_kgK,published_mu_Pa_s,mu_diff_percent,published_kappa_W_mK,kappa_diff_percent");
    for &t in temperatures {
        let (lo, hi) = case_writer::gas_properties::AIR_FIT_RANGE_K;
        if !(lo..=hi).contains(&t) {
            eprintln!(
                "warning: {t} K is outside {lo}-{hi} K, where the air fits and the published \
                 values hold; the value is extrapolated."
            );
        }
        let (mu, kappa) = (gas.viscosity(t), gas.conductivity(t));
        let reference = air_reference(t);
        let cell = |v: Option<f64>| v.map(|x| format!("{x:.5e}")).unwrap_or_default();
        let diff = |v: Option<f64>| v.map(|x| format!("{x:+.3}")).unwrap_or_default();
        println!(
            "{t},{mu:.5e},{kappa:.5e},{:.2},{},{},{},{}",
            gas.cp(t),
            cell(reference.map(|r| r.0)),
            diff(reference.map(|r| percent_difference(mu, r.0))),
            cell(reference.map(|r| r.1)),
            diff(reference.map(|r| percent_difference(kappa, r.1))),
        );
    }
    let text = match gas.thermophysical_properties(energy) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("Error: {e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    if let Some(case) = write {
        let path = case.join("constant").join("thermophysicalProperties");
        let written = std::fs::create_dir_all(case.join("constant"))
            .and_then(|_| std::fs::write(&path, text));
        if let Err(e) = written {
            eprintln!(
                "Error: could not write constant/thermophysicalProperties: {e}. Choose a folder \
                 you can write to."
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
        eprintln!("wrote constant/thermophysicalProperties");
    }
    EXIT_SUCCESS
}

/// Inputs of `orion transonic-airfoil` that replace the reference case's values.
#[derive(Default)]
pub struct TransonicOverrides {
    pub mach: Option<f64>,
    pub alpha: Option<f64>,
    pub transits: Option<f64>,
    pub sector_cells: Option<u32>,
    pub radial_cells: Option<u32>,
    pub outer_radius: Option<f64>,
}

/// ADV-12: `orion transonic-airfoil` — see `Command::TransonicAirfoil`.
pub fn transonic_airfoil(
    case: &std::path::Path,
    solver: &str,
    report: bool,
    overrides: &TransonicOverrides,
) -> i32 {
    use meshing::transonic_airfoil::{
        case_report, write_transonic_airfoil, TransonicAirfoilSpec, TransonicSolver, REFERENCE_CD,
        REFERENCE_CL,
    };
    let solver = match solver {
        "density-based" => TransonicSolver::DensityBased,
        "pressure-based" => TransonicSolver::PressureBased,
        other => {
            eprintln!(
                "Error: unknown solver '{other}'. Use --solver density-based or pressure-based."
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let mut spec = TransonicAirfoilSpec::reference(solver);
    if let Some(v) = overrides.mach {
        spec.mach = v;
    }
    if let Some(v) = overrides.alpha {
        spec.alpha_deg = v;
    }
    if let Some(v) = overrides.transits {
        spec.transits = v;
    }
    if let Some(v) = overrides.sector_cells {
        spec.mesh.cells_per_sector = v;
    }
    if let Some(v) = overrides.radial_cells {
        spec.mesh.radial_cells = v;
    }
    if let Some(v) = overrides.outer_radius {
        spec.mesh.outer_radius = v * spec.mesh.chord;
    }
    if report {
        return match case_report(case, &spec) {
            Ok((r, coeffs)) => {
                let show = |x: Option<f64>| x.map_or("none".to_string(), |v| format!("{v:.4}"));
                let forces = coeffs.map_or("no forceCoeffs output".to_string(), |(cl, cd)| {
                    format!(
                        "Cl {cl:.4} (reference {REFERENCE_CL}), Cd {cd:.5} (reference {REFERENCE_CD})"
                    )
                });
                println!(
                    "transonic-airfoil: {}, upper shock x/c {}, lower shock x/c {}, {forces}",
                    solver.application(),
                    show(r.upper_x_c),
                    show(r.lower_x_c)
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_transonic_airfoil(case, &spec) {
        Ok(s) => {
            println!(
                "transonic-airfoil: {}, U {:.2} m/s, {} cells, end time {:.4e} s",
                solver.application(),
                s.speed_m_s,
                s.cells,
                s.end_time_s
            );
            eprintln!("{}", solver.help());
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-09: `orion pulse-case` — see `Command::PulseCase`.
pub fn pulse_case(
    case: &std::path::Path,
    outlet: &str,
    relaxation_length_m: f64,
    report: bool,
) -> i32 {
    use case_writer::acoustic_pulse::{reflection_report, write_pulse_case, PulseSpec};
    use case_writer::compressible_bc::OutletKind;
    let base = PulseSpec::default();
    let outlet = match outlet {
        "non-reflecting" => OutletKind::NonReflecting {
            far_field_pressure_pa: base.pressure_pa,
            far_field_velocity_m_s: [0.0; 3],
            far_field_temperature_k: base.temperature_k,
            relaxation_length_m,
            gamma: base.gamma,
        },
        "fixed-pressure" => OutletKind::FixedPressure {
            pressure_pa: base.pressure_pa,
        },
        "supersonic" => OutletKind::Supersonic,
        other => {
            eprintln!(
                "Error: unknown outlet '{other}'. Use non-reflecting, fixed-pressure or supersonic."
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let spec = PulseSpec { outlet, ..base };
    if report {
        return match reflection_report(case, &spec) {
            Ok(r) => {
                println!(
                    "pulse-case: outlet {}, outgoing {:.3} Pa, reflected {:.4} Pa, reflection {:.3} percent",
                    spec.outlet.label(),
                    r.incident_pa,
                    r.reflected_pa,
                    r.reflection_percent
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_pulse_case(case, &spec) {
        Ok(()) => {
            println!(
                "pulse-case: outlet {}, speed of sound {:.1} m/s, pulse reaches the probe at {:.3e} s, a reflection at {:.3e} s, end time {:.3e} s",
                spec.outlet.label(),
                spec.speed_of_sound(),
                spec.incident_arrival_s(),
                spec.reflection_arrival_s(),
                spec.end_time_s()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-30: `orion porous-case` — see `Command::PorousCase`.
pub fn porous_case(
    case: &std::path::Path,
    darcy: f64,
    forchheimer: f64,
    zone_length_m: f64,
    screen_k: Option<f64>,
    velocity_m_s: f64,
    report: bool,
) -> i32 {
    use case_writer::porous::{
        measured_drop_pa, write_porous_channel, PorousChannelSpec, PorousZone,
    };
    let base = PorousChannelSpec::default();
    let zone = match screen_k {
        Some(k) => PorousZone::screen("porousZone", k, zone_length_m),
        None => PorousZone::isotropic("porousZone", darcy, forchheimer),
    };
    let spec = PorousChannelSpec {
        zone_start_m: 0.5 - 0.5 * zone_length_m,
        zone_length_m,
        velocity_m_s,
        zone,
        ..base
    };
    let expected = spec.expected_drop_pa();
    if report {
        return match measured_drop_pa(case, &spec) {
            Ok(m) => {
                println!(
                    "porous-case: measured {m:.4} Pa, Darcy-Forchheimer {expected:.4} Pa, {:+.3} percent",
                    (m - expected) / expected * 100.0
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_porous_channel(case, &spec) {
        Ok(()) => {
            println!("porous-case: Darcy-Forchheimer pressure drop {expected:.4} Pa");
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-17: `orion abl-case` — see `Command::AblCase`.
pub fn abl_case(case: &std::path::Path, abl: case_writer::abl::AblSpec) -> i32 {
    use case_writer::abl::{write_abl_case, AblCaseSpec};
    let spec = AblCaseSpec {
        abl,
        ..AblCaseSpec::default()
    };
    match write_abl_case(case, &spec) {
        Ok(()) => {
            println!(
                "abl-case: friction velocity {:.4} m/s, k {:.4} m^2/s^2",
                abl.u_star(),
                abl.k()
            );
            println!("z_m,U_m_s,epsilon_m2_s3");
            for z in [2.0, 5.0, 10.0, 20.0, 40.0, 70.0, 100.0, 150.0, 250.0, 400.0] {
                println!("{z},{:.4},{:.5e}", abl.velocity(z), abl.epsilon(z));
            }
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-29: `orion heated-plate` — see `Command::HeatedPlate`.
pub fn heated_plate(
    case: &std::path::Path,
    spec: &case_writer::heated_plate::HeatedPlateSpec,
    report: bool,
) -> i32 {
    use case_writer::heated_plate::{plate_temperatures, write_heated_plate};
    let (sa, ba) = (
        spec.surface_temperature_k(),
        spec.heated_face_temperature_k(),
    );
    if report {
        return match plate_temperatures(case, &spec.iterations.to_string()) {
            Ok((s, b)) => {
                let tc = spec.cold_temperature_k;
                println!(
                    "heated-plate: surface {s:.3} K (analytic {sa:.3} K, {:+.3} percent of the rise), heated face {b:.3} K (analytic {ba:.3} K, {:+.3} percent of the rise)",
                    (s - sa) / (sa - tc) * 100.0,
                    (b - ba) / (ba - tc) * 100.0
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_heated_plate(case, spec) {
        Ok(()) => {
            println!("heated-plate: analytic surface {sa:.3} K, heated face {ba:.3} K");
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-04: `orion hypersonic-plate` — see `Command::HypersonicPlate`.
pub fn hypersonic_plate(
    case: &std::path::Path,
    spec: &case_writer::hypersonic_plate::HypersonicPlateSpec,
    report: bool,
) -> i32 {
    use case_writer::hypersonic_plate::{
        eckert, heat_flux_stations, mean_error_percent, write_hypersonic_plate,
    };
    if report {
        let time = match latest_time_folder(case) {
            Some(t) => t,
            None => {
                eprintln!(
                    "Error: the case has no solved time folder. Run blockMesh and rhoCentralFoam in it first."
                );
                return EXIT_OPERATIONAL_FAILURE;
            }
        };
        return match heat_flux_stations(case, &time, spec) {
            Ok(stations) => {
                for k in [0.25, 0.5, 0.75, 1.0] {
                    let x = k * spec.plate_length_m;
                    if let Some(st) = stations
                        .iter()
                        .min_by(|a, b| (a.x_m - x).abs().total_cmp(&(b.x_m - x).abs()))
                    {
                        println!(
                            "hypersonic-plate: x {:.4} m, heat flux {:.0} W/m2 (Eckert {:.0}, {:+.1} percent), Stanton {:.3e} (Eckert {:.3e})",
                            st.x_m,
                            st.q_w_m2,
                            st.eckert_q_w_m2,
                            st.error_percent(),
                            st.stanton,
                            st.eckert_stanton
                        );
                    }
                }
                let mean = mean_error_percent(&stations, spec, 0.3);
                println!(
                    "hypersonic-plate: mean absolute heat-flux error over the last 70 percent of the plate: {}",
                    mean.map_or("none".to_string(), |m| format!("{m:.1} percent"))
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_hypersonic_plate(case, spec) {
        Ok(()) => {
            let e = eckert(spec, spec.plate_length_m);
            println!(
                "hypersonic-plate: U {:.1} m/s, end time {:.4e} s, Eckert heat flux at the plate end {:.0} W/m2 (reference temperature {:.0} K)",
                spec.speed_m_s(),
                spec.end_time_s(),
                e.heat_flux_w_m2,
                e.t_ref_k
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// The newest numeric time folder of a case, as its folder name.
fn latest_time_folder(case: &std::path::Path) -> Option<String> {
    std::fs::read_dir(case)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.parse::<f64>().ok().map(|t| (t, n))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, n)| n)
}

/// ADV-06: `orion wedge-shock` — see `Command::WedgeShock`.
pub fn wedge_shock(
    case: &std::path::Path,
    spec: &meshing::wedge_shock::WedgeSpec,
    report: bool,
) -> i32 {
    use meshing::wedge_shock::{case_report, write_wedge};
    if report {
        let Some(time) = latest_time_folder(case) else {
            eprintln!(
                "Error: the case has no solved time folder. Run blockMesh and rhoCentralFoam in it first."
            );
            return EXIT_OPERATIONAL_FAILURE;
        };
        return match (spec.theory(), case_report(case, &time, spec)) {
            (Some((beta, ratio)), Ok(r)) => {
                println!(
                    "wedge-shock: shock angle {:.2} degrees (theory {beta:.2}, {:+.2} degrees), pressure ratio {:.3} (theory {ratio:.3}, {:+.1} percent)",
                    r.angle_deg,
                    r.angle_deg - beta,
                    r.pressure_ratio,
                    (r.pressure_ratio / ratio - 1.0) * 100.0
                );
                EXIT_SUCCESS
            }
            (_, Err(e)) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
            (None, _) => {
                eprintln!("Error: the ramp angle has no attached shock. Lower it.");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_wedge(case, spec) {
        Ok(()) => {
            let (beta, ratio) = spec.theory().unwrap_or((f64::NAN, f64::NAN));
            println!(
                "wedge-shock: U {:.1} m/s, end time {:.4e} s, theory: shock angle {beta:.2} degrees, pressure ratio {ratio:.3}",
                spec.speed_m_s(),
                spec.end_time_s()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// The arguments of `orion rotor-sweep` after parsing.
pub struct RotorSweepArgs<'a> {
    pub base: &'a std::path::Path,
    pub out: &'a std::path::Path,
    pub sweep: run_control::rotor_sweep::RotorSweep,
    pub report: bool,
    pub patches: &'a [String],
    pub axis: [f64; 3],
    pub origin: [f64; 3],
    pub density: f64,
}

/// ADV-23: `orion rotor-sweep` — see `Command::RotorSweep`.
pub fn rotor_sweep(a: &RotorSweepArgs) -> i32 {
    use run_control::rotor_sweep::{curve, curve_csv, curve_svg, generate};
    if a.report {
        if a.patches.is_empty() {
            eprintln!(
                "Error: name the blade patches with --patches, such as --patches blade1,blade2."
            );
            return EXIT_INVALID_INVOCATION;
        }
        return match curve(a.out, &a.sweep, a.patches, a.origin, a.axis, a.density) {
            Ok(points) => {
                let csv = a.out.join("rotor-curve.csv");
                let svg = a.out.join("rotor-curve.svg");
                if let Err(e) = std::fs::write(&csv, curve_csv(a.sweep.kind, &points))
                    .and_then(|()| std::fs::write(&svg, curve_svg(a.sweep.kind, &points)))
                {
                    eprintln!(
                        "Error: could not write the curve ({}). Check the folder is writable.",
                        e.kind()
                    );
                    return EXIT_OPERATIONAL_FAILURE;
                }
                for p in &points {
                    println!(
                        "{}: {} {}, CT {:.6e}, CP {:.6e}, figure of merit {:.4}",
                        p.case,
                        a.sweep.kind.label(),
                        p.value,
                        p.performance.thrust_coefficient,
                        p.performance.power_coefficient,
                        p.performance.figure_of_merit
                    );
                }
                println!(
                    "rotor-sweep: {} points written to rotor-curve.csv and rotor-curve.svg",
                    points.len()
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match generate(a.base, a.out, &a.sweep) {
        Ok(cases) => {
            for (dir, c) in &cases {
                println!(
                    "rotor-sweep: {} {}: omega {:.4} rad/s, speed {:.4} m/s",
                    dir.file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned()), // path-ok: the folder name only
                    c.value,
                    c.omega_rad_s,
                    c.speed_m_s
                );
            }
            println!("rotor-sweep: {} cases written", cases.len());
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-18: `orion rotor-performance` — see `Command::RotorPerformance`.
pub fn rotor_performance(
    case: &std::path::Path,
    patches: &[String],
    origin: [f64; 3],
    rotor: &post_processing::rotor_performance::RotorSetup,
) -> i32 {
    use post_processing::rotor_performance::{case_performance, report_rows};
    match case_performance(case, patches, origin, rotor) {
        Ok(p) => {
            for (label, unit, value) in report_rows(&p) {
                if unit.is_empty() {
                    println!("{label}: {value:.6e}");
                } else {
                    println!("{label}: {value:.6e} {unit}");
                }
            }
            println!(
                "Advance ratio: {:.4}, propeller CT {:.6e}, CP {:.6e}, efficiency {:.4}",
                p.advance_ratio, p.propeller_ct, p.propeller_cp, p.efficiency
            );
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-24: `orion fan-curve` — see `Command::FanCurve`.
pub fn fan_curve(
    cases: &[std::path::PathBuf],
    inlet: &str,
    outlet: &str,
    density: f64,
    reference: Option<&str>,
    out: &std::path::Path,
) -> i32 {
    use run_control::fan_curve::{
        compare, curve_csv, curve_svg, parse_reference, point, FAN_01_CSV,
    };
    let reference = match reference {
        None => None,
        Some("fan-01") => parse_reference(FAN_01_CSV).ok(),
        Some(file) => match std::fs::read_to_string(file)
            .map_err(|e| {
                format!(
                    "The reference curve file could not be read ({}). Check the path.",
                    e.kind()
                )
            })
            .and_then(|t| parse_reference(&t))
        {
            Ok(r) => Some(r),
            Err(e) => {
                eprintln!("Error: {e}");
                return EXIT_INVALID_INVOCATION;
            }
        },
    };
    let mut points = Vec::new();
    for case in cases {
        let label = case
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match point(case, &label, inlet, outlet, density, true) {
            Ok(p) => points.push(p),
            Err(e) => {
                eprintln!("Error: {label}: {e}");
                return EXIT_OPERATIONAL_FAILURE;
            }
        }
    }
    points.sort_by(|a, b| a.flow_m3_s.total_cmp(&b.flow_m3_s));
    for p in &points {
        println!(
            "fan-curve: {}: flow {:.4} m3/s, total rise {:.3} Pa, static rise {:.3} Pa, total-to-static rise {:.3} Pa",
            p.case, p.flow_m3_s, p.total_rise_pa, p.static_rise_pa, p.total_to_static_rise_pa
        );
    }
    let written = std::fs::create_dir_all(out)
        .and_then(|()| std::fs::write(out.join("fan-curve.csv"), curve_csv(&points)))
        .and_then(|()| {
            std::fs::write(
                out.join("fan-curve.svg"),
                curve_svg(&points, reference.as_deref()),
            )
        });
    if let Err(e) = written {
        eprintln!(
            "Error: the curve files could not be written ({}). Choose a folder you can write to with --out.",
            e.kind()
        );
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!("fan-curve: wrote fan-curve.csv and fan-curve.svg");
    if let Some(r) = &reference {
        match compare(&points, r) {
            Ok(c) => {
                for d in &c.rows {
                    println!(
                        "fan-curve: flow {:.4} m3/s: computed {:.2} Pa, published {:.2} Pa, {:+.1} percent",
                        d.flow_m3_s, d.computed_pa, d.reference_pa, d.percent
                    );
                }
                println!(
                    "fan-curve: largest deviation {:.1} percent over {} points",
                    c.max_abs_percent,
                    c.rows.len()
                );
            }
            Err(e) => {
                eprintln!("Error: {e}");
                return EXIT_OPERATIONAL_FAILURE;
            }
        }
    }
    EXIT_SUCCESS
}

/// ADV-21: `orion multi-rotor` — see `Command::MultiRotor`.
pub fn multi_rotor(
    case: &std::path::Path,
    spec: &meshing::multi_rotor::MultiRotorSpec,
    report: bool,
) -> i32 {
    use meshing::multi_rotor::{case_report, write_multi_rotor};
    if report {
        return match case_report(case, spec) {
            Ok(rows) => {
                for r in &rows {
                    let p = &r.performance;
                    println!(
                        "multi-rotor: rotor {} at {:.0} rpm, {:.2} revolutions: thrust {:.4} N, torque {:.5} N m, power {:.3} W, CT {:.4e}, CP {:.4e}",
                        r.name,
                        r.rpm,
                        r.revolutions,
                        p.thrust_n,
                        p.torque_nm,
                        p.power_w,
                        p.thrust_coefficient,
                        p.power_coefficient
                    );
                }
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_multi_rotor(case, spec) {
        Ok(()) => {
            println!(
                "multi-rotor: {} rotors, run time {:.4} s ({} revolutions of the slowest, {:.0} rpm)",
                spec.rotors.len(),
                spec.end_time_s(),
                spec.revolutions,
                spec.slowest_rpm()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-18: `orion hover-rotor` — see `Command::HoverRotor`.
pub fn hover_rotor(
    case: &std::path::Path,
    spec: &meshing::hover_rotor::HoverSpec,
    report: bool,
) -> i32 {
    use meshing::hover_rotor::{
        compare_althoff_cq, compare_ct, write_case, ALTHOFF_CQ_TOLERANCE, REFERENCE_CT,
        REFERENCE_TOLERANCE,
    };
    use post_processing::rotor_performance::{case_performance, report_rows, RotorSetup};
    let althoff = spec.blades == 4 && spec.taper_start < 1.0;
    if report {
        let rotor = RotorSetup {
            radius_m: spec.radius_m,
            omega_rad_s: spec.omega_rad_s(),
            axis: [0.0, 0.0, 1.0],
            axial_speed_m_s: 0.0,
            density_kg_m3: spec.air_density_kg_m3,
        };
        let patches: Vec<String> = (1..=spec.blades).map(|k| format!("blade{k}")).collect();
        return match case_performance(case, &patches, [0.0; 3], &rotor) {
            Ok(p) => {
                for (label, unit, value) in report_rows(&p) {
                    if unit.is_empty() {
                        println!("{label}: {value:.6e}");
                    } else {
                        println!("{label}: {value:.6e} {unit}");
                    }
                }
                let reference = meshing::hover_rotor::HoverSpec::default();
                if althoff {
                    let c = compare_althoff_cq(p.thrust_coefficient, p.power_coefficient);
                    println!(
                        "hover-rotor: CQ {:.4e} against the measured {:.4e} at CT {:.5} (Althoff, NASA TP-2832, tip Mach 0.512): {:+.2} percent; error over tolerance ({:.1} percent) {:.2}",
                        c.cq,
                        c.reference_cq,
                        c.ct,
                        c.error_percent,
                        100.0 * ALTHOFF_CQ_TOLERANCE,
                        c.error_over_tolerance
                    );
                } else if (spec.collective_deg - reference.collective_deg).abs() < 1e-9
                    && (spec.rpm / reference.rpm - 1.0).abs() < 0.2
                {
                    let c = compare_ct(p.thrust_coefficient);
                    println!(
                        "hover-rotor: CT {:.5} against the published {REFERENCE_CT} (Caradonna and Tung, 8 degrees): {:+.2} percent; error over tolerance ({:.1} percent) {:.2}",
                        c.measured_ct,
                        c.error_percent,
                        100.0 * REFERENCE_TOLERANCE,
                        c.error_over_tolerance
                    );
                } else {
                    println!(
                        "hover-rotor: the published thrust coefficient is for 8 degrees collective; this case has {} degrees, so no comparison is made",
                        spec.collective_deg
                    );
                }
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_case(case, spec) {
        Ok(()) => {
            println!(
                "hover-rotor: tip speed {:.1} m/s, thrust at the published CT {:.1} N, blade surface cell {:.4} m",
                spec.tip_speed_m_s(),
                REFERENCE_CT * spec.thrust_unit_n(),
                spec.surface_cell_m()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-07: `orion blunt-body CASE --shock-fit-from SOLVED` — the shock-fitting aid.
fn shock_fit_write(
    case: &std::path::Path,
    flow: &meshing::blunt_body::BluntSpec,
    solved: &std::path::Path,
) -> i32 {
    use meshing::shock_fit::{
        case_spec, detect_shock_curve, write_fitted_blunt_body, ShockFitSpec,
    };
    let fail = |e: String| {
        eprintln!("Error: {e}");
        EXIT_OPERATIONAL_FAILURE
    };
    let coarse = match case_spec(solved, flow) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let Some(time) = latest_time_folder(solved) else {
        return fail(
            "the solved case has no time folder. Run blockMesh, rhoCentralFoam and `postProcess -func writeCellCentres -latestTime` in it first.".into(),
        );
    };
    let read = |f: &str| {
        std::fs::read_to_string(solved.join(&time).join(f)).map_err(|e| {
            format!(
                "could not read {time}/{f} of the solved case ({}). Run `postProcess -func writeCellCentres -latestTime` in it first.",
                e.kind()
            )
        })
    };
    let curve = read("C")
        .and_then(|c| meshing::transonic_airfoil::internal_vectors(&c))
        .and_then(|c| {
            let p = meshing::transonic_airfoil::internal_scalars(&read("p")?)?;
            detect_shock_curve(coarse.tangential_cells as usize, &c, &p, coarse.pressure_pa)
        });
    let curve = match curve {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let fit = ShockFitSpec::for_coarse(&coarse);
    match write_fitted_blunt_body(case, flow, &curve, &fit) {
        Ok(mesh) => {
            println!(
                "shock-fit: mesh fitted to the shock of the solved case: {} cells round, {} + {} + {} outward ({} across the shock band of {} solved cells each side), {} cells in all",
                mesh.tangential_cells,
                mesh.radial_cells[0],
                mesh.radial_cells[1],
                mesh.radial_cells[2],
                mesh.radial_cells[1],
                fit.band_half_width_cells,
                mesh.cells()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-07: `orion blunt-body FITTED --report --compare REFINED`.
fn shock_fit_compare(
    case: &std::path::Path,
    flow: &meshing::blunt_body::BluntSpec,
    refined: &std::path::Path,
) -> i32 {
    use meshing::shock_fit::{
        case_spec, read_shock_region, AidComparison, ShockCurve, ShockFitSpec, CURVE_FILE,
        REQUIRED_REDUCTION_PERCENT, SAME_THICKNESS_PERCENT,
    };
    let run = || -> Result<AidComparison, String> {
        let curve = ShockCurve::from_text(
            &std::fs::read_to_string(case.join(CURVE_FILE)).map_err(|e| {
                format!(
                "could not read {CURVE_FILE} ({}). Compare a case written with --shock-fit-from.",
                e.kind()
            )
            })?,
        )?;
        let w = ShockFitSpec::for_coarse(flow).band_half_width_cells;
        let side = |dir: &std::path::Path| -> Result<_, String> {
            let spec = case_spec(dir, flow)?;
            let time = latest_time_folder(dir).ok_or(
                "a case has no solved time folder. Run blockMesh, rhoCentralFoam and `postProcess -func writeCellCentres -latestTime` in both.",
            )?;
            read_shock_region(dir, &time, &spec, &curve, w)
        };
        Ok(AidComparison {
            before: side(refined)?,
            after: side(case)?,
        })
    };
    match run() {
        Ok(c) => {
            let r = flow.radius_m;
            println!(
                "shock-fit: shock region cells {} refined both ways, {} fitted: {:.1} percent fewer (at least {REQUIRED_REDUCTION_PERCENT} needed)",
                c.before.cells_in_region,
                c.after.cells_in_region,
                c.reduction_percent()
            );
            println!(
                "shock-fit: stagnation-line shock thickness {:.5} radii refined, {:.5} fitted ({:+.1} percent, at most +{SAME_THICKNESS_PERCENT} allowed); stand-off {:.4} and {:.4} radii",
                c.before.thickness_m / r,
                c.after.thickness_m / r,
                c.thickness_change_percent(),
                c.before.standoff_m / r,
                c.after.standoff_m / r
            );
            println!(
                "shock-fit: {}",
                if c.passes() {
                    "pass: fewer cells in the shock region at the same shock thickness"
                } else {
                    "not met"
                }
            );
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-31: `orion pulsating-sphere` — see `Command::PulsatingSphere`.
pub fn pulsating_sphere(
    case: &std::path::Path,
    spec: &meshing::pulsating_sphere::PulsatingSpec,
    report: bool,
) -> i32 {
    use meshing::pulsating_sphere::{sphere_report, write_pulsating_sphere, TOLERANCE_PERCENT};
    if report {
        return match sphere_report(case, spec) {
            Ok(r) => {
                println!(
                    "pulsating-sphere: far-field pressure amplitude {:.5} Pa at {:.2} m from the Ffowcs Williams-Hawkings integral of the sphere's surface data; analytic {:.5} Pa ({:+.2} percent, within {TOLERANCE_PERCENT} needed); phase {:+.4} rad",
                    r.fwh_amplitude_pa,
                    r.observer_m,
                    r.analytic_amplitude_pa,
                    r.error_percent(),
                    r.phase_error_rad
                );
                println!(
                    "pulsating-sphere: surface pressure amplitude {:+.2} percent against the analytic one; {} observer samples after the start-up periods; {}",
                    r.surface_error_percent,
                    r.samples,
                    if r.passes() { "pass" } else { "not met" }
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_pulsating_sphere(case, spec) {
        Ok(()) => {
            println!(
                "pulsating-sphere: {:.1} Hz (ka {}), time step {:.4e} s, end time {:.4e} s, {:.0} cells a wavelength; analytic far-field amplitude {:.5} Pa at {} radii",
                spec.frequency_hz(),
                spec.ka,
                spec.time_step_s(),
                spec.end_time_s(),
                spec.cells_per_wavelength(),
                spec.analytic_amplitude_pa(spec.observer_radii * spec.radius_m),
                spec.observer_radii
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-28: `orion fsi-flap` — see `Command::FsiFlap`.
pub fn fsi_flap(case: &std::path::Path, spec: &meshing::fsi_flap::FlapSpec, report: bool) -> i32 {
    use meshing::fsi_flap::{
        flap_report, write_flap_case, REFERENCE_PEAK_M, REFERENCE_PEAK_TIME_S, TOLERANCE_PERCENT,
    };
    if report {
        return match flap_report(case) {
            Ok(r) => {
                println!(
                    "fsi-flap: flap tip first swing {:.5} m at {:.2} s; reference {REFERENCE_PEAK_M} m at {REFERENCE_PEAK_TIME_S} s (preCICE tutorials, OpenFOAM with deal.II): {:+.2} percent, within {TOLERANCE_PERCENT} needed; {}",
                    r.peak_m,
                    r.peak_time_s,
                    r.error_percent(),
                    if r.passes() { "pass" } else { "not met" }
                );
                println!(
                    "fsi-flap: {} coupling windows to {:.2} s",
                    r.windows, r.end_time_s
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_flap_case(case, spec) {
        Ok(()) => {
            println!(
                "fsi-flap: coupled case written ({} s, time window {} s). Run blockMesh and pimpleFoam in fluid/. At the same time, run ccx_preCICE -i flap -precice-participant Solid in solid/.",
                spec.end_time_s, spec.time_window_s
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-26: `orion store-separation` — see `Command::StoreSeparation`.
pub fn store_separation(
    case: &std::path::Path,
    spec: &meshing::store_separation::StoreSpec,
    release: bool,
    report: bool,
) -> i32 {
    use meshing::store_separation::{
        describe, start_release, store_report, write_store_case, ReleaseStep, TOLERANCE_PERCENT,
    };
    if report {
        return match store_report(case) {
            Ok(r) => {
                println!("store-separation: time (s), centre of gravity X Y Z (ft) and yaw pitch roll (deg), computed then published, miss (ft)");
                for p in &r.points {
                    println!(
                        "{:.2}  {:+.2} {:+.2} {:+.2}  {:+.2} {:+.2} {:+.2}   {:+.2} {:+.2} {:+.2}  {:+.2} {:+.2} {:+.2}   {:.3}",
                        p.time_s,
                        p.computed[0], p.computed[1], p.computed[2], p.computed[3], p.computed[4], p.computed[5],
                        p.published[0], p.published[1], p.published[2], p.published[3], p.published[4], p.published[5],
                        p.miss_ft
                    );
                }
                println!(
                    "store-separation: largest path miss {:.2} percent of the {:.2} ft published travel, within {TOLERANCE_PERCENT} needed; {} (gravity alone: {:.1} percent)",
                    r.path_error_percent,
                    r.travel_ft,
                    if r.passes() { "pass" } else { "not met" },
                    r.gravity_only_error_percent
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    if release {
        return match start_release(case) {
            Ok(ReleaseStep::SecondOrderSettle) => {
                println!("store-separation: first settling part done; the case now settles with second-order schemes. Run rhoPimpleFoam again, then this command with --release again.");
                EXIT_SUCCESS
            }
            Ok(ReleaseStep::Released(s)) => {
                println!("store-separation: store released at {} s on a moving mesh. Run rhoPimpleFoam to {} s.", s.start_time_s, s.end_time_s);
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_store_case(case, spec) {
        Ok(()) => {
            println!(
                "store-separation: {} Run blockMesh, snappyHexMesh -overwrite, createPatch -overwrite and rhoPimpleFoam to settle the flow. Then run this command with --release.",
                describe(spec)
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-01: `orion blunt-body` — see `Command::BluntBody`.
pub fn blunt_body(
    case: &std::path::Path,
    spec: &meshing::blunt_body::BluntSpec,
    report: bool,
    shock_fit_from: Option<&std::path::Path>,
    compare: Option<&std::path::Path>,
) -> i32 {
    use meshing::blunt_body::{billig_cylinder_standoff, case_report, write_blunt_body};
    if let Some(solved) = shock_fit_from {
        return shock_fit_write(case, spec, solved);
    }
    if report {
        if let Some(refined) = compare {
            return shock_fit_compare(case, spec, refined);
        }
        // A fitted case reads back with its own cell counts.
        let fitted;
        let spec = if case.join(meshing::shock_fit::FIT_FILE).exists() {
            match meshing::shock_fit::case_spec(case, spec) {
                Ok(s) => {
                    fitted = s;
                    &fitted
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    return EXIT_OPERATIONAL_FAILURE;
                }
            }
        } else {
            spec
        };
        let Some(time) = latest_time_folder(case) else {
            eprintln!(
                "Error: the case has no solved time folder. Run blockMesh and rhoCentralFoam in it first."
            );
            return EXIT_OPERATIONAL_FAILURE;
        };
        return match case_report(case, &time, spec) {
            Ok(r) => {
                let billig = billig_cylinder_standoff(spec.mach);
                println!(
                    "blunt-body: stand-off {:.4} radii (Billig perfect gas {billig:.4}, {:+.1} percent), density ratio across the shock {:.2}",
                    r.standoff_radii,
                    (r.standoff_radii / billig - 1.0) * 100.0,
                    r.density_ratio
                );
                println!(
                    "blunt-body: carbuncles {} (flux {})",
                    r.carbuncles,
                    spec.flux.keyword()
                );
                if r.carbuncles > 0 {
                    eprintln!(
                        "Warning: {}",
                        meshing::blunt_body::carbuncle_advice(spec.flux)
                    );
                }
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_blunt_body(case, spec) {
        Ok(()) => {
            println!(
                "blunt-body: U {:.1} m/s, end time {:.4e} s, Billig perfect-gas stand-off {:.4} radii",
                spec.speed_m_s(),
                spec.end_time_s(),
                billig_cylinder_standoff(spec.mach)
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-14: `orion flat-plate` — see `Command::FlatPlate`.
pub fn flat_plate(
    case: &std::path::Path,
    spec: &meshing::flat_plate_transition::PlateSpec,
    report: bool,
) -> i32 {
    use meshing::flat_plate_transition::{
        case_report, solved_time, write_plate, T3A_EXPERIMENT_X_M,
    };
    if report {
        let Ok(time) = solved_time(case) else {
            eprintln!(
                "Error: the case has no solved time folder. Run blockMesh and simpleFoam in it first."
            );
            return EXIT_OPERATIONAL_FAILURE;
        };
        return match case_report(case, &time, spec) {
            Ok(r) => {
                let at =
                    |v: Option<f64>| v.map_or("not reached".to_string(), |x| format!("{x:.3} m"));
                println!(
                    "flat-plate: transition at x {:.3} m (Re_theta {:.0}, Tu {:.2} percent)",
                    r.x_transition_m, r.re_theta_at_transition, r.tu_at_transition_percent
                );
                println!(
                    "flat-plate: Mayle correlation {} ({} percent), Langtry-Menter {}, Abu-Ghannam and Shaw {}",
                    at(r.x_mayle_m),
                    r.error_percent().map_or("no".to_string(), |e| format!("{e:+.1}")),
                    at(r.x_langtry_menter_m),
                    at(r.x_abu_ghannam_shaw_m)
                );
                println!(
                    "flat-plate: T3A experiment {T3A_EXPERIMENT_X_M:.3} m ({:+.1} percent; valid for the default conditions only)",
                    r.experiment_error_percent()
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_plate(case, spec) {
        Ok(()) => {
            let (na, nb) = spec.cells_x();
            println!(
                "flat-plate: {} cells, inlet k {:.4e} m2/s2, omega {:.1} 1/s, Re_L {:.3e}",
                (na + nb) * spec.ny,
                spec.k_inlet(),
                spec.omega_inlet(),
                spec.reynolds_length()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-20: `orion actuator-disk --wind-tunnel --blade-element` — the blade-element rotor.
pub fn wind_tunnel_rotor(
    case: &std::path::Path,
    spec: &meshing::wind_tunnel_rotor::TunnelRotorSpec,
    report: bool,
) -> i32 {
    use meshing::wind_tunnel_rotor::{wake_report, write_case};
    use meshing::wind_tunnel_wake::{TOLERANCE_PERCENT, WAKE_DISTANCE_DIAMETERS};
    if report {
        let Ok(time) = meshing::actuator_disk::solved_time(case) else {
            eprintln!(
                "Error: the case has no solved time folder. Run blockMesh, topoSet and simpleFoam in it first."
            );
            return EXIT_OPERATIONAL_FAILURE;
        };
        return match wake_report(case, &time, spec) {
            Ok(r) => {
                println!(
                    "actuator-disk: blade-element rotor, wake {WAKE_DISTANCE_DIAMETERS} diameters behind it (x {:.3} m): mean u/U over the rotor disk {:.4} against the measured {:.4}; deficit {:.4} against {:.4}: {:+.1} percent (limit {TOLERANCE_PERCENT}, error over tolerance {:.2})",
                    r.plane_x_m,
                    r.sim_disk_mean,
                    r.measured_disk_mean,
                    1.0 - r.sim_disk_mean,
                    1.0 - r.measured_disk_mean,
                    r.deficit_error_percent(),
                    r.error_over_tolerance()
                );
                let rows: Vec<String> = r
                    .profile
                    .iter()
                    .map(|(mm, sim, exp)| format!("{mm:.0} mm: {sim:.3} against {exp:.3}"))
                    .collect();
                println!("actuator-disk: u/U by radius: {}", rows.join("; "));
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_case(case, spec) {
        Ok(()) => {
            println!(
                "actuator-disk: blade-element rotor at {:.0} rpm, thrust over density {:.2} m4/s2 (Ct {}), cells of {} m",
                spec.rpm(),
                spec.target_thrust(),
                meshing::wind_tunnel_wake::MEASURED_CT,
                spec.cell_m
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-19: `orion actuator-disk` — see `Command::ActuatorDisk`.
pub fn actuator_disk(
    case: &std::path::Path,
    spec: &meshing::actuator_disk::DiskSpec,
    report: bool,
) -> i32 {
    use meshing::actuator_disk::{case_report, solved_time, write_disk};
    if report {
        let Ok(time) = solved_time(case) else {
            eprintln!(
                "Error: the case has no solved time folder. Run blockMesh and simpleFoam in it first."
            );
            return EXIT_OPERATIONAL_FAILURE;
        };
        if spec.turbulence_intensity.is_some() {
            return match meshing::wind_tunnel_wake::wake_report(case, &time, spec) {
                Ok(r) => {
                    println!(
                        "actuator-disk: wake {} diameters behind the rotor (x {:.3} m): mean u/U over the rotor disk {:.4} against the measured {:.4}; deficit {:.4} against {:.4}: {:+.1} percent (limit {}, error over tolerance {:.2})",
                        meshing::wind_tunnel_wake::WAKE_DISTANCE_DIAMETERS,
                        r.plane_x_m,
                        r.sim_disk_mean,
                        r.measured_disk_mean,
                        1.0 - r.sim_disk_mean,
                        1.0 - r.measured_disk_mean,
                        r.deficit_error_percent(),
                        meshing::wind_tunnel_wake::TOLERANCE_PERCENT,
                        r.error_over_tolerance()
                    );
                    let rows: Vec<String> = r
                        .profile
                        .iter()
                        .map(|(mm, sim, exp)| format!("{mm:.0} mm: {sim:.3} against {exp:.3}"))
                        .collect();
                    println!("actuator-disk: u/U by radius: {}", rows.join("; "));
                    EXIT_SUCCESS
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    EXIT_OPERATIONAL_FAILURE
                }
            };
        }
        return match case_report(case, &time, spec) {
            Ok(r) => {
                println!(
                    "actuator-disk: thrust {:.2} against the set {:.2} per unit density ({:+.2} percent)",
                    r.thrust_by_plane
                        .iter()
                        .find(|(d, _)| (*d - 1.0).abs() < 1e-9)
                        .map_or(f64::NAN, |(_, t)| *t),
                    r.set_thrust,
                    r.thrust_error_percent()
                );
                println!(
                    "actuator-disk: velocity through the disk is {:.3} of momentum theory ({:.2} m/s)",
                    r.disk_velocity_ratio,
                    spec.disk_velocity_m_s()
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_disk(case, spec) {
        Ok(()) => {
            println!(
                "actuator-disk: Ct {}, induction {:.3}, set thrust {:.2} per unit density, disk velocity {:.2} m/s",
                spec.thrust_coefficient,
                spec.induction(),
                spec.set_thrust(),
                spec.disk_velocity_m_s()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-19: `orion actuator-line` — see `Command::ActuatorLine`.
pub fn actuator_line(
    case: &std::path::Path,
    spec: &meshing::actuator_line::LineSpec,
    report: bool,
) -> i32 {
    use meshing::actuator_line::{case_report, solved_time, write_line};
    if report {
        return match solved_time(case).and_then(|t| case_report(case, &t, spec)) {
            Ok(r) => {
                println!(
                    "actuator-line: downwash at the line {:.4} m/s against {:.4} (Prandtl lifting-line theory, {:+.2} percent); spread across the middle of the span {:.1} percent over {} stations",
                    r.line_downwash,
                    r.theory_downwash,
                    r.error_percent(),
                    100.0 * r.spread,
                    r.stations
                );
                let others: Vec<String> = r
                    .by_distance
                    .iter()
                    .map(|(d, w)| {
                        format!(
                            "{w:.4} m/s at {d} m ({:+.1} percent)",
                            100.0 * (w / r.theory_downwash - 1.0)
                        )
                    })
                    .collect();
                println!(
                    "actuator-line: the same mean at other distances: {}",
                    others.join(", ")
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_line(case, spec) {
        Ok(()) => {
            println!(
                "actuator-line: {} columns of cells carry {} m4/s2 of lift; Prandtl downwash at the line {:.4} m/s",
                spec.columns(),
                spec.lift_over_rho,
                spec.downwash_at_line()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-10: `orion ramp-inlet` — see `Command::RampInlet`.
pub fn ramp_inlet(
    case: &std::path::Path,
    spec: &meshing::ramp_inlet::RampSpec,
    report: bool,
) -> i32 {
    use meshing::ramp_inlet::{case_report, solved_time, write_ramp_inlet};
    if report {
        return match solved_time(case).and_then(|t| case_report(case, &t, spec)) {
            Ok(r) => {
                println!(
                    "ramp-inlet: face at x = {:.4} m, from {:.4} to {:.4} m, {} cells",
                    r.measured.plane_position, r.face.y_lo_m, r.face.y_hi_m, r.measured.cells
                );
                println!(
                    "ramp-inlet: total pressure recovery {:.4} against {:.4} from the oblique shock relations ({:+.2} percent); with a terminal normal shock the ideal inlet gives {:.4}",
                    r.measured.recovery,
                    r.theory.recovery,
                    r.recovery_error_percent(),
                    r.theory.recovery_with_normal_shock
                );
                println!(
                    "ramp-inlet: distortion {:.2} percent, mass flow ratio {:.3}, mean Mach number {:.3} (theory {:.3})",
                    100.0 * r.measured.distortion,
                    r.measured.mass_flow_ratio.unwrap_or(f64::NAN),
                    r.measured.mean_mach,
                    r.theory.mach3
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_ramp_inlet(case, spec) {
        Ok(()) => {
            let t = spec.theory();
            println!(
                "ramp-inlet: theory recovery {:.4} (shock angles {:.2} and {:.2} degrees), end time {:.3e} s",
                t.as_ref().map_or(f64::NAN, |t| t.recovery),
                t.as_ref().map_or(f64::NAN, |t| t.beta1_deg),
                t.as_ref().map_or(f64::NAN, |t| t.beta2_deg),
                spec.end_time_s()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-10: `orion inlet-analysis` — see `Command::InletAnalysis`.
#[allow(clippy::too_many_arguments)]
pub fn inlet_analysis(
    case: &std::path::Path,
    axis: &str,
    position: f64,
    cut_axis: &str,
    range: &str,
    free: (f64, f64, f64),
    capture_area: Option<f64>,
) -> i32 {
    use post_processing::inlet_analysis::{analyse_plane, FreeStream, Gas, PlaneSpec};
    let axis_index = |s: &str| match s.to_ascii_lowercase().as_str() {
        "x" => Ok(0usize),
        "y" => Ok(1),
        "z" => Ok(2),
        other => Err(format!(
            "The axis \"{other}\" is not x, y or z. Use --axis x, --axis y or --axis z."
        )),
    };
    let run = || -> Result<(), String> {
        let a = axis_index(axis)?;
        let c = axis_index(cut_axis)?;
        let (lo, hi) = range
            .split_once(',')
            .and_then(|(l, h)| Some((l.trim().parse::<f64>().ok()?, h.trim().parse::<f64>().ok()?)))
            .ok_or(
                "The range must be two numbers separated by a comma, such as --range 0.016,0.044.",
            )?;
        let (p, t, mach) = free;
        let gas = Gas::AIR;
        let time = meshing::ramp_inlet::solved_time(case)?;
        let cells = meshing::ramp_inlet::read_cells(case, &time)?;
        let r = analyse_plane(
            &cells.as_data(),
            &PlaneSpec {
                axis: a,
                position,
                cut_axis: c,
                lo,
                hi,
                capture_area_m2: capture_area,
            },
            &FreeStream {
                p_pa: p,
                t_k: t,
                speed_m_s: mach * (gas.gamma * gas.r * t).sqrt(),
            },
            &gas,
        )?;
        println!(
            "inlet-analysis: plane at {} = {:.5} m, {} cells, area {:.4e} m2",
            axis.to_ascii_lowercase(),
            r.plane_position,
            r.cells,
            r.area_m2
        );
        println!(
            "inlet-analysis: total pressure recovery {:.4} (area-weighted {:.4}), distortion {:.2} percent, mean Mach number {:.3}",
            r.recovery,
            r.recovery_area_weighted,
            100.0 * r.distortion,
            r.mean_mach
        );
        match r.mass_flow_ratio {
            Some(m) => println!(
                "inlet-analysis: mass flow {:.4e} kg/s, mass flow ratio {m:.4}",
                r.mass_flow_kg_s
            ),
            None => println!(
                "inlet-analysis: mass flow {:.4e} kg/s (give --capture-area for the mass flow ratio)",
                r.mass_flow_kg_s
            ),
        }
        if r.reverse_cells > 0 {
            eprintln!(
                "Warning: {} cells of the plane have flow against it and are left out of the mass weights.",
                r.reverse_cells
            );
        }
        Ok(())
    };
    match run() {
        Ok(()) => EXIT_SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-25: `orion falling-sphere --spin` — see `Command::FallingSphere`.
pub fn spinning_sphere(
    case: &std::path::Path,
    spec: &meshing::spinning_sphere::SpinSpec,
    report: bool,
) -> i32 {
    use meshing::spinning_sphere::{spin_report, write_spin};
    if report {
        return match spin_report(case, spec) {
            Ok(r) => {
                println!(
                    "falling-sphere: spin decay time {:.4e} s from the fit of {} samples (Reynolds number {:.4}); Stokes's {:.4e} s: {:+.2} percent",
                    r.fitted_tau_s,
                    r.samples,
                    r.reynolds,
                    r.stokes_tau_s,
                    r.error_percent()
                );
                println!(
                    "falling-sphere: spin fell to {:.4} of its start (Stokes {:.4}); the centre drifted at most {:.2e} m/s",
                    r.decay_ratio, r.stokes_decay_ratio, r.max_drift_m_s
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_spin(case, spec) {
        Ok(()) => {
            println!(
                "falling-sphere: spin {:.2} rad/s decaying with Stokes's {:.3e} s (Reynolds number {:.4}), end time {:.3e} s",
                spec.omega0_rad_s(),
                spec.decay_time_s(),
                spec.reynolds(),
                spec.end_time_s()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-25: `orion falling-sphere` — see `Command::FallingSphere`.
pub fn falling_sphere(
    case: &std::path::Path,
    spec: &meshing::falling_sphere::SphereSpec,
    report: bool,
    prescribed_speed: Option<f64>,
) -> i32 {
    use meshing::falling_sphere::{case_report, prescribed_report, write_prescribed, write_sphere};
    if let Some(speed) = prescribed_speed {
        if report {
            return match prescribed_report(case, spec, speed) {
                Ok(r) => {
                    println!(
                        "falling-sphere: prescribed {speed:.5} m/s (Reynolds number {:.3}), drag {:.4e} N, Cd {:.3}, drift {:.2} percent over the averaging window",
                        r.reynolds,
                        r.drag_n,
                        r.cd,
                        100.0 * r.drift
                    );
                    println!(
                        "falling-sphere: Cd against Schiller-Naumann {:.3} ({:+.2} percent), against Oseen {:.3} ({:+.2} percent)",
                        r.cd_schiller_naumann,
                        r.error_percent(),
                        r.cd_oseen,
                        r.oseen_error_percent()
                    );
                    if let Some(e) = r.path_error_m {
                        println!(
                            "falling-sphere: the mesh moved {e:+.3e} m from the prescribed path ({:.2e} diameters)",
                            e / spec.diameter_m
                        );
                    }
                    EXIT_SUCCESS
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    EXIT_OPERATIONAL_FAILURE
                }
            };
        }
        return match write_prescribed(case, spec, speed) {
            Ok(()) => {
                println!(
                    "falling-sphere: prescribed speed {speed:.5} m/s, Reynolds number {:.3}, drag balance speed {:.5} m/s",
                    spec.reynolds(speed),
                    spec.terminal_speed(meshing::falling_sphere::cd_schiller_naumann)
                );
                EXIT_SUCCESS
            }
            Err(problems) => {
                for p in problems {
                    eprintln!("Error: {p}");
                }
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    if report {
        return match case_report(case, spec) {
            Ok(r) => {
                println!(
                    "falling-sphere: terminal speed {:.5} m/s (Reynolds number {:.3}), fell {:.1} diameters, acceleration left {:.2} percent of gravity",
                    r.terminal_m_s,
                    r.reynolds,
                    r.fallen_diameters,
                    100.0 * r.residual_acceleration
                );
                println!(
                    "falling-sphere: drag balance {:.5} m/s with Schiller-Naumann ({:+.2} percent), {:.5} m/s with Oseen ({:+.2} percent)",
                    r.schiller_naumann_m_s,
                    r.error_percent(),
                    r.oseen_m_s,
                    r.oseen_error_percent()
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_sphere(case, spec) {
        Ok(()) => {
            println!(
                "falling-sphere: drag balance speed {:.5} m/s, relaxation time {:.2e} s, end time {:.2e} s",
                spec.terminal_speed(meshing::falling_sphere::cd_schiller_naumann),
                spec.relaxation_time_s(),
                spec.end_time_s()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-11: `orion nozzle-case` — see `Command::NozzleCase`.
pub fn nozzle_case(
    case: &std::path::Path,
    spec: &meshing::nozzle_thrust::NozzleSpec,
    report: bool,
) -> i32 {
    use meshing::nozzle_thrust::{exit_result, write_nozzle};
    let iso = spec.isentropic();
    if report {
        let Some(time) = latest_time_folder(case) else {
            eprintln!(
                "Error: the case has no solved time folder. Run blockMesh and rhoCentralFoam in it first."
            );
            return EXIT_OPERATIONAL_FAILURE;
        };
        return match exit_result(case, &time, spec) {
            Ok(r) => {
                println!(
                    "nozzle-case: thrust {:.2} N per metre (isentropic {:.2}, {:+.2} percent), mass flow {:.4} kg/s per metre (isentropic {:.4}, {:+.2} percent), exit pressure {:.0} Pa (isentropic {:.0})",
                    r.thrust_n_m,
                    iso.thrust_n_m,
                    (r.thrust_n_m / iso.thrust_n_m - 1.0) * 100.0,
                    r.mass_flow_kg_s_m,
                    iso.mass_flow_kg_s_m,
                    (r.mass_flow_kg_s_m / iso.mass_flow_kg_s_m - 1.0) * 100.0,
                    r.exit_pressure_pa,
                    iso.exit_pressure_pa
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_nozzle(case, spec) {
        Ok(()) => {
            println!(
                "nozzle-case: exit Mach {:.3}, isentropic thrust {:.2} N per metre, mass flow {:.4} kg/s per metre, end time {:.4e} s",
                iso.exit_mach,
                iso.thrust_n_m,
                iso.mass_flow_kg_s_m,
                spec.end_time_s()
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-40: `orion venturi-case` — see `Command::VenturiCase`.
pub fn venturi_case(case: &std::path::Path, spec: &case_writer::venturi::VenturiSpec) -> i32 {
    match case_writer::venturi::write_venturi_case(case, spec) {
        Ok(s) => {
            println!(
                "venturi-case: throat velocity {:.3} m/s, Bernoulli throat pressure {:.0} Pa, cavitation number {:.3}, {}; {} cells, run to {:.3} s",
                s.throat_velocity_m_s,
                s.ideal_throat_pressure_pa,
                s.cavitation_number,
                if s.expects_vapour {
                    "vapour expected"
                } else {
                    "no vapour expected"
                },
                s.cells,
                s.end_time_s
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-06: `orion time-step-study` — see `Command::TimeStepStudy`.
#[allow(clippy::too_many_arguments)]
pub fn time_step_study(
    case: &std::path::Path,
    dt: f64,
    ratio: f64,
    probe_field: Option<&str>,
    probe: usize,
    component: Option<&str>,
    coefficient: Option<&str>,
    openfoam: Option<&str>,
) -> i32 {
    use numerical_trust::study::OutputQuantity;
    use numerical_trust::time_step_study::{
        next_study_folder, prepare_time_step_study, run_time_step_study, time_step_result,
        TimeStepQuantity,
    };
    let quantity = match (
        probe_field,
        coefficient.map(str::to_ascii_lowercase).as_deref(),
    ) {
        (Some(field), None) => {
            let component = match component.map(str::to_ascii_lowercase).as_deref() {
                None => None,
                Some("x") => Some(0),
                Some("y") => Some(1),
                Some("z") => Some(2),
                Some(other) => {
                    eprintln!("Error: unknown component '{other}'. Use --component x, y or z.");
                    return EXIT_INVALID_INVOCATION;
                }
            };
            TimeStepQuantity::Probe {
                field: field.to_string(),
                index: probe,
                component,
            }
        }
        (None, Some("cd")) => TimeStepQuantity::Coefficient(OutputQuantity::Cd),
        (None, Some("cl")) => TimeStepQuantity::Coefficient(OutputQuantity::Cl),
        (None, Some("cm")) => TimeStepQuantity::Coefficient(OutputQuantity::Cm),
        (None, Some(other)) => {
            eprintln!("Error: unknown coefficient '{other}'. Use --coefficient cd, cl or cm.");
            return EXIT_INVALID_INVOCATION;
        }
        _ => {
            eprintln!(
                "Error: no quantity was chosen. Pass --probe-field <FIELD> or --coefficient \
                 cd|cl|cm."
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let folder = next_study_folder(case);
    let study = match prepare_time_step_study(case, &folder, dt, ratio) {
        Ok(study) => study,
        Err(why) => {
            eprintln!("Error: {why}.");
            return EXIT_INVALID_INVOCATION;
        }
    };
    let saved: SavedState = crate::state_file::StateFile::in_app_data()
        .and_then(|f| f.load())
        .unwrap_or_default();
    let installation = match resolve_installation(
        openfoam,
        &saved.openfoam,
        &wsl2_bridge::installation::WslProbe,
    ) {
        Ok(installation) => installation,
        Err(refusal) => {
            eprintln!("{}", refusal.message);
            return refusal.exit_code;
        }
    };
    eprintln!(
        "Time-step study: time steps {} s, {} s and {} s to end time {} s.",
        study.time_steps[0], study.time_steps[1], study.time_steps[2], study.end_time
    );
    let bridge_installation = installation.clone();
    let make_backend = move || -> Box<dyn wsl2_bridge::Backend + Send> {
        Box::new(wsl2_bridge::Wsl2Bridge::for_installation(
            &bridge_installation,
        ))
    };
    let cancelled = std::sync::atomic::AtomicBool::new(false);
    if let Err(why) = run_time_step_study(&study, &installation, 1, &make_backend, &cancelled) {
        eprintln!("Error: {why}.");
        return EXIT_OPERATIONAL_FAILURE;
    }
    match time_step_result(&study, &quantity) {
        Ok(result) => {
            for line in result.lines() {
                println!("{line}");
            }
            0
        }
        Err(why) => {
            eprintln!("Error: {why}.");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-13: `orion validate` — see `Command::Validate`.
pub fn validate(
    case_id: Option<&str>,
    all: bool,
    list: bool,
    into: Option<&std::path::Path>,
    openfoam: Option<&str>,
) -> i32 {
    use crate::validation as v;
    let library = match v::library() {
        Ok(library) => library,
        Err(why) => {
            eprintln!("Error: {why}. Reinstall ORION or report this build.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let selection = match case_id {
        _ if list => v::Selection::List,
        _ if all => v::Selection::All,
        Some(id) => v::Selection::One(id),
        None => {
            eprintln!("Error: no case was chosen. Pass a case id, --all or --list.");
            return EXIT_INVALID_INVOCATION;
        }
    };
    let chosen = match v::select(&library, &selection) {
        Ok(chosen) => chosen,
        Err(why) => {
            eprintln!("Error: {why}.");
            return EXIT_INVALID_INVOCATION;
        }
    };
    if list {
        println!("case\tname\tpublished\ttolerance\tquantity\tsource\tcitation");
        for c in &chosen {
            let unit = match c.tolerance_unit {
                v::ToleranceUnit::Percent => "%",
                v::ToleranceUnit::Degree => " deg",
            };
            println!(
                "{}\t{}\t{}\t{}{unit}\t{}\t{}\t{}",
                c.id, c.name, c.published, c.tolerance, c.quantity, c.source, c.citation
            );
        }
        return EXIT_SUCCESS;
    }
    let saved: SavedState = crate::state_file::StateFile::in_app_data()
        .and_then(|f| f.load())
        .unwrap_or_default();
    let installation = match resolve_installation(
        openfoam,
        &saved.openfoam,
        &wsl2_bridge::installation::WslProbe,
    ) {
        Ok(installation) => installation,
        Err(refusal) => {
            eprintln!("{}", refusal.message);
            return refusal.exit_code;
        }
    };
    if !v::supports(&installation) {
        eprintln!(
            "Error: the validation library needs OpenFOAM v2406. Pass --openfoam <distribution>:v2406."
        );
        return EXIT_OPERATIONAL_FAILURE;
    }
    let bridge_installation = installation.clone();
    let make_backend = move || -> Box<dyn wsl2_bridge::Backend + Send> {
        Box::new(wsl2_bridge::Wsl2Bridge::for_installation(
            &bridge_installation,
        ))
    };
    let folder = match into {
        Some(folder) => folder.to_path_buf(),
        None => v::next_run_folder(std::path::Path::new(".")),
    };
    let folder = match std::path::absolute(&folder) {
        Ok(folder) => folder,
        Err(e) => {
            eprintln!("Error: the folder cannot be used ({e}). Choose another with --into.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    if v::run_library(&chosen, &folder, &installation, &make_backend) == 0 {
        EXIT_SUCCESS
    } else {
        EXIT_OPERATIONAL_FAILURE
    }
}

/// NUM-08 / NUM-10: `orion compare-study` — see `Command::CompareStudy`.
pub fn compare_study(
    case: &std::path::Path,
    setup: &std::path::Path,
    vary: &str,
    length_unit: &str,
    parallel: usize,
    openfoam: Option<&str>,
) -> i32 {
    use crate::compare_study as cs;
    let Some(kind) = cs::CompareKind::parse(vary) else {
        eprintln!("Error: unknown setting '{vary}'. Use --vary schemes or --vary turbulence.");
        return EXIT_INVALID_INVOCATION;
    };
    let unit = match length_unit.to_ascii_lowercase().as_str() {
        "mm" => case_writer::units::LengthUnit::Millimetre,
        "cm" => case_writer::units::LengthUnit::Centimetre,
        "m" => case_writer::units::LengthUnit::Metre,
        "in" => case_writer::units::LengthUnit::Inch,
        "ft" => case_writer::units::LengthUnit::Foot,
        other => {
            eprintln!(
                "Error: unknown length unit '{other}'. Use --length-unit mm, cm, m, in or ft."
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let state = match std::fs::read_to_string(setup)
        .map_err(|e| format!("it could not be read ({e})"))
        .and_then(|t| crate::setup_file::from_text(&t))
    {
        Ok(state) => state,
        Err(why) => {
            eprintln!(
                "Error: the setup file cannot be used: {why}. Export it again with Case Setup > \
                 Export setup."
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let study_dir = cs::next_study_folder(case, kind);
    let made = match cs::prepare(case, &state, Some(unit), kind, &study_dir) {
        Ok(made) => made,
        Err(why) => {
            eprintln!("Error: {why}.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let saved: SavedState = crate::state_file::StateFile::in_app_data()
        .and_then(|f| f.load())
        .unwrap_or_default();
    let installation = match resolve_installation(
        openfoam,
        &saved.openfoam,
        &wsl2_bridge::installation::WslProbe,
    ) {
        Ok(installation) => installation,
        Err(refusal) => {
            eprintln!("{}", refusal.message);
            return refusal.exit_code;
        }
    };
    eprintln!("{}: {} cases solving.", kind.title(), made.len());
    let timeout = std::time::Duration::from_secs(6 * 3600);
    if let Err(why) = cs::run(&made, &installation, parallel, timeout) {
        eprintln!("Error: {why}.");
        return EXIT_OPERATIONAL_FAILURE;
    }
    match cs::write_outputs(&study_dir, kind) {
        Ok((_, table)) => {
            print!("{table}");
            eprintln!(
                "Wrote {} and {} in the study folder.",
                cs::TABLE_FILE,
                cs::PLOT_FILE
            );
            EXIT_SUCCESS
        }
        Err(why) => {
            eprintln!("Error: {why}.");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-18: `orion symmetry-check` — see `Command::SymmetryCheck`.
pub fn symmetry_check(
    case: &std::path::Path,
    normal: &str,
    point: Option<&str>,
    tolerance: f64,
    patches: &[String],
    density: f64,
) -> i32 {
    use post_processing::symmetry_check::{check_case, SymmetryPlane};
    let invalid = |why: String| {
        eprintln!("Error: {why}.");
        EXIT_INVALID_INVOCATION
    };
    let normal = match parse_force_direction(normal) {
        Ok(n) => n,
        Err(why) => return invalid(why.replace("force direction", "normal")),
    };
    let point = match point {
        None => [0.0; 3],
        Some(text) => {
            let parts: Result<Vec<f64>, _> =
                text.split(',').map(|t| t.trim().parse::<f64>()).collect();
            match parts.ok().as_deref() {
                Some(&[x, y, z]) => [x, y, z],
                _ => {
                    return invalid(format!(
                        "the point '{text}' is not three numbers such as 0,0,0"
                    ))
                }
            }
        }
    };
    if !density.is_finite() || density <= 0.0 {
        return invalid("--density must be above 0 kg/m3".to_string());
    }
    let plane = match SymmetryPlane::new(point, normal) {
        Ok(p) => p,
        Err(why) => return invalid(why),
    };
    match check_case(case, patches, density, plane, tolerance) {
        Ok(check) => {
            print!("{}", check.report());
            if check.symmetric {
                EXIT_SUCCESS
            } else {
                EXIT_OPERATIONAL_FAILURE
            }
        }
        Err(why) => {
            eprintln!("Error: {why}.");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-18: `orion periodicity-check` — see `Command::PeriodicityCheck`.
pub fn periodicity_check(case: &std::path::Path, tolerance: f64, density: f64) -> i32 {
    if !density.is_finite() || density <= 0.0 {
        eprintln!("Error: --density must be above 0 kg/m3.");
        return EXIT_INVALID_INVOCATION;
    }
    if !tolerance.is_finite() || tolerance < 0.0 {
        eprintln!("Error: --tolerance must be a percentage of 0 or more.");
        return EXIT_INVALID_INVOCATION;
    }
    match post_processing::periodicity_check::check_case(case, density, tolerance) {
        Ok(check) => {
            print!("{}", check.report());
            if check.periodic {
                EXIT_SUCCESS
            } else {
                EXIT_OPERATIONAL_FAILURE
            }
        }
        Err(why) => {
            eprintln!("Error: {why}.");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-16: `orion run-container` — see `Command::RunContainer`.
pub fn run_container(case: &std::path::Path, image: &str, engine: &str) -> i32 {
    if let Some(problem) = run_control::container::image_problem(image) {
        eprintln!("Error: {problem}");
        return EXIT_INVALID_INVOCATION;
    }
    let result = run_control::container::run(engine, image, case, |step| {
        eprintln!("Running {} in the container...", step.name);
    });
    match result {
        Ok(done) => {
            for d in &done {
                println!("step {} {:.1}s", d.name, d.seconds);
            }
            EXIT_SUCCESS
        }
        Err(why) => {
            eprintln!("Error: {why}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-04: `orion record-actions` — see `Command::RecordActions`.
pub fn record_actions(project_dir: &std::path::Path, name: &str, out: &std::path::Path) -> i32 {
    if out.exists() {
        eprintln!("Error: the output file already exists. Choose a new --out file.");
        return EXIT_INVALID_INVOCATION;
    }
    let (script, objects) = match crate::action_script::record(project_dir, name) {
        Ok(r) => r,
        Err(why) => {
            eprintln!("Error: {why}.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    if let Err(why) = crate::action_script::save(&script, &objects, out) {
        eprintln!("Error: {why}.");
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!(
        "recorded {} action(s) of project {name}",
        script.actions.len()
    );
    EXIT_SUCCESS
}

/// INT-04: `orion replay-actions` — see `Command::ReplayActions`.
pub fn replay_actions(
    script: &std::path::Path,
    project_dir: &std::path::Path,
    name: &str,
    write_case: Option<&std::path::Path>,
) -> i32 {
    let loaded = match crate::action_script::load(script) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("Error: {why}. Record the session again with 'orion record-actions'.");
            return EXIT_INVALID_INVOCATION;
        }
    };
    if project_store::project_file::project_exists(project_dir, name) {
        eprintln!(
            "Error: a project named '{name}' already exists in that folder. Choose another name."
        );
        return EXIT_INVALID_INVOCATION;
    }
    let objects = crate::action_script::objects_folder(script);
    let replayed = match crate::action_script::replay(&loaded, &objects, project_dir, name) {
        Ok(r) => r,
        Err(why) => {
            eprintln!("Error: {why}.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    if let Some(case) = write_case {
        if let Err(why) = crate::action_script::write_case_files(&replayed.state, case) {
            eprintln!(
                "Error: Case Setup's files could not be written ({why}). The project '{name}' \
                 was made; fix the case folder and write the files from Case Setup."
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    println!(
        "replayed {} action(s) into project {name}",
        replayed.actions
    );
    EXIT_SUCCESS
}

/// INT-09: `orion export-mesh` — see `Command::ExportMesh`.
pub fn export_mesh(
    case: &std::path::Path,
    format: &str,
    out: &std::path::Path,
    results: Option<&str>,
) -> i32 {
    let vtk = format.eq_ignore_ascii_case("vtk");
    let cgns = format.eq_ignore_ascii_case("cgns");
    if !vtk && !cgns && !format.eq_ignore_ascii_case("gmsh") {
        eprintln!(
            "Error: '{format}' is not a format ORION writes itself. Use --format gmsh, vtk or \
             cgns, or run foamMeshToFluent in the case for Fluent."
        );
        return EXIT_INVALID_INVOCATION;
    }
    if out.exists() {
        eprintln!("Error: the output already exists. Choose a new --out path.");
        return EXIT_INVALID_INVOCATION;
    }
    if cgns {
        let fields = match results {
            None => None,
            Some(time) => {
                let time = if time.is_empty() {
                    latest_time_folder(case)
                } else {
                    Some(time.to_string())
                };
                let loaded = time.and_then(|t| {
                    post_processing::field_reader::read_result_fields(&case.join(t)).ok()
                });
                match loaded {
                    Some(f) => Some(f),
                    None => {
                        eprintln!(
                            "Error: the case has no readable results. Run the solver in it, or \
                             leave out --results."
                        );
                        return EXIT_OPERATIONAL_FAILURE;
                    }
                }
            }
        };
        return match meshing::cgns::export_cgns(case, fields.as_ref(), out) {
            Ok(summary) => {
                print_mesh_summary(&summary);
                EXIT_SUCCESS
            }
            Err(why) => {
                eprintln!("Error: {why}.");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    if vtk {
        return match meshing::vtk_exchange::export_vtk_folder(case, out) {
            Ok(summary) => {
                print_mesh_summary(&summary);
                EXIT_SUCCESS
            }
            Err(why) => {
                eprintln!("Error: {why}.");
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    let text = match meshing::mesh_formats::gmsh_text(case) {
        Ok(t) => t,
        Err(why) => {
            eprintln!("Error: {why}.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let summary = match meshing::mesh_formats::MeshSummary::of_case(case) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("Error: {why}.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    if let Err(e) = std::fs::write(out, text) {
        eprintln!(
            "Error: the file could not be written ({}). Choose a folder you can write to.",
            e.kind()
        );
        return EXIT_OPERATIONAL_FAILURE;
    }
    print_mesh_summary(&summary);
    EXIT_SUCCESS
}

fn print_mesh_summary(summary: &meshing::mesh_formats::MeshSummary) {
    println!("cells {}", summary.cells);
    for (name, faces) in &summary.patches {
        println!("patch {name} {faces}");
    }
}

/// PRJ-06: `orion import-case` — see `Command::ImportCase`.
pub fn import_case(case: &std::path::Path, into: &std::path::Path, name: Option<&str>) -> i32 {
    let name = match name {
        Some(name) => name.to_string(),
        None => crate::case_import::free_name(into, &crate::case_import::default_name(case)),
    };
    match crate::case_import::import_case(case, into, &name, Default::default()) {
        Ok(report) => {
            println!("project {}", report.project_name);
            for line in report.lines() {
                println!("{line}");
            }
            EXIT_SUCCESS
        }
        Err(problem) => {
            eprintln!("Error: {problem}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-09: `orion import-mesh` — see `Command::ImportMesh`.
pub fn import_mesh(case: &std::path::Path, format: &str, from: &std::path::Path) -> i32 {
    let cgns = format.eq_ignore_ascii_case("cgns");
    if !cgns && !format.eq_ignore_ascii_case("vtk") {
        eprintln!(
            "Error: '{format}' is not a format ORION imports itself. Use --format vtk or cgns, \
             or run gmshToFoam or fluentMeshToFoam for Gmsh or Fluent."
        );
        return EXIT_INVALID_INVOCATION;
    }
    if case.join("constant/polyMesh/points").exists() {
        eprintln!("Error: the case already has a mesh. Choose an empty case folder.");
        return EXIT_INVALID_INVOCATION;
    }
    let imported = if cgns {
        meshing::cgns::import_cgns(from, case)
    } else {
        meshing::vtk_exchange::import_vtk(from, case)
    };
    match imported {
        Ok(summary) => {
            print_mesh_summary(&summary);
            EXIT_SUCCESS
        }
        Err(why) => {
            eprintln!("Error: {why}.");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// RUN-06: `orion decomposition-preview` — see `Command::DecompositionPreview`.
pub fn decomposition_preview(
    case: &std::path::Path,
    cores: u32,
    method: &str,
    openfoam: Option<&str>,
) -> i32 {
    use case_writer::dict_writer::DecompositionMethod;
    let Some(method) = DecompositionMethod::from_keyword(&method.to_ascii_lowercase()) else {
        eprintln!("Error: unknown method '{method}'. Use --method scotch, simple or hierarchical.");
        return EXIT_INVALID_INVOCATION;
    };
    if cores < 2 {
        eprintln!("Error: --cores {cores} is too few. Give 2 or more processors.");
        return EXIT_INVALID_INVOCATION;
    }
    let saved: SavedState = crate::state_file::StateFile::in_app_data()
        .and_then(|f| f.load())
        .unwrap_or_default();
    let installation = match resolve_installation(
        openfoam,
        &saved.openfoam,
        &wsl2_bridge::installation::WslProbe,
    ) {
        Ok(installation) => installation,
        Err(refusal) => {
            eprintln!("{}", refusal.message);
            return refusal.exit_code;
        }
    };
    let mut bridge = wsl2_bridge::Wsl2Bridge::for_installation(&installation);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    match run_control::decomposition_preview::preview(
        &mut bridge,
        &installation.distribution,
        case,
        &std::env::temp_dir(),
        cores,
        method,
        &cancel,
    ) {
        Ok(p) => {
            for line in p.stats.report_lines() {
                println!("{line}");
            }
            if let Some(i) = p.independent_imbalance_percent {
                eprintln!("Independent count from cellDecomposition: {i:.4} %.");
            }
            if let Some(r) = p.reported_imbalance_percent {
                eprintln!("decomposePar reports: {r:.4} %.");
            }
            EXIT_SUCCESS
        }
        Err(why) => {
            eprintln!("Error: {why}.");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// MSH-20: `orion shock-check` — see `Command::ShockCheck`.
pub fn shock_check(case: &std::path::Path, mach: f64, nose_radius: f64, body: &str) -> i32 {
    use meshing::shock_zone::{check_case, standoff_distance, BluntBody};
    let body = match body.to_ascii_lowercase().as_str() {
        "cylinder" => BluntBody::Cylinder,
        "sphere" => BluntBody::Sphere,
        other => {
            eprintln!("Error: unknown body '{other}'. Use --body cylinder or --body sphere.");
            return EXIT_INVALID_INVOCATION;
        }
    };
    match check_case(case, body, mach, nose_radius) {
        Ok(zone) => {
            println!(
                "shock-check: {} standoff {:.5} m, recommended size {:.5} m; {} shock faces, \
                 {} shock cells, largest spacing across the shock {:.5} m",
                body.label(),
                standoff_distance(body, mach, nose_radius),
                zone.recommended,
                zone.faces,
                zone.cells.len(),
                zone.largest_spacing
            );
            match zone.warning() {
                Some(w) => println!("warning: {w}"),
                None if zone.faces == 0 => println!("no shock found in p"),
                None => println!("shock zone OK"),
            }
            EXIT_SUCCESS
        }
        Err(problem) => {
            eprintln!("Error: {problem}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-20: `orion check-references` — see `Command::CheckReferences`.
pub fn check_references(phase: Option<&str>) -> i32 {
    use numerical_trust::reference_definitions as defs;
    if let Some(p) = phase {
        if !defs::is_known_phase(p) {
            eprintln!(
                "Error: unknown phase '{p}'. Use --phase with one of {}.",
                defs::PHASES.join(", ")
            );
            return EXIT_INVALID_INVOCATION;
        }
    }
    let cases = match defs::embedded() {
        Ok(c) => c,
        Err(problem) => {
            eprintln!("Error: {problem}. Reinstall ORION or report this build.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let report = defs::check_phase(&cases, phase);
    for check in &report.cases {
        let Some(def) = cases.iter().find(|c| c.id == check.id) else {
            continue;
        };
        println!(
            "{}\t{}/5\t{}\t{}\t{} {}",
            def.id,
            check.filled(),
            def.open_data_source,
            def.quantity,
            def.tolerance.map(|t| t.to_string()).unwrap_or_default(),
            def.tolerance_unit
        );
        if !check.missing.is_empty() {
            eprintln!(
                "Error: reference case '{}' has no {}. Fill it in docs/verification/reference-cases.toml.",
                check.id,
                check.missing.join(", ")
            );
        }
    }
    println!(
        "check-references: {} cases, {:.0} percent of fields filled",
        report.cases.len(),
        report.percent_filled()
    );
    if report.is_complete() {
        EXIT_SUCCESS
    } else {
        EXIT_OPERATIONAL_FAILURE
    }
}

/// PHY-08 / PHY-06: the inputs of `orion forward-step-case`.
#[derive(clap::Args, Debug, Clone)]
pub struct ForwardStepArgs {
    /// The case folder to write into.
    pub case: std::path::PathBuf,
    /// Freestream Mach number.
    #[arg(long, default_value_t = 3.0)]
    pub mach: f64,
    /// Freestream static pressure, Pa.
    #[arg(long, value_name = "PA", default_value_t = 100000.0)]
    pub pressure: f64,
    /// Freestream static temperature, K.
    #[arg(long, value_name = "K", default_value_t = 300.0)]
    pub temperature: f64,
    /// Step height, m (the channel is 15 step heights long, 5 high).
    #[arg(long, value_name = "M", default_value_t = 0.2)]
    pub step_height: f64,
    /// Cells across one step height (4 to 200).
    #[arg(long, value_name = "N", default_value_t = 16)]
    pub cells_per_step: usize,
    /// Flux scheme: kurganov or tadmor.
    #[arg(long, default_value = "kurganov")]
    pub flux: String,
    /// Shock-capturing limiter: van-leer, van-albada or minmod.
    #[arg(long, default_value = "van-leer")]
    pub limiter: String,
    /// A gas preset (the models of `orion gas-properties`): air-sutherland,
    /// air-sutherland-fitted or air-constant. Without it the gas is built from --mol-weight,
    /// --cp, --mu, --sutherland-as, --sutherland-ts and --prandtl.
    #[arg(long, value_name = "MODEL")]
    pub gas: Option<String>,
    /// Molar mass, kg/kmol (air 28.96586).
    #[arg(long, value_name = "KG_KMOL", default_value_t = 28.965_86)]
    pub mol_weight: f64,
    /// Specific heat at constant pressure, J/(kg K) (air 1005).
    #[arg(long, value_name = "J_KG_K", default_value_t = 1005.0)]
    pub cp: f64,
    /// A constant dynamic viscosity, Pa s (0 for an inviscid gas). Without it the gas follows
    /// Sutherland's law with --sutherland-as and --sutherland-ts.
    #[arg(long, value_name = "PA_S")]
    pub mu: Option<f64>,
    /// Sutherland's coefficient As (air 1.458e-6).
    #[arg(long, default_value_t = 1.458e-6)]
    pub sutherland_as: f64,
    /// Sutherland's temperature Ts, K (air 110.4).
    #[arg(long, value_name = "K", default_value_t = 110.4)]
    pub sutherland_ts: f64,
    /// Prandtl number of a constant viscosity (--mu). Sutherland's law takes the
    /// conductivity from OpenFOAM's Eucken relation instead.
    #[arg(long, default_value_t = 0.72)]
    pub prandtl: f64,
    /// Outlet: auto (supersonic for Mach 1 and above, non-reflecting below), supersonic,
    /// non-reflecting (waveTransmissive on p, U and T towards the freestream over one channel
    /// length) or fixed-pressure (the freestream pressure; reflects acoustic waves).
    #[arg(long, default_value = "auto")]
    pub outlet: String,
    /// End time, s (default: two flow-through times).
    #[arg(long, value_name = "S")]
    pub end_time: Option<f64>,
    /// Courant limit of the adjustable time step.
    #[arg(long, default_value_t = 0.2)]
    pub max_co: f64,
    /// A fixed time step, s, instead of the adjustable one.
    #[arg(long, value_name = "S")]
    pub delta_t: Option<f64>,
    /// Write interval, s (default: a tenth of the end time).
    #[arg(long, value_name = "S")]
    pub write_interval: Option<f64>,
    /// Time scheme: euler or backward.
    #[arg(long, default_value = "euler")]
    pub time_scheme: String,
}

/// The case `ForwardStepArgs` describe, or the message for an unknown name.
pub fn forward_step_spec(
    args: &ForwardStepArgs,
) -> Result<case_writer::compressible::ForwardStepSpec, String> {
    use case_writer::compressible::*;
    let flux = match args.flux.to_ascii_lowercase().as_str() {
        "kurganov" => FluxScheme::Kurganov,
        "tadmor" => FluxScheme::Tadmor,
        other => {
            return Err(format!(
                "Error: unknown flux scheme '{other}'. Use --flux kurganov or --flux tadmor."
            ))
        }
    };
    let limiter = match args.limiter.to_ascii_lowercase().as_str() {
        "van-leer" | "vanleer" => Limiter::VanLeer,
        "van-albada" | "vanalbada" => Limiter::VanAlbada,
        "minmod" => Limiter::Minmod,
        other => {
            return Err(format!(
                "Error: unknown limiter '{other}'. Use --limiter van-leer, van-albada or minmod."
            ))
        }
    };
    let scheme = match args.time_scheme.to_ascii_lowercase().as_str() {
        "euler" => TimeScheme::Euler,
        "backward" => TimeScheme::Backward,
        other => {
            return Err(format!(
                "Error: unknown time scheme '{other}'. Use --time-scheme euler or backward."
            ))
        }
    };
    let gas = match args.gas.as_deref() {
        Some("air-sutherland") => GasModel::air_sutherland(),
        Some("air-sutherland-fitted") => GasModel::air_sutherland_fitted(),
        Some("air-constant") => GasModel::air_constant(),
        Some(other) => {
            return Err(format!(
                "Error: unknown gas model '{other}'. Use air-sutherland, air-sutherland-fitted \
                 or air-constant (rhoCentralFoam cannot use the polynomial model)."
            ))
        }
        None => GasModel::perfect_gas(
            "user gas",
            args.mol_weight,
            args.cp,
            match args.mu {
                Some(mu_pa_s) => TransportLaw::Constant {
                    mu_pa_s,
                    prandtl: args.prandtl,
                },
                None => TransportLaw::Sutherland {
                    a_s: args.sutherland_as,
                    t_s_k: args.sutherland_ts,
                },
            },
        ),
    };
    let mut spec = ForwardStepSpec {
        step_height_m: args.step_height,
        cells_per_step_height: args.cells_per_step,
        mach: args.mach,
        pressure_pa: args.pressure,
        temperature_k: args.temperature,
        gas,
        outlet: OutletKind::Supersonic,
        flux,
        limiter,
        time: TimeControls {
            end_time_s: 0.0,
            adjustable: args.delta_t.is_none(),
            max_courant: args.max_co,
            delta_t_s: args.delta_t.unwrap_or(0.0),
            write_interval_s: 0.0,
            scheme,
        },
    };
    spec.time.end_time_s = args.end_time.unwrap_or_else(|| spec.default_end_time_s());
    spec.time.write_interval_s = args.write_interval.unwrap_or(spec.time.end_time_s / 10.0);
    spec.outlet = match args.outlet.to_ascii_lowercase().as_str() {
        "auto" if spec.mach >= 1.0 => OutletKind::Supersonic,
        "auto" | "non-reflecting" => spec.non_reflecting_outlet(),
        "supersonic" => OutletKind::Supersonic,
        "fixed-pressure" => OutletKind::FixedPressure {
            pressure_pa: spec.pressure_pa,
        },
        other => {
            return Err(format!(
                "Error: unknown outlet '{other}'. Use --outlet auto, supersonic, non-reflecting \
                 or fixed-pressure."
            ))
        }
    };
    Ok(spec)
}

/// PHY-08 / PHY-06: `orion forward-step-case` — see `Command::ForwardStepCase`.
pub fn forward_step_case(args: &ForwardStepArgs) -> i32 {
    let spec = match forward_step_spec(args) {
        Ok(spec) => spec,
        Err(message) => {
            eprintln!("{message}");
            return EXIT_INVALID_INVOCATION;
        }
    };
    match case_writer::compressible::write_forward_step_case(&args.case, &spec) {
        Ok(s) => {
            println!(
                "forward-step-case: U {:.2} m/s, rho {:.4} kg/m3, gamma {:.4}; {} cells, first time step {:.3e} s, run to {:.4e} s",
                s.velocity_m_s, s.density_kg_m3, s.gamma, s.cells, s.first_time_step_s, s.end_time_s
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("Error: {p}");
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

fn write_text(path: &std::path::Path, text: &str) -> Result<(), i32> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    project_store::atomic_write::atomic_write(path, text.as_bytes()).map_err(|e| {
        eprintln!("Error: could not write {name} ({e}). Choose a folder you can write to.");
        EXIT_OPERATIONAL_FAILURE
    })
}

/// NUM-11: `orion lhs-design` — see `Command::LhsDesign`.
pub fn lhs_design(vars: &[String], samples: usize, seed: u64, out: &std::path::Path) -> i32 {
    let variables: Result<Vec<_>, String> = vars
        .iter()
        .map(|v| crate::study_design::parse_variable(v))
        .collect();
    let csv = variables.and_then(|v| crate::study_design::design_csv(&v, samples, seed));
    match csv {
        Ok(csv) => match write_text(out, &csv) {
            Ok(()) => {
                println!(
                    "wrote a Latin hypercube design of {samples} samples over {} parameter{} (seed {seed})",
                    vars.len(),
                    if vars.len() == 1 { "" } else { "s" }
                );
                EXIT_SUCCESS
            }
            Err(code) => code,
        },
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-11: `orion propagate-uncertainty` — see `Command::PropagateUncertainty`.
pub fn propagate_uncertainty(study: &std::path::Path, coefficient: &str) -> i32 {
    let text = crate::study_results::read_study(study)
        .and_then(|r| crate::study_design::propagation_text(&r, coefficient));
    match text {
        Ok(t) => {
            println!("{t}");
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-12: `orion optimize` — see `Command::Optimize`.
#[allow(clippy::too_many_arguments)]
pub fn optimize(
    vars: &[String],
    evaluator: &str,
    evaluator_args: &[String],
    evals: usize,
    tolerance: f64,
    tool: Option<&str>,
    tool_args: &[String],
    out: Option<&std::path::Path>,
) -> i32 {
    let request = crate::study_design::SearchRequest {
        vars,
        evaluator,
        evaluator_args,
        evals,
        tolerance,
        tool,
        tool_args,
    };
    let never = std::sync::atomic::AtomicBool::new(false);
    let found = crate::study_design::search(&request, &never, &mut |count, result| match result {
        Ok(v) => eprintln!("evaluation {count} of {evals}: objective {v}"),
        Err(e) => eprintln!("evaluation {count} of {evals} failed: {e}"),
    });
    match found {
        Ok(f) => {
            let csv = f.csv();
            print!("{csv}");
            if let Some(path) = out {
                if let Err(code) = write_text(path, &csv) {
                    return code;
                }
            }
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-14: `orion surrogate` — see `Command::Surrogate`.
pub fn surrogate(
    study: &std::path::Path,
    coefficient: &str,
    params: &[String],
    at: Option<&str>,
    table: Option<&std::path::Path>,
) -> i32 {
    let run = || -> Result<(String, String), String> {
        let results = crate::study_results::read_study(study)?;
        let s = crate::study_design::fit_surrogate(&results, coefficient, params)?;
        let at = at.map(crate::study_design::parse_point).transpose()?;
        let text = crate::study_design::surrogate_text(&s, coefficient, at.as_ref())?;
        Ok((text, s.table_csv()))
    };
    match run() {
        Ok((text, csv)) => {
            if let Some(path) = table {
                if let Err(code) = write_text(path, &csv) {
                    return code;
                }
            }
            println!("{text}");
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// PRJ-10: `orion note` — see `Command::Note`.
pub fn note(
    dir: &std::path::Path,
    name: &str,
    on: &str,
    text: Option<&str>,
    add_tags: &[String],
    remove_tags: &[String],
) -> i32 {
    use project_store::annotations::{Annotations, Target};
    let run = || -> Result<String, String> {
        if !project_store::project_file::project_exists(dir, name) {
            return Err(format!(
                "There is no project '{name}' in that folder. Check the name, or run 'orion \
                 search' on the folder to list its projects."
            ));
        }
        let target = match on.split_once(':') {
            None if on == "project" => Target::Project,
            Some(("case", id)) if !id.is_empty() => Target::Case(id.to_string()),
            Some(("run", id)) if !id.is_empty() => Target::Run(id.to_string()),
            _ => {
                return Err(format!(
                    "'{on}' is not something a note can be on. Use project, case:<folder> (for \
                     example case:case-004) or run:<id>."
                ))
            }
        };
        let mut notes = Annotations::load(dir, name)
            .map_err(|e| format!("The project's notes could not be read ({e}). Check the file."))?;
        let changing = text.is_some() || !add_tags.is_empty() || !remove_tags.is_empty();
        if let Some(t) = text {
            notes.set_text(&target, t)?;
        }
        for tag in add_tags {
            notes.add_tag(&target, tag)?;
        }
        for tag in remove_tags {
            if !notes.remove_tag(&target, tag) {
                return Err(format!(
                    "'{on}' has no tag '{tag}'. Check the spelling, or show its tags without \
                     --remove-tag."
                ));
            }
        }
        if changing {
            notes.save(dir, name).map_err(|e| {
                format!("The notes could not be written ({e}). Choose a folder you can write to.")
            })?;
        }
        let note = notes.note(&target);
        Ok(format!(
            "{on}: tags [{}]; note: {}",
            note.tags.join(", "),
            if note.text.is_empty() {
                "(none)"
            } else {
                &note.text
            }
        ))
    };
    match run() {
        Ok(line) => {
            println!("{line}");
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// PRJ-11: `orion search` — see `Command::Search`.
pub fn search(
    dir: &std::path::Path,
    text: &str,
    tags: &[String],
    solver: Option<&str>,
    since: Option<&str>,
    until: Option<&str>,
    kind: Option<&str>,
) -> i32 {
    for date in [since, until].into_iter().flatten() {
        if let Some(problem) = crate::project_search::date_problem(date) {
            eprintln!("Error: {problem}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    if !dir.is_dir() {
        eprintln!("Error: the folder to search could not be read. Check that it exists.");
        return EXIT_OPERATIONAL_FAILURE;
    }
    let items = crate::project_search::index(dir);
    let query = crate::project_search::Query {
        text: text.to_string(),
        tags: tags.to_vec(),
        solver: solver.map(str::to_string),
        since: since.map(str::to_string),
        until: until.map(str::to_string),
        kind: kind.and_then(crate::project_search::Kind::parse),
    };
    print!(
        "{}",
        crate::project_search::results_text(&crate::project_search::search(&items, &query))
    );
    EXIT_SUCCESS
}

/// INT-15: prints a `cluster_cli` result: the text on stdout and exit 0, or the problem on
/// stderr and exit 2 (an invalid value) or 1 (the work failed).
pub fn print_cluster_result(result: Result<String, crate::cluster_cli::Failure>) -> i32 {
    match result {
        Ok(text) => {
            println!("{text}");
            EXIT_SUCCESS
        }
        Err((invalid, e)) => {
            eprintln!("Error: {e}");
            if invalid {
                EXIT_INVALID_INVOCATION
            } else {
                EXIT_OPERATIONAL_FAILURE
            }
        }
    }
}

/// MIL-08: `orion study-derivatives` — see `Command::StudyDerivatives`.
#[allow(clippy::too_many_arguments)]
pub fn study_derivatives(
    study: &std::path::Path,
    out: &std::path::Path,
    sweep: &str,
    alpha_param: &str,
    beta_param: &str,
    alpha0: f64,
    beta0: f64,
    axes: &[String],
) -> i32 {
    use post_processing::axis_systems::AxisSystem;
    let results = match crate::study_results::read_study(study) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Error: {e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let request = crate::stability_derivatives::DerivativeRequest {
        sweep: sweep.to_string(),
        alpha_param: alpha_param.to_string(),
        beta_param: beta_param.to_string(),
        alpha0_deg: alpha0,
        beta0_deg: beta0,
        axes: axes
            .iter()
            .map(|a| match a.as_str() {
                "body" => AxisSystem::Body,
                "wind" => AxisSystem::Wind,
                _ => AxisSystem::Stability,
            })
            .collect(),
    };
    let groups = match crate::stability_derivatives::derivatives(&results, &request) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("Error: {e}. Nothing was exported.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let references = results.cases.iter().find_map(|c| {
        run_control::polar::read_references(&study.join(&c.folder))
            .ok()
            .map(|r| (r.a_ref_m2, r.l_ref_m, r.cof_r_m))
    });
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = crate::stability_derivatives::csv(&groups, &request, references);
    if let Err(e) = project_store::atomic_write::atomic_write(out, text.as_bytes()) {
        eprintln!("Error: could not write {name} ({e}). Choose a folder you can write to.");
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!("study-derivatives: wrote {name}");
    EXIT_SUCCESS
}

/// ADV-27 / MIL-11: the options both `export-loads` and `export-alder` take.
#[derive(clap::Args, Debug, Clone)]
pub struct LoadArgs {
    /// Wall patches to export (comma separated); every wall patch when omitted.
    #[arg(long, value_name = "A,B", value_delimiter = ',')]
    pub patches: Vec<String>,
    /// The axis the sections are cut along: the span axis (y) or a body axis (x or z).
    #[arg(long, value_name = "AXIS", default_value = "y", value_parser = ["x", "y", "z"])]
    pub axis: String,
    /// The number of equal strips between the patches' smallest and largest coordinate.
    #[arg(long, value_name = "N", default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=10000))]
    pub sections: u32,
    /// The load-case label written into the headers; the case folder's name when omitted.
    #[arg(long, value_name = "NAME")]
    pub label: Option<String>,
}

impl LoadArgs {
    pub fn options(&self, surface: Option<String>) -> run_control::case_loads::LoadOptions {
        run_control::case_loads::LoadOptions {
            patches: self.patches.clone(),
            axis: run_control::case_loads::axis_index(&self.axis).unwrap_or(1),
            sections: self.sections as usize,
            label: self.label.clone(),
            surface,
        }
    }
}

fn make_parent_dir(out: &std::path::Path) -> Result<(), String> {
    match out.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(dir) => std::fs::create_dir_all(dir).map_err(|e| {
            format!("Error: could not create the output folder ({e}). Choose a writable folder.")
        }),
        None => Ok(()),
    }
}

/// The probe signal `field`/`probe`/`component` of `case`: (times, values), or the exit code
/// after its error was printed.
fn probe_signal(
    case: &std::path::Path,
    field: &str,
    probe: usize,
    component: Option<&str>,
) -> Result<(Vec<f64>, Vec<f64>), i32> {
    use post_processing::probes;
    let sets = probes::probe_sets(case, field);
    let Some(set) = sets
        .iter()
        .find(|s| s.file_name().is_some_and(|n| n == "probes"))
        .or(sets.first())
    else {
        eprintln!(
            "Error: the case has no probes output for {field}. Turn on probes in Case Setup and run the case. Nothing was written."
        );
        return Err(EXIT_OPERATIONAL_FAILURE);
    };
    let history = probes::read_probe_set(set, field).map_err(|e| {
        eprintln!("Error: {e}. Nothing was written.");
        EXIT_OPERATIONAL_FAILURE
    })?;
    let component = match component {
        Some("x") => Some(0),
        Some("y") => Some(1),
        Some("z") => Some(2),
        _ => None,
    };
    let Some(values) = history.signal(probe, component) else {
        eprintln!(
            "Error: the probes output has {} probes, so there is no probe {probe}. Choose --probe 0 to {}.",
            history.probes.len(),
            history.probes.len().saturating_sub(1)
        );
        return Err(EXIT_INVALID_INVOCATION);
    };
    Ok((history.times, values))
}

/// PST-11: `orion compare` — see `Command::Compare`.
pub fn compare(
    first: &std::path::Path,
    second: &std::path::Path,
    out: Option<&std::path::Path>,
) -> i32 {
    use post_processing::{case_loader, run_compare, vtk_export::ExportMesh};
    use std::sync::atomic::AtomicBool;
    let name = |p: &std::path::Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "case".into())
    };
    let fail = |e: String| {
        eprintln!("Error: {e}. Nothing was written.");
        EXIT_OPERATIONAL_FAILURE
    };
    let mut loaded = Vec::new();
    for case in [first, second] {
        let fields = match case_loader::load_case(case, &AtomicBool::new(false)) {
            Ok(l) => l.fields,
            Err(e) => {
                return fail(format!(
                    "the results of '{}' could not be loaded ({e:?}). Run the case first",
                    name(case)
                ))
            }
        };
        let mesh = match ExportMesh::load(case) {
            Ok(m) => m,
            Err(e) => {
                return fail(format!(
                    "the mesh of '{}' could not be read: {e}",
                    name(case)
                ))
            }
        };
        loaded.push((mesh, fields));
    }
    let (mesh, fields_b) = loaded.pop().expect("two runs");
    let (mesh_a, fields_a) = loaded.pop().expect("two runs");
    if let Err(e) = run_compare::same_mesh(&mesh_a, &mesh) {
        return fail(e);
    }
    let comparison = match run_compare::compare_fields(&fields_a, &fields_b, mesh.cell_count()) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if let Some(out) = out {
        let text =
            match post_processing::vtk_export::vtu_text(&mesh, &comparison.as_result_fields()) {
                Ok(t) => t,
                Err(e) => return fail(e),
            };
        if let Err(e) = make_parent_dir(out) {
            eprintln!("{e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
        if let Err(e) = project_store::atomic_write::atomic_write(out, text.as_bytes()) {
            eprintln!(
                "Error: could not write {} ({e}). Choose a writable folder.",
                name(out)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    for d in &comparison.fields {
        println!("{} max_abs {:e} rms {:e}", d.name, d.max_abs, d.rms);
    }
    for (which, names) in [
        ("first", &comparison.only_in_first),
        ("second", &comparison.only_in_second),
    ] {
        if !names.is_empty() {
            eprintln!(
                "Note: only the {which} run wrote {}; not compared.",
                names.join(", ")
            );
        }
    }
    tracing::info!(
        "compare: {} fields over {} cells",
        comparison.fields.len(),
        comparison.cell_count
    );
    EXIT_SUCCESS
}

/// MSH-02: `orion o-grid` — see `Command::OGrid`.
pub fn o_grid(case: &std::path::Path, grid: &meshing::block_mesh::OGrid, overwrite: bool) -> i32 {
    write_block_mesh(
        case,
        meshing::block_mesh::o_grid_cylinder(grid),
        overwrite,
        "o-grid",
    )
}

/// MSH-06: `orion airfoil-grid` — see `Command::AirfoilGrid`.
pub fn airfoil_grid(
    case: &std::path::Path,
    grid: &meshing::block_mesh::AirfoilOGrid,
    xz_plane: bool,
    overwrite: bool,
) -> i32 {
    write_block_mesh(
        case,
        meshing::block_mesh::o_grid_airfoil(grid).map(|m| {
            if xz_plane {
                m.turned_into_xz_plane()
            } else {
                m
            }
        }),
        overwrite,
        "airfoil-grid",
    )
}

/// MSH-07: `orion wedge-pipe` — see `Command::WedgePipe`.
pub fn wedge_pipe(
    case: &std::path::Path,
    pipe: &meshing::block_mesh::WedgePipe,
    overwrite: bool,
) -> i32 {
    write_block_mesh(
        case,
        meshing::block_mesh::wedge_pipe(pipe),
        overwrite,
        "wedge-pipe",
    )
}

/// Writes CASE/system/blockMeshDict (refusing to replace one without `overwrite`) and prints
/// the blocks and cells.
fn write_block_mesh(
    case: &std::path::Path,
    mesh: Result<meshing::block_mesh::BlockMesh, String>,
    overwrite: bool,
    what: &str,
) -> i32 {
    let mesh = match mesh {
        Ok(m) => m,
        Err(why) => {
            eprintln!("Error: {why}");
            return 1;
        }
    };
    let dict = case.join("system").join("blockMeshDict");
    if dict.exists() && !overwrite {
        eprintln!(
            "Error: the case already has system/blockMeshDict. Give --overwrite to replace it, or choose another case folder."
        );
        return 1;
    }
    if let Err(e) = std::fs::create_dir_all(case.join("system"))
        .and_then(|()| std::fs::write(&dict, mesh.dict_text()))
    {
        eprintln!(
            "Error: could not write system/blockMeshDict ({}). Check that the case folder is writable.",
            e.kind()
        );
        return 1;
    }
    let cells: u64 = mesh
        .blocks
        .iter()
        .map(|b| b.cells.iter().map(|&c| u64::from(c)).product::<u64>())
        .sum();
    println!("system/blockMeshDict");
    println!("blocks {} cells {cells}", mesh.blocks.len());
    tracing::info!("{what}: {} blocks, {cells} cells", mesh.blocks.len());
    0
}

/// What `orion average` reads.
pub struct AverageArgs<'a> {
    pub from: Option<f64>,
    pub field: Option<&'a str>,
    pub probe: usize,
    pub component: Option<&'a str>,
}

/// PST-09: `orion average` — see `Command::Average`.
pub fn average(case: &std::path::Path, args: &AverageArgs) -> i32 {
    use run_control::averaging_start::{suggest, AveragingStart};
    use run_control::time_average::time_average;
    let signals: Vec<(String, Vec<f64>, Vec<f64>)> = match args.field {
        Some(field) => match probe_signal(case, field, args.probe, args.component) {
            Ok((t, v)) => vec![(format!("{field}[{}]", args.probe), t, v)],
            Err(code) => return code,
        },
        None => {
            let samples = run_control::force_coeffs::find_force_coeffs_file(case)
                .and_then(|f| run_control::force_coeffs::read_force_coeffs_samples(&f))
                .unwrap_or_default();
            if samples.is_empty() {
                eprintln!(
                    "Error: the case has no forceCoeffs output. Turn on force coefficients in Case Setup and run the case, or give --field to average a probe."
                );
                return EXIT_OPERATIONAL_FAILURE;
            }
            let t: Vec<f64> = samples.iter().map(|s| s.time).collect();
            vec![
                (
                    "CD".into(),
                    t.clone(),
                    samples.iter().map(|s| s.cd).collect(),
                ),
                (
                    "CL".into(),
                    t.clone(),
                    samples.iter().map(|s| s.cl).collect(),
                ),
                ("Cm".into(), t, samples.iter().map(|s| s.cm).collect()),
            ]
        }
    };
    let from = match args.from {
        Some(from) => from,
        None => match suggest(&signals[0].1, &signals[0].2) {
            AveragingStart::Settled {
                suggested_start, ..
            } => suggested_start,
            AveragingStart::NotSettled(why) => {
                eprintln!(
                    "Error: no averaging start can be suggested ({why}). Give --from with the time to average from."
                );
                return EXIT_OPERATIONAL_FAILURE;
            }
        },
    };
    let mut lines = Vec::new();
    for (name, times, values) in &signals {
        match time_average(times, values, from) {
            Ok(a) => {
                if lines.is_empty() {
                    lines.push(format!("from {:e}", a.start));
                }
                lines.push(format!("{name} mean {:e} rms {:e}", a.mean, a.rms));
            }
            Err(e) => {
                eprintln!("Error: {name}: {e}.");
                return EXIT_OPERATIONAL_FAILURE;
            }
        }
    }
    for line in &lines {
        println!("{line}");
    }
    tracing::info!("average: {} signals from {from:e} s", signals.len());
    EXIT_SUCCESS
}

/// What `orion spectrum` reads.
pub struct SpectrumArgs<'a> {
    pub field: &'a str,
    pub probe: usize,
    pub component: Option<&'a str>,
    pub from: Option<f64>,
}

/// PST-10: `orion spectrum` — see `Command::Spectrum`.
pub fn spectrum(case: &std::path::Path, out: &std::path::Path, args: &SpectrumArgs) -> i32 {
    use post_processing::spectrum;
    let fail = |e: String| {
        eprintln!("Error: {e}. Nothing was written.");
        EXIT_OPERATIONAL_FAILURE
    };
    let (times, values) = match probe_signal(case, args.field, args.probe, args.component) {
        Ok(signal) => signal,
        Err(code) => return code,
    };
    let from = args.from.unwrap_or(f64::NEG_INFINITY);
    let (times, values): (Vec<f64>, Vec<f64>) = times
        .iter()
        .zip(values)
        .filter(|(t, _)| **t >= from)
        .map(|(t, v)| (*t, v))
        .unzip();
    let s = match spectrum::amplitude_spectrum(&times, &values) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    if let Err(e) = make_parent_dir(out) {
        eprintln!("{e}");
        return EXIT_OPERATIONAL_FAILURE;
    }
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Err(e) = project_store::atomic_write::atomic_write(out, s.to_csv().as_bytes()) {
        eprintln!("Error: could not write {name} ({e}). Choose a writable folder.");
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!("{name}");
    println!("peak_hz {:e}", s.peak_hz);
    println!("peak_amplitude {:e}", s.peak_amplitude);
    tracing::info!(
        "spectrum: {} samples, peak {:.6e} Hz",
        times.len(),
        s.peak_hz
    );
    EXIT_SUCCESS
}

/// ADV-27 / MIL-11: `orion export-loads` — see `Command::ExportLoads`.
pub fn export_loads(case: &std::path::Path, out: &std::path::Path, args: &LoadArgs) -> i32 {
    let loads = match run_control::case_loads::case_loads(case, &args.options(None)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Error: {e}. Nothing was exported.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let stamp = match cli_export_stamp(case) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let stem = out
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned()) // path-ok: the file stem only
        .unwrap_or_else(|| "loads".into());
    let sections_out = out.with_file_name(format!("{stem}-sections.csv"));
    if sections_out == out {
        eprintln!("Error: OUT must not be named like its sections file. Choose another --out.");
        return EXIT_INVALID_INVOCATION;
    }
    if let Err(e) = make_parent_dir(out) {
        eprintln!("{e}");
        return EXIT_OPERATIONAL_FAILURE;
    }
    let name_of = |p: &std::path::Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    for (path, text) in [
        (out, stamp.csv(&loads.face_csv())),
        (sections_out.as_path(), stamp.csv(&loads.section_csv())),
    ] {
        if let Err(e) = project_store::atomic_write::atomic_write(path, text.as_bytes()) {
            eprintln!(
                "Error: could not write {} ({e}). Choose a writable folder.",
                name_of(path)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    println!("{}", name_of(out));
    println!("{}", name_of(&sections_out));
    tracing::info!(
        "export-loads: wrote {} and {}",
        name_of(out),
        name_of(&sections_out)
    );
    EXIT_SUCCESS
}

/// ORN-C-008: `orion export-alder` — see `Command::ExportAlder`.
pub fn export_alder(
    case: &std::path::Path,
    out: &std::path::Path,
    args: &LoadArgs,
    surface: Option<String>,
) -> i32 {
    let producer = run_control::alder_export::Producer {
        orion_version: env!("CARGO_PKG_VERSION"),
    };
    let text = match run_control::alder_export::alder_exchange_toml(
        case,
        &producer,
        &args.options(surface),
    ) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("Error: {e}. Nothing was exported.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let text = match cli_export_stamp(case) {
        Ok(stamp) => stamp.csv(&text),
        Err(e) => {
            eprintln!("{e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!("Error: could not create the output folder ({e}). Choose a writable folder.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    if let Err(e) = project_store::atomic_write::atomic_write(out, text.as_bytes()) {
        eprintln!("Error: could not write {name} ({e}). Choose a writable folder.");
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!("{name}");
    tracing::info!("export-alder: wrote {name}");
    EXIT_SUCCESS
}

/// ORN-C-005: `orion export-polar` — see `Command::ExportPolar`.
pub fn export_polar(cases: &[std::path::PathBuf], out: &std::path::Path) -> i32 {
    use run_control::polar;
    let dirs = polar_case_dirs(cases);
    let mut points = Vec::with_capacity(dirs.len());
    let mut markings = Vec::with_capacity(dirs.len());
    let mut failed = false;
    for dir in &dirs {
        match project_store::marking::HandlingMarking::for_case_dir(dir) {
            Ok(m) => markings.push(m),
            Err(e) => {
                eprintln!("{}", marking_unreadable(&e));
                return EXIT_OPERATIONAL_FAILURE;
            }
        }
        match polar::read_case_point(dir) {
            Ok(p) => points.push(p),
            Err(e) => {
                let name = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                eprintln!("Error: case '{name}': {e}");
                failed = true;
            }
        }
    }
    if failed {
        eprintln!("No polar files were written. Fix or leave out the cases above and run again.");
        return EXIT_OPERATIONAL_FAILURE;
    }
    // MIL-07: one marking for the polar files, from every case's project.
    let marking = match project_store::marking::HandlingMarking::combine(&markings) {
        Ok(m) => m,
        Err(problem) => {
            eprintln!("Error: {problem}. No polar files were written.");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let polar = polar::build_polar(points);
    let created = rfc3339(std::time::SystemTime::now());
    // MIL-03: the WSL2 distribution is the one chosen in Settings > OpenFOAM, when saved.
    let saved: Option<SavedState> =
        crate::state_file::StateFile::in_app_data().and_then(|f| f.load());
    let distribution = saved.and_then(|s| s.openfoam.chosen.map(|i| i.distribution));
    let producer = polar::Producer {
        orion_version: env!("CARGO_PKG_VERSION"),
        build_id: crate::BUILD_ID,
        wsl_distribution: distribution.as_deref(),
        created_utc: &created,
    };
    let mut files = vec![
        ("polar.csv", polar::polar_csv(&polar, &producer)),
        ("polar.json", polar::polar_json(&polar, &producer)),
    ];
    if let Some(text) = polar::aero_cfd_toml(&polar, &producer) {
        files.push(("aero_cfd.toml", text));
    } else if let Some(fit) = polar.fit.filter(|f| !polar::avides_accepts(f)) {
        eprintln!(
            "Warning: the fitted polar (cd0 {:.5}, k1 {:.5}) is outside what AVIDES accepts \
             (0 < cd0 < 1, 0 < k1 < 2); aero_cfd.toml was not written. Check the cases' \
             reference area and the angles of attack.",
            fit.cd0, fit.k1
        );
    }
    for w in &polar.warnings {
        eprintln!("Warning: {w}");
    }
    let files: Vec<(&str, String)> = files
        .into_iter()
        .map(|(name, text)| (name, mark_polar_file(name, &text, &marking)))
        .collect();
    if let Err(e) = std::fs::create_dir_all(out) {
        eprintln!("Error: could not create the output folder ({e}). Choose a writable folder.");
        return EXIT_OPERATIONAL_FAILURE;
    }
    for (name, text) in &files {
        if let Err(e) = project_store::atomic_write::atomic_write(&out.join(name), text.as_bytes())
        {
            eprintln!("Error: could not write {name} ({e}). Choose a writable folder.");
            return EXIT_OPERATIONAL_FAILURE;
        }
        println!("{name}");
    }
    tracing::info!(
        "export-polar: {} cases, fit {}",
        polar.points.len(),
        if polar.fit.is_some() { "yes" } else { "no" }
    );
    EXIT_SUCCESS
}

/// MIL-07: a polar file with the marking — `# ` lines in CSV and TOML, a `"marking"` list of
/// lines in JSON. Unchanged with no marking.
pub fn mark_polar_file(
    name: &str,
    text: &str,
    marking: &project_store::marking::HandlingMarking,
) -> String {
    if marking.is_empty() {
        return text.to_string();
    }
    if name.ends_with(".json") {
        if let Ok(serde_json::Value::Object(mut map)) = serde_json::from_str(text) {
            map.insert("marking".to_string(), serde_json::json!(marking.lines()));
            let mut out = serde_json::to_string_pretty(&serde_json::Value::Object(map))
                .unwrap_or_else(|_| text.to_string());
            out.push('\n');
            return out;
        }
    }
    marking.mark_text(text, "# ")
}

/// TOR-01-wCJb3Tc: the one stdout line a case produces — `<case>: completed` or
/// `<case>: failed`, nothing else. Every diagnostic and progress line goes to stderr.
pub fn result_line(case: &run_control::sweep::CaseOutcome) -> String {
    format!(
        "{}: {}",
        case_name(&case.dir),
        if case.failed { "failed" } else { "completed" }
    )
}

fn case_name(dir: &std::path::Path) -> String {
    dir.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("case")
        .to_string()
}

/// TOR-01-wCJb3Tc: the stderr progress line for one sweep event.
pub fn progress_line(event: &run_control::sweep::SweepProgress) -> String {
    use run_control::sweep::SweepProgress;
    match event {
        SweepProgress::Started { dir, .. } => format!("{}: started", case_name(dir)),
        SweepProgress::Finished(outcome) => match (&outcome.failure, outcome.failed) {
            (Some(why), true) => format!("{}: failed ({why})", case_name(&outcome.dir)),
            (None, true) => format!("{}: failed", case_name(&outcome.dir)),
            (_, false) if outcome.converged => {
                format!("{}: completed (converged)", case_name(&outcome.dir))
            }
            (_, false) => format!("{}: completed (not converged)", case_name(&outcome.dir)),
        },
    }
}

/// TOR-06-CGM1u0g: the refusal text when the project file `<dir>/<name>.orion.json` marks
/// its mesh out of date (it names the change and the next action, exactly as the GUI's refused
/// Run does); `None` when the mesh is current, or the project has no readable project file.
pub fn out_of_date_mesh_refusal(
    project_dir: &std::path::Path,
    project_name: &str,
) -> Option<String> {
    let path = project_store::project_file::project_file_path(project_dir, project_name);
    let (state, _) =
        project_store::autosave::load_stamped::<crate::project_state::ProjectState>(&path).ok()?;
    state.mesh.out_of_date.map(|mark| mark.refusal_text())
}

/// TOR-04-QSCqMYm / TOR-04-UKZ58Gn / TOR-04-dOtQK8Z / TOR-01-wCJb3Tc / TOR-01-3Vko3rn:
/// validates the sweep script, generates one case variant per combination (each with its own
/// parameter values written into its dictionaries), runs them respecting the configured
/// concurrency limit (one failure never stops the rest), prints exactly one result line per case
/// to stdout (`result_line` — nothing else; progress and diagnostics go to stderr), records
/// every case in the named project's Run History, and returns the exit code: 0 when every
/// case ran to completion (converged or not); 1 when any case failed, timed out or was cancelled (`unfinished_cases_message`), or on a setup failure (the case
/// variants could not be made); 2 for an invalid invocation (the sweep file missing or
/// invalid). TOR-04-dOtQK8Z.
///
/// INT-02 / INT-03: scripted automation from the command line, with no GUI.
pub fn run_script(file: &str, options: &HeadlessOptions) -> i32 {
    let sweep_path = std::path::Path::new(file);
    let sweep = match run_control::sweep::parse_sweep_file(sweep_path) {
        Ok(sweep) => sweep,
        Err(e) => {
            eprintln!("Error: {e}");
            return EXIT_INVALID_INVOCATION;
        }
    };

    // Epic czhzI0d (TOR-06-CGM1u0g): a project whose mesh a suppression or roll-back made out of
    // date is not run — same refusal text as the GUI's Run, nothing written or started.
    if let Some(refusal) = out_of_date_mesh_refusal(&sweep.project_dir, &sweep.project_name) {
        eprintln!("Error: {refusal}");
        return EXIT_OPERATIONAL_FAILURE;
    }

    // Epic 5VCJdAl: the installation is settled before anything is written or started.
    let saved: SavedState = match &options.app_state {
        Some(path) => crate::state_file::StateFile::at(path).load(),
        None => crate::state_file::StateFile::in_app_data().and_then(|f| f.load()),
    }
    .unwrap_or_default();
    let probe: Box<dyn wsl2_bridge::installation::InstallationProbe> =
        test_probe(options).unwrap_or_else(|| Box::new(wsl2_bridge::installation::WslProbe));
    let installation =
        match resolve_installation(options.openfoam.as_deref(), &saved.openfoam, &*probe) {
            Ok(installation) => installation,
            Err(refusal) => {
                eprintln!("{}", refusal.message);
                return refusal.exit_code;
            }
        };
    eprintln!(
        "Using {} in WSL2 distribution '{}'.",
        installation.display(), // path-ok: the OpenFOAM folder inside WSL2, not a Windows path
        installation.distribution
    );

    eprintln!(
        "Starting sweep: {} case(s), concurrency {}.",
        sweep.combinations.len(),
        sweep.concurrency
    );

    let sweep_stem = sweep_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("sweep")
        .to_string();
    let variants_dir = match variants_dir_for(sweep_path, &sweep_stem) {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!(
                "Error: could not resolve the folder of sweep file '{file}' ({e}). Run the \
                 command from a folder you can read, or give the sweep file's full path."
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let variants = match run_control::sweep::generate_case_variants(&sweep, &variants_dir) {
        Ok(variants) => variants,
        Err(e) => {
            eprintln!("Error: {e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };

    let on_progress =
        |event: run_control::sweep::SweepProgress| eprintln!("{}", progress_line(&event));
    let bridge_installation = installation.clone();
    let concurrent = concurrent_cases(sweep.concurrency, variants.len());
    let pre_solve: run_control::sweep::PreSolve =
        std::sync::Arc::new(move |case_dir, installation, backend, stop| {
            headless_mesh(case_dir, installation, backend, concurrent, stop)
        });
    // Issue #92: Ctrl+C and the sweep's case timeout stop the cases cleanly.
    let control = run_control::sweep::SweepControl {
        cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        case_timeout: sweep.case_timeout,
        cores: sweep.cores_per_case,
        // PHY-39: each case's inputs go into the project's own store.
        inputs_store: Some((sweep.project_dir.clone(), sweep.project_name.clone())),
        // RUN-13: the divergence guard is on by default, as it is in the GUI.
        divergence_guard: Some(run_control::divergence::DivergenceGuard::default()),
        wall_time_limit: None,
        memory_limit: sweep.memory_cap,
    };
    install_ctrl_c(std::sync::Arc::clone(&control.cancel));
    if let Some(timeout) = sweep.case_timeout {
        eprintln!(
            "Each case is stopped if it is still meshing or solving {} minute(s) after it \
             started (case_timeout_minutes).",
            timeout.as_secs_f64() / 60.0
        );
    }
    let report = match stub_sweep(
        &variants,
        sweep.concurrency,
        &installation,
        options,
        on_progress,
        &control,
    ) {
        Some(report) => report,
        None => run_control::sweep::run_sweep_controlled(
            &variants,
            sweep.concurrency,
            &installation,
            move |_index| {
                Box::new(wsl2_bridge::Wsl2Bridge::for_installation(
                    &bridge_installation,
                ))
            },
            on_progress,
            pre_solve,
            &control,
        ),
    };

    let mut cases = report.cases.clone();
    cases.sort_by_key(|c| c.index);
    for case in &cases {
        println!("{}", result_line(case));
    }
    eprintln!(
        "Sweep finished: {} completed, {} converged, {} failed, of {} total.",
        report.completed, report.converged, report.failed, report.total
    );

    if let Err(e) = record_headless_history(&sweep, &sweep_stem, &script_name(sweep_path), &cases) {
        // The sweep itself ran (its exit code stands); only its history entry could not be saved.
        eprintln!(
            "Warning: the sweep's runs could not be added to the project's Run History ({e}). \
             Check the project folder is writable; the case logs are in each case folder."
        );
    }

    if let Some(message) = unfinished_cases_message(&cases) {
        eprintln!("{message}");
        return EXIT_OPERATIONAL_FAILURE;
    }
    EXIT_SUCCESS
}

/// TOR-04-dOtQK8Z: when any case failed (its mesh failed the quality gate, its solver crashed
/// or could not start), timed out, was cancelled by Ctrl+C or never started because of it —
/// the stderr error that goes with exit 1, naming how many of each and the next action. `None`
/// when every case ran to completion (the sweep exits 0, converged or not).
pub fn unfinished_cases_message(cases: &[run_control::sweep::CaseOutcome]) -> Option<String> {
    use run_control::sweep::CaseStop;
    let count = |stop: CaseStop| cases.iter().filter(|c| c.stopped == Some(stop)).count();
    let failed = cases
        .iter()
        .filter(|c| c.failed && c.stopped.is_none())
        .count();
    let (timed_out, cancelled, not_started) = (
        count(CaseStop::TimedOut),
        count(CaseStop::Cancelled),
        count(CaseStop::NotStarted),
    );
    if failed + timed_out + cancelled + not_started == 0 {
        return None;
    }
    let mut parts = Vec::new();
    if failed > 0 {
        parts.push(format!("{failed} failed"));
    }
    if timed_out > 0 {
        parts.push(format!("{timed_out} timed out"));
    }
    if cancelled > 0 {
        parts.push(format!("{cancelled} cancelled by Ctrl+C"));
    }
    if not_started > 0 {
        parts.push(format!("{not_started} not started"));
    }
    let next = if timed_out > 0 {
        "check the timed-out cases or raise case_timeout_minutes in the sweep file, then run \
         the sweep again"
    } else if failed > 0 {
        "fix the failed cases (their mesh.log and run.log are in each case folder), then run \
         the sweep again"
    } else {
        "run the sweep again to finish them"
    };
    Some(format!(
        "Error: the sweep did not run every case to completion: {}. Each one's line above \
         names the cause; {next}.",
        parts.join(", ")
    ))
}

/// Issue #92: the first Ctrl+C sets `cancel` — the sweep stops its running cases (and their
/// OpenFOAM processes), starts no more, prints its results and exits 1. A second Ctrl+C quits
/// at once.
fn install_ctrl_c(cancel: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let result = ctrlc::set_handler(move || {
        if cancel.swap(true, std::sync::atomic::Ordering::SeqCst) {
            eprintln!(
                "Error: a second Ctrl+C quit the sweep at once; its OpenFOAM processes may \
                 still be running in WSL2. Run 'wsl --shutdown' in a terminal to end them."
            );
            std::process::exit(EXIT_OPERATIONAL_FAILURE);
        }
        eprintln!(
            "Ctrl+C: stopping the running cases; no further case will start. Press Ctrl+C \
             again to quit at once."
        );
    });
    if let Err(e) = result {
        eprintln!(
            "Warning: Ctrl+C could not be set up to stop the sweep cleanly ({e}); Ctrl+C will \
             end the program at once, and its OpenFOAM processes may keep running."
        );
    }
}

/// The CLI tests' fixture probe (`--stub-installations`, or the stub sweep's own machine: v2406
/// in "Ubuntu"). Debug builds only — a release build always asks WSL2.
#[cfg(debug_assertions)]
fn test_probe(
    options: &HeadlessOptions,
) -> Option<Box<dyn wsl2_bridge::installation::InstallationProbe>> {
    match (&options.stub_installations, options.stub_backend) {
        (Some(spec), _) => Some(Box::new(fixture_probe(spec))),
        (None, true) => Some(Box::new(fixture_probe(
            "Ubuntu|v2406|/usr/lib/openfoam/openfoam2406",
        ))),
        (None, false) => None,
    }
}

#[cfg(not(debug_assertions))]
fn test_probe(
    _options: &HeadlessOptions,
) -> Option<Box<dyn wsl2_bridge::installation::InstallationProbe>> {
    None
}

/// The fixed, deterministic stub sweep the CLI tests run against (`--stub-backend`): the first
/// case's distribution is unreachable, every other case runs to completion. Debug builds only.
#[cfg(debug_assertions)]
fn stub_sweep(
    variants: &[std::path::PathBuf],
    concurrency: usize,
    installation: &wsl2_bridge::OpenFoamInstallation,
    options: &HeadlessOptions,
    on_progress: impl Fn(run_control::sweep::SweepProgress) + Send + Sync + 'static,
    control: &run_control::sweep::SweepControl,
) -> Option<run_control::sweep::SweepReport> {
    if !options.stub_backend {
        return None;
    }
    let unreachable = installation.distribution.clone();
    let outcomes: Option<Vec<String>> = options
        .stub_outcomes
        .as_ref()
        .map(|list| list.split(',').map(|s| s.trim().to_string()).collect());
    Some(run_control::sweep::run_sweep_controlled(
        variants,
        concurrency,
        installation,
        move |index| {
            let outcome = match &outcomes {
                Some(list) => list.get(index).map(String::as_str).unwrap_or("complete"),
                None if index == 0 => "fail",
                None => "complete",
            };
            match outcome {
                "fail" => Box::new(stub_backend::StubBackend::forced_unreachable(&unreachable)),
                "hang" => Box::new(stub_backend::StubBackend::new().with_keeps_running()),
                _ => Box::new(stub_backend::StubBackend::new().with_exit_code(0)),
            }
        },
        on_progress,
        std::sync::Arc::new(|_, _, _, _| Ok(None)),
        control,
    ))
}

#[cfg(not(debug_assertions))]
fn stub_sweep(
    _variants: &[std::path::PathBuf],
    _concurrency: usize,
    _installation: &wsl2_bridge::OpenFoamInstallation,
    _options: &HeadlessOptions,
    _on_progress: impl Fn(run_control::sweep::SweepProgress) + Send + Sync + 'static,
    _control: &run_control::sweep::SweepControl,
) -> Option<run_control::sweep::SweepReport> {
    None
}

/// TOR-04-MVwrYN1 / TOR-04-b7idm8a / TOR-04-bUeOlDv: before a headless case's solver, a case
/// that has no mesh yet (no `constant/polyMesh/faces`) but has a `system/blockMeshDict` is
/// meshed in the resolved installation, its whole log written to `<case>/mesh.log`: with a
/// `system/snappyHexMeshDict` (an app-written case) by the same mesher the Mesh Workspace uses
/// (`meshing::runner::run_mesh_sequence`, on the same default core count); without one (a
/// blockMesh-only case such as pitzDaily, issue #94) by blockMesh then checkMesh
/// (`run_block_mesh_sequence`). A case with no mesh is refused, naming the fix, when it has
/// no `system/blockMeshDict`, or when its only mesh is decomposed (`processor<N>` folders),
/// which meshing would delete (PR #106 review). The mesh must then pass the same
/// quality gate the GUI applies (`MeshRunOutcome::passes_quality_gate`), or the case fails —
/// naming the failing stage or check — and its solver never starts.
///
/// Meshing first clears the case's previous mesh (`runner::clear_previous_mesh`): the
/// `constant/polyMesh` folder and every `processor<N>` folder, including a parallel run's
/// unreconstructed results. The `run-script` help says so.
///
/// Issue #93: `concurrent_cases` is how many cases mesh at once. The snappy mesher gets
/// `mesh_cores_per_case` of the default core count, so concurrent cases share the cores rather
/// than each taking them all.
pub fn headless_mesh(
    case_dir: &std::path::Path,
    installation: &wsl2_bridge::OpenFoamInstallation,
    backend: &mut dyn wsl2_bridge::Backend,
    concurrent_cases: usize,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<Option<std::path::PathBuf>, String> {
    if has_poly_mesh(&case_dir.join("constant/polyMesh")) {
        return Ok(None);
    }
    // PR #106 review: a decomposed mesh is a mesh. Meshing would clear the processor folders
    // (`clear_previous_mesh`) and any unreconstructed results in them, so it is refused.
    if let Some(folder) = decomposed_mesh_folder(case_dir) {
        return Err(format!(
            "the case has no mesh in constant/polyMesh but a decomposed one in {folder}, and \
             meshing it would delete the processor folders and any results in them; reconstruct \
             the mesh (reconstructParMesh -constant on v2406, reconstructPar -constant on \
             OpenFOAM 11) or move the processor folders out of the case, then run again"
        ));
    }
    let has_snappy_dict = case_dir.join("system/snappyHexMeshDict").is_file();
    if !case_dir.join("system/blockMeshDict").is_file() {
        // blockMesh reads system/blockMeshDict (both versions); an OpenFOAM 11 tutorial whose
        // Allrun passes `-dict $FOAM_TUTORIALS/resources/blockMesh/<name>` has none in the case.
        return Err(
            "the case has no mesh and no system/blockMeshDict to make one; put the case's \
             blockMeshDict in system/blockMeshDict (an OpenFOAM 11 tutorial whose Allrun runs \
             'blockMesh -dict $FOAM_TUTORIALS/resources/blockMesh/<name>' needs that file \
             copied there), or mesh the case first, then run again"
                .to_string(),
        );
    }
    // What the user fixes when the mesh fails: the app's Mesh Workspace settings for a case it
    // wrote (snappy), the case's own blockMeshDict for a blockMesh-only case.
    let (fix_stage, fix_check) = if has_snappy_dict {
        (
            "fix the mesh settings in the app",
            "improve the mesh in the app",
        )
    } else {
        ("fix system/blockMeshDict", "improve system/blockMeshDict")
    };
    let mut outcome = if has_snappy_dict {
        // The same default core count the Mesh Workspace starts from (physical cores − 1,
        // TOR-02-beIdTso), shared between the cases meshing at once (issue #93); a machine that
        // cannot report its cores fails the case, never a guess.
        let default_cores = wsl2_bridge::detected_default_core_count().map_err(|e| {
            format!(
                "the meshing core count could not be determined ({e}); mesh the case in the \
                 app, then run again"
            )
        })?;
        let cores = mesh_cores_per_case(default_cores, concurrent_cases);
        meshing::runner::run_mesh_sequence(backend, installation, case_dir, cores, stop)
    } else {
        // Issue #94: a blockMesh-only case (the pitzDaily tutorial) — blockMesh, then the
        // same checkMesh quality gate.
        meshing::runner::run_block_mesh_sequence(backend, installation, case_dir, stop)
    };
    // TOR-02-EioUsOx / TOR-02-JUj2d4X: the same "Named patches" check the Mesh Workspace adds —
    // every patch the case's geometry names must end up with faces in the mesh.
    if outcome.stage_failed.is_none() && !outcome.cancelled && !outcome.checks.is_empty() {
        let named = meshing::patch_faces::named_patches_in_case(case_dir).map_err(|e| {
            format!("the case's named patches could not be read ({e}); mesh the case in the app")
        })?;
        if let Some(check) = meshing::patch_faces::named_patches_check(case_dir, &named) {
            outcome.checks.push(check);
        }
    }
    let log_path = case_dir.join("mesh.log");
    std::fs::write(&log_path, &outcome.log_text).map_err(|e| {
        format!(
            "could not write mesh.log in the case folder ({e}); check the case folder is writable",
        )
    })?;
    if outcome.cancelled {
        // Issue #92: the case's stop flag (timeout or Ctrl+C) stopped the mesher's process;
        // the sweep names which one.
        return Err("meshing was stopped (see mesh.log)".to_string());
    }
    if let Some(stage) = outcome.stage_failed {
        return Err(format!(
            "meshing failed at {} (see mesh.log); {fix_stage}, then run again",
            stage.program()
        ));
    }
    if !outcome.passes_quality_gate() {
        // A failure no override can clear (Named patches, TOR-02-JUj2d4X) is the one to fix
        // first, so it is named ahead of any other failed check.
        let blocking = outcome
            .checks
            .iter()
            .find(|c| !c.passed && c.overridable_blocked);
        return Err(match blocking.or_else(|| outcome.first_failed_check()) {
            // A check with its own problem text (Named patches) names the patch and the fix.
            Some(check) if check.problem.is_some() => format!(
                "the mesh failed the quality check '{}' (see mesh.log): {}",
                check.name,
                check.problem.as_deref().unwrap_or_default()
            ),
            Some(check) => format!(
                "the mesh failed the quality check '{}' ({}, limit {}; see mesh.log); \
                 {fix_check}, then run again",
                check.name, check.value_text, check.limit
            ),
            None => format!(
                "the mesh quality report could not be read (see mesh.log); {fix_check}, then \
                 run again"
            ),
        });
    }
    Ok(Some(log_path))
}

/// Whether `poly_mesh` (a `constant/polyMesh` folder) holds a mesh: its `faces` file, plain or
/// compressed.
fn has_poly_mesh(poly_mesh: &std::path::Path) -> bool {
    poly_mesh.join("faces").is_file() || poly_mesh.join("faces.gz").is_file()
}

/// PR #106 review: the first `processor<N>` (or collated `processors<N>`) folder of the case
/// that holds a decomposed mesh, by name.
fn decomposed_mesh_folder(case_dir: &std::path::Path) -> Option<String> {
    let mut found: Vec<String> = std::fs::read_dir(case_dir)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let digits = name
                .strip_prefix("processors")
                .or_else(|| name.strip_prefix("processor"))?;
            let numbered = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit());
            (numbered && has_poly_mesh(&entry.path().join("constant/polyMesh"))).then_some(name)
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Issue #93: the cores one headless case meshes on when `concurrent_cases` cases mesh at once —
/// the machine's default meshing core count (physical cores − 1) divided between them, rounded
/// down, and never less than 1 (one core meshes serially, issue #80). The sweep's cases together
/// never exceed the default.
pub fn mesh_cores_per_case(default_cores: u32, concurrent_cases: usize) -> u32 {
    let cases = u32::try_from(concurrent_cases.max(1)).unwrap_or(u32::MAX);
    (default_cores / cases).max(1)
}

/// How many of a sweep's cases run (and so mesh) at once: its concurrency limit, or fewer when
/// it has fewer cases than that.
pub fn concurrent_cases(concurrency: usize, cases: usize) -> usize {
    concurrency.min(cases).max(1)
}

/// TOR-01-3Vko3rn / TOR-01-WdZJz4m: the stderr text for an invalid command line — the problem
/// named (which option, command or argument), then the usage hint.
pub fn invalid_invocation_message(err: &clap::Error) -> String {
    use clap::error::{ContextKind, ContextValue, ErrorKind};
    let context = |kind| match err.get(kind) {
        Some(ContextValue::String(s)) => Some(s.clone()),
        Some(ContextValue::Strings(v)) if !v.is_empty() => Some(v.join(", ")),
        _ => None,
    };
    let named = match err.kind() {
        ErrorKind::UnknownArgument => {
            context(ContextKind::InvalidArg).map(|a| format!("unknown option '{a}'"))
        }
        ErrorKind::InvalidSubcommand => {
            context(ContextKind::InvalidSubcommand).map(|c| format!("unknown command '{c}'"))
        }
        ErrorKind::MissingRequiredArgument => {
            context(ContextKind::InvalidArg).map(|a| format!("missing required argument {a}"))
        }
        _ => None,
    };
    let problem = named.unwrap_or_else(|| {
        let rendered = err.render().to_string();
        let first = rendered
            .lines()
            .next()
            .unwrap_or("the command line is not valid");
        first.trim_start_matches("error: ").trim().to_string()
    });
    format!("Error: {problem}.\nTry 'orion --help' for usage.")
}

/// Where a sweep's case variants are written: `<sweep folder>/<stem>-variants`, as a full
/// path. The real backend translates each case folder to a WSL path and refuses a relative
/// one, so `run-script sweep.toml` (a path relative to the current folder) must resolve here.
/// `std::path::absolute` keeps a plain `C:\...` path (no `\\?\` prefix, unlike `canonicalize`).
pub fn variants_dir_for(
    sweep_path: &std::path::Path,
    sweep_stem: &str,
) -> std::io::Result<std::path::PathBuf> {
    let absolute = std::path::absolute(sweep_path)?;
    let folder = absolute
        .parent()
        .ok_or_else(|| std::io::Error::other("the sweep file has no parent folder"))?;
    Ok(folder.join(format!("{sweep_stem}-variants")))
}

/// The sweep file's own name (e.g. `sweep.toml`), as the Run History shows it.
fn script_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "the sweep file".to_string())
}

/// An RFC 3339 (UTC) timestamp for a `SystemTime`, in the same format the GUI records.
fn rfc3339(time: std::time::SystemTime) -> String {
    change_history::rfc3339_from_system_time(time)
}

/// TOR-04-5XAwmFI: a headless sweep's cases land in the named project's own Run History file
/// (`run_control::history::history_file_for_project` — exactly the file the GUI reads), each
/// with its own start time, case directory, and log, marked Headless.
pub fn record_headless_history(
    sweep: &run_control::sweep::SweepFile,
    sweep_stem: &str,
    script_name: &str,
    cases: &[run_control::sweep::CaseOutcome],
) -> std::io::Result<()> {
    use run_control::history::{
        history_file_for_project, RunHistory, RunRecord, RunSource, RunStatusRecord,
    };
    let history_path = history_file_for_project(&sweep.project_dir, &sweep.project_name);
    let mut history = match RunHistory::load(&history_path) {
        Ok(history) => history,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => RunHistory::default(),
        Err(e) => return Err(e),
    };
    // Issue #92: a case the cancelled sweep never started has no run to record.
    let ran = cases
        .iter()
        .filter(|c| c.stopped != Some(run_control::sweep::CaseStop::NotStarted));
    for case in ran {
        let started_at = rfc3339(case.started_at);
        let started_at_text = started_at.clone();
        let started_secs = case
            .started_at
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default();
        history.push(RunRecord {
            inputs: case.inputs.clone(),
            // Unique across repeated sweeps of the same script.
            id: format!("{sweep_stem}-{}-{started_secs}", case_name(&case.dir)),
            started_at,
            status: if case.failed {
                RunStatusRecord::Failed
            } else if case.converged {
                RunStatusRecord::Converged
            } else {
                RunStatusRecord::Finished
            },
            source: RunSource::Headless(script_name.to_string()),
            log_path: case.log_path.clone(),
            locked: false,
            case_dir: Some(case.dir.clone()),
            final_iteration: None,
            solver_process: None,
            summary: headless_run_summary(case, &started_at_text),
        });
    }
    history.save(&history_path)
}

/// PRJ-05: a headless case's run summary, read from its solver log (the run ended when the log
/// was last written).
fn headless_run_summary(
    case: &run_control::sweep::CaseOutcome,
    started_at: &str,
) -> run_control::history::RunSummary {
    let Some(log_path) = case.log_path.as_deref() else {
        return run_control::history::RunSummary {
            mesh_cells: run_control::history::read_mesh_cell_count(&case.dir),
            ..Default::default()
        };
    };
    let log_text = std::fs::read_to_string(log_path).unwrap_or_default();
    let ended_at = std::fs::metadata(log_path)
        .and_then(|m| m.modified())
        .map(rfc3339)
        .unwrap_or_default();
    run_control::history::RunSummary::from_log(&log_text, &case.dir, started_at, &ended_at)
}

/// The `--app-data` folder made ready (created if it does not exist). A folder that cannot be
/// created, or a path that is a file, is an invalid invocation (exit 2): the message names the
/// folder (its name, never the whole path) and the fix.
pub fn prepare_app_data(dir: &std::path::Path) -> Result<(), String> {
    let name = dir.file_name().map_or_else(
        || "the folder".to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    if dir.exists() && !dir.is_dir() {
        return Err(format!(
            "Error: --app-data '{name}' is a file, not a folder. Give --app-data a folder, for \
             example a new empty one."
        ));
    }
    std::fs::create_dir_all(dir).map_err(|e| {
        format!(
            "Error: --app-data folder '{name}' could not be created ({e}). Give --app-data a \
             folder you can write to."
        )
    })
}

/// Parses argv, handling `--version`/`--help` via clap's own exit (stdout, code 0), and
/// printing a ORION-specific usage hint on any other parse failure before exiting 2.
///
/// Satisfies TOR-01-SXtfmvw (--version) and TOR-01-WdZJz4m (exit 2 on invalid invocation).
pub fn parse() -> Cli {
    use clap::FromArgMatches;
    let parsed = crate::cli_help::command()
        .try_get_matches()
        .and_then(|matches| Cli::from_arg_matches(&matches));
    match parsed {
        Ok(cli) => cli,
        Err(err) => {
            use clap::error::ErrorKind;
            match err.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    // clap already wrote the requested text to stdout; mirror its exit code.
                    print!("{err}");
                    std::process::exit(EXIT_SUCCESS);
                }
                _ => {
                    eprintln!("{}", invalid_invocation_message(&err));
                    std::process::exit(EXIT_INVALID_INVOCATION);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// ADV-37: `orion bend-case` writes the bend dictionary for turbulent water and refuses a
    /// laminar flow (exit 1) and an unknown fluid (exit 2).
    #[test]
    fn test_num_20_check_references_exit_codes() {
        assert_eq!(check_references(Some("6")), EXIT_SUCCESS);
        assert_eq!(check_references(None), EXIT_SUCCESS);
        assert_eq!(check_references(Some("8")), EXIT_INVALID_INVOCATION);
    }

    #[test]
    fn test_adv_37_bend_case_command_writes_the_case_and_refuses_bad_input() {
        let dir = std::env::temp_dir().join(format!("orion-bend-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let q = 2.0 * std::f64::consts::PI * 0.05 * 0.05 / 4.0;
        assert_eq!(
            bend_case(&dir, 0.05, 0.075, 0.5, 0.5, q, Some("water")),
            EXIT_SUCCESS
        );
        let dict = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert_eq!(dict.matches("hex (").count(), 15);
        let bad = std::env::temp_dir().join(format!("orion-bend-cli-bad-{}", std::process::id()));
        assert_eq!(
            bend_case(&bad, 0.05, 0.075, 0.5, 0.5, 1e-6, None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            bend_case(&bad, 0.05, 0.075, 0.5, 0.5, q, Some("oil")),
            EXIT_INVALID_INVOCATION
        );
        assert!(!bad.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-03: `orion gas-properties` writes the polynomial air file for enthalpy, refuses it
    /// for internal energy, and refuses an unknown model as an invalid invocation.
    #[test]
    fn test_adv_03_gas_properties_command() {
        let dir = std::env::temp_dir().join(format!("orion-gasprops-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(
            gas_properties("air-polynomial", &[300.0, 1000.0], "enthalpy", Some(&dir)),
            EXIT_SUCCESS
        );
        let text = std::fs::read_to_string(dir.join("constant/thermophysicalProperties")).unwrap();
        assert!(text.contains("transport       polynomial;"));
        assert_eq!(
            gas_properties("air-polynomial", &[300.0], "internal", None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            gas_properties("air-sutherland-fitted", &[300.0], "internal", None),
            EXIT_SUCCESS
        );
        assert_eq!(
            gas_properties("helium", &[300.0], "enthalpy", None),
            EXIT_INVALID_INVOCATION
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// MSH-20: `orion shock-check` exits 2 for an unknown body and 1 for a case it cannot
    /// read or a Mach number with no shock.
    /// RUN-06: `orion decomposition-preview` parses, and refuses an invalid input before it
    /// touches OpenFOAM: fewer than 2 cores or an unknown method exit 2.
    #[test]
    fn test_run_06_decomposition_preview_arguments_and_exit_codes() {
        let cli = Cli::try_parse_from(["orion", "decomposition-preview", "case", "--cores", "4"])
            .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::DecompositionPreview { cores: 4, ref method, .. }) if method == "scotch"
        ));
        let case = std::path::Path::new("case");
        assert_eq!(
            decomposition_preview(case, 1, "scotch", None),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            decomposition_preview(case, 4, "metis", None),
            EXIT_INVALID_INVOCATION
        );
    }

    /// NUM-16: the force direction parses (axis letters or three numbers) and an invalid one,
    /// or an unknown method, exits 2 before any file is read.
    /// INT-09: `orion export-mesh` refuses an unknown format and an existing file (exit 2) and a
    /// folder with no mesh (exit 1, naming the fix).
    #[test]
    fn test_int_09_export_mesh_arguments_and_exit_codes() {
        let missing = std::path::Path::new("definitely-not-a-case-folder");
        let out = std::env::temp_dir().join(format!("orion-int09-{}.msh", std::process::id()));
        std::fs::remove_file(&out).ok();
        assert_eq!(
            export_mesh(missing, "fluent", &out, None),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            export_mesh(missing, "gmsh", &out, None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            export_mesh(missing, "cgns", &out, None),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_file(&out).ok();
        std::fs::write(&out, "x").unwrap();
        assert_eq!(
            export_mesh(missing, "gmsh", &out, None),
            EXIT_INVALID_INVOCATION
        );
        std::fs::remove_file(&out).ok();
        let cli = Cli::try_parse_from(["orion", "export-mesh", "case", "--out", "a.msh"]).unwrap();
        assert!(
            matches!(cli.command, Some(Command::ExportMesh { ref format, .. }) if format == "gmsh")
        );
    }

    /// NUM-18: `orion periodicity-check` refuses a bad density or tolerance (exit 2), a folder
    /// with no result exits 1 with the next action, and the arguments parse.
    #[test]
    fn test_num_18_periodicity_check_arguments_and_exit_codes() {
        let missing = std::path::Path::new("definitely-not-a-case-folder");
        assert_eq!(
            periodicity_check(missing, 0.5, 0.0),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            periodicity_check(missing, -1.0, 1.0),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            periodicity_check(missing, 0.5, 1.0),
            EXIT_OPERATIONAL_FAILURE
        );
        let cli = Cli::try_parse_from(["orion", "periodicity-check", "case", "--tolerance", "1"])
            .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::PeriodicityCheck { tolerance, .. }) if tolerance == 1.0
        ));
    }

    /// NUM-18: `orion symmetry-check` refuses an invalid normal, point, density or tolerance
    /// with exit 2 before reading the case; a case without results exits 1 naming the next action.
    #[test]
    fn test_num_18_symmetry_check_arguments_and_exit_codes() {
        let missing = std::path::Path::new("no-such-case");
        assert_eq!(
            symmetry_check(missing, "up", None, 0.5, &[], 1.0),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            symmetry_check(missing, "y", Some("1,2"), 0.5, &[], 1.0),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            symmetry_check(missing, "y", None, 0.5, &[], 0.0),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            symmetry_check(missing, "y", Some("0,0,0"), 0.5, &[], 1.0),
            EXIT_OPERATIONAL_FAILURE
        );
        let cli =
            Cli::try_parse_from(["orion", "symmetry-check", "case", "--patches", "a,b"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::SymmetryCheck { ref patches, tolerance, .. })
                if patches == &["a", "b"] && tolerance == 0.5
        ));
    }

    #[test]
    fn test_num_16_force_direction_and_method_arguments() {
        assert_eq!(parse_force_direction("x"), Ok([1.0, 0.0, 0.0]));
        assert_eq!(parse_force_direction(" Z "), Ok([0.0, 0.0, 1.0]));
        assert_eq!(parse_force_direction("1, 0.5,0"), Ok([1.0, 0.5, 0.0]));
        for bad in ["", "w", "1,2", "0,0,0", "1,2,x"] {
            assert!(parse_force_direction(bad).is_err(), "{bad}");
        }
        let missing = std::path::Path::new("no-such-case");
        assert_eq!(
            flow_balance(missing, 1.0, false, None, None, Some(("up", "surface"))),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            flow_balance(missing, 1.0, false, None, None, Some(("x", "magic"))),
            EXIT_INVALID_INVOCATION
        );
    }

    #[test]
    fn test_msh_20_shock_check_exit_codes() {
        let missing = std::env::temp_dir().join("orion-shock-check-missing-case");
        assert_eq!(
            shock_check(&missing, 6.0, 0.1, "cone"),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            shock_check(&missing, 6.0, 0.1, "cylinder"),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            shock_check(&missing, 0.8, 0.1, "sphere"),
            EXIT_OPERATIONAL_FAILURE
        );
    }

    /// NUM-06: `orion time-step-study` parses its options and refuses invalid inputs with exit
    /// 2 before anything is copied or run.
    #[test]
    fn test_num_06_time_step_study_command_refuses_invalid_inputs() {
        let root = std::env::temp_dir().join(format!("orion-num06-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let case = root.join("case");
        std::fs::create_dir_all(case.join("system")).unwrap();
        std::fs::write(
            case.join("system/controlDict"),
            "startTime       0;\nendTime         1;\ndeltaT          0.1;\n",
        )
        .unwrap();
        std::fs::write(
            case.join("system/fvSchemes"),
            "ddtSchemes\n{\n    default         Euler;\n}\n",
        )
        .unwrap();
        let cli = Cli::try_parse_from([
            "orion",
            "time-step-study",
            case.to_str().unwrap(),
            "--dt",
            "0.05",
            "--probe-field",
            "U",
            "--component",
            "x",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::TimeStepStudy { ratio, probe: 0, .. }) if ratio == 2.0
        ));
        let run = |dt: f64, field: Option<&str>, component: Option<&str>, coef: Option<&str>| {
            time_step_study(
                &case,
                dt,
                2.0,
                field,
                0,
                component,
                coef,
                Some("none:v2406"),
            )
        };
        // No quantity, an unknown coefficient or component, a step off the end time.
        assert_eq!(run(0.05, None, None, None), EXIT_INVALID_INVOCATION);
        assert_eq!(run(0.05, None, None, Some("cx")), EXIT_INVALID_INVOCATION);
        assert_eq!(
            run(0.05, Some("U"), Some("w"), None),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(run(0.03, Some("T"), None, None), EXIT_INVALID_INVOCATION);
        assert_eq!(run(-1.0, Some("T"), None, None), EXIT_INVALID_INVOCATION);
        // Nothing was copied for a refused study.
        assert!(!root.join("time-step-study-1").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// PHY-08: `orion forward-step-case` writes the case with the gas entered, a bad gas exits
    /// 1 and an unknown limiter exits 2.
    #[test]
    fn test_phy_08_forward_step_case_command() {
        let dir = std::env::temp_dir().join(format!("orion-fwdstep-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let args = |extra: &[&str]| {
            let mut argv = vec!["orion", "forward-step-case", dir.to_str().unwrap()];
            argv.extend_from_slice(extra);
            match Cli::try_parse_from(argv).unwrap().command {
                Some(Command::ForwardStepCase(a)) => a,
                other => panic!("{other:?}"),
            }
        };
        let ok = args(&["--cp", "1005", "--mu", "0", "--flux", "tadmor"]);
        assert_eq!(forward_step_case(&ok), EXIT_SUCCESS);
        let thermo =
            std::fs::read_to_string(dir.join("constant/thermophysicalProperties")).unwrap();
        assert!(thermo.contains("Cp          1005;"));
        assert!(thermo.contains("transport       const;"));
        let _ = std::fs::remove_dir_all(&dir);
        // ADV-03 / ADV-09: a shared gas preset, and a subsonic case gets the non-reflecting
        // outlet on its own.
        let sub = args(&["--gas", "air-sutherland-fitted", "--mach", "0.5"]);
        assert_eq!(forward_step_case(&sub), EXIT_SUCCESS);
        let p = std::fs::read_to_string(dir.join("0/p")).unwrap();
        assert!(p.contains("type waveTransmissive; field p;"), "{p}");
        let thermo =
            std::fs::read_to_string(dir.join("constant/thermophysicalProperties")).unwrap();
        assert!(thermo.contains("As          1.54716e-6;"), "{thermo}");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            forward_step_case(&args(&["--gas", "air-polynomial"])),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            forward_step_case(&args(&["--outlet", "sideways"])),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            forward_step_case(&args(&["--cp", "100"])),
            EXIT_OPERATIONAL_FAILURE
        );
        assert!(!dir.exists());
        assert_eq!(
            forward_step_case(&args(&["--limiter", "superbee"])),
            EXIT_INVALID_INVOCATION
        );
    }

    /// ADV-12: `orion transonic-airfoil` writes either solver's case, reports a missing run as
    /// 1 and an unknown solver as 2.
    #[test]
    fn test_adv_12_transonic_airfoil_command() {
        let dir = std::env::temp_dir().join(format!("orion-transonic-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(
            transonic_airfoil(
                &dir,
                "pressure-based",
                false,
                &TransonicOverrides::default()
            ),
            EXIT_SUCCESS
        );
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(control.contains("application     rhoPimpleFoam;"));
        assert_eq!(
            transonic_airfoil(&dir, "pressure-based", true, &TransonicOverrides::default()),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            transonic_airfoil(&dir, "implicit", false, &TransonicOverrides::default()),
            EXIT_INVALID_INVOCATION
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-04: `orion hypersonic-plate` writes the case, reports a missing run as 1 and an
    /// invalid Mach number as 1 with the fix on stderr.
    #[test]
    fn test_adv_04_hypersonic_plate_command() {
        use case_writer::hypersonic_plate::HypersonicPlateSpec;
        let dir = std::env::temp_dir().join(format!("orion-hyperplate-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = HypersonicPlateSpec::default();
        assert_eq!(hypersonic_plate(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").exists());
        assert_eq!(
            hypersonic_plate(&dir, &spec, true),
            EXIT_OPERATIONAL_FAILURE
        );
        let bad = HypersonicPlateSpec { mach: 1.0, ..spec };
        assert_eq!(
            hypersonic_plate(&dir, &bad, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-06: `orion wedge-shock` writes the case, reports a missing run as 1 and an
    /// unattached shock as 1.
    #[test]
    fn test_adv_06_wedge_shock_command() {
        use meshing::wedge_shock::WedgeSpec;
        let dir = std::env::temp_dir().join(format!("orion-wedge-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = WedgeSpec::default();
        assert_eq!(wedge_shock(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").exists());
        assert_eq!(wedge_shock(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = WedgeSpec {
            theta_deg: 45.0,
            ..spec
        };
        assert_eq!(wedge_shock(&dir, &bad, false), EXIT_OPERATIONAL_FAILURE);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-23 / ADV-18: `orion rotor-sweep` refuses a base case without a rotating zone, makes
    /// the cases from one that has it, and `orion rotor-performance` reports a missing forces
    /// output as 1.
    #[test]
    fn test_adv_23_rotor_sweep_command() {
        use run_control::rotor_sweep::{RotorSweep, SweepKind};
        let root = std::env::temp_dir().join(format!("orion-rotor-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let base = root.join("base");
        std::fs::create_dir_all(base.join("constant")).unwrap();
        let sweep = RotorSweep {
            kind: SweepKind::RotationRate,
            values: vec![500.0, 1000.0],
            radius_m: 0.1,
            fixed: 0.0,
        };
        let no_patches: Vec<String> = Vec::new();
        fn args<'a>(
            base: &'a std::path::Path,
            out: &'a std::path::Path,
            sweep: &RotorSweep,
            report: bool,
            patches: &'a [String],
        ) -> RotorSweepArgs<'a> {
            RotorSweepArgs {
                base,
                out,
                sweep: sweep.clone(),
                report,
                patches,
                axis: [0.0, 0.0, 1.0],
                origin: [0.0; 3],
                density: 1.2,
            }
        }
        let out = root.join("cases");
        assert_eq!(
            rotor_sweep(&args(&base, &out, &sweep, false, &no_patches)),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::write(
            base.join("constant/MRFProperties"),
            "MRF1\n{\n    omega     1;\n}\n",
        )
        .unwrap();
        assert_eq!(
            rotor_sweep(&args(&base, &out, &sweep, false, &no_patches)),
            EXIT_SUCCESS
        );
        assert!(out.join("case-0002/constant/MRFProperties").exists());
        assert_eq!(
            rotor_sweep(&args(&base, &out, &sweep, true, &no_patches)),
            EXIT_INVALID_INVOCATION
        );
        let rotor = post_processing::rotor_performance::RotorSetup {
            radius_m: 0.1,
            omega_rad_s: 10.0,
            axis: [0.0, 0.0, 1.0],
            axial_speed_m_s: 0.0,
            density_kg_m3: 1.2,
        };
        assert_eq!(
            rotor_performance(&out.join("case-0001"), &["blade".into()], [0.0; 3], &rotor),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&root).ok();
    }

    /// ADV-24: `orion fan-curve` reports a case with no result as 1 and a reference file that is
    /// not numbers as 2.
    #[test]
    fn test_adv_24_fan_curve_command_errors() {
        let dir = std::env::temp_dir().join(format!("orion-fan-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("case")).unwrap();
        let cases = [dir.join("case")];
        assert_eq!(
            fan_curve(&cases, "inlet", "outlet", 1.2, None, &dir),
            EXIT_OPERATIONAL_FAILURE
        );
        let bad = dir.join("ref.csv");
        std::fs::write(&bad, "flow,rise\n1,2\n3,x\n").unwrap();
        assert_eq!(
            fan_curve(
                &cases,
                "inlet",
                "outlet",
                1.2,
                Some(bad.to_str().unwrap()),
                &dir
            ),
            EXIT_INVALID_INVOCATION
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-21: `orion multi-rotor` writes a two-rotor case, refuses a rotor with no rate, and
    /// reports a missing run as 1.
    #[test]
    fn test_adv_21_multi_rotor_command() {
        use meshing::multi_rotor::MultiRotorSpec;
        let dir = std::env::temp_dir().join(format!("orion-multi-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = MultiRotorSpec::default();
        assert_eq!(multi_rotor(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("constant/MRFProperties").exists());
        assert_eq!(multi_rotor(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let mut bad = MultiRotorSpec::default();
        bad.rotors[0].rpm = 0.0;
        let other = dir.join("bad");
        assert_eq!(multi_rotor(&other, &bad, false), EXIT_OPERATIONAL_FAILURE);
        assert!(!other.exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-01: `orion blunt-body` writes the case in both gases, and reports a missing run and an
    /// invalid Mach number as 1.
    #[test]
    fn test_adv_01_blunt_body_command() {
        use meshing::blunt_body::{BluntGas, BluntSpec};
        let dir = std::env::temp_dir().join(format!("orion-blunt-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = BluntSpec::default();
        assert_eq!(blunt_body(&dir, &spec, false, None, None), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").exists());
        assert_eq!(
            blunt_body(&dir, &spec, true, None, None),
            EXIT_OPERATIONAL_FAILURE
        );
        let real = BluntSpec {
            gas: BluntGas::VariableCp,
            ..BluntSpec::default()
        };
        assert_eq!(blunt_body(&dir, &real, false, None, None), EXIT_SUCCESS);
        let thermo =
            std::fs::read_to_string(dir.join("constant/thermophysicalProperties")).unwrap();
        assert!(thermo.contains("janaf"));
        let bad = BluntSpec {
            mach: 2.0,
            ..BluntSpec::default()
        };
        assert_eq!(
            blunt_body(&dir, &bad, false, None, None),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-07: `--shock-fit-from` refuses an unsolved case and `--compare` a case that was not
    /// fitted, both with 1.
    #[test]
    fn test_adv_07_shock_fit_refusals() {
        use meshing::blunt_body::BluntSpec;
        let base = std::env::temp_dir().join(format!("orion-shockfit-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&base).ok();
        let (solved, fitted) = (base.join("solved"), base.join("fitted"));
        let spec = BluntSpec::default();
        assert_eq!(blunt_body(&solved, &spec, false, None, None), EXIT_SUCCESS);
        assert_eq!(
            blunt_body(&fitted, &spec, false, Some(&solved), None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert!(!fitted.join("system/blockMeshDict").exists());
        assert_eq!(
            blunt_body(&solved, &spec, true, None, Some(&solved)),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&base).ok();
    }

    /// ADV-31 and ADV-28: `orion pulsating-sphere` and `orion fsi-flap` write their cases and
    /// report a missing run as 1.
    #[test]
    fn test_adv_31_adv_28_commands() {
        let base = std::env::temp_dir().join(format!("orion-adv31-28-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&base).ok();
        let sphere = base.join("sphere");
        let spec = meshing::pulsating_sphere::PulsatingSpec::default();
        assert_eq!(pulsating_sphere(&sphere, &spec, false), EXIT_SUCCESS);
        assert!(sphere.join("system/blockMeshDict").exists());
        assert_eq!(
            pulsating_sphere(&sphere, &spec, true),
            EXIT_OPERATIONAL_FAILURE
        );
        let flap = base.join("flap");
        let spec = meshing::fsi_flap::FlapSpec::default();
        assert_eq!(fsi_flap(&flap, &spec, false), EXIT_SUCCESS);
        assert!(flap.join("precice-config.xml").exists());
        assert_eq!(fsi_flap(&flap, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = meshing::fsi_flap::FlapSpec {
            end_time_s: 0.0,
            ..spec
        };
        assert_eq!(
            fsi_flap(&base.join("bad"), &bad, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&base).ok();
    }

    /// ADV-26: `orion store-separation` writes the settling stage, refuses to release an unmeshed
    /// case and to report a missing run, and refuses a release time that is not published.
    #[test]
    fn test_adv_26_store_separation_command() {
        use meshing::store_separation::StoreSpec;
        let dir = std::env::temp_dir().join(format!("orion-store-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = StoreSpec::default();
        assert_eq!(store_separation(&dir, &spec, false, false), EXIT_SUCCESS);
        assert!(dir.join("constant/triSurface/storeFins.stl").exists());
        assert!(dir.join("system/snappyHexMeshDict").exists());
        assert_eq!(
            store_separation(&dir, &spec, true, false),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            store_separation(&dir, &spec, false, true),
            EXIT_OPERATIONAL_FAILURE
        );
        let bad = StoreSpec {
            start_time_s: 0.055,
            ..spec
        };
        assert_eq!(
            store_separation(&dir.join("bad"), &bad, false, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-14: `orion flat-plate` writes the case, reports a missing run as 1 and a turbulence
    /// level out of range as 1.
    #[test]
    fn test_adv_14_flat_plate_command() {
        use meshing::flat_plate_transition::PlateSpec;
        let dir = std::env::temp_dir().join(format!("orion-plate-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = PlateSpec::default();
        assert_eq!(flat_plate(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").exists());
        assert_eq!(flat_plate(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = PlateSpec {
            tu_percent: 40.0,
            ..spec
        };
        assert_eq!(flat_plate(&dir, &bad, false), EXIT_OPERATIONAL_FAILURE);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-19: `orion actuator-disk` writes the case, reports a missing run as 1 and a thrust
    /// coefficient of 1 or more as 1.
    #[test]
    fn test_adv_19_actuator_disk_command() {
        use meshing::actuator_disk::DiskSpec;
        let dir = std::env::temp_dir().join(format!("orion-disk-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = DiskSpec::default();
        assert_eq!(actuator_disk(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("constant/fvOptions").exists());
        assert_eq!(actuator_disk(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = DiskSpec {
            thrust_coefficient: 1.0,
            ..spec
        };
        assert_eq!(actuator_disk(&dir, &bad, false), EXIT_OPERATIONAL_FAILURE);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-18, ADV-19, ADV-10: the three new case commands write their cases, name a missing run
    /// as exit 1, and reject bad inputs.
    #[test]
    fn test_adv_18_19_10_case_commands() {
        let base = std::env::temp_dir().join(format!("orion-adv-new-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&base).ok();
        let hover = base.join("hover");
        let spec = meshing::hover_rotor::HoverSpec::default();
        assert_eq!(hover_rotor(&hover, &spec, false), EXIT_SUCCESS);
        assert!(hover.join("constant/triSurface/blade1.stl").exists());
        assert_eq!(hover_rotor(&hover, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = meshing::hover_rotor::HoverSpec {
            rpm: 4000.0,
            ..spec
        };
        assert_eq!(
            hover_rotor(&base.join("hover-bad"), &bad, false),
            EXIT_OPERATIONAL_FAILURE
        );
        let line = base.join("line");
        let lspec = meshing::actuator_line::LineSpec::default();
        assert_eq!(actuator_line(&line, &lspec, false), EXIT_SUCCESS);
        assert!(line.join("constant/fvOptions").exists());
        assert_eq!(actuator_line(&line, &lspec, true), EXIT_OPERATIONAL_FAILURE);
        let ramp = base.join("ramp");
        let rspec = meshing::ramp_inlet::RampSpec::default();
        assert_eq!(ramp_inlet(&ramp, &rspec, false), EXIT_SUCCESS);
        assert!(ramp.join("system/blockMeshDict").exists());
        assert_eq!(ramp_inlet(&ramp, &rspec, true), EXIT_OPERATIONAL_FAILURE);
        // The analysis tool names a bad axis and a bad range, and a missing solved case.
        let free = (101_325.0, 300.0, 3.0);
        assert_eq!(
            inlet_analysis(&ramp, "w", 0.1, "y", "0,1", free, None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            inlet_analysis(&ramp, "x", 0.1, "y", "0;1", free, None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            inlet_analysis(&ramp, "x", 0.1, "y", "0,1", free, None),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&base).ok();
    }

    /// ADV-25: `orion falling-sphere` writes the case, reports a missing run as 1 and a sphere
    /// lighter than air as 1.
    #[test]
    fn test_adv_25_falling_sphere_command() {
        use meshing::falling_sphere::SphereSpec;
        let dir = std::env::temp_dir().join(format!("orion-sphere-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = SphereSpec::default();
        assert_eq!(falling_sphere(&dir, &spec, false, None), EXIT_SUCCESS);
        assert!(dir.join("constant/dynamicMeshDict").exists());
        assert_eq!(
            falling_sphere(&dir, &spec, true, None),
            EXIT_OPERATIONAL_FAILURE
        );
        let bad = SphereSpec {
            sphere_density_kg_m3: 1.0,
            ..spec
        };
        assert_eq!(
            falling_sphere(&dir, &bad, false, None),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-11: `orion nozzle-case` writes the case, reports a missing run as 1 and a pressure
    /// ratio that puts a shock in the nozzle as 1.
    #[test]
    fn test_adv_11_nozzle_case_command() {
        use meshing::nozzle_thrust::NozzleSpec;
        let dir = std::env::temp_dir().join(format!("orion-nozzle-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = NozzleSpec::default();
        assert_eq!(nozzle_case(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").exists());
        assert_eq!(nozzle_case(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = NozzleSpec {
            pressure_ratio: 1.5,
            ..spec
        };
        assert_eq!(nozzle_case(&dir, &bad, false), EXIT_OPERATIONAL_FAILURE);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-09: `orion pulse-case` writes the case, reports a missing run as 1 and an unknown
    /// outlet as 2.
    #[test]
    fn test_adv_09_pulse_case_command() {
        let dir = std::env::temp_dir().join(format!("orion-pulse-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(pulse_case(&dir, "non-reflecting", 1.0, false), EXIT_SUCCESS);
        assert!(dir.join("0/p").exists());
        assert_eq!(
            pulse_case(&dir, "non-reflecting", 1.0, true),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            pulse_case(&dir, "open", 1.0, false),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            pulse_case(&dir, "non-reflecting", -1.0, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-30: `orion porous-case` writes the case, refuses a 1-cell zone and reports a missing
    /// run as 1.
    #[test]
    fn test_adv_30_porous_case_command() {
        let dir = std::env::temp_dir().join(format!("orion-porous-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(
            porous_case(&dir, 1e6, 100.0, 0.2, None, 1.0, false),
            EXIT_SUCCESS
        );
        assert!(dir.join("system/fvOptions").exists());
        assert_eq!(
            porous_case(&dir, 1e6, 100.0, 0.2, None, 1.0, true),
            EXIT_OPERATIONAL_FAILURE
        );
        let thin = dir.join("thin");
        assert_eq!(
            porous_case(&thin, 0.0, 0.0, 0.005, Some(2.0), 3.0, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-17: `orion abl-case` writes the case and refuses a zero roughness.
    #[test]
    fn test_adv_17_abl_case_command() {
        use case_writer::abl::AblSpec;
        let dir = std::env::temp_dir().join(format!("orion-abl-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(abl_case(&dir, AblSpec::default()), EXIT_SUCCESS);
        assert!(dir.join("0/U").exists());
        let bad = dir.join("bad");
        let zero = AblSpec {
            z0_m: 0.0,
            ..AblSpec::default()
        };
        assert_eq!(abl_case(&bad, zero), EXIT_OPERATIONAL_FAILURE);
        assert!(!bad.exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-29: `orion heated-plate` writes the case, refuses a zero conductivity and reports a
    /// missing run as 1.
    #[test]
    fn test_adv_29_heated_plate_command() {
        use case_writer::heated_plate::HeatedPlateSpec;
        let dir = std::env::temp_dir().join(format!("orion-plate-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = HeatedPlateSpec::default();
        assert_eq!(heated_plate(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("0/solid/T").exists());
        assert_eq!(heated_plate(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = HeatedPlateSpec {
            solid_conductivity: 0.0,
            ..spec
        };
        assert_eq!(
            heated_plate(&dir.join("bad"), &bad, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-40: `orion venturi-case` writes the case, and a throat wider than the inlet exits 1
    /// and writes nothing.
    #[test]
    fn test_adv_40_venturi_case_command_writes_the_case_and_refuses_bad_input() {
        use case_writer::venturi::VenturiSpec;
        let dir = std::env::temp_dir().join(format!("orion-venturi-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(venturi_case(&dir, &VenturiSpec::default()), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").is_file());
        let bad =
            std::env::temp_dir().join(format!("orion-venturi-cli-bad-{}", std::process::id()));
        let wide = VenturiSpec {
            throat_diameter_m: 0.08,
            ..VenturiSpec::default()
        };
        assert_eq!(venturi_case(&bad, &wide), EXIT_OPERATIONAL_FAILURE);
        assert!(!bad.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// FAA-11: `orion ice-shape` on a case that has no droplet hits exits 1, names the next
    /// step and writes nothing; the command parses with its defaults.
    #[test]
    fn test_faa_11_ice_shape_command_names_the_problem_and_parses() {
        let dir = std::env::temp_dir().join(format!("orion-ice-cli-{}", std::process::id()));
        let out = dir.join("out");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            ice_shape(&dir, "wing", 880.0, &out),
            EXIT_OPERATIONAL_FAILURE
        );
        assert!(!out.exists());
        let parsed = Cli::try_parse_from([
            "orion",
            "ice-shape",
            "case",
            "--patch",
            "wing",
            "--out",
            "o",
        ])
        .expect("parses");
        assert!(matches!(
            parsed.command,
            Some(Command::IceShape { ice_density, .. }) if ice_density == 880.0
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-37: `orion flow-balance` on a folder with no result exits 1 and a bad density exits 2.
    #[test]
    fn test_adv_37_flow_balance_command_names_the_problem() {
        let dir = std::env::temp_dir().join(format!("orion-flow-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            flow_balance(&dir, 1000.0, false, None, None, None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            flow_balance(&dir, 0.0, false, None, None, None),
            EXIT_INVALID_INVOCATION
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-36: `orion pipe-case` writes the wedge case for water at Reynolds number 1000 and
    /// refuses a pipe with no diameter (exit 1) and an unknown fluid (exit 2), writing nothing.
    #[test]
    fn test_adv_36_pipe_case_command_writes_the_case_and_refuses_bad_input() {
        let dir = std::env::temp_dir().join(format!("orion-pipe-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // Re 1000 for water in a 50 mm pipe: U = Re mu / (rho D), Q = U A.
        let q = 1000.0 * 1.002e-3 / (998.2 * 0.05) * std::f64::consts::PI * 0.05 * 0.05 / 4.0;
        let ok = pipe_case(
            &dir,
            0.05,
            5.0,
            Some(q),
            None,
            Some("water"),
            None,
            None,
            0.0,
            None,
            false,
            Some(0.5),
        );
        assert_eq!(ok, EXIT_SUCCESS);
        // ADV-35: the scalar's field, scheme, solver and function object are in the case, and a
        // case that has not been solved has no balance (exit 1).
        assert!(dir.join("0/tracer").is_file());
        assert!(std::fs::read_to_string(dir.join("system/fvSchemes"))
            .unwrap()
            .contains("div(phi,tracer)"));
        assert!(std::fs::read_to_string(dir.join("system/controlDict"))
            .unwrap()
            .contains("scalarTransport"));
        assert_eq!(scalar_balance(&dir, "tracer"), EXIT_OPERATIONAL_FAILURE);
        // A power-law fluid (ADV-38) at a laminar flow rate.
        let pl = std::env::temp_dir().join(format!("orion-pipe-cli-pl-{}", std::process::id()));
        let q_pl = 0.15 * std::f64::consts::PI * 0.05 * 0.05 / 4.0;
        let code = pipe_case(
            &pl,
            0.05,
            3.0,
            Some(q_pl),
            None,
            None,
            Some(1000.0),
            None,
            0.0,
            Some((0.5, 0.6)),
            false,
            None,
        );
        assert_eq!(code, EXIT_SUCCESS);
        let transport = std::fs::read_to_string(pl.join("constant/transportProperties")).unwrap();
        assert!(transport.contains("powerLaw"));
        let _ = std::fs::remove_dir_all(&pl);
        assert!(dir.join("system/blockMeshDict").is_file());
        assert!(dir.join("0/U").is_file());
        let bad = std::env::temp_dir().join(format!("orion-pipe-cli-bad-{}", std::process::id()));
        assert_eq!(
            pipe_case(
                &bad,
                0.0,
                5.0,
                Some(q),
                None,
                None,
                None,
                None,
                0.0,
                None,
                false,
                None
            ),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            pipe_case(
                &bad,
                0.05,
                5.0,
                Some(q),
                None,
                Some("oil"),
                None,
                None,
                0.0,
                None,
                false,
                None
            ),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            pipe_case(&bad, 0.05, 5.0, None, None, None, None, None, 0.0, None, false, None),
            EXIT_INVALID_INVOCATION
        );
        assert!(!bad.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    /// NUM-08 / NUM-10: `compare-study` parses, and refuses an unknown setting, length unit or
    /// setup file with exit 2 before making or running anything.
    #[test]
    fn test_num_08_compare_study_parses_and_refuses_bad_input() {
        let cli = Cli::try_parse_from([
            "orion",
            "compare-study",
            "c",
            "--setup",
            "s.toml",
            "--vary",
            "schemes",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::CompareStudy { parallel: 1, .. })
        ));
        let none = std::path::Path::new("none");
        assert_eq!(
            compare_study(none, none, "mesh", "m", 1, None),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            compare_study(none, none, "schemes", "yd", 1, None),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            compare_study(none, none, "turbulence", "m", 1, None),
            EXIT_INVALID_INVOCATION
        );
    }
    use clap::Parser;

    /// `run-script sweep.toml` (relative to the current folder) still hands the backend full
    /// case paths — the real WSL2 bridge refuses a relative one.
    #[test]
    #[cfg_attr(not(windows), ignore = "uses Windows paths")]
    fn test_variants_dir_is_absolute_for_a_relative_sweep_path() {
        let dir = variants_dir_for(std::path::Path::new("sweep.toml"), "sweep").unwrap();
        assert!(dir.is_absolute(), "{}", dir.display());
        assert_eq!(dir, std::env::current_dir().unwrap().join("sweep-variants"));
        assert!(
            !dir.to_string_lossy().starts_with(r"\?\"),
            "{}",
            dir.display()
        );

        let nested = variants_dir_for(std::path::Path::new(r"studies\wing.toml"), "wing").unwrap();
        assert_eq!(
            nested,
            std::env::current_dir()
                .unwrap()
                .join("studies")
                .join("wing-variants")
        );
    }

    /// TOR-01-3Vko3rn: an invalid command line names what is wrong, then the usage hint
    /// TOR-01-WdZJz4m's scenario checks for.
    #[test]
    fn test_invalid_invocation_names_the_problem() {
        let message = |args: &[&str]| {
            let err = Cli::try_parse_from(args).expect_err("invalid");
            invalid_invocation_message(&err)
        };
        assert_eq!(
            message(&["orion", "--bogus"]),
            "Error: unknown option '--bogus'.\nTry 'orion --help' for usage."
        );
        let missing = message(&["orion", "run-script"]);
        assert!(
            missing.starts_with("Error: missing required argument"),
            "{missing}"
        );
        assert!(missing.contains("<FILE>"), "{missing}");
        let unknown = message(&["orion", "frobnicate"]);
        assert!(
            unknown.starts_with("Error: unknown command 'frobnicate'"),
            "{unknown}"
        );
    }

    /// An app-written case with no mesh yet (blockMeshDict + snappyHexMeshDict).
    fn unmeshed_case(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "orion-headless-gate-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        for file in ["blockMeshDict", "snappyHexMeshDict"] {
            std::fs::write(dir.join("system").join(file), "// dictionary\n").unwrap();
        }
        std::fs::write(dir.join("system/controlDict"), "endTime 10;\n").unwrap();
        // `write_case` always writes the geometry; here no face is named (unnamed region only).
        std::fs::create_dir_all(dir.join("constant/triSurface")).unwrap();
        std::fs::write(
            dir.join("constant/triSurface/geometry.stl"),
            "solid geometry\nendsolid geometry\n",
        )
        .unwrap();
        dir
    }

    /// TOR-02-EioUsOx / TOR-02-JUj2d4X (issue #55): a headless mesh where a named patch ended up
    /// with 0 faces fails the case with the Named patches problem, as the Mesh Workspace does.
    #[test]
    fn test_tor_02_eiousox_headless_mesh_fails_a_zero_face_named_patch() {
        use stub_backend::fixtures;
        let dir = unmeshed_case("named-patches");
        // Written by the app: its blockMeshDict carries the SI marker.
        std::fs::write(
            dir.join("system/blockMeshDict"),
            format!("{}\n", meshing::case_writer::SI_LENGTHS_MARKER),
        )
        .unwrap();
        std::fs::write(
            dir.join("constant/triSurface/geometry.stl"),
            "solid wing\nendsolid wing\n",
        )
        .unwrap();
        let mut backend = stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS))
            .with_program_files("checkMesh", fixtures::block_row_polymesh_files(6));
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(
            why.starts_with("the mesh failed the quality check 'Named patches' (see mesh.log): "),
            "{why}"
        );
        assert!(
            why.contains(&meshing::patch_faces::zero_faces_problem("wing")),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-JUj2d4X: when other checks fail too, the headless error names the Named patches
    /// failure (which no override can clear) rather than the first failed checkMesh check.
    #[test]
    fn test_tor_02_juj2d4x_headless_names_the_non_overridable_failure_first() {
        let dir = unmeshed_case("named-patches-first");
        std::fs::write(
            dir.join("system/blockMeshDict"),
            format!("{}\n", meshing::case_writer::SI_LENGTHS_MARKER),
        )
        .unwrap();
        std::fs::write(
            dir.join("constant/triSurface/geometry.stl"),
            "solid wing\nendsolid wing\n",
        )
        .unwrap();
        let mut backend = failing_checkmesh();
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(
            why.starts_with("the mesh failed the quality check 'Named patches' (see mesh.log): "),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PR #86 review: a prepared motorBike-style snappy case (its own `.obj`, no
    /// `geometry.stl`) meshes and passes the gate headless — nothing is named on S-01, so no
    /// Named patches check applies, as in the GUI.
    #[test]
    fn test_tor_04_mvwryn1_prepared_snappy_case_without_geometry_stl_passes() {
        use stub_backend::fixtures;
        let dir = unmeshed_case("motorbike");
        std::fs::remove_file(dir.join("constant/triSurface/geometry.stl")).unwrap();
        std::fs::write(
            dir.join("constant/triSurface/motorBike.obj"),
            "o motorBike\n",
        )
        .unwrap();
        let mut backend = stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS))
            .with_program_files("checkMesh", fixtures::block_row_polymesh_files(6));
        let log =
            headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).expect("passes the gate");
        assert_eq!(log, Some(dir.join("mesh.log")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A stop flag that is never set: the case runs to its end.
    fn no_stop() -> std::sync::atomic::AtomicBool {
        std::sync::atomic::AtomicBool::new(false)
    }

    /// Issue #92: a set stop flag (timeout or Ctrl+C) stops headless meshing — its process is
    /// cancelled, its log kept — and the case fails without its quality gate.
    #[test]
    fn test_issue_92_stopped_headless_mesh_fails_and_keeps_its_log() {
        for snappy in [true, false] {
            let dir = unmeshed_case(&format!("stopped-{snappy}"));
            if !snappy {
                std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
            }
            let mut backend = stub_backend::StubBackend::new().with_keeps_running();
            let running = backend.running_flag();
            let stop = std::sync::atomic::AtomicBool::new(true);
            let why = headless_mesh(&dir, &v11(), &mut backend, 64, &stop).unwrap_err();
            assert_eq!(why, "meshing was stopped (see mesh.log)");
            assert!(dir.join("mesh.log").is_file());
            assert!(
                !running.load(std::sync::atomic::Ordering::SeqCst),
                "process stopped"
            );
            assert!(
                !backend
                    .programs_started
                    .iter()
                    .any(|(p, _)| p == "checkMesh"),
                "{:?}",
                backend.programs_started
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// TOR-04-dOtQK8Z: every case that ran to completion (converged or not) leaves no error
    /// (exit 0); a case that failed, timed out or was cancelled gives an error naming how many
    /// and the next action (exit 1).
    #[test]
    fn test_tor_04_dotqk8z_unfinished_cases_message_per_outcome() {
        use run_control::sweep::{CaseOutcome, CaseStop};
        let case = |stopped: Option<CaseStop>, failed: bool, converged: bool| CaseOutcome {
            index: 0,
            dir: std::path::PathBuf::from(r"C:\s\case-0001"),
            failed,
            converged,
            started_at: std::time::SystemTime::now(),
            failure: None,
            log_path: None,
            mesh_log_path: None,
            stopped,
            inputs: None,
        };
        // Ran to completion, 2 of 3 not converged: no error.
        assert_eq!(
            unfinished_cases_message(&[
                case(None, false, false),
                case(None, false, true),
                case(None, false, false)
            ]),
            None
        );
        // One failed case (mesh gate, solver crash, refused start).
        assert_eq!(
            unfinished_cases_message(&[case(None, true, false), case(None, false, false)])
                .as_deref(),
            Some(
                "Error: the sweep did not run every case to completion: 1 failed. Each one's \
                 line above names the cause; fix the failed cases (their mesh.log and run.log \
                 are in each case folder), then run the sweep again."
            )
        );
        // One timed out.
        assert_eq!(
            unfinished_cases_message(&[case(Some(CaseStop::TimedOut), true, false)]).as_deref(),
            Some(
                "Error: the sweep did not run every case to completion: 1 timed out. Each one's \
                 line above names the cause; check the timed-out cases or raise \
                 case_timeout_minutes in the sweep file, then run the sweep again."
            )
        );
        // One cancelled.
        assert_eq!(
            unfinished_cases_message(&[case(Some(CaseStop::Cancelled), true, false)]).as_deref(),
            Some(
                "Error: the sweep did not run every case to completion: 1 cancelled by Ctrl+C. \
                 Each one's line above names the cause; run the sweep again to finish them."
            )
        );
        // A mix.
        let message = unfinished_cases_message(&[
            case(Some(CaseStop::TimedOut), true, false),
            case(Some(CaseStop::TimedOut), true, false),
            case(None, false, false),
            case(None, true, false),
            case(Some(CaseStop::Cancelled), true, false),
            case(Some(CaseStop::NotStarted), true, false),
        ])
        .expect("unfinished cases");
        assert_eq!(
            message,
            "Error: the sweep did not run every case to completion: 1 failed, 2 timed out, 1 \
             cancelled by Ctrl+C, 1 not started. Each one's line above names the cause; check \
             the timed-out cases or raise case_timeout_minutes in the sweep file, then run the \
             sweep again."
        );
    }

    fn v11() -> wsl2_bridge::OpenFoamInstallation {
        wsl2_bridge::OpenFoamInstallation::new(
            "Ubuntu",
            "/opt/openfoam11",
            wsl2_bridge::OpenFoamVersion::V11,
        )
    }

    /// The stub run of the 6-cell fixture mesh whose checkMesh fails three checks.
    fn failing_checkmesh() -> stub_backend::StubBackend {
        use stub_backend::fixtures;
        let mut files = fixtures::block_row_polymesh_files(6);
        files.push(fixtures::set_file("faceSet", "nonOrthoFaces", &[0]));
        files.push(fixtures::set_file("faceSet", "skewFaces", &[3]));
        files.push(fixtures::set_file("cellSet", "highAspectRatioCells", &[5]));
        stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_FAIL_3))
            .with_program_files("checkMesh", files)
    }

    /// TOR-04-MVwrYN1 (review fix): an unmeshed headless case is meshed by the shared mesher
    /// (`run_mesh_sequence`: blockMesh … checkMesh, in the resolved installation's
    /// distribution) and must pass the GUI's quality gate; its whole log is `mesh.log`.
    #[test]
    fn test_tor_04_mvwryn1_headless_mesh_uses_the_shared_mesher_and_gate() {
        use stub_backend::fixtures;
        let dir = unmeshed_case("pass");
        let mut backend = stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS))
            .with_program_files("checkMesh", fixtures::block_row_polymesh_files(6));
        let log =
            headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).expect("passes the gate");
        assert_eq!(log, Some(dir.join("mesh.log")));
        let programs: Vec<&str> = backend
            .programs_started
            .iter()
            .map(|(p, _)| p.as_str())
            .collect();
        assert_eq!(programs.first(), Some(&"blockMesh"));
        assert_eq!(programs.last(), Some(&"checkMesh"));
        let text = std::fs::read_to_string(dir.join("mesh.log")).unwrap();
        assert!(text.contains("=== checkMesh ==="), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #93: concurrent cases share the default meshing cores — divided, rounded down, at
    /// least 1 each — so together they never exceed the default.
    #[test]
    fn test_issue_93_mesh_cores_are_divided_between_concurrent_cases() {
        assert_eq!(mesh_cores_per_case(7, 1), 7);
        assert_eq!(mesh_cores_per_case(7, 2), 3);
        assert_eq!(mesh_cores_per_case(7, 3), 2);
        assert_eq!(mesh_cores_per_case(7, 4), 1);
        assert_eq!(mesh_cores_per_case(7, 20), 1);
        assert_eq!(mesh_cores_per_case(1, 1), 1);
        assert_eq!(mesh_cores_per_case(15, 4), 3);
        for default in 1..=64u32 {
            for cases in 1..=64usize {
                let each = mesh_cores_per_case(default, cases);
                assert!(each >= 1);
                if default as usize >= cases {
                    assert!(
                        each as usize * cases <= default as usize,
                        "{default}/{cases}"
                    );
                }
            }
        }
        // The cases that actually run at once: never more than the sweep has.
        assert_eq!(concurrent_cases(4, 20), 4);
        assert_eq!(concurrent_cases(8, 2), 2);
        assert_eq!(concurrent_cases(3, 0), 1);
    }

    /// Issue #93: headless meshing runs snappyHexMesh on the divided count — `-np <cores>` in
    /// parallel, or serially (issue #80) when a case is left with 1 core.
    #[test]
    fn test_issue_93_headless_mesh_uses_the_divided_core_count() {
        use stub_backend::fixtures;
        let default = wsl2_bridge::detected_default_core_count().expect("cores on Windows");
        for concurrent in [1usize, 2, 64] {
            let dir = unmeshed_case(&format!("cores-{concurrent}"));
            let mut backend = stub_backend::StubBackend::new()
                .with_exit_code(0)
                .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS))
                .with_program_files("checkMesh", fixtures::block_row_polymesh_files(6));
            headless_mesh(&dir, &v11(), &mut backend, concurrent, &no_stop())
                .expect("passes the gate");
            let each = mesh_cores_per_case(default, concurrent);
            let started = &backend.programs_started;
            if each == 1 {
                let programs: Vec<&str> = started.iter().map(|(p, _)| p.as_str()).collect();
                assert_eq!(
                    programs,
                    ["blockMesh", "snappyHexMesh", "checkMesh"],
                    "{concurrent}"
                );
            } else {
                let (program, args) = &started[2];
                assert_eq!(program, "mpirun");
                assert_eq!(
                    args[..2],
                    ["-np".to_string(), each.to_string()],
                    "{concurrent}"
                );
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Issue #94: an unmeshed case with a blockMeshDict and no snappyHexMeshDict (the pitzDaily
    /// tutorial with no `constant/polyMesh`) is meshed with blockMesh and must pass the same
    /// quality gate before its solver runs; snappyHexMesh never starts.
    #[test]
    fn test_tor_04_mvwryn1_block_mesh_only_case_is_meshed_before_solving() {
        use stub_backend::fixtures;
        let dir = unmeshed_case("block-only");
        std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
        std::fs::remove_dir_all(dir.join("constant/triSurface")).unwrap();
        let mut backend = stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS))
            .with_program_files("checkMesh", fixtures::block_row_polymesh_files(6));
        let log = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop())
            .expect("meshed and passes the gate");
        assert_eq!(log, Some(dir.join("mesh.log")));
        let programs: Vec<&str> = backend
            .programs_started
            .iter()
            .map(|(p, _)| p.as_str())
            .collect();
        assert_eq!(programs, ["blockMesh", "checkMesh"]);
        let _ = std::fs::remove_dir_all(&dir);

        // A failed gate still refuses the solve, and names the case's own blockMeshDict as the
        // thing to fix (PR #106 review: the app has no mesh settings for this case).
        let dir = unmeshed_case("block-only-fails");
        std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
        let mut backend = failing_checkmesh();
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(
            why.starts_with("the mesh failed the quality check '"),
            "{why}"
        );
        assert!(
            why.ends_with("; improve system/blockMeshDict, then run again"),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&dir);

        // blockMesh itself failing names system/blockMeshDict too.
        let dir = unmeshed_case("block-only-blockmesh-fails");
        std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
        let mut backend = stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_exit_code("blockMesh", 1);
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert_eq!(
            why,
            "meshing failed at blockMesh (see mesh.log); fix system/blockMeshDict, then run again"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PR #106 review: an unmeshed case with no system/blockMeshDict (an OpenFOAM 11 tutorial
    /// whose Allrun meshes it from `$FOAM_TUTORIALS/resources/blockMesh/<name>`) fails, naming
    /// where the dictionary goes; nothing runs.
    #[test]
    fn test_tor_04_mvwryn1_unmeshed_case_without_block_mesh_dict_is_refused() {
        let dir = unmeshed_case("no-dicts");
        std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
        std::fs::remove_file(dir.join("system/blockMeshDict")).unwrap();
        let mut backend = stub_backend::StubBackend::new().with_exit_code(0);
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(
            why.starts_with(
                "the case has no mesh and no system/blockMeshDict to make one; put the case's \
                 blockMeshDict in system/blockMeshDict"
            ),
            "{why}"
        );
        assert!(
            why.contains("$FOAM_TUTORIALS/resources/blockMesh/<name>"),
            "{why}"
        );
        assert!(backend.programs_started.is_empty());
        let _ = std::fs::remove_dir_all(&dir);

        // A case that has a mesh needs no dictionary: it is left as it is.
        let dir = unmeshed_case("meshed-no-dicts");
        std::fs::remove_file(dir.join("system/blockMeshDict")).unwrap();
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        std::fs::write(dir.join("constant/polyMesh/faces.gz"), "gz").unwrap();
        let mut backend = stub_backend::StubBackend::new().with_exit_code(0);
        assert_eq!(
            headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()),
            Ok(None)
        );
        assert!(backend.programs_started.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PR #106 review: a case whose only mesh is decomposed (`processor<N>/constant/polyMesh`,
    /// nothing in `constant/polyMesh`) is never re-meshed — meshing would delete the processor
    /// folders and their unreconstructed results. It fails naming the fix, and every processor
    /// folder and result is still there. BlockMesh-only and snappy cases alike.
    #[test]
    fn test_tor_04_mvwryn1_decomposed_mesh_is_not_re_meshed() {
        for (label, snappy) in [("decomposed-block", false), ("decomposed-snappy", true)] {
            let dir = unmeshed_case(label);
            if !snappy {
                std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
            }
            for n in 0..2 {
                let processor = dir.join(format!("processor{n}"));
                std::fs::create_dir_all(processor.join("constant/polyMesh")).unwrap();
                std::fs::write(processor.join("constant/polyMesh/faces"), "faces").unwrap();
                std::fs::create_dir_all(processor.join("100")).unwrap();
                std::fs::write(processor.join("100/U"), "result").unwrap();
            }
            let mut backend = stub_backend::StubBackend::new().with_exit_code(0);
            let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
            assert!(
                why.starts_with(
                    "the case has no mesh in constant/polyMesh but a decomposed one in \
                     processor0, and meshing it would delete the processor folders"
                ),
                "{label}: {why}"
            );
            assert!(why.contains("reconstructParMesh -constant"), "{why}");
            assert!(backend.programs_started.is_empty(), "{label}");
            for n in 0..2 {
                assert!(
                    dir.join(format!("processor{n}/100/U")).is_file(),
                    "{label}: results kept"
                );
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
        // Collated (OpenFOAM 11 `processors<N>`) too.
        let dir = unmeshed_case("decomposed-collated");
        std::fs::create_dir_all(dir.join("processors4/constant/polyMesh")).unwrap();
        std::fs::write(dir.join("processors4/constant/polyMesh/faces"), "faces").unwrap();
        let mut backend = stub_backend::StubBackend::new().with_exit_code(0);
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(why.contains("a decomposed one in processors4"), "{why}");
        assert!(backend.programs_started.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-MVwrYN1 (review fix): a mesh that fails the quality gate fails the headless case —
    /// naming the failing check — and its solver never starts.
    #[test]
    fn test_tor_04_mvwryn1_failed_quality_gate_refuses_to_solve() {
        let dir = unmeshed_case("gate-fails");
        let mut backend = failing_checkmesh();
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(
            why.starts_with("the mesh failed the quality check '"),
            "{why}"
        );
        assert!(why.contains("see mesh.log"), "{why}");
        assert!(dir.join("mesh.log").is_file());

        let _ = std::fs::remove_dir_all(&dir);

        // Through a sweep: the case fails and no solver starts.
        let dir = unmeshed_case("gate-fails-sweep");
        let observations = std::sync::Arc::new(std::sync::Mutex::new(None));
        let keep = std::sync::Arc::clone(&observations);
        let report = run_control::sweep::run_sweep_with(
            std::slice::from_ref(&dir),
            1,
            &v11(),
            move |_| {
                let backend = failing_checkmesh();
                *keep.lock().unwrap() = Some(backend.observations());
                Box::new(backend) as Box<dyn wsl2_bridge::Backend + Send>
            },
            |_| {},
            std::sync::Arc::new(|c, i, b, s| headless_mesh(c, i, b, 1, s)),
        );
        let case = &report.cases[0];
        assert!(case.failed);
        assert!(
            case.failure
                .as_deref()
                .unwrap_or_default()
                .starts_with("the mesh failed the quality check '"),
            "{:?}",
            case.failure
        );
        let obs = observations.lock().unwrap().clone().unwrap();
        let started: Vec<String> = obs
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.program.clone())
            .collect();
        assert!(
            !started.iter().any(|p| p == "foamRun"),
            "no solver: {started:?}"
        );
        assert_eq!(case.mesh_log_path, Some(dir.join("mesh.log")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
