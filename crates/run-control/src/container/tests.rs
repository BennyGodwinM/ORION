use super::*;

fn dir(label: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "orion-container-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn case_with(label: &str, control: &str, mesh_dict: bool, mesh: bool) -> PathBuf {
    let case = dir(label);
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(case.join("system/controlDict"), control).unwrap();
    if mesh_dict {
        std::fs::write(case.join("system/blockMeshDict"), "x").unwrap();
    }
    if mesh {
        std::fs::create_dir_all(case.join("constant/polyMesh")).unwrap();
        std::fs::write(case.join("constant/polyMesh/faces"), "x").unwrap();
    }
    case
}

/// INT-16: the steps are the mesher (only when the case has no mesh), checkMesh, then the solver
/// the controlDict names.
#[test]
fn test_int_16_the_plan_is_blockmesh_checkmesh_then_the_application() {
    let case = case_with("plan", "application   icoFoam;\n", true, false);
    let names: Vec<String> = plan(&case).unwrap().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["blockMesh", "checkMesh", "icoFoam"]);
    let meshed = case_with(
        "plan-meshed",
        "// a comment\napplication simpleFoam ;\n",
        true,
        true,
    );
    let names: Vec<String> = plan(&meshed).unwrap().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["checkMesh", "simpleFoam"]);
}

/// INT-16: a case that cannot run is refused with the next step named, and the solver name is
/// never anything but a plain word.
#[test]
fn test_int_16_refusals_name_the_problem_and_the_fix() {
    let none = dir("none");
    assert!(plan(&none).unwrap_err().contains("no system/controlDict"));
    let no_app = case_with("noapp", "endTime 1;\n", true, false);
    assert!(plan(&no_app).unwrap_err().contains("names no application"));
    let bad = case_with("bad", "application \"x; rm -rf /\";\n", true, false);
    assert!(plan(&bad).unwrap_err().contains("not a plain solver name"));
    let no_mesh = case_with("nomesh", "application icoFoam;\n", false, false);
    assert!(plan(&no_mesh)
        .unwrap_err()
        .contains("no mesh and no system/blockMeshDict"));
    assert!(image_problem("orion-openfoam:v2406").is_none());
    assert!(image_problem("registry.example/team/foam@sha256:abc").is_none());
    for bad in ["", "-v", "a b", "a;b", "a$(x)"] {
        assert!(image_problem(bad).is_some(), "{bad}");
    }
    let case = case_with("badimage", "application icoFoam;\n", true, false);
    let why = run("docker", "--privileged", &case, |_| {}).unwrap_err();
    assert!(why.contains("is not an image name"), "{why}");
}

/// INT-16: the engine gets an argument list, never a shell string.
#[test]
fn test_int_16_the_engine_arguments_are_an_argument_list() {
    let step = Step {
        name: "icoFoam".into(),
        command: vec!["icoFoam".into()],
    };
    let args = engine_args("img:1", "/data/my case", Some((1000, 1001)), &step);
    assert_eq!(
        args,
        [
            "run",
            "--rm",
            "-v",
            "/data/my case:/case",
            "-w",
            "/case",
            "--user",
            "1000:1001",
            "img:1",
            "foam-run",
            "icoFoam"
        ]
    );
    assert!(!engine_args("img:1", "C:\\cases\\a", None, &step).contains(&"--user".to_string()));
}

