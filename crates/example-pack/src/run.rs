//! The validation run (VER-20.2): each example's case is copied to a scratch folder, its
//! commands run there with OpenFOAM, and the expected result is read from the last time written.

use crate::{digest, files_under, Manifest, Reduce, RunResult, MAX_RUN_SECONDS};
use std::path::Path;

/// The numbers of an ascii OpenFOAM field's `internalField`: one entry per cell, three
/// components for a vector (one entry when the field is uniform).
pub fn internal_field(text: &str) -> Option<Vec<Vec<f64>>> {
    let body = &text[text.find("internalField")? + "internalField".len()..];
    let numbers = |s: &str| -> Option<Vec<f64>> {
        s.trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .split_whitespace()
            .map(|v| v.parse().ok())
            .collect()
    };
    let body = body.trim_start();
    if let Some(rest) = body.strip_prefix("uniform") {
        return Some(vec![numbers(&rest[..rest.find(';')?])?]);
    }
    let start = body.find("\n(")? + 2;
    let end = start + body[start..].find("\n)")?;
    body[start..end]
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(numbers)
        .collect()
}

pub fn reduce(values: &[Vec<f64>], how: Reduce) -> Option<f64> {
    let first = values.iter().filter_map(|v| v.first().copied());
    let all_finite = values.iter().flatten().all(|v| v.is_finite());
    if values.is_empty() || !all_finite {
        return None;
    }
    match how {
        Reduce::Max => first.reduce(f64::max),
        Reduce::Min => first.reduce(f64::min),
        Reduce::Mean => Some(first.sum::<f64>() / values.len() as f64),
        Reduce::MaxMagnitude => values
            .iter()
            .map(|v| v.iter().map(|c| c * c).sum::<f64>().sqrt())
            .reduce(f64::max),
    }
}

/// The expected result's number, read from the last time folder of `case` (not time 0).
pub fn measure(case: &Path, manifest: &Manifest) -> Result<f64, String> {
    let field = &manifest.expected.field;
    let latest = std::fs::read_dir(case)
        .map_err(|e| format!("could not read the case ({})", e.kind()))?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.parse::<f64>().ok().map(|t| (t, name))
        })
        .filter(|(t, _)| *t > 0.0)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .ok_or("the run wrote no time folder")?
        .1;
    let text = std::fs::read_to_string(case.join(&latest).join(field))
        .map_err(|e| format!("could not read {latest}/{field} ({})", e.kind()))?;
    internal_field(&text)
        .and_then(|v| reduce(&v, manifest.expected.reduce))
        .ok_or_else(|| format!("{latest}/{field} holds no finite values"))
}

/// Whether `value` is within the manifest's tolerance of its expected value.
pub fn within(value: f64, manifest: &Manifest) -> bool {
    let e = &manifest.expected;
    (value - e.value).abs() <= e.value.abs() * e.tolerance_percent / 100.0
}

fn copy_case(from: &Path, to: &Path) -> std::io::Result<()> {
    for file in files_under(from) {
        let target = to.join(&file);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(from.join(&file), target)?;
    }
    Ok(())
}

/// Runs one example with the OpenFOAM installation whose `etc/bashrc` is `bashrc`, in
/// `scratch/<id>`. Each command's output goes to `log.<command>` there.
pub fn run_example(
    dir: &Path,
    manifest: &Manifest,
    bashrc: &str,
    openfoam: &str,
    scratch: &Path,
) -> Result<RunResult, String> {
    let work = scratch.join(&manifest.id);
    let _ = std::fs::remove_dir_all(&work);
    copy_case(&dir.join(format!("{}.case", manifest.id)), &work)
        .map_err(|e| format!("could not copy the case ({})", e.kind()))?;
    let start = std::time::Instant::now();
    for command in &manifest.run {
        let log = std::fs::File::create(work.join(format!("log.{}", command[0])))
            .map_err(|e| format!("could not write a log ({})", e.kind()))?;
        let errors = log
            .try_clone()
            .map_err(|e| format!("could not write a log ({})", e.kind()))?;
        // The script is fixed; the paths and the command are its arguments.
        let status = std::process::Command::new("bash")
            .arg("-c")
            .arg(
                "case_dir=$1; shift; command=(\"$@\"); set --; source \"$0\" >/dev/null 2>&1; \
                 cd \"$case_dir\" && \"${command[@]}\"",
            )
            .arg(bashrc)
            .arg(&work)
            .args(command)
            .stdout(log)
            .stderr(errors)
            .status()
            .map_err(|e| format!("could not start bash ({})", e.kind()))?;
        if !status.success() {
            return Err(format!(
                "{} failed; read log.{} in the scratch folder",
                command[0], command[0]
            ));
        }
    }
    let seconds = start.elapsed().as_secs_f64().ceil();
    let value = measure(&work, manifest)?;
    Ok(RunResult {
        id: manifest.id.clone(),
        openfoam: openfoam.to_string(),
        passed: within(value, manifest) && seconds < MAX_RUN_SECONDS,
        value,
        seconds,
        digest: digest(dir, manifest),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_scalar_vector_and_uniform_fields() {
        let scalar = "dimensions [0 0 0 1 0 0 0];\ninternalField nonuniform List<scalar>\n3\n(\n1\n5\n3\n)\n;\n";
        let v = internal_field(scalar).unwrap();
        assert_eq!(reduce(&v, Reduce::Max), Some(5.0));
        assert_eq!(reduce(&v, Reduce::Min), Some(1.0));
        assert_eq!(reduce(&v, Reduce::Mean), Some(3.0));
        let vector = "internalField   nonuniform List<vector>\n2\n(\n(3 4 0)\n(1 0 0)\n)\n;\n";
        let v = internal_field(vector).unwrap();
        assert_eq!(reduce(&v, Reduce::MaxMagnitude), Some(5.0));
        let v = internal_field("internalField uniform (0 2 0);\n").unwrap();
        assert_eq!(reduce(&v, Reduce::MaxMagnitude), Some(2.0));
        let nan = internal_field("internalField uniform nan;\n").unwrap();
        assert_eq!(reduce(&nan, Reduce::Max), None);
    }
}
