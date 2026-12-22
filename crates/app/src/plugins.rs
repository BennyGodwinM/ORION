//! INT-05: a plugin interface. A plugin is a folder of plain files that adds to ORION: it holds
//! no code, so installing one can never run anything.
//!
//! A plugin folder sits in the plugins folder (`%APPDATA%\ORION\plugins`, or the folder named by
//! the `ORION_PLUGINS` environment variable or the `--plugins` option) and has a `plugin.toml`:
//!
//! ```toml
//! orion_plugin = 1
//! id = "sample"
//! name = "Sample plugin"
//! version = "1.0.0"
//!
//! [[solver_template]]
//! id = "cavity"
//! title = "Lid-driven cavity (icoFoam)"
//! description = "A 20 x 20 cell cavity ..."
//! folder = "cavity-case"                 # a whole case folder, copied as it is
//! steps = ["blockMesh", "icoFoam"]
//!
//! [[mesh_recipe]]
//! id = "refined-box"
//! title = "A refined box mesh"
//! description = "..."
//! folder = "box-recipe"                  # files copied into the case's system folder
//! steps = ["blockMesh", "checkMesh"]
//! ```
//!
//! A solver template shows in the New Project dialog's "Start from" list and in `orion
//! new-case`; it makes a case folder that must hold the files a run needs (checked, and named
//! when missing). A mesh recipe is applied to a case with `orion apply-mesh-recipe`. A plugin
//! that names a kind this version does not read (a post-processing tool or a report) is shown
//! with that problem, and its other parts still load.

use serde::Deserialize;
use std::path::{Path, PathBuf};

/// The plugin file in a plugin folder.
pub const MANIFEST: &str = "plugin.toml";
/// The format version this build reads.
pub const FORMAT_VERSION: u32 = 1;
/// The marker a written template leaves in its case folder, so it may be written again.
pub const MARKER_FILE: &str = "orion-plugin-template.txt";
/// The environment variable that names the plugins folder.
pub const FOLDER_VARIABLE: &str = "ORION_PLUGINS";

const MAX_FILES: usize = 5000;
const MAX_BYTES: u64 = 200 * 1024 * 1024;
/// The kinds a later version may read; a plugin that uses one is shown with the problem.
const FUTURE_KINDS: [&str; 2] = ["post_tool", "report"];

#[derive(Debug, Deserialize)]
struct Manifest {
    orion_plugin: u32,
    id: String,
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    solver_template: Vec<Entry>,
    #[serde(default)]
    mesh_recipe: Vec<Entry>,
    #[serde(flatten)]
    other: toml::Table,
}

#[derive(Debug, Deserialize)]
struct Entry {
    id: String,
    title: String,
    #[serde(default)]
    description: String,
    folder: String,
    #[serde(default)]
    steps: Vec<String>,
}

/// What a plugin adds: a whole case, or the files of a mesh recipe.
#[derive(Clone, Debug, PartialEq)]
pub struct Addition {
    pub plugin_id: String,
    pub plugin_name: String,
    pub id: String,
    pub title: String,
    pub description: String,
    /// The folder of files, inside the plugin's folder.
    pub folder: PathBuf,
    /// The commands that take the written case to a result, in order.
    pub steps: Vec<String>,
}

impl Addition {
    /// `<plugin id>/<id>`: how the command line names it.
    pub fn name(&self) -> String {
        format!("{}/{}", self.plugin_id, self.id)
    }
}

/// One loaded plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub version: String,
    pub solver_templates: Vec<Addition>,
    pub mesh_recipes: Vec<Addition>,
    /// Problems with parts of this plugin that did not load, each naming the fix.
    pub problems: Vec<String>,
}

/// Every plugin found, and the folders that could not be read as one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loaded {
    pub plugins: Vec<Plugin>,
    pub problems: Vec<String>,
}

impl Loaded {
    pub fn templates(&self) -> Vec<Addition> {
        self.plugins
            .iter()
            .flat_map(|p| p.solver_templates.clone())
            .collect()
    }

