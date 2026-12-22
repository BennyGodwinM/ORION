//! `readme-status <data.json> <README.md>`: rewrites the block between the status markers in
//! README.md from the Gantt chart's `data.json` (https://bennygodwinm.github.io/ORION/gantt/data.json).
//! A development tool, not part of the shipped build.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [data_path, readme_path] = args.as_slice() else {
        eprintln!(
            "Error: expected two arguments, <data.json> and <README.md>.\n\
             Usage: cargo run -p readme-status -- data.json README.md"
        );
        return ExitCode::from(2);
    };
    match run(data_path, readme_path) {
        Ok(changed) => {
            println!("{}", if changed { "updated" } else { "unchanged" });
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::from(1)
        }
    }
}

fn run(data_path: &str, readme_path: &str) -> Result<bool, String> {
    let raw = std::fs::read_to_string(data_path).map_err(|e| {
        format!(
            "could not read the Gantt data file ({e}). Download it from {} first.",
            readme_status::DATA_URL
        )
    })?;
    let data: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("the Gantt data file is not valid JSON ({e}). Download it again."))?;
    let readme = std::fs::read_to_string(readme_path)
        .map_err(|e| format!("could not read the README ({e}). Pass the path to README.md."))?;
    let block = readme_status::render(&data)?;
    let updated = readme_status::splice(&readme, &block)?;
    if updated == readme {
        return Ok(false);
    }
    std::fs::write(readme_path, updated)
        .map_err(|e| format!("could not write the README ({e}). Check that it is writable."))?;
    Ok(true)
}
