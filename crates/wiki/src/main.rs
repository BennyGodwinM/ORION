//! `wiki build <folder>`: writes the offline help wiki.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [command, out] = args.as_slice() else {
        eprintln!("usage: wiki build <folder>");
        return ExitCode::from(2);
    };
    if command != "build" {
        eprintln!("usage: wiki build <folder>");
        return ExitCode::from(2);
    }
    match wiki::write(std::path::Path::new(out)) {
        Ok(pages) => {
            println!("{pages} files written");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}