    pub fn recipes(&self) -> Vec<Addition> {
        self.plugins
            .iter()
            .flat_map(|p| p.mesh_recipes.clone())
            .collect()
    }

    /// The solver template named `<plugin>/<id>`.
    pub fn template(&self, name: &str) -> Option<Addition> {
        self.templates().into_iter().find(|t| t.name() == name)
    }

    pub fn recipe(&self, name: &str) -> Option<Addition> {
        self.recipes().into_iter().find(|t| t.name() == name)
    }
}

/// The plugins folder: `ORION_PLUGINS` if set, else `%APPDATA%\ORION\plugins`.
pub fn plugins_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(FOLDER_VARIABLE).filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    dirs::config_dir().map(|d| d.join("ORION").join("plugins"))
}

fn plain_word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A relative folder name that stays inside the plugin: no `..`, no root, no drive.
fn inside(folder: &str) -> Option<PathBuf> {
    let path = Path::new(folder);
    let ok = !folder.is_empty()
        && path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
    ok.then(|| path.to_path_buf())
}

fn read_plugin(folder: &Path) -> Result<Plugin, String> {
    let label = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = std::fs::read_to_string(folder.join(MANIFEST)).map_err(|_| {
        format!(
            "The plugin folder '{label}' has no {MANIFEST}. Add one, or remove the folder from \
             the plugins folder."
        )
    })?;
    let manifest: Manifest = toml::from_str(&text).map_err(|e| {
        format!(
            "The plugin '{label}' has a {MANIFEST} that cannot be read ({}). Fix that line.",
            e.message().trim()
        )
    })?;
    if manifest.orion_plugin != FORMAT_VERSION {
        return Err(format!(
            "The plugin '{label}' is plugin format {}, and this ORION reads format \
             {FORMAT_VERSION}. Install a version of the plugin made for this ORION.",
            manifest.orion_plugin
        ));
    }
    if !plain_word(&manifest.id) {
        return Err(format!(
            "The plugin '{label}' has an id that is not plain letters, digits, '-' or '_'. \
             Change the id in {MANIFEST}."
        ));
    }
    let mut plugin = Plugin {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        solver_templates: Vec::new(),
        mesh_recipes: Vec::new(),
        problems: Vec::new(),
    };
    for kind in FUTURE_KINDS {
        if manifest.other.contains_key(kind) {
            plugin.problems.push(format!(
                "The plugin '{}' adds a {kind}, which this version of ORION does not read. The \
                 rest of the plugin works.",
                plugin.id
            ));
        }
    }
    for (kind, entries) in [
        ("solver template", &manifest.solver_template),
        ("mesh recipe", &manifest.mesh_recipe),
    ] {
        for entry in entries {
            match addition(folder, &manifest, entry) {
                Ok(a) => {
                    let list = if kind == "solver template" {
                        &mut plugin.solver_templates
                    } else {
                        &mut plugin.mesh_recipes
                    };
                    if list.iter().any(|x| x.id == a.id) {
                        plugin.problems.push(format!(
                            "The plugin '{}' has two {kind}s with the id '{}'. Give each its own id.",
                            plugin.id, a.id
                        ));
                    } else {
                        list.push(a);
                    }
                }
                Err(why) => plugin.problems.push(format!(
                    "The {kind} '{}' of plugin '{}' was not loaded: {why}",
                    entry.id, plugin.id
                )),
            }
        }
    }
    Ok(plugin)
}

