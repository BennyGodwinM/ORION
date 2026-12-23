# ORION project file format

## Purpose and scope

This document specifies the files that store an ORION project (requirement ARC-08). It describes what the current code reads and writes.

A project lives in one folder. Its main file is `<name>.orion.json`, a UTF-8 JSON file. Other files beside it hold histories and records (see "Sidecar files").

The current format version is **1**. Version **0** means a file with no `format_version` key. That covers StokesFOAM-era `<name>.stokesfoam.json` files and early `<name>.orion.json` files.

A project name is not empty, does not contain `\ / : * ? " < > |` or control characters, and does not end with a period.

## The envelope

A saved project file is one JSON object with these keys.

| Key | Type | Content |
| --- | --- | --- |
| `saved_at_unix_ns` | unsigned integer | When the file was written, in nanoseconds since the Unix epoch. One background writer gives strictly increasing values. |
| `state` | object | The project state (see below). |
| `format_version` | unsigned integer | The format version, currently 1. |
| `sha256` | string | Checksum: 64 lowercase hex digits. |

```json
{"format_version":1,"saved_at_unix_ns":1797984000000000000,"sha256":"<64 hex digits>","state":{"project":{"name":"Wing Study","units":"Meters"},"geometry":{},"mesh":{}}}
```

The skeleton shows the layout only. Its `geometry` and `mesh` objects lack required fields.

Recovery files and kept versions use the same envelope.

A roll-back or change suppression rewrites the project file with the same envelope (version and checksum included).

### How the checksum is computed

1. Build the JSON object with `saved_at_unix_ns`, `state` and `format_version`.
2. Serialize it as compact JSON (no added whitespace), with the keys of every object in sorted order.
3. Take the SHA-256 of those bytes and write it as lowercase hex under `sha256`.

The file itself is that object, including `sha256`, written as compact JSON. Writes are atomic: a temporary file is written, flushed and renamed over the target.

### How the checksum is checked

A file is treated as an envelope if it is a JSON object with any of the keys `saved_at_unix_ns`, `state` or `sha256`. The reader then does this:

- If `sha256` is a string, it removes that key, serializes the rest as above and compares. A mismatch means the file is damaged.
- If `sha256` is present but not a string, the file is damaged.
- If there is no `sha256`, the object must have exactly two keys. This is the form written before checksums existed. Any other key count is damaged.

The reader parses the JSON and serializes it again before hashing, so whitespace and key order in the file do not affect the check.

A file that is not such an envelope is read as a bare `state` object (the oldest form). Its save time is then the file's modification time.

A file created by New Project is written in the same envelope, with the current format version and a checksum, holding the default state with the project's name and unit. It is complete before the first save.

## The state object

"Required" means a file without the field cannot be read. "Optional" means it may be absent or `null` and reads as none. "Default" gives the value used when the field is absent.

Lengths are in the project's length unit unless a field name says otherwise. Fields ending in `_text` hold what the user typed, as a string.

An enum value is written as its variant name string (for example `"Meters"`). A variant that carries data is written as an object with one key, the variant name.

The reader ignores keys it does not know within a file of the current format or older. A file of a newer format is refused (see "Newer files").

After parsing, ORION validates the state and rejects the file if a check fails. The checks include: the project name is valid; history file names match the project name; patch names are valid OpenFOAM words; mesh indices are in range; patches exist only with a mesh; geometry numbers are finite; core counts are 1 to 256; `step_index` is 0 to 3; `chord_m` is positive.

### `project` (required key, may be `null`)

- `name`: project name. Required.
- `units`: `Millimeters`, `Centimeters`, `Meters`, `Inches` or `Feet`. Required.

### `geometry` (required)

- `imported_mesh`: the triangle surface. Optional.
  - `vertices`: list of `[x, y, z]`. `triangles`: list of three vertex indices. Both required within the mesh.
- `imported_file_name`: name of the imported file. Optional.
- `watertight_loop_count`: integer. Required.
- `repair_report`: result of the last repair. Optional.
  - `loops_fixed`, `volume_before`, `volume_after`, `remaining_open_loops`: required.
  - `duplicates_removed`, `degenerates_removed`, `normals_flipped`: default 0.
- `wrap_report`: the last surface wrap, as a two-item array `[report, unit]`. Optional.
  - Report: `largest_deviation` and `remaining_open_loops` required; `wrapped_to_original` and `original_to_wrapped` default 0.
  - Unit: a `units` value.
