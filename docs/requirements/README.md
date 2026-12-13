# Requirements Baseline

This directory holds the formal Gherkin-style requirements (`.feature.md` files), their
traceability sidecars (`.feature.tracing.json`), and the Change Records (`changes/*.toml`) that
explain each change to a merged requirement. `/peak-workflow:capture-requirements` writes all three.

A full requirements specification, an atomic requirements checklist, and a traceability table
already exist for this project at `docs/requirements-specification.md`,
`docs/atomic-requirements-checklist.md`, and `docs/traceability-table.md`. These are the primary
source material `/peak-workflow:capture-requirements` derives the `.feature.md` files from — it
should not re-derive requirements from scratch, but should translate each existing requirement ID
(e.g. `GEO-01`, `PHY-24`, `VER-16`) into a Gherkin-style TOR and preserve the ID mapping.

## Conventions

- Feature numbers (`NN`) are stable once assigned and never reused.
- TOR IDs (`TOR-NN-XXXXXXX`) are **immutable** once merged to develop — they are foreign keys
  referenced by epic specs, tests, and handoffs — and are never reused.
- A change in meaning gets a **new ID**: a `supersede` Change Record names the successor. A
  requirement nobody needs any more is retired with a `retire` record. Only a same-meaning
  rewording with passing test evidence keeps its ID (a `reword` record).
- Change Records are history: written once, never edited.
- Every change travels through a `docs/{task-short-name}` branch via
  `/peak-workflow:capture-requirements`; merging the branch is the approval.
- `docs/.peak-workflow.toml` holds the project's format (kept by `/peak-workflow:setup` and
  `/peak-workflow:upgrade` — do not edit it) and `[lifecycle] disputed_threshold_days`, how long
  a requirement may stay disputed before it blocks work (default 30; `# Safety` requirements: 0).

## Lifecycle

1. Run `/peak-workflow:discover` to establish or update the product vision and ConOps.
2. On UI projects run `/peak-workflow:mockup` to inventory screens and draw wireframes.
3. Run `/peak-workflow:capture-requirements` to derive TOR requirements from the vision/ConOps
   (and from the existing specification documents above, for this project).
4. Run `/peak-workflow:plan-project` to derive epics that implement the TOR requirements
   (and from `docs/implementation-plan.md`'s existing 11-phase build order, for this project).
5. Run `/peak-workflow:start-epic <id>` to implement each epic — tests are derived from
   TOR Given/When/Then.
6. Run `/peak-workflow:wrapup-epic <id>` to independently verify each TOR requirement is satisfied.
