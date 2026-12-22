# Reproducible build (VER-19)

Two builds of the same commit, on two machines or in two directories, give a byte-identical
`orion` executable (same SHA-256).

## Recipe

`scripts/reproducible-build.ps1` (Windows, MSVC) and `scripts/reproducible-build.sh` (Linux) run
`cargo build --release --locked -p app --bin orion` with:

| Setting | Why |
| --- | --- |
| `--remap-path-prefix` for the source directory, `CARGO_HOME`, `RUSTUP_HOME` and the toolchain sysroot | panic messages, `file!()` and dependency paths would otherwise carry the build machine's directories |
| `ORION_BUILD_ID` = commit sha, `SOURCE_DATE_EPOCH` = commit time | the only embedded identifier is the commit (`crates/app/build.rs`); no wall-clock time is embedded anywhere |
| `-C link-arg=/Brepro` (MSVC) | the linker's PE timestamp and PDB GUID come from the content, not the clock |
| `-C link-arg=/PDBALTPATH:%_PDB%` (MSVC) | the PE does not embed the build directory's PDB path |
| `--locked`, `CARGO_INCREMENTAL=0` | exact dependency versions from `Cargo.lock`; no incremental state |

The same toolchain version must be used on both machines (the workflow installs current stable on
both runners at about the same time; for a release, pin it with `rust-toolchain.toml` if the two
runs may straddle a Rust release).

## Check

The [Reproducible build workflow](../.github/workflows/reproducible.yml) (manual run or `v*` tag)
builds `orion.exe` on two `windows-latest` machines from different directories and fails if the
SHA-256 values differ. Locally: run the script from two clones at different paths and compare
the printed hashes.