#[cfg(unix)]
fn fake_engine(label: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir(label).join("engine");
    std::fs::write(&path, format!("#!/bin/bash\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// INT-16: each step is one container; its output is in log.<step>; the first failure stops the
/// run and names the log.
#[cfg(unix)]
#[test]
fn test_int_16_each_step_runs_in_its_own_container_with_a_log() {
    let case = case_with("fake", "application icoFoam;\n", true, false);
    let record = case.join("calls.txt");
    let engine = fake_engine(
        "fake-engine",
        &format!(
            "echo \"$@\" >> '{}'\necho \"output of $5\"",
            record.display()
        ),
    );
    let mut seen = Vec::new();
    let done = run(engine.to_str().unwrap(), "img:1", &case, |s| {
        seen.push(s.name.clone())
    })
    .unwrap();
    assert_eq!(seen, ["blockMesh", "checkMesh", "icoFoam"]);
    assert_eq!(done.len(), 3);
    for step in ["blockMesh", "checkMesh", "icoFoam"] {
        assert!(case.join(format!("log.{step}")).is_file(), "{step}");
    }
    let calls = std::fs::read_to_string(&record).unwrap();
    assert_eq!(calls.lines().count(), 3);
    assert!(
        calls.lines().all(|l| l.contains("img:1 foam-run")),
        "{calls}"
    );
    assert!(calls.lines().last().unwrap().ends_with("foam-run icoFoam"));

    // A failing step stops the run and names its log and its last line.
    let failing = fake_engine(
        "fake-fail",
        "if [[ \"$*\" == *checkMesh* ]]; then echo 'Failed 1 mesh checks.'; exit 1; fi",
    );
    let case = case_with("fake-fail-case", "application icoFoam;\n", true, false);
    let why = run(failing.to_str().unwrap(), "img:1", &case, |_| {}).unwrap_err();
    assert!(
        why.contains("checkMesh failed in the container (exit 1)"),
        "{why}"
    );
    assert!(why.contains("Read log.checkMesh"), "{why}");
    assert!(why.contains("Failed 1 mesh checks."), "{why}");
    assert!(
        !case.join("log.icoFoam").exists(),
        "the solver never started"
    );
}

/// INT-16: an engine that is not installed, and an image that is not on the machine, are named
/// with the way out.
#[cfg(unix)]
#[test]
fn test_int_16_a_missing_engine_or_image_names_the_fix() {
    let case = case_with("noengine", "application icoFoam;\n", true, false);
    let why = run("orion-no-such-engine", "img:1", &case, |_| {}).unwrap_err();
    assert!(why.contains("was not found"), "{why}");
    assert!(why.contains("--engine"), "{why}");
    let engine = fake_engine(
        "noimage",
        "echo \"Unable to find image 'img:1' locally\"; exit 125",
    );
    let why = run(engine.to_str().unwrap(), "img:1", &case, |_| {}).unwrap_err();
    assert!(why.contains("is not on this machine"), "{why}");
    assert!(why.contains("docker build"), "{why}");
}

/// INT-16, real (needs Docker, the image from docker/openfoam-v2406 and OpenFOAM v2406 on the
/// host): the sample cavity case run in the container gives the same fields as the same case run
/// on the host. Run with `ORION_CONTAINER_IMAGE=orion-openfoam:v2406 cargo test -p run-control
/// --lib real_int_16 -- --ignored`.
#[test]
#[ignore = "needs Docker, the OpenFOAM image and OpenFOAM v2406 on the host"]
fn test_int_16_real_a_case_in_the_container_equals_the_host_run() {
    let image = std::env::var("ORION_CONTAINER_IMAGE").unwrap_or(DEFAULT_IMAGE.to_string());
    let bashrc = Path::new("/usr/lib/openfoam/openfoam2406/etc/bashrc");
    assert!(
        bashrc.is_file(),
        "OpenFOAM v2406 must be installed on the host"
    );
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/sample-plugin/cavity-case");
    let copy = |label: &str| {
        let to = dir(label);
        let status = Command::new("cp")
            .arg("-r")
            .arg(format!("{}/.", source.display()))
            .arg(&to)
            .status()
            .unwrap();
        assert!(status.success());
        to
    };
    let host = copy("real-host");
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(
            "source {} && cd '{}' && blockMesh > log.blockMesh && checkMesh > log.checkMesh && \
             icoFoam > log.icoFoam",
            bashrc.display(),
            host.display()
        ))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let boxed = copy("real-container");
    let done = run(DEFAULT_ENGINE, &image, &boxed, |s| {
        eprintln!("step {}", s.name)
    })
    .unwrap();
    assert_eq!(done.len(), 3);
    let check = std::fs::read_to_string(boxed.join("log.checkMesh")).unwrap();
    assert!(check.contains("Mesh OK"), "{check}");

    // Every field of every written time is identical, byte for byte.
    let mut compared = 0;
    for time in ["0.1", "0.2", "0.3", "0.4", "0.5"] {
        for field in ["U", "p", "phi"] {
            let a = std::fs::read(host.join(time).join(field)).unwrap();
            let b = std::fs::read(boxed.join(time).join(field)).unwrap();
            assert_eq!(
                a, b,
                "{time}/{field} differs between the host and the container"
            );
            compared += 1;
        }
    }
    assert_eq!(compared, 15);
    eprintln!("compared {compared} field files, all identical");
}
