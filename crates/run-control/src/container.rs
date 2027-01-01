//! INT-16: running a case inside a container image of the OpenFOAM environment.
//!
//! The image is built from `docker/openfoam-v2406/Dockerfile`. A case is run one step at a time
//! (`blockMesh` when the case has no mesh, `checkMesh`, then the solver named by `application`
//! in `system/controlDict`), each step in its own short-lived container with the case folder
//! mounted at `/case`. The container's output of each step goes to `log.<step>` in the case, as
//! the OpenFOAM tutorials do. Every command is an argument list: nothing the user types is put
//! in a shell string, and the application name and image name are checked character by character.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The image the Dockerfile in `docker/openfoam-v2406` builds.
pub const DEFAULT_IMAGE: &str = "orion-openfoam:v2406";
/// The container engine used when none is named. `podman` takes the same arguments.
pub const DEFAULT_ENGINE: &str = "docker";
/// The command inside the image that loads the OpenFOAM environment and runs what follows.
pub const RUNNER: &str = "foam-run";

/// One command run in the container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The command's name, which is also the suffix of its log file.
    pub name: String,
    /// The command and its arguments inside the container.
    pub command: Vec<String>,
}

/// A step that finished.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    pub name: String,
    pub seconds: f64,
    pub log_file: PathBuf,
}

fn plain_word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// An image name: letters, digits and `. _ - : / @`, not starting with `-`.
pub fn image_problem(image: &str) -> Option<String> {
    let ok = !image.is_empty()
        && image.len() <= 200
        && !image.starts_with('-')
        && image
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-:/@".contains(c));
    (!ok).then(|| {
        ui_text::tr!(
            "run_control.container.is_not_an_image_name_use",
            image = image,
            DEFAULT_IMAGE = DEFAULT_IMAGE
        )
    })
}

/// The value of a top-level `key value;` entry of an OpenFOAM dictionary.
fn entry(text: &str, key: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//"))
        .find_map(|l| {
            let rest = l.strip_prefix(key)?;
            let rest = rest.strip_prefix(char::is_whitespace)?;
            Some(rest.trim().trim_end_matches(';').trim().to_string())
        })
}

fn has_mesh(case: &Path) -> bool {
    let mesh = case.join("constant/polyMesh");
    mesh.join("faces").is_file() || mesh.join("faces.gz").is_file()
}

/// The solver a case names: `application` in `system/controlDict`, checked to be a plain word.
pub fn application(case: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(case.join("system/controlDict")).map_err(|_| {
        ui_text::tr!("run_control.container.the_case_has_no_system_controldict").to_string()
    })?;
    let app = entry(&text, "application").ok_or_else(|| {
        ui_text::tr!("run_control.container.system_controldict_names_no_application").to_string()
    })?;
    if plain_word(&app) {
        Ok(app)
    } else {
        Err(ui_text::tr!(
            "run_control.container.the_application_in_system_controldict_is",
            app = app
        ))
    }
}

/// The steps that take `case` to a result: `blockMesh` if it has no mesh and a blockMeshDict,
/// `checkMesh`, then its solver.
pub fn plan(case: &Path) -> Result<Vec<Step>, String> {
    let app = application(case)?;
    let mut steps = Vec::new();
    let step = |name: &str, command: &[&str]| Step {
        name: name.to_string(),
        command: command.iter().map(|s| s.to_string()).collect(),
    };
    if !has_mesh(case) {
        if !case.join("system/blockMeshDict").is_file() {
            return Err(ui_text::tr!("run_control.container.the_case_has_no_mesh_and").to_string());
        }
        steps.push(step("blockMesh", &["blockMesh"]));
    }
    steps.push(step("checkMesh", &["checkMesh"]));
    steps.push(step(&app, &[app.as_str()]));
    Ok(steps)
}

