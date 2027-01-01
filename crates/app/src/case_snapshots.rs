//! Epic czhzI0d: a plain-text snapshot of the case after every recorded change, and what is built
//! on them — rolling the case back to any change, undoing that, and suppressing a change of any
//! kind (TOR-06-emazp5M … TOR-06-1nZkFiD).
//!
//! A snapshot holds the case's *inputs* — everything a person set: the geometry and its patches,
//! the domain, the refinement boxes, the material point, the mesh settings and Case Setup's
//! values. It holds none of what a run produced (the mesh check results, the solved flag, file
//! stamps): those are not "the case", and a roll-back marks them out of date instead of rewinding
//! them. The imported surface is too large to repeat, so it is stored once by content hash in the
//! project's snapshot store and each snapshot names it (TOR-06-rQSTdKm). No snapshot holds an
//! absolute path (TOR-06-xNpQNiR).
//!
//! The *state comparison* the requirements speak of is [`Snapshotter::differences`]: the inputs
//! of two states, compared part by part.

use crate::project_state::ProjectState;
use change_history::{category, ChangeEntry, ChangeLog, PROJECT_EDIT_KIND};
use geometry::mesh::TriangleMesh;
use project_store::snapshots::SnapshotStore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io;
use std::path::Path;
use std::sync::Arc;

/// The `format` of a snapshot file.
const FORMAT: u32 = 1;

/// One write a change made: the dotted name of the part of the case, and its value before and
/// after. A name ending `.*` is a list or object replaced as a whole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Op {
    pub path: String,
    pub old: Value,
    pub new: Value,
}

/// A snapshot as read back: the case inputs right after change `n` (the store's `entries/<n>`)
/// and the writes that change made (its `deltas/<n>`).
#[derive(Clone, Debug, PartialEq)]
pub struct SnapshotFile {
    pub state: Value,
    pub ops: Vec<Op>,
}

/// The snapshot number an entry names (`ChangeEntry::snapshot`): the store's entry number.
pub fn snapshot_number(snapshot: &str) -> Option<u64> {
    snapshot.parse().ok()
}

/// A part of the case that two states hold differently — what the diff on screen lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub path: String,
}

fn bad(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

// ---- the imported surface, as one file ----------------------------------------------------

const MESH_MAGIC: &[u8; 8] = b"SFMESH01";

/// The surface as bytes: a header, the vertices (`f32`, little-endian) and the triangles (`u32`).
pub fn encode_mesh(mesh: &TriangleMesh) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + mesh.vertices.len() * 12 + mesh.triangles.len() * 12);
    out.extend_from_slice(MESH_MAGIC);
    out.extend_from_slice(&(mesh.vertices.len() as u64).to_le_bytes());
    out.extend_from_slice(&(mesh.triangles.len() as u64).to_le_bytes());
    for v in &mesh.vertices {
        for c in v {
            out.extend_from_slice(&c.to_le_bytes());
        }
    }
    for t in &mesh.triangles {
        for i in t {
            out.extend_from_slice(&i.to_le_bytes());
        }
    }
    out
}

pub fn decode_mesh(bytes: &[u8]) -> io::Result<TriangleMesh> {
    let header = bytes
        .get(..24)
        .filter(|h| &h[..8] == MESH_MAGIC)
        .ok_or_else(|| bad(ui_text::tr!("case_snapshots.a_stored_geometry_file_is_not")))?;
    let n_vertices = u64::from_le_bytes(header[8..16].try_into().unwrap()) as usize;
    let n_triangles = u64::from_le_bytes(header[16..24].try_into().unwrap()) as usize;
    let expected = n_vertices
        .checked_mul(12)
        .and_then(|v| n_triangles.checked_mul(12).and_then(|t| v.checked_add(t)))
        .and_then(|b| b.checked_add(24));
    if expected != Some(bytes.len()) {
        return Err(bad(ui_text::tr!(
            "case_snapshots.a_stored_geometry_file_has_the"
        )));
    }
    let floats = |range: &[u8]| -> Vec<f32> {
        let (chunks, _) = range.as_chunks::<4>();
        chunks.iter().map(|c| f32::from_le_bytes(*c)).collect()
    };
    let vertex_bytes = &bytes[24..24 + n_vertices * 12];
    let triangle_bytes = &bytes[24 + n_vertices * 12..];
    let coords = floats(vertex_bytes);
    let vertices = coords.as_chunks::<3>().0.to_vec();
    let indices: Vec<u32> = triangle_bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    let triangles = indices.as_chunks::<3>().0.to_vec();
    Ok(TriangleMesh {
        vertices,
        triangles,
    })
}

