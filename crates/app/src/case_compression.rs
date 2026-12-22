//! INT-18: `orion compress-case` — compress the stored time folders of a case, or expand them
//! again. Without `--apply` it only says what it would do and changes nothing: the option is
//! the user's consent. The work is in `run_control::compression`.

use run_control::compression;
use run_control::storage::gb_text;
use std::path::Path;

/// The text for stdout, or the problem and the next action.
pub fn run(case_dir: &Path, apply: bool, restore: bool) -> Result<String, String> {
    if !case_dir.join("system").is_dir() && !case_dir.join("constant").is_dir() {
        return Err(
            "The folder is not an OpenFOAM case (it has no system or constant folder). Give the case folder."
                .to_string(),
        );
    }
    if restore {
        let files = compression::compressed_files(case_dir);
        if files.is_empty() {
            return Ok("compress-case: no compressed time-folder files. Nothing to expand.".into());
        }
        let bytes: u64 = files.iter().map(|f| f.bytes).sum();
        if !apply {
            return Ok(format!(
                "compress-case: {} compressed file(s), {} on disk, would be expanded. Nothing was changed. Add --apply to expand them.",
                files.len(),
                gb_text(bytes)
            ));
        }
        let out = compression::restore(case_dir)?;
        return Ok(format!(
            "compress-case: expanded {} file(s): {} -> {}",
            out.files,
            gb_text(out.bytes_before),
            gb_text(out.bytes_after)
        ));
    }
    let plan = compression::plan(case_dir);
    if plan.files.is_empty() {
        return Ok(
            "compress-case: nothing to compress (the first and the latest time stay as they are, and small or already compressed files are skipped)."
                .into(),
        );
    }
    if !apply {
        return Ok(format!(
            "compress-case: {} file(s) in {} time folder(s) ({}), {} now, would be compressed. Nothing was changed. Add --apply to compress them.",
            plan.files.len(),
            plan.times.len(),
            plan.times.join(", "),
            gb_text(plan.plain_bytes())
        ));
    }
    let out = compression::compress(case_dir, &plan)?;
    Ok(format!(
        "compress-case: compressed {} file(s): {} -> {} (saved {})",
        out.files,
        gb_text(out.bytes_before),
        gb_text(out.bytes_after),
        gb_text(out.bytes_before.saturating_sub(out.bytes_after))
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(label: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("orion-cc-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("system")).unwrap();
        for t in ["0", "1", "2"] {
            std::fs::create_dir_all(d.join(t)).unwrap();
            std::fs::write(d.join(t).join("p"), "0.1\n".repeat(5000)).unwrap();
        }
        d
    }

    #[test]
    fn test_int_18_nothing_is_changed_without_apply() {
        let d = case("dry");
        let t = run(&d, false, false).unwrap();
        assert!(
            t.contains("would be compressed. Nothing was changed"),
            "{t}"
        );
        assert!(d.join("1/p").exists() && !d.join("1/p.gz").exists());
        let t = run(&d, true, false).unwrap();
        assert!(t.contains("compressed 1 file(s)"), "{t}");
        assert!(!d.join("1/p").exists() && d.join("1/p.gz").exists());
        let t = run(&d, false, true).unwrap();
        assert!(t.contains("would be expanded. Nothing was changed"), "{t}");
        assert!(d.join("1/p.gz").exists());
        let t = run(&d, true, true).unwrap();
        assert!(t.contains("expanded 1 file(s)"), "{t}");
        assert!(d.join("1/p").exists() && !d.join("1/p.gz").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn test_int_18_a_folder_that_is_not_a_case_is_refused() {
        let d = std::env::temp_dir().join(format!("orion-cc-none-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let e = run(&d, true, false).unwrap_err();
        assert!(e.contains("Give the case folder"), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