- `patches.patches`: named surface patches. Required.
  - `name`: patch name. Required.
  - `face_indices`: triangle indices. Required.
  - `kind`: `Wall`, `Inlet`, `Outlet` or `Symmetry`. Default `Wall`.
- `domain`: the flow domain. Required.
  - `upstream_chords`, `downstream_chords`: size in chord lengths. Required.
  - `shape`: `Box`, `Cylinder` or `HalfSpace`. Default `Box`.
- `refinement_boxes`: list of `center` and `half_extents` triples. Required.
- `material_point`: `[x, y, z]`. Default zero.
- `transforms`: transforms applied since import, in order. Default empty. Each is `Scale` (`factors`, `center`), `Translate` (`offset`), `Rotate` (`axis`, `degrees`, `center`) or `Mirror` (`axis`, `offset`).

### `mesh` (required)

- `last_outcome`: result of the last mesh run. Optional.
  - `stage_failed`: the stage that failed. Optional.
  - `failure_cause`: why it failed. Optional.
  - `log_text`: run log. `checks`: quality checks. `cancelled`: bool. All required.
  - `layer_coverage`: per-patch boundary layer results. Default empty. In each, `patch` and `percent` are required; `faces`, `average_layers`, `thickness_m` default 0.
  - `snappy_processes`: process count. Optional.
  - Each check: `name`, `value`, `limit`, `passed`, `failed_cells` required; `value_text` default empty; `overridable_blocked` default false; `failed_cells_problem`, `problem`, `advisory` optional.
- `override_recorded`: the user recorded a mesh quality override. Required.
- `mesh_settings`: snappyHexMesh settings. Default when absent. All its fields are defaulted or optional:
  - `base_cell_size`: optional. `base_cell_size_derived`: default false.
  - `surface_levels`: per patch `patch`, `min`, `max` (required) and `derived` (default false). Default empty.
  - `zones`: refinement zones, each a `shape` (`Box`, `Sphere`, `Cylinder` or `ClosedSurface`) and a `level`. Default empty.
  - `geometry_box_levels`: levels of the geometry refinement boxes, entries may be `null`. Default empty.
  - `layers`: `n_surface_layers`, `expansion_ratio`, `final_layer_thickness`, `min_thickness` (required within it) and `first_layer_thickness_m` (optional). Default values when absent.
  - `shells`: `inner_distance`, `growth_ratio`, `count`. Optional.
  - `feature_angle_deg`: optional.
  - `stages`: `castellated`, `snap`, `add_layers`, each default true.
  - `polyhedral`, `export_vtk`: default false.
  - `rotor_zone`: a rotating cylinder of cells (`name`, `origin`, `axis`, `radius`, `extent`, `rotation` as `Rpm` or `RadPerSecond`, `non_rotating_patches`). Optional.
  - `ami_zones`: each a `zone` like `rotor_zone` and an `interface_level` (defaulted). Default empty.
  - `adaptive`: adaptive refinement settings. Optional.
  - `tuning`: snap and layer iteration controls. Default values when absent.
  - `surface_level_min`, `surface_level_max`: old keys. They are read and never written.
- `material_point`: the point the last mesh run checked. Default zero.
- `num_cores`: project core count. Optional.
- `disk_stamp`: stamp of the mesh files when the outcome was made. Optional.
- `built_from`: case inputs the mesh was built from (`fingerprint`, `inputs`). Optional. `inputs` is free-form JSON.
- `out_of_date`: set when the mesh no longer matches the case (`change_id`, `description`, and optional `how`: `Suppressed` or `RolledBack`). Optional.

### `case_setup` (default when absent)

- `wizard`: the Case Setup Wizard's inputs (below).
- `step_index`: current wizard step, 0 to 3. Required.
- `solved`: bool. Required.
- `chord_m`: chord length in metres. Optional.
- `written_stamp`: stamp of the files Case Setup wrote. Optional.

Within `case_setup.wizard`:

