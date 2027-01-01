//! `orion-release`: the release tool behind VER-21 and the update check of VER-17.
//!
//!   orion-release keygen                      print `secret=<hex>` and `public=<hex>` (stdout)
//!   orion-release public-key                  print the public key of ORION_RELEASE_KEY (stdout)
//!   orion-release manifest <dir> <version> <notes-file>
//!                                             write manifest.json + manifest.sig into <dir>;
//!                                             the secret key is read from ORION_RELEASE_KEY
//!                                             (channel: preview for a pre-release version,
//!                                             else stable)
//!   orion-release feed <out.json> <package-dir>...
//!                                             write the feed a URL update source serves
//!   orion-release verify <dir> <public-hex>   check signature and every file hash
//!   orion-release apply <package-dir> <install-dir> <installed-version> <public-hex>
//!   orion-release rollback <install-dir>
//!
//! Exit codes: 0 success, 1 operational failure (bad signature, hash mismatch), 2 bad invocation.
//! Results go to stdout; diagnostics go to stderr.

use std::path::Path;
use std::process::ExitCode;

use release_update as ru;

fn usage() -> ExitCode {
    eprintln!(
        "{}",
        ui_text::tr!("release_update.error_invalid_invocation_usage_orion")
    );
    ExitCode::from(2)
}

fn fail(e: impl std::fmt::Display) -> ExitCode {
    eprintln!("{}", ui_text::tr!("release_update.error", e = e));
    ExitCode::from(1)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = |i: usize| args.get(i).map(String::as_str);
    match (a(0), args.len()) {
        (Some("--version"), 1) => {
            // not-ui-text: parseable stdout output
            println!("orion-release v{}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        (Some("keygen"), 1) => {
            let (secret, public) = ru::generate_keypair();
            // not-ui-text: parseable stdout output
            println!("secret={secret}\npublic={public}");
            ExitCode::SUCCESS
        }
        (Some("public-key"), 1) => {
            let Ok(secret) = std::env::var("ORION_RELEASE_KEY") else {
                return fail(ui_text::tr!("release_update.orion_release_key_is_not_set"));
            };
            match ru::public_key_of(&secret) {
                Ok(p) => {
                    println!("{p}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        (Some("manifest"), 4) => {
            let Ok(secret) = std::env::var("ORION_RELEASE_KEY") else {
                return fail(ui_text::tr!("release_update.orion_release_key_is_not_set"));
            };
            let notes = match std::fs::read_to_string(args[3].as_str()) {
                Ok(n) => n,
                Err(e) => {
                    return fail(ui_text::tr!(
                        "release_update.could_not_read_the_release_notes",
                        args = args[3],
                        e = e
                    ))
                }
            };
            match ru::write_signed_manifest(Path::new(&args[1]), &args[2], &notes, &secret) {
                Ok(m) => {
                    // not-ui-text: parseable stdout output
                    println!("manifest v{} {} files", m.version, m.files.len());
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        (Some("feed"), n) if n >= 3 => {
            let packages: Vec<_> = args[2..].iter().map(std::path::PathBuf::from).collect();
            let feed = match ru::source::build_feed(&packages) {
                Ok(f) => f,
                Err(e) => return fail(e),
            };
            let written = serde_json::to_vec_pretty(&feed)
                .map_err(std::io::Error::from)
                .and_then(|body| std::fs::write(&args[1], body));
            match written {
                Ok(()) => {
                    // not-ui-text: parseable stdout output
                    println!("feed {} releases", feed.releases.len());
                    ExitCode::SUCCESS
                }
                Err(e) => fail(ui_text::tr!(
                    "release_update.could_not_write_the_feed_check",
                    e = e
                )),
            }
        }
        (Some("verify"), 3) => match ru::verify_package(Path::new(&args[1]), &args[2]) {
            Ok(p) => {
                println!(
                    // not-ui-text: parseable stdout output
                    "ok v{} {} files",
                    p.manifest.version,
                    p.manifest.files.len()
                );
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        (Some("apply"), 5) => {
            match ru::apply_update(Path::new(&args[1]), Path::new(&args[2]), &args[3], &args[4]) {
                Ok(a) => {
                    // not-ui-text: parseable stdout output
                    println!("updated v{} -> v{}", a.from_version, a.to_version);
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        (Some("rollback"), 2) => match ru::roll_back(Path::new(&args[1])) {
            Ok(v) => {
                // not-ui-text: parseable stdout output
                println!("restored v{v}");
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        _ => usage(),
    }
}
