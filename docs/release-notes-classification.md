# Classifying release-note changes (FAA-07)

Every version section of `CHANGELOG.md` (the release notes, VER-13) has a `### Result-affecting
changes` section. A change is **result-affecting** when it can change a computed result without
an error message: the case files ORION writes for the solver, a force or moment coefficient, the
convergence report, a mesh-convergence or uncertainty value, or the validation comparison. Every
other change is not result-affecting and needs no entry there.

Each result-affecting entry names the functions it touches, in this form, so a user can judge
whether earlier results or a tool qualification (FAA-09) need to be repeated:

```
- <what changed> (functions: force and moment integration, convergence report)
```

A release with no such change says `- None found in the changes above.` and says how that was
checked. `crates/spec-check/tests/release_notes.rs` fails when a version section has no
`### Result-affecting changes` section, or when an entry that is not `None` names no function.
Entries already published in `docs/result-affecting-problems.md` (FAA-06) are the defects that
such a change may fix.