- `solver_family`: the chosen solver family. Optional.
- `patch_roles`: required. Each has `patch_name` (required), `mesh_patch_type`, `role` (`Inlet`, `Outlet`, `Wall`, `Freestream`), `velocity_condition` and `pressure_condition` (all optional).
- `inlet_velocity_text`, `turbulence_intensity_text`, `turbulence_length_scale_text`, `kinematic_viscosity_text`: required.
- `schemes`: required: `turbulence_model`, `div_scheme`, `grad_scheme`, `laplacian_scheme`.
- `reference_length_text`, `reference_area_text`, `freestream_density_text`, `drag_direction_text`, `lift_direction_text`, `reference_pressure_text`: default empty.
- `moment_centre_text`: three strings, default empty.
- `force_monitoring`, `reference_lengths_in_project_unit`: default false.
- `force_axes_typed`: default true.
- `unit_system`: `Si` or `Imperial`. Default `Si`.
- `controls`: flow angles and solver controls (angles, iterations, residuals, relaxation, `simplec`, time stepping, `time_scheme`). Each field is defaulted.
- `raw_overrides`: map of string to string. Default empty.
- `function_objects`: optional function object choices. Each field is defaulted.
- `wall_treatment`: `WallFunctions` (default) or `ResolveWall`.

These wizard fields are written only when set to a non-default value. All are defaulted on read, and they are not in the key list below:

- `physics`: physics model choice.
- `initial_condition`: initial condition, default uniform.
- `map_source`: path of a source to map fields from.
- `linear_solvers`: linear solver preset.
- `freestream_temperature_text`, `freestream_pressure_text`, `gravity_text`, `wall_temperature_text`, `fuel_mass_fraction_text`, `ignition_temperature_text`: strings.
- `les`, `des`: LES and DES settings.
- `imported_chemistry`: imported chemistry data.

### `run` (default when absent)

- `num_cores`: solver core count. Optional.

### `history_files` (optional)

- `change_history`: file name, always `<name>.history.jsonl`.
- `run_history`: file name, always `<name>.runs.json`.

### `parameters` (default when absent)

- `parameters`: study parameters in the order made. Each has `name`, `kind`, `value`, `min`, `max` (required) and optional `expression` and `hinge`. The last two are written only when set and are not in the key list.
  - `kind`: `Velocity`, `Mach`, `Altitude`, `Alpha`, `Beta`, `Gamma`, `Aileron`, `Flap`, `Elevator`, `Rudder`, `Gear` or `BladePitch`.
  - `hinge`: `patch`, `point_m`, `axis`, and optional `blades`, `rotor_point_m`, `rotor_axis`.
- `warm_start`: bool, default false. Written only when true.

### `study_matrix` (optional)

One of:

- `FullFactorial`: `factors`, each a `parameter` name and a list of `values`.
- `OneAtATime`: `factors`, as above.
- `Explicit`: `cases` (each a map from parameter name to number) and optional `labels` (one per case).

## Complete key list

One `path: kind` line per key. `[]` marks array items. This is the key tree of a fully populated state; keys written only when set to a non-default value may be missing from it (see above). In map-like values such as `built_from.inputs` and `Explicit.cases[]`, the listed keys are examples.

