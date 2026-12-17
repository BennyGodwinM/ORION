//! MON-21: the field reader, run while a writer standing in for the solver rewrites the time
//! directory's files (truncate, then write in small pieces, the way a solver writes a field it
//! has opened in place), either fails with an error that says the files are incomplete or
//! returns every cell's true value. It never panics and never returns a half-read list.

use post_processing::field_reader::{read_result_fields, FieldData};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const CELLS: usize = 3000;
const GENERATIONS: u32 = 40;

fn header(class: &str, object: &str) -> String {
    format!("FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {class};\n    object {object};\n}}\n\ndimensions [0 2 -2 0 0 0 0];\n")
}

/// `p` for generation `g`: cell j holds `g * j`.
fn p_text(g: u32) -> String {
    let mut text = header("volScalarField", "p");
    text.push_str(&format!(
        "internalField nonuniform List<scalar>\n{CELLS}\n(\n"
    ));
    for j in 0..CELLS {
        text.push_str(&format!("{}\n", f64::from(g) * j as f64));
    }
    text.push_str(")\n;\nboundaryField\n{\n}\n");
    text
}

/// `U` for generation `g`: cell j holds `(g j 0)`.
fn u_text(g: u32) -> String {
    let mut text = header("volVectorField", "U");
    text.push_str(&format!(
        "internalField nonuniform List<vector>\n{CELLS}\n(\n"
    ));
    for j in 0..CELLS {
        text.push_str(&format!("({g} {j} 0)\n"));
    }
    text.push_str(")\n;\nboundaryField\n{\n}\n");
    text
}

fn write_in_pieces(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?; // truncates, as an in-place rewrite does
    for piece in text.as_bytes().chunks(700) {
        file.write_all(piece)?;
        file.flush()?;
    }
    Ok(())
}

#[test]
fn test_mon_21_a_field_read_during_a_rewrite_is_an_error_or_every_true_value() {
    let case = std::env::temp_dir().join(format!("orion-mon21-fields-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    let time_dir = case.join("100");
    std::fs::create_dir_all(&time_dir).unwrap();
    write_in_pieces(&time_dir.join("p"), &p_text(1)).unwrap();
    write_in_pieces(&time_dir.join("U"), &u_text(1)).unwrap();

    let done = Arc::new(AtomicBool::new(false));
    let writer = {
        let (done, time_dir) = (Arc::clone(&done), time_dir.clone());
        std::thread::spawn(move || {
            let mut errors = Vec::new();
            for g in 2..=GENERATIONS {
                for (name, text) in [("p", p_text(g)), ("U", u_text(g))] {
                    if let Err(e) = write_in_pieces(&time_dir.join(name), &text) {
                        errors.push(format!("{name} generation {g}: {e}"));
                    }
                }
            }
            done.store(true, Ordering::SeqCst);
            errors
        })
    };

    let (mut ok, mut incomplete) = (0, 0);
    while !done.load(Ordering::SeqCst) {
        match read_result_fields(&time_dir) {
            Ok(fields) => {
                ok += 1;
                let Some(FieldData::Scalars(p)) = fields.fields.get("p") else {
                    panic!("p is not a per-cell scalar list");
                };
                let Some(FieldData::Vectors(u)) = fields.fields.get("U") else {
                    panic!("U is not a per-cell vector list");
                };
                assert_eq!((p.len(), u.len()), (CELLS, CELLS), "a half-read list");
                // Every value is from one generation: p[j] = g j, U[j] = (g' j' 0).
                let g = p[1];
                assert!(p.iter().enumerate().all(|(j, v)| *v == g * j as f64));
                assert!(u
                    .iter()
                    .enumerate()
                    .all(|(j, v)| v[1] == j as f64 && v[0] == u[0][0]));
            }
            Err(_) => incomplete += 1,
        }
    }
    let errors = writer.join().expect("the writer thread");
    assert!(
        errors.is_empty(),
        "the reads blocked the writer: {errors:?}"
    );
    eprintln!("MON-21: {ok} complete reads, {incomplete} reads of a file still being written");
    // Afterwards the final generation reads back whole.
    let fields = read_result_fields(&time_dir).expect("the finished files read");
    assert_eq!(
        fields.scalar_values("p", CELLS).map(|p| p[1]),
        Some(f64::from(GENERATIONS))
    );
    let _ = std::fs::remove_dir_all(&case);
}