// ---- paths ---------------------------------------------------------------------------------

/// The part of the case a path names, for the diff: `geometry.domain.upstream_chords` reads as
/// "Domain upstream (chords)" in the history; here it is the stable dotted name.
fn is_opaque(path: &str) -> bool {
    path == "geometry.imported_mesh"
}

/// Every write that takes `old` to `new`, by dotted path. Objects and equal-length lists are
/// compared part by part; a list of another length, or a value of another shape, is one write of
/// the whole (`path.*`).
pub fn diff_ops(path: &str, old: &Value, new: &Value, out: &mut Vec<Op>) {
    if old == new {
        return;
    }
    let join = |key: &str| {
        if path.is_empty() {
            key.to_string()
        } else {
            format!("{path}.{key}")
        }
    };
    match (old, new) {
        (Value::Object(a), Value::Object(b)) if !is_opaque(path) => {
            let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let (x, y) = (
                    a.get(key).unwrap_or(&Value::Null),
                    b.get(key).unwrap_or(&Value::Null),
                );
                diff_ops(&join(key), x, y, out);
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                diff_ops(&join(&i.to_string()), x, y, out);
            }
        }
        _ => {
            let whole = !is_opaque(path)
                && (old.is_array() || old.is_object() || new.is_array() || new.is_object());
            out.push(Op {
                path: if whole {
                    format!("{path}.*")
                } else {
                    path.to_string()
                },
                old: old.clone(),
                new: new.clone(),
            });
        }
    }
}

/// Writes `value` at the dotted `path` of `root` (a trailing `.*` names the part above it).
pub fn set_path(root: &mut Value, path: &str, value: Value) -> Result<(), String> {
    let path = path.strip_suffix(".*").unwrap_or(path);
    let mut here = root;
    let segments: Vec<&str> = path.split('.').collect();
    for (n, segment) in segments.iter().enumerate() {
        let last = n + 1 == segments.len();
        let next = match here {
            Value::Object(map) => {
                if last {
                    map.insert((*segment).to_string(), value);
                    return Ok(());
                }
                map.entry((*segment).to_string()).or_insert(Value::Null)
            }
            Value::Array(list) => {
                let index: usize = segment.parse().map_err(|_| {
                    ui_text::tr!(
                        "case_snapshots.is_not_a_list_position_in",
                        segment = segment,
                        path = path
                    )
                })?;
                let slot = list.get_mut(index).ok_or_else(|| {
                    ui_text::tr!("case_snapshots.is_beyond_the_end_of_its", path = path)
                })?;
                if last {
                    *slot = value;
                    return Ok(());
                }
                slot
            }
            Value::Null if !last => {
                *here = Value::Object(Default::default());
                here.as_object_mut()
                    .unwrap()
                    .entry((*segment).to_string())
                    .or_insert(Value::Null)
            }
            _ => {
                return Err(ui_text::tr!(
                    "case_snapshots.does_not_name_a_part_of",
                    path = path
                ))
            }
        };
        here = next;
    }
    Ok(())
}

// ---- which part of the case an entry is --------------------------------------------------

