//! UIX-21, UIX-22, UIX-39, VER-20: the committed example pack passes its checks, is what the
//! generator writes, and the release check refuses what it must.

use example_pack::{generate, Results, RunResult, CATALOGUE};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel))
        .unwrap_or_else(|e| panic!("could not read {rel}: {e}"))
        .replace("\r\n", "\n")
}

fn examples() -> Vec<(PathBuf, example_pack::Manifest)> {
    example_pack::load(&root().join("docs/examples/pack")).unwrap()
}

fn check(examples: &[(PathBuf, example_pack::Manifest)]) -> Vec<String> {
    let options = example_pack::option_flags(&read("crates/app/options.csv"));
    example_pack::check(examples, &options, env!("CARGO_PKG_VERSION"))
}

#[test]
fn test_uix_21_and_39_the_committed_pack_passes_the_manifest_check() {
    assert_eq!(check(&examples()), Vec::<String>::new());
}

#[test]
fn test_uix_21_the_catalogue_is_the_one_of_appendix_a1() {
    let spec = read("docs/requirements-specification.md");
    let start = spec.find("### A.1 Catalogue").unwrap();
    let table = &spec[start..start + spec[start..].find("### A.2").unwrap()];
    let rows: Vec<(&str, &str)> = table
        .lines()
        .filter(|l| l.contains("| Solver type |") || l.contains("| Application |"))
        .map(|l| {
            let mut cells = l.split('|').map(str::trim).skip(1);
            (cells.next().unwrap(), cells.next().unwrap())
        })
        .collect();
    assert_eq!(rows, CATALOGUE.to_vec());
}

#[test]
fn test_uix_21_and_39_the_check_finds_each_kind_of_problem() {
    let mut list = examples();
    let gone = list.remove(0).1.catalogue;
    let m = &mut list[1].1;
    m.options = vec!["case.custom_schemes".into(), "no.such".into()];
    m.app_versions = String::new();
    m.openfoam.clear();
    m.goal = "Find a; and find b.".into();
    let problems = check(&list).join("\n");
    for needle in [
        gone.as_str(),
        "advanced option case.custom_schemes",
        "unknown option no.such",
        "app_versions",
        "openfoam must name",
        "more than one goal",
    ] {
        assert!(problems.contains(needle), "{needle} not in {problems}");
    }
}

#[test]
fn test_ver_20_the_release_check_lists_and_refuses() {
    let examples = examples();
    let passing = || Results {
        results: examples
            .iter()
            .map(|(dir, m)| RunResult {
                id: m.id.clone(),
                openfoam: "v2406".into(),
                passed: true,
                value: m.expected.value,
                seconds: 1.0,
                digest: example_pack::digest(dir, m),
            })
            .collect(),
    };
    let (listing, problems) = example_pack::release_check(&examples, &passing());
    assert_eq!(problems, Vec::<String>::new());
    for (entry, _) in CATALOGUE {
        assert!(listing.contains(entry), "{entry}");
    }
    let refused = |change: fn(&mut RunResult)| {
        let mut results = passing();
        let id = results.results[0].id.clone();
        change(&mut results.results[0]);
        let (_, problems) = example_pack::release_check(&examples, &results);
        assert!(problems.iter().any(|p| p.starts_with(&id)), "{problems:?}");
        assert!(
            problems.iter().any(|p| p.contains("1 passing examples")),
            "{problems:?}"
        );
    };
    refused(|r| r.value = r.value * 2.0 + 1.0);
    refused(|r| r.seconds = 600.0);
    refused(|r| r.digest.clear());
    refused(|r| r.id.push('x'));
}

/// The committed validation run is the release evidence (VER-20.2).
#[test]
fn test_ver_20_the_committed_validation_run_passes() {
    let results = example_pack::load_results(&root().join("docs/examples/pack")).unwrap();
    let (_, problems) = example_pack::release_check(&examples(), &results);
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn test_uix_21_solver_type_examples_are_what_the_case_writer_writes() {
    let temp = std::env::temp_dir().join(format!("orion-example-pack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    for spec in generate::specs() {
        let generate::Source::Family(family, shape) = spec.source else {
            continue;
        };
        let case = temp.join(spec.id);
        generate::write_family_case(&case, family, shape).unwrap();
        let committed = root().join(format!("docs/examples/pack/{0}/{0}.case", spec.id));
        let files = example_pack::files_under(&case);
        assert_eq!(files, example_pack::files_under(&committed), "{}", spec.id);
        for file in files {
            let text = |dir: &Path| {
                std::fs::read_to_string(dir.join(&file))
                    .unwrap()
                    .replace("\r\n", "\n")
            };
            assert_eq!(text(&case), text(&committed), "{} {file}", spec.id);
        }
    }
    std::fs::remove_dir_all(&temp).unwrap();
}

#[test]
fn test_uix_22_every_example_has_a_guide_with_result_and_tolerance() {
    let manifests: Vec<_> = examples().into_iter().map(|(_, m)| m).collect();
    let guides = read("docs/user-guide/src/39-example-guides.md");
    assert_eq!(
        guides,
        generate::guides(&manifests),
        "run `cargo run -p example-pack -- generate`"
    );
    assert_eq!(
        guides.matches("**Expected result.**").count(),
        manifests.len()
    );
    assert_eq!(guides.matches(" percent.\n").count(), manifests.len());
    // UIX-21: the wiki links to the pack; UIX-22.5: the guides are in the book.
    assert!(read("docs/user-guide/src/38-downloads-and-videos.md").contains("39-example-guides.md"));
    assert!(read("docs/user-guide/guide.yaml").contains("39-example-guides.md"));
}
