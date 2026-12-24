pub mod axis_systems;
pub mod case_loader;
pub mod clip;
pub mod compact_mesh;
pub mod contours;
pub mod cut_plane;
pub mod derived_fields;
pub mod domain_balance;
pub mod field_reader;
pub mod flow_balance;
pub mod foam_files;
pub mod forces_reader;
pub mod fwh;
pub mod inlet_analysis;
pub mod iso_surface;
pub mod line_plot;
pub mod nonphysical;
pub mod pdf;
pub mod pdf_chart;
pub mod periodicity_check;
pub mod poly_mesh;
pub mod probes;
pub mod provenance;
pub mod reconstruct_marker;
pub mod report;
pub mod rotor_performance;
pub mod run_compare;
pub mod shock_surface;
pub mod slice;
pub mod spectrum;
pub mod streamlines;
pub mod surface_loads;
pub mod surface_pressure;
pub mod surface_values;
pub mod symmetry_check;
pub mod vector_glyphs;
pub mod volume_render;
pub mod vtk_export;
pub mod wall_heat;
pub mod wall_treatment;
pub mod y_plus;

#[derive(Clone, Debug, PartialEq)]
pub enum PostProcessingError {
    /// The parsers' own "this text ends early or holds an unreadable value", before the caller
    /// that knows the file names it (`foam_files::name_incomplete`). Issue #151: it never
    /// reaches a user without a file — the readers turn it into a `File` error.
    Incomplete,
    /// Issue #151: a mesh or result file that could not be read, typed by what is wrong
    /// (`FileErrorKind`), naming the file relative to the case, the cause, and the next action.
    File(foam_files::FileError),
}

impl From<foam_files::FileError> for PostProcessingError {
    fn from(error: foam_files::FileError) -> Self {
        PostProcessingError::File(error)
    }
}
