---
title: "Projects, History and Recovery"
---

# Projects, History and Recovery {#ch:projects-history-recovery}

## What you will learn

- What a project folder contains, and why every file is plain text or an inspectable binary.
- How [autosave]{.idx}, file locks and crash-safe writes work, and what the application does after a crash.
- What the change history records, and which kinds of entry exist.
- How [suppression]{.idx} removes one change without rewriting history, and how dependencies are found.
- What a [snapshot]{.idx} is, where snapshots are stored, and what they leave out.
- How [rollback]{.idx} and Undo rollback work, and how an interrupted rollback is recovered.
- How the application marks a mesh and its results [out of date]{.idx}.

::: note
This chapter explains how the mechanisms work. Chapter 25 (@sec:s06) gives the procedures and the exact texts of the History & Trust screen.
:::

## The project folder

A project is a folder. The application keeps everything in it as ordinary files. You can copy the folder, put it under version control, archive it, and read most of it in a text editor. Nothing is stored in a hidden database.

A project named `wing` produces:

| File | Contents |
|---|---|
| `wing.orion.json` | The project file: its name and length unit, and the saved state. A project saved by the earlier StokesFOAM name (`wing.stokesfoam.json`) is renamed to this on open |
| `wing.history.jsonl` | The change history, one JSON record per line, appended and never rewritten |
| `wing.runs.json` | The run history |
| `wing.lock` | An operating-system file lock, held while the project is open |
| `wing.recovery-a.json`, `wing.recovery-b.json` | Two alternating autosave segments |
| `wing.history-behind.json` | A marker written when the saved project is behind the history |
| `wing.credibility.json` | The credibility record's choices: bases, acceptability criteria, assumptions, compliance claims (Chapter 15) |
| `wing.convergence.json` | Mesh convergence studies (Chapter 15) |
| `wing.marking.json` | The handling marking, when one is set (Chapter 25) |
| `wing.versions/` | The last 10 autosaves and 5 saves, each restorable from History & Trust |
| `wing.rollback-journal.json` | Exists only while a rollback is running |
| `wing.snapshots/` | Snapshots of the case inputs, and the blob store |