```text
case_setup: object
case_setup.chord_m: float
case_setup.solved: bool
case_setup.step_index: integer
case_setup.wizard: object
case_setup.wizard.controls: object
case_setup.wizard.controls.adjust_time_step: bool
case_setup.wizard.controls.angle_of_attack_text: string
case_setup.wizard.controls.end_time_text: string
case_setup.wizard.controls.iterations_text: string
case_setup.wizard.controls.max_courant_text: string
case_setup.wizard.controls.relaxation_p_text: string
case_setup.wizard.controls.relaxation_turbulence_text: string
case_setup.wizard.controls.relaxation_u_text: string
case_setup.wizard.controls.residual_p_text: string
case_setup.wizard.controls.residual_turbulence_text: string
case_setup.wizard.controls.residual_u_text: string
case_setup.wizard.controls.sideslip_text: string
case_setup.wizard.controls.simplec: bool
case_setup.wizard.controls.time_scheme: string
case_setup.wizard.controls.time_step_text: string
case_setup.wizard.controls.write_interval_text: string
case_setup.wizard.drag_direction_text: string
case_setup.wizard.force_axes_typed: bool
case_setup.wizard.force_monitoring: bool
case_setup.wizard.freestream_density_text: string
case_setup.wizard.function_objects: object
case_setup.wizard.function_objects.field_average: bool
case_setup.wizard.function_objects.field_min_max: bool
case_setup.wizard.function_objects.probe_locations_text: string
case_setup.wizard.function_objects.probes: bool
case_setup.wizard.function_objects.residuals: bool
case_setup.wizard.function_objects.surface_averages: bool
case_setup.wizard.function_objects.surface_sampling: bool
case_setup.wizard.inlet_velocity_text: string
case_setup.wizard.kinematic_viscosity_text: string
case_setup.wizard.lift_direction_text: string
case_setup.wizard.moment_centre_text: array
case_setup.wizard.moment_centre_text[]: string
case_setup.wizard.patch_roles: array
case_setup.wizard.patch_roles[]: object
case_setup.wizard.patch_roles[].mesh_patch_type: string
case_setup.wizard.patch_roles[].patch_name: string
case_setup.wizard.patch_roles[].pressure_condition: string
case_setup.wizard.patch_roles[].role: string
case_setup.wizard.patch_roles[].velocity_condition: string
case_setup.wizard.raw_overrides: object
case_setup.wizard.reference_area_text: string
case_setup.wizard.reference_length_text: string
case_setup.wizard.reference_lengths_in_project_unit: bool
case_setup.wizard.reference_pressure_text: string
case_setup.wizard.schemes: object
case_setup.wizard.schemes.div_scheme: string
case_setup.wizard.schemes.grad_scheme: string
case_setup.wizard.schemes.laplacian_scheme: string
case_setup.wizard.schemes.turbulence_model: string
case_setup.wizard.solver_family: string
case_setup.wizard.surroundings_temperature_text: string
case_setup.wizard.turbulence_intensity_text: string
case_setup.wizard.turbulence_length_scale_text: string
case_setup.wizard.unit_system: string
case_setup.wizard.wall_emissivity_text: string
case_setup.wizard.wall_thermal: string
case_setup.wizard.wall_treatment: string
case_setup.written_stamp: integer
geometry: object
geometry.domain: object
geometry.domain.downstream_chords: float
geometry.domain.shape: string
geometry.domain.upstream_chords: float
geometry.imported_file_name: string
geometry.imported_mesh: object
geometry.imported_mesh.triangles: array
geometry.imported_mesh.triangles[]: array
geometry.imported_mesh.triangles[][]: integer
geometry.imported_mesh.vertices: array
geometry.imported_mesh.vertices[]: array
geometry.imported_mesh.vertices[][]: float
geometry.material_point: array
geometry.material_point[]: float
geometry.patches: object
geometry.patches.patches: array
geometry.patches.patches[]: object
geometry.patches.patches[].face_indices: array
geometry.patches.patches[].face_indices[]: integer
geometry.patches.patches[].kind: string
geometry.patches.patches[].name: string
geometry.refinement_boxes: array
geometry.refinement_boxes[]: object
geometry.refinement_boxes[].center: array
geometry.refinement_boxes[].center[]: float
geometry.refinement_boxes[].half_extents: array
geometry.refinement_boxes[].half_extents[]: float
geometry.repair_report: object
geometry.repair_report.degenerates_removed: integer
geometry.repair_report.duplicates_removed: integer
geometry.repair_report.loops_fixed: integer
geometry.repair_report.normals_flipped: integer
geometry.repair_report.remaining_open_loops: integer
geometry.repair_report.volume_after: float
geometry.repair_report.volume_before: float
geometry.transforms: array
geometry.transforms[]: object
geometry.transforms[].Mirror: object
geometry.transforms[].Mirror.axis: string
geometry.transforms[].Mirror.offset: float
geometry.transforms[].Rotate: object
geometry.transforms[].Rotate.axis: string
geometry.transforms[].Rotate.center: array
geometry.transforms[].Rotate.center[]: float
geometry.transforms[].Rotate.degrees: float
geometry.transforms[].Scale: object
geometry.transforms[].Scale.center: array
geometry.transforms[].Scale.center[]: float
geometry.transforms[].Scale.factors: array
geometry.transforms[].Scale.factors[]: float
geometry.transforms[].Translate: object
geometry.transforms[].Translate.offset: array
geometry.transforms[].Translate.offset[]: float
geometry.watertight_loop_count: integer
geometry.wrap_report: array
geometry.wrap_report[]: object|string
geometry.wrap_report[].largest_deviation: float
geometry.wrap_report[].original_to_wrapped: float
geometry.wrap_report[].remaining_open_loops: integer
geometry.wrap_report[].wrapped_to_original: float
history_files: object
history_files.change_history: string
history_files.run_history: string
mesh: object
mesh.built_from: object
mesh.built_from.fingerprint: string
mesh.built_from.inputs: object
mesh.built_from.inputs.geometry: object
mesh.built_from.inputs.geometry.domain: object
mesh.built_from.inputs.geometry.domain.upstream_chords: float
mesh.built_from.inputs.mesh_settings: object
mesh.built_from.inputs.mesh_settings.base_cell_size: float
mesh.disk_stamp: integer
mesh.last_outcome: object
mesh.last_outcome.cancelled: bool
mesh.last_outcome.checks: array
mesh.last_outcome.checks[]: object
mesh.last_outcome.checks[].advisory: bool
mesh.last_outcome.checks[].failed_cells: array
mesh.last_outcome.checks[].failed_cells[]: integer
mesh.last_outcome.checks[].failed_cells_problem: string
mesh.last_outcome.checks[].limit: string
mesh.last_outcome.checks[].name: string
mesh.last_outcome.checks[].overridable_blocked: bool
mesh.last_outcome.checks[].passed: bool
mesh.last_outcome.checks[].problem: string
mesh.last_outcome.checks[].value: float
mesh.last_outcome.checks[].value_text: string
mesh.last_outcome.failure_cause: object
mesh.last_outcome.failure_cause.CouldNotStart: string
mesh.last_outcome.failure_cause.DistributionUnreachable: object
mesh.last_outcome.failure_cause.DistributionUnreachable.distribution: string
mesh.last_outcome.failure_cause.QualityReportUnreadable: string
mesh.last_outcome.failure_cause.Setup: string
mesh.last_outcome.layer_coverage: array
mesh.last_outcome.layer_coverage[]: object
mesh.last_outcome.layer_coverage[].average_layers: float
mesh.last_outcome.layer_coverage[].faces: integer
mesh.last_outcome.layer_coverage[].patch: string
mesh.last_outcome.layer_coverage[].percent: float
mesh.last_outcome.layer_coverage[].thickness_m: float
mesh.last_outcome.log_text: string
mesh.last_outcome.snappy_processes: integer
mesh.last_outcome.stage_failed: string
mesh.material_point: array
mesh.material_point[]: float
mesh.mesh_settings: object
mesh.mesh_settings.adaptive: object
mesh.mesh_settings.adaptive.buffer_layers: integer
mesh.mesh_settings.adaptive.field: string
mesh.mesh_settings.adaptive.fluxes: array
mesh.mesh_settings.adaptive.fluxes[]: array
mesh.mesh_settings.adaptive.fluxes[][]: string
mesh.mesh_settings.adaptive.lower: float
mesh.mesh_settings.adaptive.max_cells: integer
mesh.mesh_settings.adaptive.max_levels: integer
mesh.mesh_settings.adaptive.refine_interval: integer
mesh.mesh_settings.adaptive.unrefine_below: float
mesh.mesh_settings.adaptive.upper: float
mesh.mesh_settings.ami_zones: array
mesh.mesh_settings.ami_zones[]: object
mesh.mesh_settings.ami_zones[].interface_level: integer
mesh.mesh_settings.ami_zones[].zone: object
mesh.mesh_settings.ami_zones[].zone.axis: array
mesh.mesh_settings.ami_zones[].zone.axis[]: float
mesh.mesh_settings.ami_zones[].zone.extent: float
mesh.mesh_settings.ami_zones[].zone.name: string
mesh.mesh_settings.ami_zones[].zone.non_rotating_patches: array
mesh.mesh_settings.ami_zones[].zone.non_rotating_patches[]: string
mesh.mesh_settings.ami_zones[].zone.origin: array
mesh.mesh_settings.ami_zones[].zone.origin[]: float
mesh.mesh_settings.ami_zones[].zone.radius: float
mesh.mesh_settings.ami_zones[].zone.rotation: object
mesh.mesh_settings.ami_zones[].zone.rotation.RadPerSecond: float
mesh.mesh_settings.base_cell_size: float
mesh.mesh_settings.base_cell_size_derived: bool
mesh.mesh_settings.export_vtk: bool
mesh.mesh_settings.feature_angle_deg: float
mesh.mesh_settings.geometry_box_levels: array
mesh.mesh_settings.geometry_box_levels[]: integer
mesh.mesh_settings.layers: object
mesh.mesh_settings.layers.expansion_ratio: float
mesh.mesh_settings.layers.final_layer_thickness: float
mesh.mesh_settings.layers.first_layer_thickness_m: float
mesh.mesh_settings.layers.min_thickness: float
mesh.mesh_settings.layers.n_surface_layers: integer
mesh.mesh_settings.polyhedral: bool
mesh.mesh_settings.rotor_zone: object
mesh.mesh_settings.rotor_zone.axis: array
mesh.mesh_settings.rotor_zone.axis[]: float
mesh.mesh_settings.rotor_zone.extent: float
mesh.mesh_settings.rotor_zone.name: string
mesh.mesh_settings.rotor_zone.non_rotating_patches: array
mesh.mesh_settings.rotor_zone.non_rotating_patches[]: string
mesh.mesh_settings.rotor_zone.origin: array
mesh.mesh_settings.rotor_zone.origin[]: float
mesh.mesh_settings.rotor_zone.radius: float
mesh.mesh_settings.rotor_zone.rotation: object
mesh.mesh_settings.rotor_zone.rotation.RadPerSecond: float
mesh.mesh_settings.rotor_zone.rotation.Rpm: float
mesh.mesh_settings.shells: object
mesh.mesh_settings.shells.count: integer
mesh.mesh_settings.shells.growth_ratio: float
mesh.mesh_settings.shells.inner_distance: float
mesh.mesh_settings.stages: object
mesh.mesh_settings.stages.add_layers: bool
mesh.mesh_settings.stages.castellated: bool
mesh.mesh_settings.stages.snap: bool
mesh.mesh_settings.surface_levels: array
mesh.mesh_settings.surface_levels[]: object
mesh.mesh_settings.surface_levels[].derived: bool
mesh.mesh_settings.surface_levels[].max: integer
mesh.mesh_settings.surface_levels[].min: integer
mesh.mesh_settings.surface_levels[].patch: string
mesh.mesh_settings.tuning: object
mesh.mesh_settings.tuning.layer_feature_angle_deg: integer
mesh.mesh_settings.tuning.layer_relax_iter: integer
mesh.mesh_settings.tuning.n_feature_snap_iter: integer
mesh.mesh_settings.tuning.n_relax_iter: integer
mesh.mesh_settings.tuning.n_smooth_patch: integer
mesh.mesh_settings.tuning.n_solve_iter: integer
mesh.mesh_settings.tuning.relaxed_quality: bool
mesh.mesh_settings.zones: array
mesh.mesh_settings.zones[]: object
mesh.mesh_settings.zones[].level: integer
mesh.mesh_settings.zones[].shape: object
mesh.mesh_settings.zones[].shape.Box: object
mesh.mesh_settings.zones[].shape.Box.max: array
mesh.mesh_settings.zones[].shape.Box.max[]: float
mesh.mesh_settings.zones[].shape.Box.min: array
mesh.mesh_settings.zones[].shape.Box.min[]: float
mesh.mesh_settings.zones[].shape.ClosedSurface: object
mesh.mesh_settings.zones[].shape.ClosedSurface.source: string
mesh.mesh_settings.zones[].shape.Cylinder: object
mesh.mesh_settings.zones[].shape.Cylinder.point1: array
mesh.mesh_settings.zones[].shape.Cylinder.point1[]: float
mesh.mesh_settings.zones[].shape.Cylinder.point2: array
mesh.mesh_settings.zones[].shape.Cylinder.point2[]: float
mesh.mesh_settings.zones[].shape.Cylinder.radius: float
mesh.mesh_settings.zones[].shape.Sphere: object
mesh.mesh_settings.zones[].shape.Sphere.centre: array
mesh.mesh_settings.zones[].shape.Sphere.centre[]: float
mesh.mesh_settings.zones[].shape.Sphere.radius: float
mesh.num_cores: integer
mesh.out_of_date: object
mesh.out_of_date.change_id: integer
mesh.out_of_date.description: string
mesh.out_of_date.how: string
mesh.override_recorded: bool
parameters: object
parameters.parameters: array
parameters.parameters[]: object
parameters.parameters[].kind: string
parameters.parameters[].max: float
parameters.parameters[].min: float
parameters.parameters[].name: string
parameters.parameters[].value: float
parameters.warm_start: bool
project: object
project.name: string
project.units: string
run: object
run.num_cores: integer
study_matrix: object
study_matrix.Explicit: object
study_matrix.Explicit.cases: array
study_matrix.Explicit.cases[]: object
study_matrix.Explicit.cases[].alpha: float
study_matrix.Explicit.labels: array
study_matrix.Explicit.labels[]: string
study_matrix.FullFactorial: object
study_matrix.FullFactorial.factors: array
study_matrix.FullFactorial.factors[]: object
study_matrix.FullFactorial.factors[].parameter: string
study_matrix.FullFactorial.factors[].values: array
study_matrix.FullFactorial.factors[].values[]: float
study_matrix.OneAtATime: object
study_matrix.OneAtATime.factors: array
study_matrix.OneAtATime.factors[]: object
study_matrix.OneAtATime.factors[].parameter: string
study_matrix.OneAtATime.factors[].values: array
study_matrix.OneAtATime.factors[].values[]: float
```

