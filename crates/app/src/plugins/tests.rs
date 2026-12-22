use super::*;

fn dir(label: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "orion-plugins-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The sample plugin of docs/examples, installed in a new plugins folder.
fn installed_sample(label: &str) -> PathBuf {
    let plugins = dir(label);
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/sample-plugin");
    copy_tree(&sample, &plugins.join("sample"));
    plugins
}

fn plugin_with(label: &str, manifest: &str) -> PathBuf {
    let plugins = dir(label);
    let folder = plugins.join("one");
    std::fs::create_dir_all(folder.join("case/system")).unwrap();
    std::fs::write(folder.join(MANIFEST), manifest).unwrap();
    plugins
}

const HEAD: &str = "orion_plugin = 1\nid = \"one\"\nname = \"One\"\n";

/// INT-05: a sample plugin adds a solver template and a mesh recipe, and both are listed.
#[test]
fn test_int_05_the_sample_plugin_adds_a_solver_template_and_a_mesh_recipe() {
    let plugins = installed_sample("list");
    let loaded = load_all(&plugins);
    assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
    assert_eq!(loaded.plugins.len(), 1);
    assert!(loaded.plugins[0].problems.is_empty());
    let templates = loaded.templates();
    assert_eq!(templates.len(), 1, "one solver template");
    assert_eq!(templates[0].name(), "sample/cavity");
    assert_eq!(templates[0].title, "Lid-driven cavity (icoFoam)");
    assert_eq!(loaded.recipes().len(), 1);
    assert!(loaded.template("sample/nothing").is_none());
}

/// INT-05: the template makes a valid case, and writing it again into its own folder is allowed
/// while another case is never overwritten.
#[test]
fn test_int_05_the_template_makes_a_valid_case_and_protects_other_cases() {
    let plugins = installed_sample("write");
    let template = load_all(&plugins).template("sample/cavity").unwrap();
    let case = dir("write-case").join("cavity.case");
    let written = write_template(&case, &template).unwrap();
    assert_eq!(written.files, 8);
    assert_eq!(written.steps, ["blockMesh", "checkMesh", "icoFoam"]);
    assert!(case_problems(&case).is_empty());
    for file in ["system/controlDict", "system/blockMeshDict", "0/U", "0/p"] {
        assert!(case.join(file).is_file(), "{file}");
    }
    assert!(
        write_template(&case, &template).is_ok(),
        "the same template again"
    );
    // A case of the user's, or of another template, is refused with the way out.
    let other = dir("write-other");
    std::fs::create_dir_all(other.join("system")).unwrap();
    std::fs::write(other.join("system/controlDict"), "mine").unwrap();
    let why = write_template(&other, &template).unwrap_err().join(" ");
    assert!(why.contains("Choose a new or empty folder"), "{why}");
    assert_eq!(
        std::fs::read_to_string(other.join("system/controlDict")).unwrap(),
        "mine"
    );
}

/// INT-05: a template that does not make a valid case is refused, naming the missing file.
#[test]
fn test_int_05_a_template_with_no_mesh_or_schemes_is_refused_naming_the_files() {
    let manifest =
        format!("{HEAD}[[solver_template]]\nid = \"bare\"\ntitle = \"Bare\"\nfolder = \"case\"\n");
    let plugins = plugin_with("bare", &manifest);
    std::fs::write(plugins.join("one/case/system/controlDict"), "x").unwrap();
    let template = load_all(&plugins).template("one/bare").unwrap();
    let why = write_template(&dir("bare-case"), &template)
        .unwrap_err()
        .join(" ");
    assert!(why.contains("no system/fvSchemes"), "{why}");
    assert!(why.contains("no system/fvSolution"), "{why}");
    assert!(why.contains("no mesh"), "{why}");
    assert!(why.contains("does not make a valid case"), "{why}");
}

/// INT-05: a plugin that is wrong is a problem naming the fix, and the other plugins still load.
#[test]
fn test_int_05_a_broken_plugin_is_a_problem_and_the_rest_load() {
    let plugins = installed_sample("broken");
    // No manifest.
    std::fs::create_dir_all(plugins.join("empty")).unwrap();
    // Another format.
    std::fs::create_dir_all(plugins.join("newer")).unwrap();
    std::fs::write(
        plugins.join("newer").join(MANIFEST),
        "orion_plugin = 7\nid = \"newer\"\nname = \"N\"\n",
    )
    .unwrap();
    // Unreadable text.
    std::fs::create_dir_all(plugins.join("garbled")).unwrap();
    std::fs::write(plugins.join("garbled").join(MANIFEST), "orion_plugin = [").unwrap();
    // A folder that leaves the plugin, a missing folder, a bad id, a future kind.
    std::fs::create_dir_all(plugins.join("odd")).unwrap();
    std::fs::write(
        plugins.join("odd").join(MANIFEST),
        "orion_plugin = 1\nid = \"odd\"\nname = \"Odd\"\n\
             [[solver_template]]\nid = \"up\"\ntitle = \"Up\"\nfolder = \"../sample\"\n\
             [[solver_template]]\nid = \"gone\"\ntitle = \"Gone\"\nfolder = \"nowhere\"\n\
             [[solver_template]]\nid = \"bad id\"\ntitle = \"Bad\"\nfolder = \"x\"\n\
             [[report]]\nid = \"r\"\n",
    )
    .unwrap();
    let loaded = load_all(&plugins);
    assert!(
        loaded.template("sample/cavity").is_some(),
        "the good one loads"
    );
    let all = loaded.problems.join("\n");
    assert!(all.contains("has no plugin.toml"), "{all}");
    assert!(all.contains("plugin format 7"), "{all}");
    assert!(all.contains("cannot be read"), "{all}");
    let odd = loaded
        .plugins
        .iter()
        .find(|p| p.id == "odd")
        .expect("the odd plugin still loads");
    let text = odd.problems.join("\n");
    assert!(odd.solver_templates.is_empty());
    assert!(text.contains("not a folder inside the plugin"), "{text}");
    assert!(text.contains("does not exist in the plugin"), "{text}");
    assert!(text.contains("not plain letters"), "{text}");
    assert!(text.contains("adds a report"), "{text}");
}

/// INT-05: a link inside a plugin is refused, so a plugin can never pull in a file from elsewhere.
#[cfg(unix)]
#[test]
fn test_int_05_a_plugin_holding_a_link_is_refused() {
    let plugins = installed_sample("link");
    let case = plugins.join("sample/cavity-case");
    std::os::unix::fs::symlink("/etc/hostname", case.join("secret")).unwrap();
    let template = load_all(&plugins).template("sample/cavity").unwrap();
    let why = write_template(&dir("link-case"), &template)
        .unwrap_err()
        .join(" ");
    assert!(why.contains("is a link"), "{why}");
    assert!(why.contains("plain files only"), "{why}");
}

/// INT-05: a mesh recipe's files go into the case's system folder; a file already there is kept
/// unless the user says to replace it.
#[test]
fn test_int_05_a_mesh_recipe_is_applied_to_a_case_without_overwriting() {
    let plugins = installed_sample("recipe");
    let loaded = load_all(&plugins);
    let template = loaded.template("sample/cavity").unwrap();
    let recipe = loaded.recipe("sample/cavity-40").unwrap();
    let case = dir("recipe-case");
    write_template(&case, &template).unwrap();
    let before = std::fs::read_to_string(case.join("system/blockMeshDict")).unwrap();
    assert!(before.contains("(20 20 1)"));
    let why = apply_recipe(&case, &recipe, false).unwrap_err();
    assert!(why.contains("already has blockMeshDict"), "{why}");
    assert!(why.contains("--replace"), "{why}");
    assert_eq!(
        std::fs::read_to_string(case.join("system/blockMeshDict")).unwrap(),
        before
    );
    let done = apply_recipe(&case, &recipe, true).unwrap();
    assert_eq!(done.steps, ["blockMesh", "checkMesh"]);
    let after = std::fs::read_to_string(case.join("system/blockMeshDict")).unwrap();
    assert!(after.contains("(40 40 1)"), "{after}");
    // A folder with no system folder is not a case.
    let why = apply_recipe(&dir("recipe-none"), &recipe, false).unwrap_err();
    assert!(why.contains("no system folder"), "{why}");
}

/// INT-05: the commands. `new-case --list` shows the plugin's template, `new-case --template
/// plugin:...` writes it, `plugins` lists it, `apply-mesh-recipe` applies the recipe.
#[test]
fn test_int_05_the_commands_list_write_and_apply() {
    let plugins = installed_sample("cli");
    let case = dir("cli-case").join("c");
    assert_eq!(crate::cli::new_case(None, None, true, Some(&plugins)), 0);
    assert_eq!(crate::cli::plugins(Some(&plugins)), 0);
    assert_eq!(
        crate::cli::new_case(
            Some(&case),
            Some("plugin:sample/cavity"),
            false,
            Some(&plugins)
        ),
        0
    );
    assert!(case.join("system/blockMeshDict").is_file());
    assert_eq!(
        crate::cli::new_case(
            Some(&case),
            Some("plugin:sample/nope"),
            false,
            Some(&plugins)
        ),
        2,
        "an unknown template is an invalid invocation"
    );
    assert_eq!(
        crate::cli::apply_mesh_recipe(&case, "sample/cavity-40", false, Some(&plugins)),
        1,
        "the case already has the file"
    );
    assert_eq!(
        crate::cli::apply_mesh_recipe(&case, "sample/cavity-40", true, Some(&plugins)),
        0
    );
    assert_eq!(
        crate::cli::apply_mesh_recipe(&case, "sample/nope", true, Some(&plugins)),
        2
    );
}

/// INT-05, real OpenFOAM v2406 (skipped where it is not installed): the case the sample template
/// makes meshes, passes checkMesh and runs icoFoam to its end time.
#[test]
fn test_int_05_real_the_sample_template_meshes_and_runs() {
    let bashrc = Path::new("/usr/lib/openfoam/openfoam2406/etc/bashrc");
    if !bashrc.is_file() {
        eprintln!("skipped: OpenFOAM v2406 is not installed here");
        return;
    }
    let plugins = installed_sample("real");
    let template = load_all(&plugins).template("sample/cavity").unwrap();
    let case = dir("real-case");
    write_template(&case, &template).unwrap();
    let script = format!(
        "source {} && cd '{}' && blockMesh > log.blockMesh && checkMesh > log.checkMesh && \
         icoFoam > log.icoFoam",
        bashrc.display(),
        case.display()
    );
    let out = std::process::Command::new("bash")
        .arg("-c")
        .arg(&script)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let check = std::fs::read_to_string(case.join("log.checkMesh")).unwrap();
    assert!(check.contains("Mesh OK"), "{check}");
    assert!(check.contains("cells:            400"), "{check}");
    let run = std::fs::read_to_string(case.join("log.icoFoam")).unwrap();
    assert!(run.contains("End"), "{run}");
    assert!(case.join("0.5").is_dir(), "wrote the end time");
}
