# Result-affecting problems (FAA-06)

A result-affecting problem is a defect that can change a computed result without an error
message. ORION publishes the list here and ships it with each build
(`crates/app/resources/result-affecting-problems.json`), so the check works with the network off.

When a project is opened, ORION reads the ORION version recorded with each run (`runs.json`,
`summary.orion_version`). If a run was made by an affected version, a banner names the problem,
the affected functions and the workaround. Runs made before the version was recorded are not
judged.

## Entry format

| Field | Meaning |
| --- | --- |
| `id` | `RAP-NNNN` |
| `title` | One sentence naming the defect |
| `introduced` | The first affected ORION version |
| `fixed` | The first version without the problem; leave out while it is not fixed |
| `functions` | The affected functions (for example `force and moment integration`) |
| `workaround` | What the user can do to get a correct result now |

## Current list

No result-affecting problems are known for any released version of ORION.