## Sidecar files

All names are relative to the project folder.

| Name | Content |
| --- | --- |
| `<name>.history.jsonl` | Change history, one JSON entry per line, appended. |
| `<name>.history-behind.json` | Marker naming edits the change history is missing. |
| `<name>.runs.json` | Run history, a JSON object with a `records` array, updated in place. |
| `<name>.convergence.json` | Convergence studies. |
| `<name>.credibility.json` | Credibility record. |
| `<name>.marking.json` | Handling marking: distribution statement, export-control and CUI flags. |
| `<name>.notes.json` | Notes and tags on the project, study cases and runs. |
| `<name>.cad-link.json` | Path and stamp (size, time, SHA-256) of the linked CAD file. |
| `<name>.openfoam.json` | The OpenFOAM installation this project uses. |
| `<name>.orion.json.lock` | Lock file held while the project is open; holds the process id. |
| `<name>.rollback-journal.json` | Journal of an unfinished roll-back, used to undo it at next open. |
| `recovery/<name>.recovery-a.json`, `recovery/<name>.recovery-b.json` | Autosave copies, in the envelope format. Older builds wrote them beside the project file; those are still read. |
| `<name>.versions/` | Kept copies of the project file: `autosave-<stamp>.json` (last 10) and `save-<stamp>.json` (last 5), with a 20-digit stamp. |
| `<name>.snapshots/` | Snapshot store for roll-back: `objects/<sha256>`, `entries/<n>.json`, `deltas/<n>.json`. |
| `<name>.study/` | Study case folders. |
| `<name>.case/` | The OpenFOAM case folder. |
| `backups/<file name>.v<version>-<YYYYMMDDTHHMMSSZ>.bak` | Copies taken before migration. |

