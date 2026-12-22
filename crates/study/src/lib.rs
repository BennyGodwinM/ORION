//! Phase 6 parametric studies (PHY-24 to PHY-28): named parameters with units and ranges,
//! expressions between them, the study matrix (full factorial, one factor at a time, explicit
//! list), and the bindings from parameters to case settings (alpha and beta to the inflow
//! vector and the force axes together). Pure functions, no I/O: the GUI and the headless sweep
//! build on this.

pub mod bindings;
pub mod envelope;
pub mod expr;
pub mod matrix;
pub mod optimize;
pub mod parameters;
pub mod sampling;
pub mod surrogate;

pub use bindings::WindAxes;
pub use matrix::{Factor, StudyCase, StudyMatrix};
pub use parameters::{check_one, Hinge, Parameter, ParameterKind, ParameterSet};