: Files of a project. {#tbl:project-files}

The project name is part of every file name. The application refuses to create a project whose name already exists in the folder, compared the way the file system compares names, so `alpha` and `Alpha` collide on Windows. It also refuses when files left by an earlier project of the same name are still in the folder (a lock, recovery data, a history). Those files are keyed on the name alone, and a new project would otherwise pick up another project's history.

::: note
**Plain text.** The project file, the history and the snapshots are JSON. The history is one record per line, so a line-based tool such as `grep`, a diff or a version-control system works on it. The only binary files are blobs in the snapshot store, and those are named by the hash of their content.
:::

The OpenFOAM case files are written into the case folder by the case writer from the project state, and are regenerated from it. They are outputs of the project. The project is the source.

## Crash-safe saving

A save that writes straight over the old file can leave a half-written file if power fails in the middle. The application never does that.

**Atomic writes.** Each file is written to a temporary file in the same folder, flushed to disk with `fsync`, and then renamed over the old name. A rename is one atomic step, so a reader sees either the whole old file or the whole new file. The extra step of syncing the folder entry has no effect on Windows with NTFS, which journals the directory itself.

**The lock.** While a project is open, the application holds an operating-system lock on `<name>.lock`. A second copy of the application cannot open the same project. The operating system releases the lock if the process ends for any reason. A lock that is *left over*, meaning that nothing holds it but the file is there, therefore means an unclean shutdown. The application takes that as the sign that recovery may be needed.

### Autosave

Every 60 seconds by default, the application writes the project state to one of two recovery segments, `recovery-a` and `recovery-b`, alternately. The interval is **Autosave interval (seconds)** under Settings, General, from 1 to 60 seconds. Each autosave and each explicit save is also kept as an earlier version (below).

Two segments exist for a reason. If the machine fails while one is being written, the temporary file is discarded by the atomic write and the other segment is intact. At worst you lose one interval of work, and the previous state is always readable.

### Recovery

When you open a project whose lock was left behind, the application compares the project file and the two segments. Each carries a `saved_at` time stamp in nanoseconds. It picks the **newest readable** one and offers it to you. You can accept it or keep the last explicit save.

The history can be ahead of the saved project. The history is appended on every recorded edit, while the project file is written at save and autosave points. If the history has entries that the recovered project does not reflect, the application appends a `recovery_note` entry that says so, and writes a `history-behind` marker. Loading or recovering a project does not otherwise add entries to the history. The log records what you did, and opening a file is not an edit.

### Undo and redo

**Undo** (Ctrl+Z) and redo are a separate mechanism from the change history. They keep a stack of snapshots in memory for the session. Undo steps back through your own edits in this session. The history is the permanent record across sessions. An edit counts when it is complete, that is when a field loses focus, you press Enter or you change a selection. It does not count per keystroke. Typing "0.0725" in a field is one change, not six.

### Damaged files and backups

The project file, the recovery segments and every change-history line carry a SHA-256 checksum. A file whose content no longer matches its checksum is reported as damaged. If the project file is damaged, the banner offers **Open the newest backup**: the damaged file is set aside beside it as `<name>.orion.json.damaged` and the newest kept version that reads whole opens in its place.

### Earlier versions

The application keeps the last 10 autosaves and the last 5 explicit saves in `<name>.versions/`. History & Trust lists them under **Earlier versions**, newest first, each with **Restore** (Chapter 25). A restore can be undone with Ctrl+Z and is kept in the project file only when you save.

### Disk space

Every save, autosave and Save As first checks the free space on the volume. Below 5 GB the application warns; below 1 GB it stops writing safely (a run is stopped so it can be resumed, and no new run starts), so a full disk does not leave a half-written file.

## The change history

The history is an append-only log. Every edit that changes what the case would produce adds one record. Records are never edited or deleted. This is what makes the log an audit trail: you can show what the case was at any point and who changed what.

### Entry fields

Each entry has:

| Field | Meaning |
|---|---|
| `timestamp`, `kind`, `description` | When, what type, and a sentence |
| `justification` | Your reason, where one is required (for example an override) |
| `field`, `old_value`, `new_value` | For a field edit: what changed, from, to |
| `patch_created`, `patch_referenced` | Patch names the change creates or uses |
| `touches` | Names of settings the change involves, for dependency detection |
| `suppresses`, `resolves`, `restores` | Links from meta entries to the changes they act on |
| `snapshot`, `before_snapshot` | The snapshot after the change, and before it where recorded |
| `category` | For project edits, the kind of input |
| `rolls_back_to`, `undoes_rollback` | Links from rollback entries |

: Fields of a history entry. {#tbl:entry-fields}

### Kinds of entry

| Kind | What it records | Suppressible |
|---|---|---|
| `field_edit` | A Case Setup field changed | Yes |
| `project_edit` | A change to geometry, patches, domain, refinement boxes, material point, mesh settings or core count, or to a study's parameters or matrix (the `category`) | Yes |
| `mesh_quality_override` | A mesh-quality gate override, with the justification (Chapter 12) | No (a decision, not a rebuildable value) |
| `recovery_note` | The history was ahead of the recovered project | No |
| `suppression` | A change was suppressed | No (meta) |
| `dependency_resolution` | The dependencies of a suppression were resolved with it | No (meta) |
| `restoration` | A suppressed change was restored | No (meta) |
| `rollback` | The case was rolled back to a change | No (meta) |
| `rollback_undo` | A rollback was undone | No (meta) |

: Kinds of history entry. {#tbl:kinds}

The **meta** kinds record actions taken on the history itself. They are never replayed and never suppressed, and a rollback does not mark them as rolled back.

Because the history is the project's record, it also stands for what you can claim. A mesh-quality override, for example, is in the log with your justification and the time. A later reader sees that the gate was passed by a decision, not by the mesh.

## Suppression

**Suppression** removes one change from the case as if it had never been made, and keeps the record of it.

The history is not rewritten. The application derives the suppressed state by **[replay]{.idx}**: it takes the recorded changes in order, leaves out the suppressed ones, and rebuilds the case. This is why the log can stay append-only. A suppression is itself an entry (`suppression`), and a later `restoration` entry reverses it. The History & Trust screen asks you to confirm, then reports the fields that changed as a result, each with its value before and after.

### Dependencies

Some changes make sense only because of an earlier one. A boundary condition on a patch needs the patch to exist. A surface refinement level for a patch needs the geometry that has the patch. If you suppress the earlier change and leave the later ones, the case would contain orphans. The application detects the dependencies first and names them. It never drops a change silently.

The rules:

| If you suppress | The application finds as dependants |
|---|---|
| A change that creates a patch (`patch_created`) | Changes that reference that patch (`patch_referenced`) |
| A geometry import or replacement | Later patch edits, and surface-level settings, until the next geometry change |
| A refinement box $N$ | The "Refinement box $N$ level" settings |
| A patch | The "Surface levels 'name'" settings of that patch |
| Any change | Changes whose `touches` names overlap |

: Dependency rules. {#tbl:deps}

The search is **transitive**: dependants of dependants are included. @fig:suppression-dependency shows a chain.

![Three chains of changes. Suppressing change 3, the geometry import, depends on 5 and then 8. Change 7 has no dependants.[^c16sd]](img/figures/suppression-dependency.svg){#fig:suppression-dependency width=80%}

[^c16sd]: Example numbering. The rules are those of Table @tbl:deps.

If dependants exist, a dialog lists them. For a project edit you choose **Suppress them all**, which suppresses the change and each dependant, each recorded as its own entry, or **Cancel**. For a Case Setup edit you choose **Resolve and Suppress**, which clears the dependants' reference to the change, records the resolution (`dependency_resolution`) and suppresses the change alone, or **Cancel**. Nothing changes until you confirm.

### Why a change cannot be suppressed

Every row of the History & Trust screen states, in visible text, whether it can be suppressed. When it cannot, it says why:

| Text | Reason |
|---|---|
| `Can be suppressed` | |
| `Cannot be suppressed: it records an action on the history, not an edit to the case` | The entry is meta, or a recovery note |
| `Cannot be suppressed: it was rolled back (change #R) and is kept for audit only` | A rolled-back change stays for the record |
| `Cannot be suppressed: it is already suppressed; restore it instead` | Use **Restore this change** |
| `Cannot be suppressed: it records a decision, not a value that can be rebuilt` | A mesh run or a gate override |
| `Cannot be suppressed: it was recorded before the project kept a snapshot of the case after each change, so the case cannot be rebuilt without it` | A project edit from before snapshots |
| `Cannot be suppressed: <job> is running; stop it, then try again` | `The mesh run` or `The solver run` is active |
| `Cannot be suppressed: change #5 depends on it` | A later change needs it (`changes #5 and #8 depend on it` for several) |

: Suppressibility messages. {#tbl:suppressibility}

## Snapshots

A **snapshot** is a plain-text copy of the case inputs after one recorded change. It is the thing that makes rollback exact: to return to change $n$, the application restores the snapshot taken after change $n$.

A snapshot holds the **inputs**:

- the geometry, including the generated mesh that belongs to it;
- patches and their roles;
- the domain and refinement boxes;
- the material point;
- the mesh settings;
- the Case Setup wizard values, with the chord length.

It does not hold the **outputs**: solver fields, residual histories and run results are not in it. A rollback restores what you chose and not what the solver computed. If the inputs change, the results no longer correspond to them, which is why the out-of-date mark exists.

Snapshots contain no absolute paths, so a project folder that moves to another drive or machine still works.

### The blob store

A geometry or mesh file can be large, and most changes do not alter it. Storing a copy with every snapshot would be wasteful. The application stores each large file **once**, in the `objects/` folder, under a name that is the SHA-256 hash of its content. A snapshot refers to the blob by its hash. A hundred snapshots of the same geometry share one blob. The mesh blob is stored in a compact binary format whose first bytes read `SFMESH01`.

![A project's snapshot folder: one JSON snapshot per change, shared blobs named by hash, and a journal that exists only during a rollback.[^c16sn]](img/figures/snapshot-store.svg){#fig:snapshot-store width=80%}

[^c16sn]: The figure is schematic. The project-store crate writes `<name>.snapshots/entries/<n>.json`, `<name>.snapshots/deltas/<n>.json` and `<name>.snapshots/objects/<sha256>`; the journal is `<name>.rollback-journal.json` beside the project file (Chapter 53).

The History & Trust screen shows the **number of snapshots** and the **size of the store** in megabytes (1 MB = $10^6$ bytes), so that you can see when the store is growing.

Snapshots survive a restart and a forced stop. They are written with the same crash-safe method as every other file.

## Rollback

**[Rolling back]{.idx}** returns the case to the state it had after a chosen change. You click **Roll back to here** on that row.

### What happens

1. The application checks that the rollback is allowed (below).
2. It writes a **[journal]{.idx}** recording the state before the rollback.
3. It restores the snapshot of the target change. The case then matches that snapshot. A state comparison, which compares the case with the snapshot field by field, must find **0 differences**.
4. It appends a `rollback` entry, "Rolled back to change #N". The entry's snapshot is the target's. Its `before_snapshot` is the state that you left, which is kept.
5. It clears the journal.

The changes after the target are not deleted. They are marked `Rolled back`, which means they remain in the log for audit and are not part of the current case. There is no control to re-apply one of them on its own. The reason is that they were made against a state that no longer exists, so applying one alone would not reproduce what you had. To get the later state back, undo the rollback.

![A history of ten edits rolled back to change 4. Changes 5 to 10 are marked rolled back; the rollback is entry 11, and a new edit follows.[^c16ht]](img/figures/history-timeline.svg){#fig:history-timeline width=80%}

[^c16ht]: Example numbering.

### When a rollback is refused

A rollback is refused, and the case stays unchanged, when:

- the mesher or the solver is running (the message names the job and how to stop it);
- the target has no snapshot, for example an entry made before snapshots existed;
- the target is already rolled back;
- the target is the latest change, because there is nothing to roll back.

The row then shows **Roll back to here** disabled, with `Cannot roll back to here: <reason>` under it (@tbl:s06-rollback-reasons).

### Undo rollback

Immediately after a rollback, **Undo rollback** restores the exact state from before it, using the `before_snapshot`. It appends a `rollback_undo` entry, "Undid the roll-back to change #N". The option exists only while nothing but meta entries and recovery notes follow the rollback. A **new edit ends it**: after that the state before the rollback is no longer the parent of your current case.

### An interrupted rollback

Rollback is a multi-step operation on several files, and a crash during it could leave a mix. That is why a journal is written first. If the application starts and finds a journal, it knows a rollback did not finish. It restores the state from before the rollback. The result is that the case equals the state before the rollback began, with 0 differences, and none of the interrupted rollback is partly applied.

Changing the case files for the mesh and the Case Setup uses fingerprints, 64-bit FNV-1a hashes of each file. Undo uses them to detect that the files on disk do not match what the snapshot expects. If the mesh on disk differs, the undo is refused. The Case Setup files are rewritten all together or not at all.

## Out-of-date marks

A rollback or suppression can change what an existing mesh and its results were built from. The mesh then no longer matches the inputs. The application marks this explicitly.

**What triggers it.** A rollback or suppression that alters the geometry, patches, domain, refinement boxes, material point or mesh settings. A change to Case Setup values only does not change the mesh.

**What is marked.** The existing mesh and every result built on it.

**Where it is shown.** The Mesh Workspace (S-02), Run & Monitor (S-04) and Post-Processing (S-05) each show the heading `Mesh out of date` and the text `The mesh is out of date: change #4 (<description>) was suppressed. Next: click "Mesh" on the Mesh Workspace (S-02).` (`rolled back` for a roll-back). The credibility record (Chapter 15) of the affected results carries the line `Built on an out-of-date mesh: …`.

**What is refused.** Clicking Run does not start a solver: `Cannot run the solver: the mesh is out of date, because change #4 (<description>) was suppressed.` / `Next: click "Mesh" on the Mesh Workspace (S-02), then click Run again.`

**When it clears.** After a new mesh run, or when a state comparison finds **0 differences** between the current case and the state the mesh was built from. If the comparison finds even one difference, the mark stays. A second rollback that returns the case to the state the mesh was built from clears it, and the mesh is valid again without re-meshing.

::: example
**An example sequence.** Change #3 imports a wing, #4 sets a refinement box to level 5, and you mesh and solve. You then suppress #4.

1. The mesh was built with the box. The case inputs now lack it. The mesh is marked out of date, and the three screens say so and name change #4.
2. Run is refused with a message that names change #4 and tells you to click Mesh.
3. If a later action returns the case to exactly the state the mesh was built from, and the state comparison finds 0 differences, the mark clears and the earlier mesh and results are valid again. With even one difference, the mark stays.
:::

## Key points

- A project is a folder of plain-text files. The history is append-only JSON lines.
- Every write is atomic: temporary file, flush, rename. A left-over lock marks an unclean shutdown.
- Autosave alternates between two segments, every 30 s by default, and recovery chooses the newest readable state.
- The history records edits when they complete. Meta entries (suppression, rollback and their undo) are never replayed.
- Suppression is derived by replay. Dependencies are found, named and resolved together, never dropped silently.
- A snapshot holds case inputs, not results. Large files are stored once by their SHA-256 hash.
- Rollback restores a snapshot with 0 differences, keeps later changes for audit only, and can be undone until you make a new edit.
- An interrupted rollback returns to the state before it.
- A rollback or suppression that changes mesh inputs marks the mesh and results out of date. The mark clears only on a state comparison with 0 differences.

## Check your understanding

1. Why does the history use an append-only file instead of editing entries when you suppress a change?
2. Why does a left-over lock file trigger a recovery offer, while a missing lock file does not?
3. You roll back to change 4 of 10, then change a boundary value. Can you still undo the rollback?
4. A solver run is in progress. You click Suppress this change. What happens?
5. Two snapshots refer to the same 400 MB mesh. How much disk space do the two meshes take?

::: note
**Answers.**

1. The log is the audit trail. Editing it would remove the evidence of what happened. Replay derives the suppressed state from the log, so the log stays complete.
2. The operating system releases the lock when the process ends, whatever the cause. A lock file with nothing holding it means the last session did not close the project normally.
3. No. A new edit ends the chance to undo. Only meta entries and recovery notes may follow the rollback entry.
4. The action is refused and the case stays unchanged. The message names the running job and says how to stop it.
5. About 400 MB, one blob. The snapshots refer to it by hash.
:::