/// The arguments of the engine for one step: a container that is removed when it ends, with the
/// case at `/case`, run as `user` (the case owner) when given so the files it writes stay the
/// user's own.
pub fn engine_args(image: &str, case: &str, user: Option<(u32, u32)>, step: &Step) -> Vec<String> {
    let mut args: Vec<String> = ["run", "--rm", "-v"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.push(format!("{case}:/case"));
    args.extend(["-w".to_string(), "/case".to_string()]);
    if let Some((uid, gid)) = user {
        args.extend(["--user".to_string(), format!("{uid}:{gid}")]);
    }
    args.push(image.to_string());
    args.push(RUNNER.to_string());
    args.extend(step.command.iter().cloned());
    args
}

#[cfg(unix)]
fn owner(case: &Path) -> Option<(u32, u32)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(case).ok().map(|m| (m.uid(), m.gid()))
}

#[cfg(not(unix))]
fn owner(_case: &Path) -> Option<(u32, u32)> {
    None
}

/// What a failed start of the engine means for the user.
fn start_problem(engine: &str, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        ui_text::tr!(
            "run_control.container.the_container_engine_was_not_found",
            engine = engine
        )
    } else {
        ui_text::tr!(
            "run_control.container.the_container_engine_could_not_be",
            engine = engine,
            kind = error.kind()
        )
    }
}

/// Runs `case` inside `image` with `engine`, calling `progress` as each step starts. Stops at the
/// first step that fails. Each step's output is in `log.<step>` in the case.
pub fn run(
    engine: &str,
    image: &str,
    case: &Path,
    mut progress: impl FnMut(&Step),
) -> Result<Vec<Done>, String> {
    if let Some(problem) = image_problem(image) {
        return Err(problem);
    }
    if engine.is_empty() || engine.starts_with('-') {
        return Err(
            ui_text::tr!("run_control.container.the_engine_name_is_not_usable").to_string(),
        );
    }
    let steps = plan(case)?;
    let absolute = std::path::absolute(case).map_err(|_| {
        ui_text::tr!("run_control.container.the_case_folder_cannot_be_found").to_string()
    })?;
    let mount = absolute.to_string_lossy().into_owned(); // path-ok: the mount argument, not a message
    let drive_free = mount.get(2..).unwrap_or(&mount);
    if drive_free.contains(':') || mount.contains(',') {
        return Err(ui_text::tr!("run_control.container.the_case_folder_s_path_holds").to_string());
    }
    let user = owner(&absolute);
    let mut done = Vec::new();
    for step in steps {
        progress(&step);
        let log_file = absolute.join(format!("log.{}", step.name));
        let log = std::fs::File::create(&log_file).map_err(|e| {
            ui_text::tr!(
                "run_control.container.the_log_of_could_not_be",
                step = step.name,
                kind = e.kind()
            )
        })?;
        let log_err = log.try_clone().map_err(|e| {
            ui_text::tr!(
                "run_control.container.the_log_of_could_not_be",
                step = step.name,
                kind = e.kind()
            )
        })?;
        let started = std::time::Instant::now();
        let status = Command::new(engine)
            .args(engine_args(image, &mount, user, &step))
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(log_err)
            .status()
            .map_err(|e| start_problem(engine, &e))?;
        if !status.success() {
            let log_text = std::fs::read_to_string(&log_file).unwrap_or_default();
            let tail = log_text
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .to_string();
            let missing = [
                // not-ui-text: matched against container engine output
                "Unable to find image",
                // not-ui-text: matched against container engine output
                "No such image",
                // not-ui-text: matched against container engine output
                "pull access denied",
            ];
            let why = if missing.iter().any(|m| log_text.contains(m)) {
                ui_text::tr!(
                    "run_control.container.the_image_is_not_on_this",
                    image = image
                )
            } else {
                ui_text::tr!(
                    "run_control.container.failed_in_the_container_exit_read",
                    step = step.name,
                    c = status.code().map_or("none".to_string(), |c| c.to_string()),
                    tail = if tail.is_empty() {
                        String::new()
                    } else {
                        ui_text::tr!("run_control.container.its_last_line_is", tail = tail)
                    }
                )
            };
            return Err(why);
        }
        done.push(Done {
            name: step.name.clone(),
            seconds: started.elapsed().as_secs_f64(),
            log_file,
        });
    }
    Ok(done)
}

#[cfg(test)]
mod tests;