## Versioning and compatibility

### When the version is raised

The format version is raised, together with a migration step, when the file format changes. A new field that has a default does not raise it. A renamed or removed field or variant needs a serde alias or a migration.

### Migration and backup

Opening a project checks, before anything is changed, whether it needs migration. It does if the file has the legacy name, or its `format_version` is below 1 (a missing key counts as 0).

1. The file is first copied byte for byte into `backups/`. An existing backup is never overwritten.
2. If the backup fails, the project is not opened and nothing is changed.
3. A `<name>.stokesfoam.json` file and its lock file are then renamed to the ORION names. This does not happen if a `<name>.orion.json` exists or another window holds the old lock.

The file content is converted only when it is next saved, which writes the current envelope and version.

### Older files

Golden files written by earlier builds are kept in `crates/app/tests/golden/`. Tests open each one with current code and check every field. `test_arc_08_version_n_files_open_and_save_in_n_plus_1_with_no_data_loss` opens every version 0 golden project file, saves it with the current build and checks that every value of the old `state` is in the new file unchanged (an `f32` field written as its exact `f64` widening counts as unchanged) and that the new file says version 1.

Fields kept only for older files: `mesh.mesh_settings.surface_level_min` and `surface_level_max` held one refinement level pair for every surface before per-patch levels existed. They are read, carried over to each patch when the Mesh tab next shows the geometry, and written again only until then, so a save before that loses nothing. They are not in the complete key list because a current project never has them. Schema tests compare the current key tree with `crates/app/tests/golden/schema/` and fail on any added, removed, renamed or retyped key. See `crates/app/tests/golden/README.md`.

### Newer files

The reader checks `format_version` after the checksum. A file whose version is above the current one (above 1) was written by a newer ORION and is not read at all:

- Opening the project is refused with a banner that names the file's format, the formats this build reads and the next action (open it in the newer ORION). The project does not open, and nothing is written, so a save cannot drop the settings this build does not know.
- No backup is taken, because nothing is migrated.
- A `format_version` that is not a whole number counts as damage, like a checksum mismatch.
- The same check applies to recovery files and kept versions, which use the same envelope. Such a file is not offered for recovery or restore.