fn addition(folder: &Path, manifest: &Manifest, entry: &Entry) -> Result<Addition, String> {
    if !plain_word(&entry.id) {
        return Err("its id is not plain letters, digits, '-' or '_'. Change the id.".into());
    }
    if entry.title.trim().is_empty() {
        return Err("it has no title. Add a title.".into());
    }
    let rel = inside(&entry.folder).ok_or_else(|| {
        "its folder is not a folder inside the plugin. Name a folder without '..' or a drive."
            .to_string()
    })?;
    let dir = folder.join(rel);
    let meta = std::fs::symlink_metadata(&dir).map_err(|_| {
        format!(
            "its folder '{}' does not exist in the plugin. Add the folder or fix the name.",
            entry.folder
        )
    })?;
    if !meta.is_dir() {
        return Err(format!(
            "'{}' is not a folder. Name a folder.",
            entry.folder
        ));
    }
    Ok(Addition {
        plugin_id: manifest.id.clone(),
        plugin_name: manifest.name.clone(),
        id: entry.id.clone(),
        title: entry.title.trim().to_string(),
        description: entry.description.trim().to_string(),
        folder: dir,
        steps: entry.steps.clone(),
    })
}

/// Reads every plugin in `dir`. A missing folder holds none. A plugin that cannot be read is a
/// problem in the list, never a failure of the rest.
pub fn load_all(dir: &Path) -> Loaded {
    let mut loaded = Loaded::default();
    let Ok(read) = std::fs::read_dir(dir) else {
        return loaded;
    };
    let mut folders: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    folders.sort();
    for folder in folders {
        match read_plugin(&folder) {
            Ok(plugin) => {
                if loaded.plugins.iter().any(|p| p.id == plugin.id) {
                    loaded.problems.push(format!(
                        "Two plugin folders use the id '{}'. Remove one of them.",
                        plugin.id
                    ));
                } else {
                    loaded.plugins.push(plugin);
                }
            }
            Err(why) => loaded.problems.push(why),
        }
    }
    loaded
}

/// [`load_all`] for the plugins folder of this user.
pub fn load_installed() -> Loaded {
    plugins_dir().map(|d| load_all(&d)).unwrap_or_default()
}

/// Every file under `from`, as relative paths. Refuses a link, a huge folder or too many files.
fn files_under(from: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut bytes = 0u64;
    let mut pending = vec![PathBuf::new()];
    while let Some(rel) = pending.pop() {
        let entries = std::fs::read_dir(from.join(&rel))
            .map_err(|e| format!("a folder of the plugin cannot be read ({}).", e.kind()))?;
        for entry in entries.filter_map(Result::ok) {
            let rel_path = rel.join(entry.file_name());
            let meta = std::fs::symlink_metadata(entry.path())
                .map_err(|e| format!("a file of the plugin cannot be read ({}).", e.kind()))?;
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "'{}' is a link; a plugin holds plain files only. Replace it with the file.",
                    rel_path.display() // path-ok: a relative file name inside the plugin
                ));
            }
            if meta.is_dir() {
                pending.push(rel_path);
            } else {
                bytes += meta.len();
                found.push(rel_path);
            }
            if found.len() > MAX_FILES || bytes > MAX_BYTES {
                return Err(format!(
                    "the plugin's folder is larger than a case template may be ({MAX_FILES} \
                     files, {} MB). Remove files from it.",
                    MAX_BYTES / (1024 * 1024)
                ));
            }
        }
    }
    found.sort();
    Ok(found)
}

fn copy_files(from: &Path, to: &Path, files: &[PathBuf]) -> Result<(), String> {
    for rel in files {
        let target = to.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("a folder could not be made ({}).", e.kind()))?;
        }
        std::fs::copy(from.join(rel), &target).map_err(|e| {
            format!(
                "'{}' could not be written ({}). Check that the case folder is writable.",
                rel.display(), // path-ok: a relative file name inside the plugin
                e.kind()
            )
        })?;
    }
    Ok(())
}

/// The files a run needs, missing from `case` — each with the fix. Empty when the case is valid:
/// a controlDict, fvSchemes and fvSolution, and a mesh (a blockMeshDict, or a written mesh).
pub fn case_problems(case: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    for file in [
        "system/controlDict",
        "system/fvSchemes",
        "system/fvSolution",
    ] {
        if !case.join(file).is_file() {
            problems.push(format!(
                "The case has no {file}. Add it to the template's case folder."
            ));
        }
    }
    let has_mesh = case.join("system/blockMeshDict").is_file()
        || case.join("constant/polyMesh/boundary").is_file();
    if !has_mesh {
        problems.push(
            "The case has no mesh: neither system/blockMeshDict nor constant/polyMesh. Add a \
             blockMeshDict to the template's case folder."
                .to_string(),
        );
    }
    problems
}

