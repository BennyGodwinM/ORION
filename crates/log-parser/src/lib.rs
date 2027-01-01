//! ARC-10: the log parser module. Reads an OpenFOAM solver log (`simpleFoam`, `pimpleFoam`,
//! `foamRun` and the other solvers ORION runs) into residual samples and judges convergence.
//! It depends only on the case writer (for the convergence criteria it writes), builds and
//! passes its unit tests alone, and the job runner (`run-control`) re-exports it as `run_control::residual`.

pub mod residual;
