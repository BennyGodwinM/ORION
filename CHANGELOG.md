# Changelog

All notable changes to this project are documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/).

---

## [Unreleased]

### Changed
- Renamed the app from StokesFOAM to ORION (OpenFOAM Research and Integrated Optimization
  Navigator): window and About titles, the `orion` binary and CLI, `<name>.orion.json` project
  files, the `%APPDATA%\ORION` settings folder, `ORION_*` environment variables, the markers it
  writes into case files, and the docs. Old projects, settings, case markers and `STOKESFOAM_*`
  variables are still read (a `<name>.stokesfoam.json` project is renamed on first open).

### Added
- `INTERFACE-CONTRACT.md`: what ORION must implement for sibling tools, with reasons, source contract versions and priorities. Maintained by the interface-contracts project; documentation only.
- UIX-36: pick in the Geometry and Mesh 3D views in six modes (point, edge, face, cell,
  part, box region), with the selection highlighted on the frame of the click; a "Pick"
  button beside every entity input (material point, refinement boxes, transform pivot and
  mirror plane, refinement zone coordinates, cell set).

### Changed
### Fixed

---

## [0.1.0] — UNDER DEVELOPMENT

Initial development.
