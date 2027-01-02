# The example pack (UIX-21, UIX-39, VER-20)

One folder per example: `example.toml` (the manifest), `<id>.orion.json` (the headless project
file) and `<id>.case/` (the case; in the GUI, open it with File > Open Example…, or with File > Import OpenFOAM Case…). The folders and the user guide's "Example guides" chapter are written by
the generator from `crates/example-pack/src/specs.rs`; do not edit them by hand.

From the repository root:

| Command | What it does |
| --- | --- |
| `cargo run -p example-pack -- generate --orion target/debug/orion` | writes the pack and the guides |
| `cargo run -p example-pack -- check` | manifest checks (UIX-21, UIX-39) |
| `cargo run -p example-pack -- run --bashrc <etc/bashrc> --scratch <folder> [id...]` | runs the examples with OpenFOAM and records `validation-results.toml` |
| `cargo run -p example-pack -- release-check` | lists each solver type and application with its results; exit 1 refuses the release (VER-20) |

A changed case needs a new run: each record carries a hash of the case and its commands.

The options check (UIX-21.4) covers the options a manifest names, user code and mesh motion. The
monitors a case template writes itself (force coefficients, probes, patch averages) are part of
the template, not options the user chose.