/// The category of an entry made by `state_history::changes`, and the parts of the case it owns.
pub fn classify(field: &str) -> (&'static str, &'static [&'static str]) {
    match field {
        "Geometry" => (
            category::GEOMETRY,
            &[
                "geometry.imported_mesh",
                "geometry.imported_file_name",
                "geometry.watertight_loop_count",
                "geometry.repair_report",
                "geometry.wrap_report",
            ],
        ),
        "Patch name" => (category::PATCH, &["geometry.patches"]),
        "Domain upstream (chords)" => (category::DOMAIN, &["geometry.domain.upstream_chords"]),
        "Domain downstream (chords)" => (category::DOMAIN, &["geometry.domain.downstream_chords"]),
        "Material point" => (category::MATERIAL_POINT, &["geometry.material_point"]),
        "Base cell size" => (
            category::MESH_SETTING,
            &[
                "mesh_settings.base_cell_size",
                "mesh_settings.base_cell_size_derived",
            ],
        ),
        "Refinement shells" => (category::MESH_SETTING, &["mesh_settings.shells"]),
        "Layers" => (
            category::MESH_SETTING,
            &["mesh_settings.layers.n_surface_layers"],
        ),
        "Layer expansion ratio" => (
            category::MESH_SETTING,
            &["mesh_settings.layers.expansion_ratio"],
        ),
        "Final layer thickness" => (
            category::MESH_SETTING,
            &["mesh_settings.layers.final_layer_thickness"],
        ),
        "Minimum layer thickness" => (
            category::MESH_SETTING,
            &["mesh_settings.layers.min_thickness"],
        ),
        "Core count" => (category::CORE_COUNT, &[]),
        f if f.starts_with("Parameter ") => (category::PARAMETER, &["study.parameters"]),
        "Study matrix type" => (category::STUDY_MATRIX, &["study.matrix"]),
        f if f.starts_with("Study factor ") || f.starts_with("Study case ") => {
            (category::STUDY_MATRIX, &["study.matrix"])
        }
        f if f.starts_with("Patch '") => (category::PATCH, &["geometry.patches"]),
        f if f.starts_with("Refinement box ") && f.ends_with(" level") => (
            category::MESH_SETTING,
            &["mesh_settings.geometry_box_levels"],
        ),
        f if f.starts_with("Refinement box ") => {
            (category::REFINEMENT_BOX, &["geometry.refinement_boxes"])
        }
        f if f.starts_with("Refinement zone ") => {
            (category::MESH_SETTING, &["mesh_settings.zones"])
        }
        f if f.starts_with("Surface levels '") => {
            (category::MESH_SETTING, &["mesh_settings.surface_levels"])
        }
        _ => ("", &[]),
    }
}

fn under(path: &str, region: &str) -> bool {
    path == region
        || path
            .strip_prefix(region)
            .is_some_and(|rest| rest.starts_with('.'))
}

/// A surface of at least this many triangles is hashed and stored on a background thread
/// ([`Snapshotter::is_ready`]); below it the same work takes a few milliseconds and is done where
/// it is asked for. (24 bytes of file per triangle: this is about half a megabyte.)
const BACKGROUND_TRIANGLES: usize = 20_000;

/// A surface being hashed and stored on a background thread.
struct Warming {
    /// Held so the surface's address cannot be reused by another while it is the cache key.
    mesh: Arc<TriangleMesh>,
    done: std::sync::mpsc::Receiver<io::Result<String>>,
}

/// Everything that records and applies snapshots for one open project.
pub struct Snapshotter {
    store: SnapshotStore,
    /// The surface last stored, by the identity of its shared copy — a snapshot of an unchanged
    /// surface costs a pointer comparison, not a hash of every vertex. The copy is held (not just
    /// its address) so a freed surface's address can never be mistaken for a new one.
    mesh_cache: Option<(Arc<TriangleMesh>, String)>,
    warming: Option<Warming>,
}

impl Snapshotter {
    pub fn open(project_dir: &Path, project_name: &str) -> io::Result<Self> {
        Ok(Self {
            store: SnapshotStore::open(project_dir, project_name)?,
            mesh_cache: None,
            warming: None,
        })
    }

    pub fn store(&self) -> &SnapshotStore {
        &self.store
    }

    fn cached_hash(&self, mesh: &Arc<TriangleMesh>) -> Option<String> {
        self.mesh_cache
            .as_ref()
            .filter(|(m, hash)| Arc::ptr_eq(m, mesh) && self.store.has_object(hash))
            .map(|(_, hash)| hash.clone())
    }

    /// The hash the surface is stored under, storing it first if it is not there. A surface being
    /// stored on the background thread is waited for, not stored twice.
    fn stored_hash(&mut self, mesh: &Arc<TriangleMesh>) -> io::Result<String> {
        if let Some(hash) = self.cached_hash(mesh) {
            return Ok(hash);
        }
        if let Some(warming) = self.warming.take() {
            if Arc::ptr_eq(&warming.mesh, mesh) {
                let hash = warming.done.recv().map_err(|_| {
                    bad(ui_text::tr!(
                        "case_snapshots.storing_the_geometry_was_cut_short"
                    ))
                })??;
                self.mesh_cache = Some((mesh.clone(), hash.clone()));
                return Ok(hash);
            }
            // Another surface: its result is not wanted; the thread finishes on its own.
        }
        let hash = self.store.put_object(&encode_mesh(mesh))?;
        self.mesh_cache = Some((mesh.clone(), hash.clone()));
        Ok(hash)
    }

    /// Whether `inputs(state)` can be made without hashing and storing a large surface on the
    /// calling thread (the frame). When it cannot yet, the work is started on a background thread
    /// and `false` is returned: ask again next frame. A caller that must not wait (the UI) holds
    /// the change back until this says `true`; a caller that can wait just calls `inputs`.
    pub fn is_ready(&mut self, state: &ProjectState) -> io::Result<bool> {
        let Some(mesh) = &state.geometry.imported_mesh else {
            return Ok(true);
        };
        if mesh.triangles.len() < BACKGROUND_TRIANGLES || self.cached_hash(mesh).is_some() {
            return Ok(true);
        }
        let same = self
            .warming
            .as_ref()
            .is_some_and(|w| Arc::ptr_eq(&w.mesh, mesh));
        if same {
            let polled = self.warming.as_ref().map(|w| w.done.try_recv());
            return match polled {
                Some(Ok(stored)) => {
                    self.warming = None;
                    self.mesh_cache = Some((mesh.clone(), stored?));
                    Ok(true)
                }
                Some(Err(std::sync::mpsc::TryRecvError::Empty)) => Ok(false),
                _ => {
                    self.warming = None;
                    Err(bad(ui_text::tr!(
                        "case_snapshots.storing_the_geometry_was_cut_short"
                    )))
                }
            };
        }
        let (tx, done) = std::sync::mpsc::channel();
        let (store, surface) = (self.store.clone(), mesh.clone());
        std::thread::Builder::new()
            .name("orion-snapshot".to_string())
            .spawn(move || {
                let _ = tx.send(store.put_object(&encode_mesh(&surface)));
            })?;
        self.warming = Some(Warming {
            mesh: mesh.clone(),
            done,
        });
        Ok(false)
    }

    /// Remembers that `state`'s surface is the one stored under the hash `inputs` names — so the
    /// next snapshot of `state` (made from `inputs` by [`apply_inputs`](Self::apply_inputs)) does
    /// not read the surface again to find out.
    pub fn note_applied(&mut self, inputs: &Value, state: &ProjectState) {
        let hash = inputs
            .pointer("/geometry/imported_mesh/blob")
            .and_then(Value::as_str);
        if let (Some(mesh), Some(hash)) = (&state.geometry.imported_mesh, hash) {
            self.mesh_cache = Some((mesh.clone(), hash.to_string()));
        }
    }

    /// The document stored as snapshot entry `n` for the case inputs `state` (what `write`
    /// stores): for a caller that writes the entry itself, as part of an atomic roll-back.
    pub fn entry_document(state: &Value) -> Value {
        json!({ "format": FORMAT, "state": state })
    }

    /// The case inputs of `state` as a value, storing the surface in the blob store if it is not
    /// there already.
    pub fn inputs(&mut self, state: &ProjectState) -> io::Result<Value> {
        let g = &state.geometry;
        let mesh = match &g.imported_mesh {
            None => Value::Null,
            Some(mesh) => {
                let hash = self.stored_hash(mesh)?;
                json!({ "blob": hash, "triangles": mesh.triangles.len() })
            }
        };
        let value = |v: &dyn erased::Ser| v.to_value();
        Ok(json!({
            "geometry": {
                "imported_mesh": mesh,
                "imported_file_name": g.imported_file_name,
                "watertight_loop_count": g.watertight_loop_count,
                "repair_report": value(&g.repair_report),
                "wrap_report": value(&g.wrap_report),
                "patches": value(&g.patches),
                "domain": value(&g.domain),
                "refinement_boxes": value(&g.refinement_boxes),
                "material_point": g.material_point,
            },
            "mesh_settings": value(&state.mesh.mesh_settings),
            "case_setup": {
                "wizard": value(&state.case_setup.wizard),
                "chord_m": state.case_setup.chord_m,
            },
            "study": {
                "parameters": value(&state.parameters),
                "matrix": value(&state.study_matrix),
            },
        }))
    }

    /// `base` with its case inputs replaced by `inputs`; what a run produced, the file stamps and
    /// the project itself stay as `base` has them. The result is checked as a project file is on
    /// open, so a damaged snapshot is refused, not applied.
    pub fn apply_inputs(&self, inputs: &Value, base: &ProjectState) -> io::Result<ProjectState> {
        fn part<T: serde::de::DeserializeOwned>(v: &Value, what: &str) -> io::Result<T> {
            serde_json::from_value(v.clone()).map_err(|e| {
                bad(ui_text::tr!(
                    "case_snapshots.a_snapshot_s_could_not_be",
                    what = what,
                    e = e
                ))
            })
        }
        let g = inputs
            .get("geometry")
            .ok_or_else(|| bad(ui_text::tr!("case_snapshots.a_snapshot_holds_no_geometry")))?;
        let field = |name: &str| g.get(name).cloned().unwrap_or(Value::Null);
        let mut state = base.clone();
        state.geometry.imported_mesh = match field("imported_mesh") {
            Value::Null => None,
            reference => {
                let hash = reference
                    .get("blob")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        bad(ui_text::tr!(
                            "case_snapshots.a_snapshot_names_no_geometry_file"
                        ))
                    })?;
                // The surface the case holds already is the one the snapshot names: it is kept
                // (shared, not read from the store and decoded again) — rolling back a change
                // that is not a geometry change never touches the stored file.
                let held = base
                    .geometry
                    .imported_mesh
                    .as_ref()
                    .filter(|mesh| {
                        self.mesh_cache
                            .as_ref()
                            .is_some_and(|(m, h)| Arc::ptr_eq(m, mesh) && h == hash)
                    })
                    .cloned();
                Some(match held {
                    Some(mesh) => mesh,
                    None => Arc::new(decode_mesh(&self.store.get_object(hash)?)?),
                })
            }
        };
        state.geometry.imported_file_name = part(
            &field("imported_file_name"),
            ui_text::tr!("case_snapshots.file_name"),
        )?;
        state.geometry.watertight_loop_count = part(
            &field("watertight_loop_count"),
            ui_text::tr!("case_snapshots.open_edge_count"),
        )?;
        state.geometry.repair_report = part(
            &field("repair_report"),
            ui_text::tr!("case_snapshots.repair_report"),
        )?;
        state.geometry.wrap_report = part(
            &field("wrap_report"),
            ui_text::tr!("case_snapshots.wrap_report"),
        )?;
        state.geometry.patches = part(&field("patches"), "patches")?;
        state.geometry.domain = part(&field("domain"), "domain")?;
        state.geometry.refinement_boxes = part(
            &field("refinement_boxes"),
            ui_text::tr!("case_snapshots.refinement_boxes"),
        )?;
        state.geometry.material_point = part(
            &field("material_point"),
            ui_text::tr!("case_snapshots.material_point"),
        )?;
        state.mesh.mesh_settings = part(
            inputs.get("mesh_settings").unwrap_or(&Value::Null),
            ui_text::tr!("case_snapshots.mesh_settings"),
        )?;
        let case = inputs.get("case_setup").ok_or_else(|| {
            bad(ui_text::tr!(
                "case_snapshots.a_snapshot_holds_no_case_setup"
            ))
        })?;
        state.case_setup.wizard = part(
            case.get("wizard").unwrap_or(&Value::Null),
            ui_text::tr!("case_snapshots.case_setup_values"),
        )?;
        state.case_setup.chord_m = part(
            case.get("chord_m").unwrap_or(&Value::Null),
            ui_text::tr!("case_snapshots.chord_length"),
        )?;
        // PHY-35: a snapshot made before the study parameters were kept leaves them as they are.
        if let Some(study) = inputs.get("study") {
            state.parameters = part(
                study.get("parameters").unwrap_or(&Value::Null),
                ui_text::tr!("case_snapshots.study_parameters"),
            )?;
            state.study_matrix = part(
                study.get("matrix").unwrap_or(&Value::Null),
                ui_text::tr!("case_snapshots.study_matrix"),
            )?;
        }
        state.validate().map_err(|e| {
            bad(ui_text::tr!(
                "case_snapshots.a_snapshot_does_not_hold_a",
                e = e
            ))
        })?;
        Ok(state)
    }

    /// Writes snapshot `n`: the case inputs after change `n` and the writes it made.
    fn write(&self, n: u64, state: &Value, ops: &[Op]) -> io::Result<()> {
        self.store.write_entry(n, &Self::entry_document(state))?;
        self.store
            .write_delta(n, &json!({ "format": FORMAT, "ops": ops }))
    }

    /// INT-04: writes snapshot `n` for a change a replayed action script made: the case inputs
    /// after it and the writes it made.
    pub fn write_replayed(&self, n: u64, state: &Value, ops: &[Op]) -> io::Result<()> {
        self.write(n, state, ops)
    }

    /// Writes snapshot `n` of `state` as it is now (with no writes of its own).
    pub fn snapshot_of(&mut self, n: u64, state: &ProjectState) -> io::Result<()> {
        let inputs = self.inputs(state)?;
        self.write(n, &inputs, &[])
    }

    /// The snapshot the case inputs of entry `n` were stored as.
    pub fn state_of(&self, n: u64) -> io::Result<Value> {
        let entry = self.store.read_entry(n)?;
        if entry.get("format").and_then(Value::as_u64) != Some(u64::from(FORMAT)) {
            return Err(bad(ui_text::tr!(
                "case_snapshots.a_snapshot_was_written_by_another"
            )));
        }
        entry
            .get("state")
            .cloned()
            .ok_or_else(|| bad(ui_text::tr!("case_snapshots.a_snapshot_holds_no_case")))
    }

    pub fn load(&self, n: u64) -> io::Result<SnapshotFile> {
        let state = self.state_of(n)?;
        let ops = match self.store.read_delta(n) {
            Ok(delta) => serde_json::from_value(delta.get("ops").cloned().unwrap_or(json!([])))
                .map_err(|e| {
                    bad(ui_text::tr!(
                        "case_snapshots.a_snapshot_s_writes_could_not",
                        e = e
                    ))
                })?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        Ok(SnapshotFile { state, ops })
    }

    /// Epic czhzI0d (TOR-06-xNpQNiR): gives each entry of one edit its category, the parts of the
    /// case it wrote, and a snapshot of the case right after it. The edit took the case from
    /// `before` to `after`; each write is given to the entry that owns the part of the case it is
    /// in, so a snapshot part-way through holds the entries up to it and no more, and the last
    /// holds `after` exactly. Writes no entry claims go with the first entry.
    pub fn assign_project_edits(
        &mut self,
        first_number: u64,
        before: &ProjectState,
        after: &ProjectState,
        entries: &mut [ChangeEntry],
    ) -> io::Result<()> {
        if entries.is_empty() {
            return Ok(());
        }
        let ib = self.inputs(before)?;
        let ia = self.inputs(after)?;
        let mut all = Vec::new();
        diff_ops("", &ib, &ia, &mut all);
        let mut claimed = vec![false; all.len()];
        let mut per_entry: Vec<Vec<Op>> = vec![Vec::new(); entries.len()];
        for (i, entry) in entries.iter().enumerate() {
            let field = entry.field.as_deref().unwrap_or("");
            let (_, regions) = classify(field);
            for (n, op) in all.iter().enumerate() {
                let path = op.path.strip_suffix(".*").unwrap_or(&op.path);
                if !claimed[n] && regions.iter().any(|r| under(path, r)) {
                    claimed[n] = true;
                    per_entry[i].push(op.clone());
                }
            }
        }
        for (n, op) in all.iter().enumerate() {
            if !claimed[n] {
                per_entry[0].push(op.clone());
            }
        }
        let mut running = ib;
        let last = entries.len() - 1;
        for (i, entry) in entries.iter_mut().enumerate() {
            for op in &per_entry[i] {
                set_path(&mut running, &op.path, op.new.clone()).map_err(bad)?;
            }
            if i == last {
                running = ia.clone();
            }
            let field = entry.field.clone().unwrap_or_default();
            let (cat, _) = classify(&field);
            if entry.kind == PROJECT_EDIT_KIND && !cat.is_empty() {
                entry.category = Some(cat.to_string());
                if cat == category::PATCH {
                    entry.patch_created = created_patch(entry);
                }
            }
            entry.touches = per_entry[i].iter().map(|op| op.path.clone()).collect();
            let n = first_number + i as u64;
            self.write(n, &running, &per_entry[i])?;
            entry.snapshot = Some(n.to_string());
        }
        Ok(())
    }

    /// A snapshot of `state` for each of `entries` (Case Setup's edits, which are applied by the
    /// Case Setup screen and carry no writes of their own here).
    pub fn assign_current(
        &mut self,
        first_number: u64,
        state: &ProjectState,
        entries: &mut [ChangeEntry],
    ) -> io::Result<()> {
        if entries.is_empty() {
            return Ok(());
        }
        let inputs = self.inputs(state)?;
        for (i, entry) in entries.iter_mut().enumerate() {
            let n = first_number + i as u64;
            self.write(n, &inputs, &[])?;
            entry.snapshot = Some(n.to_string());
        }
        Ok(())
    }

    /// The parts of the case two states hold differently — the state comparison: empty when the
    /// case equals the state it is compared with (TOR-06-emazp5M, TOR-06-q2GCtyK, …).
    pub fn differences(
        &mut self,
        a: &ProjectState,
        b: &ProjectState,
    ) -> io::Result<Vec<Difference>> {
        let (ia, ib) = (self.inputs(a)?, self.inputs(b)?);
        Ok(value_differences(&ia, &ib))
    }

    /// The same, between a state and a stored snapshot.
    pub fn differences_from_snapshot(
        &mut self,
        state: &ProjectState,
        number: u64,
    ) -> io::Result<Vec<Difference>> {
        let mut ours = self.inputs(state)?;
        let stored = self.state_of(number)?;
        // A snapshot made before the study parameters were kept says nothing about them.
        if stored.get("study").is_none() {
            if let Some(o) = ours.as_object_mut() {
                o.remove("study");
            }
        }
        Ok(value_differences(&ours, &stored))
    }

    /// The case with change `id` left out, as if it had never been made (TOR-06-sbcGu8z and its
    /// three siblings): each part it wrote goes back to the value it had before, except a part a
    /// later live change wrote again — that later write stands, exactly as when the changes are
    /// replayed without `id`.
    pub fn without_change(
        &mut self,
        log: &ChangeLog,
        id: u64,
        live: &ProjectState,
    ) -> Result<ProjectState, String> {
        let entry = log
            .entry(id)
            .ok_or_else(|| ui_text::tr!("case_snapshots.there_is_no_change", id = id))?;
        let number = entry
            .snapshot
            .as_deref()
            .and_then(snapshot_number)
            .ok_or(ui_text::tr!("case_snapshots.no_snapshot_of_the_case_was"))?;
        let file = self.load(number).map_err(|e| e.to_string())?;
        if file.ops.is_empty() {
            return Err(ui_text::tr!(
                "case_snapshots.change_wrote_nothing_of_its_own",
                id = id
            ));
        }
        let mut inputs = self.inputs(live).map_err(|e| e.to_string())?;
        for op in &file.ops {
            let overridden = ((id + 1)..=log.len() as u64).any(|later| {
                log.is_live(later)
                    && log
                        .entry(later)
                        .is_some_and(|e| e.touches.contains(&op.path))
            });
            if !overridden {
                set_path(&mut inputs, &op.path, op.old.clone())?;
            }
        }
        self.apply_inputs(&inputs, live).map_err(|e| e.to_string())
    }
}

fn created_patch(entry: &ChangeEntry) -> Option<String> {
    let field = entry.field.as_deref()?;
    if field == "Patch name" {
        return entry.new_value.clone();
    }
    let name = field.strip_prefix("Patch '")?.strip_suffix('\'')?;
    (entry.old_value.as_deref() == Some("—")).then(|| name.to_string())
}

fn value_differences(a: &Value, b: &Value) -> Vec<Difference> {
    let mut ops = Vec::new();
    diff_ops("", a, b, &mut ops);
    ops.into_iter()
        .map(|op| Difference { path: op.path })
        .collect()
}

/// `serde_json::to_value` for a field of any type, without a generic parameter per call.
mod erased {
    pub trait Ser {
        fn to_value(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Ser for T {
        fn to_value(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
        }
    }
}

#[cfg(test)]
mod tests;
