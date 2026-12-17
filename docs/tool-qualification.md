# Tool qualification kit (FAA-09)

An applicant who uses ORION results for compliance can show what the tool is required to do and
what its tests found. The kit covers the 4 functions whose results are used for compliance,
modelled on the tool qualification data of RTCA DO-330:

| Function | Tool operational requirements |
| --- | --- |
| Force and moment integration | PST-04, PST-08, MIL-09, MIL-11 |
| Convergence report | NUM-01, NUM-02, NUM-07 |
| Mesh convergence study | MSH-39, MSH-40, NUM-09 |
| Validation comparison | NUM-12, MIL-12, FAA-02, FAA-03 |

For each function the kit gives the requirement text and pass criterion (from
`docs/requirements-specification.md`), its status in `docs/traceability-table.md`, the test cases
(every test function in `crates/` named for one of those requirements, `test_<id>_...`,
`real_<id>_...` or `<id>_...`), and the result of each test case from a `cargo test` run.

## Making the kit for a release

```
cargo test --workspace --no-fail-fast 2>&1 | tee test-results.txt
cargo run -p spec-check -- qualification-kit --results test-results.txt --out tool-qualification-kit.md
```

Run it from the repository root. The command exits 1 and prints the reason when a function names a
requirement that is not in the specification, has no test case, or has no test case in the results.
Tests that need the real solver are opt-in (`ORION_*` variables, see the reference-case catalogue);
without them they show as "ignored" and the kit counts them as not run, so run them for a release.

## What the kit does not do

ORION is a ground analysis tool, not airborne software. The kit does not choose a tool
qualification level and does not qualify the tool for any program; the applicant agrees that with
the certification authority. Changes between releases that can change a result are listed in the
release notes (FAA-07, `docs/release-notes-classification.md`), so the applicant can see whether
a qualification needs repeating.
