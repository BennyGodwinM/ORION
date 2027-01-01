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
        ui_text::tr!(
            "plugins.the_plugin_folder_has_no_add",
            label = label,
            MANIFEST = MANIFEST
        )
    })?;
    let manifest: Manifest = toml::from_str(&text).map_err(|e| {
        ui_text::tr!(
            "plugins.the_plugin_has_a_that_cannot",
            label = label,
            MANIFEST = MANIFEST,
            message = e.message().trim()
        )
    })?;
    if manifest.orion_plugin != FORMAT_VERSION {
        return Err(ui_text::tr!(
            "plugins.the_plugin_is_plugin_format_and",
            label = label,
            orion_plugin = manifest.orion_plugin,
            FORMAT_VERSION = FORMAT_VERSION
        ));
    }
    if !plain_word(&manifest.id) {
        return Err(ui_text::tr!(
            "plugins.the_plugin_has_an_id_that",
            label = label,
            MANIFEST = MANIFEST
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
            plugin.problems.push(ui_text::tr!(
                "plugins.the_plugin_adds_a_which_this",
                id = plugin.id,
                kind = kind
            ));
        }
    }
    for (kind, entries) in [
        (
            ui_text::tr!("plugins.solver_template"),
            &manifest.solver_template,
        ),
        (ui_text::tr!("plugins.mesh_recipe"), &manifest.mesh_recipe),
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
                        plugin.problems.push(ui_text::tr!(
                            "plugins.the_plugin_has_two_s_with",
                            id = plugin.id,
                            kind = kind,
                            id2 = a.id
                        ));
                    } else {
                        list.push(a);
                    }
                }
                Err(why) => plugin.problems.push(ui_text::tr!(
                    "plugins.the_of_plugin_was_not_loaded",
                    kind = kind,
                    id = entry.id,
                    id2 = plugin.id,
                    why = why
                )),
            }
        }
    }
    Ok(plugin)
}

fn addition(folder: &Path, manifest: &Manifest, entry: &Entry) -> Result<Addition, String> {
    if !plain_word(&entry.id) {
        return Err(ui_text::tr!("plugins.its_id_is_not_plain_letters").into());
    }
    if entry.title.trim().is_empty() {
        return Err(ui_text::tr!("plugins.it_has_no_title_add_a").into());
    }
    let rel = inside(&entry.folder)
        .ok_or_else(|| ui_text::tr!("plugins.its_folder_is_not_a_folder").to_string())?;
    let dir = folder.join(rel);
    let meta = std::fs::symlink_metadata(&dir).map_err(|_| {
        ui_text::tr!(
            "plugins.its_folder_does_not_exist_in",
            folder = entry.folder
        )
    })?;
    if !meta.is_dir() {
        return Err(ui_text::tr!(
            "plugins.is_not_a_folder_name_a",
            folder = entry.folder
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
                    loaded.problems.push(ui_text::tr!(
                        "plugins.two_plugin_folders_use_the_id",
                        id = plugin.id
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
            .map_err(|e| ui_text::tr!("plugins.a_folder_of_the_plugin_cannot", kind = e.kind()))?;
        for entry in entries.filter_map(Result::ok) {
            let rel_path = rel.join(entry.file_name());
            let meta = std::fs::symlink_metadata(entry.path()).map_err(|e| {
                ui_text::tr!("plugins.a_file_of_the_plugin_cannot", kind = e.kind())
            })?;
            if meta.file_type().is_symlink() {
                return Err(ui_text::tr!(
                    "plugins.is_a_link_a_plugin_holds",
                    // path-ok: a relative file name inside the plugin
                    rel_path = rel_path.display()
                ));
            }
            if meta.is_dir() {
                pending.push(rel_path);
            } else {
                bytes += meta.len();
                found.push(rel_path);
            }
            if found.len() > MAX_FILES || bytes > MAX_BYTES {
                return Err(ui_text::tr!(
                    "plugins.the_plugin_s_folder_is_larger",
                    MAX_FILES = MAX_FILES,
                    value = MAX_BYTES / (1024 * 1024)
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
                .map_err(|e| ui_text::tr!("plugins.a_folder_could_not_be_made", kind = e.kind()))?;
        }
        std::fs::copy(from.join(rel), &target).map_err(|e| {
            ui_text::tr!(
                "plugins.could_not_be_written_check_that",
                // path-ok: a relative file name inside the plugin
                rel = rel.display(),
                kind = e.kind()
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
            problems.push(ui_text::tr!("plugins.the_case_has_no_add_it", file = file));
        }
    }
    let has_mesh = case.join("system/blockMeshDict").is_file()
        || case.join("constant/polyMesh/boundary").is_file();
    if !has_mesh {
        problems.push(ui_text::tr!("plugins.the_case_has_no_mesh_neither").to_string());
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
            return Some(ui_text::tr!("plugins.that_folder_already_holds_a_case").to_string());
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
    let files = files_under(&template.folder).map_err(|e| {
        vec![ui_text::tr!(
            "plugins.plugin",
            template = template.name(),
            e = e
        )]
    })?;
    std::fs::create_dir_all(case).map_err(|e| {
        vec![ui_text::tr!(
            "plugins.could_not_make_the_case_folder",
            kind = e.kind()
        )]
    })?;
    copy_files(&template.folder, case, &files).map_err(|e| {
        vec![ui_text::tr!(
            "plugins.plugin",
            template = template.name(),
            e = e
        )]
    })?;
    let problems = case_problems(case);
    if !problems.is_empty() {
        return Err(problems
            .into_iter()
            .map(|p| {
                ui_text::tr!(
                    "plugins.the_template_does_not_make_a",
                    template = template.name(),
                    p = p
                )
            })
            .collect());
    }
    std::fs::write(
        case.join(MARKER_FILE),
        format!("{}\n{}\n", template.name(), template.title),
    )
    .map_err(|e| {
        vec![ui_text::tr!(
            "plugins.could_not_write",
            MARKER_FILE = MARKER_FILE,
            kind = e.kind()
        )]
    })?;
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
        return Err(ui_text::tr!("plugins.the_case_has_no_system_folder").to_string());
    }
    let files = files_under(&recipe.folder)
        .map_err(|e| ui_text::tr!("plugins.plugin_2", recipe = recipe.name(), e = e))?;
    if files.is_empty() {
        return Err(ui_text::tr!(
            "plugins.the_mesh_recipe_has_no_files",
            recipe = recipe.name()
        ));
    }
    if !replace {
        let clash: Vec<String> = files
            .iter()
            .filter(|f| case.join("system").join(f).exists())
            .map(|f| f.display().to_string()) // path-ok: a relative file name inside the plugin
            .collect();
        if !clash.is_empty() {
            return Err(ui_text::tr!(
                "plugins.the_case_already_has_in_its",
                clash = clash.join(", "),
                else_value = if clash.len() == 1 { "it" } else { "them" }
            ));
        }
    }
    copy_files(&recipe.folder, &case.join("system"), &files)
        .map_err(|e| ui_text::tr!("plugins.plugin_2", recipe = recipe.name(), e = e))?;
    Ok(Written {
        name: recipe.name(),
        title: recipe.title.clone(),
        files: files.len(),
        steps: recipe.steps.clone(),
    })
}

#[cfg(test)]
mod tests;