/// What a template wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub name: String,
    pub title: String,
    pub files: usize,
    pub steps: Vec<String>,
}

/// Why `case` cannot take `template`: the folder must be new, empty, or hold this same template
/// (so nothing of the user's is overwritten).
pub fn target_problem(case: &Path, template: &Addition) -> Option<String> {
    if case.join("system/controlDict").exists() {
        let marker = std::fs::read_to_string(case.join(MARKER_FILE)).unwrap_or_default();
        if marker.lines().next().map(str::trim) != Some(template.name().as_str()) {
            return Some(
                "That folder already holds a case that is not this template. Choose a new or \
                 empty folder so nothing is overwritten."
                    .to_string(),
            );
        }
    }
    None
}

/// Writes solver template `template` into `case` (made if missing) and checks the case is valid.
/// Errors are sentences that name the fix; a case that is not valid is removed again (when the
/// template made the folder) or its template files are left for the user to see.
pub fn write_template(case: &Path, template: &Addition) -> Result<Written, Vec<String>> {
    if let Some(problem) = target_problem(case, template) {
        return Err(vec![problem]);
    }
    let files = files_under(&template.folder)
        .map_err(|e| vec![format!("Plugin {}: {e}", template.name())])?;
    std::fs::create_dir_all(case).map_err(|e| {
        vec![format!(
            "Could not make the case folder ({}). Choose a folder you can write to.",
            e.kind()
        )]
    })?;
    copy_files(&template.folder, case, &files)
        .map_err(|e| vec![format!("Plugin {}: {e}", template.name())])?;
    let problems = case_problems(case);
    if !problems.is_empty() {
        return Err(problems
            .into_iter()
            .map(|p| {
                format!(
                    "The template {} does not make a valid case. {p}",
                    template.name()
                )
            })
            .collect());
    }
    std::fs::write(
        case.join(MARKER_FILE),
        format!("{}\n{}\n", template.name(), template.title),
    )
    .map_err(|e| vec![format!("Could not write {MARKER_FILE} ({}).", e.kind())])?;
    Ok(Written {
        name: template.name(),
        title: template.title.clone(),
        files: files.len(),
        steps: template.steps.clone(),
    })
}

/// Applies mesh recipe `recipe` to `case`: its files go into `<case>/system`. A file that is
/// already there is never replaced unless `replace` is set.
pub fn apply_recipe(case: &Path, recipe: &Addition, replace: bool) -> Result<Written, String> {
    if !case.join("system").is_dir() {
        return Err(
            "The case has no system folder. Choose a case folder, or write a case \
                    with Case Setup first."
                .to_string(),
        );
    }
    let files =
        files_under(&recipe.folder).map_err(|e| format!("Plugin {}: {e}", recipe.name()))?;
    if files.is_empty() {
        return Err(format!(
            "The mesh recipe {} has no files. Add them to its folder.",
            recipe.name()
        ));
    }
    if !replace {
        let clash: Vec<String> = files
            .iter()
            .filter(|f| case.join("system").join(f).exists())
            .map(|f| f.display().to_string()) // path-ok: a relative file name inside the plugin
            .collect();
        if !clash.is_empty() {
            return Err(format!(
                "The case already has {} in its system folder. Use --replace to overwrite {}, or \
                 choose another case.",
                clash.join(", "),
                if clash.len() == 1 { "it" } else { "them" }
            ));
        }
    }
    copy_files(&recipe.folder, &case.join("system"), &files)
        .map_err(|e| format!("Plugin {}: {e}", recipe.name()))?;
    Ok(Written {
        name: recipe.name(),
        title: recipe.title.clone(),
        files: files.len(),
        steps: recipe.steps.clone(),
    })
}

#[cfg(test)]
mod tests;
