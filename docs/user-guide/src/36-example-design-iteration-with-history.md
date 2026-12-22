---
title: "Example 5: Design Iteration with Change History, Suppression and Rollback"
---

# Example 5: Design Iteration with Change History, Suppression and Rollback

`HISTORY & TRUST · AUDIT TRAIL · REVERSIBLE EDITS`

Design work is a sequence of edits, most of which turn out to be wrong, and the cost of a wrong edit is the time it takes to find and undo it. History & Trust records every edit in order and lets you remove one, or return the whole case to the state after any earlier one. This chapter follows one iteration session on a small case and shows each operation as it is used.

::: note
**Status tags.** `AVAILABLE` marks a step that works in the application as built (roll-back and the suppression of every kind of change are in History & Trust). The `TOR-06-…` ids name the requirement scenarios in `docs/requirements/06-change-history.feature.md` that each step meets.
:::

::: note
**Status tags for numbers.** `VERIFIED`: from a repository verification document or test. `ARITHMETIC`: computed here with the steps shown. `ILLUSTRATIVE`: a value invented for the story, shown only to make a ledger readable. Units: SI, with US customary in parentheses for key quantities.
:::

## Objectives

- Read the Change History table and know what each row records.
- Suppress a Case Setup edit, read the diff of the rebuilt case, and restore it.
- Resolve a dependency conflict, and know what the dependency rule protects.
- Understand what rolling back to change #N does, and how it differs from suppression.
- Know when the mesh becomes out of date and what the application refuses to do until you re-mesh.
- Use the credibility record to say what you have not yet shown.

## Prerequisites

- Familiarity with the workflow bar and with Case Setup. [Example 2: NACA 0012 Wing](33-example-airfoil-2d-naca0012.md) shows a comparable setup.
- A project with a meshed and solved case. The story uses the "wing box" reference case of the requirements, a closed box from (0, 0, 0) to (1000, 100, 200) mm with 12 triangles, a patch `wing`, 10 chords upstream and 20 downstream.

## 1. How the record works

Every edit that changes the case adds a row. A row has a number, the field, the old and new value, and the time in UTC (columns `#`, `Field`, `Old → New`, `Time (UTC)`, `Status` and `Actions`). The numbering never changes and nothing is deleted: the record is append-only. An operation that removes the effect of an edit, such as a suppression, is itself recorded as a new row.

The case on disk is a function of the record. To suppress change #N the application rebuilds the case by replaying every change except #N, then shows what differs (TOR-06-iTPXv3J). So suppression is not editing a file: it is replaying a smaller history.

### 1.1 The story ledger

The session below has 12 changes. The values are invented for the story (`ILLUSTRATIVE`), apart from the wing-box dimensions and the cell counts, which come from the repository (`VERIFIED`).

| # | Field | Old → New | Kind |
|---|---|---|---|
| 1 | Geometry | (none) → wing-box.stl, 12 triangles | geometry |
| 2 | Patch created | (none) → `wing`, 12 faces | patch |
| 3 | Domain, Downstream (chords) | 10 → 20 | domain |
| 4 | Mesh resolution, base cell size (mm) | 500 → 250 | mesh setting |
| 5 | Patch role (domain) | Unassigned → Freestream | Case Setup |
| 6 | Patch role (wing) | Unassigned → Wall | Case Setup |
| 7 | Inlet velocity (m/s) | (empty) → 20 | Case Setup |
| 8 | Turbulence model | kEpsilon → kOmegaSST | Case Setup |
| 9 | Mesh resolution, Max level (wing) | 5 → 6 | mesh setting |
| 10 | Inlet velocity (m/s) | 20 → 35 | Case Setup |
| 11 | Monitor forces and moments | off → on | Case Setup |
| 12 | Turbulence intensity (%) | 1 → 5 | Case Setup |

: The change ledger of the story {#tbl:hist-ledger}

*Source: ledger invented for this chapter; row formats follow the Change History table. Geometry, domain, patch and wing-box facts: `docs/requirements/fixtures/wing-box.md` (`VERIFIED`). The mesh run records its own entry, "Mesh run resolution: …", with the base cell size and the levels, each marked as the geometry-derived default or your value, and "Refinement shells: off" when shells are off; those entries are omitted here for brevity.*

Two numbers show what the mesh edits cost. With base cell size 250 mm the background mesh of the wing box is $124\times81\times81$ cells; at 500 mm it is fewer.

::: example
**CALC 36.1** · Background cells of the wing box at base 250 mm `VERIFIED`

Cells per axis (domain length over base size, rounded up), domain 31,000 × 20,100 × 20,200 mm:

$$
n_x = \lceil 31000/250 \rceil = 124,\quad n_y = \lceil 20100/250 \rceil = 81,\quad n_z = \lceil 20200/250 \rceil = 81
$$

Total:

$$
124\times81\times81 = 813\,564
$$

*Source: `docs/requirements/fixtures/wing-box.md`; the repository's real-solver gate records 813,564 background and 872,818 castellated cells at level 5 on the `wing` patch.*
:::

At base 500 mm:

::: example
**CALC 36.2** · Background cells of the wing box at base 500 mm `ARITHMETIC`

Cells per axis:

$$
n_x = \lceil 31000/500 \rceil = 62,\quad n_y = \lceil 20100/500 \rceil = 41,\quad n_z = \lceil 20200/500 \rceil = 41
$$

Total:

$$
62\times41\times41 = 104\,222
$$

*Same rule as CALC 36.1.*
:::

So change #4 multiplies the background cell count by $813{,}564/104{,}222 = 7.8$ (the ratio is near 8 because three axes halve, with round-up effects). Remember it for section 5: undoing change #4 changes the mesh.

## 2. Reading the table

Open **History & Trust**. The Change History table lists the rows of the ledger.

![History & Trust with the Change History table, the Mesh Convergence / GCI Study region and the Credibility Record card.](img/screens/s06-history-populated-dark.png){#fig:hist-main width=90%}

With a case that has no recorded edits, the table reads "No changes recorded yet for this case." `AVAILABLE`.

Read the Status column of @fig:hist-main `AVAILABLE` (TOR-06-cBTXGNl). Every row states in text whether it can be suppressed: "Can be suppressed", or "Cannot be suppressed: <reason>", for example "Cannot be suppressed: change #7 depends on it" or "Cannot be suppressed: it records a decision, not a value that can be rebuilt" on a mesh-run row. The Actions column holds **Suppress this change** and **Roll back to here**.

## 3. Suppress an edit

**Situation.** Change #12 raised the turbulence intensity from 1 % to 5 %. After a solve the drag moved by more than the tolerance and you suspect the new intensity. You want the case without it.

### 3.1 Steps `AVAILABLE`

1. On the row for change #12, click **Suppress this change**.
2. A confirmation dialog titled "Suppress change #12?" opens. Cancel has focus and Escape cancels. Read the description of the change, then confirm.
3. The row now reads "Suppressed" and offers **Restore this change**. A new row records the suppression itself (append-only).
4. Below the table a region reports "Change #12 suppressed — case rebuilt" and "Fields changed as a result:" with a table of Field and Before → After. Expect one line: Turbulence intensity (%), 5 → 1.

Check: the Review step of Case Setup shows intensity 1 %, and nothing else in the written case has moved. The diff region is the proof: a suppression that changes more than the fields you expect is a signal that something depended on the suppressed value.

### 3.2 Why it works

The rebuilt case is the replay of every change but #12 (TOR-06-iTPXv3J). The diff is the difference between the case before and after the replay. A suppression does not touch the log's old entries; it adds an entry, so the audit trail keeps "5 % was tried".

### 3.3 Restore

Click **Restore this change** on the row. The case is rebuilt with #12 applied again, and the restoration is a new row. The sequence suppress, restore leaves the case equal to what it was before, with two extra rows in the record.

## 4. A dependency conflict

**Situation.** You want to suppress change #5, the role of the patch `domain` (Freestream).

### 4.1 Steps `AVAILABLE`

1. Click **Suppress this change** on #5 and confirm.
2. Instead of proceeding, a dialog opens. In the story it reads:

> Change #7 depends on change #5
>
> Change #7 (Inlet velocity (m/s): (empty) → 20) applies to patch "domain", whose role was set by change #5 (Patch role (domain): Unassigned → Freestream).
>
> "Resolve and Suppress" clears that dependency on change #5, then suppresses it. Resolve this before suppressing.

(The structure and wording are those of the application's test of this dialog, with the change numbers of the story: there the entries were #41 and #37. A velocity edit on a patch whose role you are removing is the case the test covers.)

3. Click **Cancel** to leave the case untouched, or **Resolve and Suppress** to clear the dependent edit's reference to the patch and then suppress #5.

Check: after Resolve and Suppress, read the "Fields changed as a result:" table. It must account for every value that changed.

### 4.2 Why it works

A velocity on a patch means nothing if the patch has no role. Replaying the log without #5 would produce a case in which #7 refers to a role that does not exist. The application refuses to do this silently (TOR-06-XJQfbcf) and applies the suppression only once you resolve the named conflict (TOR-06-yOALijI).

## 5. Suppress a geometry, domain or mesh edit `AVAILABLE`

**Situation.** Change #9 raised the surface level on `wing` from 5 to 6, and the mesh is now far larger than you can afford. You want the case as it was before #9, without throwing away #10, #11 and #12.

1. The row for #9 states "Can be suppressed" (TOR-06-cBTXGNl). Click **Suppress this change** and confirm "Suppress change #9?".
2. The case is rebuilt without #9 (TOR-06-feyOd4Z). The report reads "Suppressed change #9." and lists Max level (wing), 6 → 5.
3. **The mesh is marked out of date.** The Mesh Workspace (S-02), Run & Monitor (S-04) and Post-Processing (S-05) each show "Mesh out of date" and "The mesh is out of date: change #9 (…) was suppressed. Next: click "Mesh" on the Mesh Workspace (S-02)." (TOR-06-7j3FtMm). The credibility record carries "Built on an out-of-date mesh: …".
4. Click **Run** on Run & Monitor: nothing starts. The message reads "Cannot run the solver: the mesh is out of date, because change #9 (…) was suppressed." and "Next: click "Mesh" on the Mesh Workspace (S-02), then click Run again." (TOR-06-CGM1u0g).
5. Click **Mesh** and wait for the new mesh. The mark clears. Without a re-mesh it clears only when a state comparison finds the case equal to the state the mesh was built from (TOR-06-EA4pCRv), for example after you restore #9.

The same pattern covers geometry import or replacement (TOR-06-sbcGu8z), patch creation, rename or deletion (TOR-06-tMERj3f), and domain, refinement box and material point changes (TOR-06-iTokSQT).

### 5.1 Dependencies of geometry and boxes `AVAILABLE`

Suppressing change #1 (the geometry import) names every later change that depends on it before anything is dropped (TOR-06-kfpL0JN): in the ledger, #2 (the patch is made from the geometry's faces) and all that follow from the patch. The dialog is titled, for example, "Changes #2 and #9 depend on change #1" and offers **Suppress them all** or **Cancel**. Suppressing a refinement box names every mesh-setting change that depends on it (TOR-06-saEGFwr). The rule is the same as in section 4: a change that would be dropped is named first, and nothing is dropped without a message.

### 5.2 Why the mesh is marked

A mesh is a product of the geometry, the patches, the domain, the refinement boxes, the material point and the mesh settings. Changing any of them without re-meshing leaves a mesh that does not match the case, and a solve on it would give an answer to a question nobody asked. The refusal prevents that.

## 6. Roll back to change #N `AVAILABLE`

Suppression removes one change. A rollback returns the whole case to the state right after change #N (TOR-06-emazp5M).

**Situation.** Changes #5 to #12 were a mistake from start to end: you changed the model, the speed and the monitoring at once and cannot say which broke the result. You want the case as it was after #4.

### 6.1 Steps

1. On the row for change #4 click **Roll back to here**. The dialog "Roll back to change #4?" names the change and says "Changes #5 to #12 stay listed, marked "Rolled back" and not applied."
2. Click **Roll back**. The case equals the state it had after change #4; the requirement is that a state comparison finds 0 differences.
3. Changes #5 to #12 stay in the table, each marked "Rolled back" and not applied. A new row reads "Rolled back to change #4" with the time (TOR-06-nwapp4B).
4. Make a new edit, for example set Inlet velocity to 25. It is recorded after the rollback row (TOR-06-9hxOvqI). The "Rolled back" rows stay for audit, and none of them offers a control to apply it by itself.

### 6.2 Why rolled-back changes cannot be re-applied one at a time

Change #10 (velocity 20 → 35) depends on #7 (velocity 20). After a rollback to #4, "#10 alone" is not a change of anything. Allowing it would produce cases that no sequence of recorded edits reached. The record keeps them as history, and the way back is Undo rollback.

### 6.3 Undo rollback

Click **Undo rollback** on the row "Rolled back to change #4". It is offered only until the next edit, so do this before step 4 of section 6.1. The case returns to the exact state from before the rollback, a state comparison again finding 0 differences. Changes #5 to #12 are no longer marked "Rolled back", and a new row records the undo (TOR-06-q2GCtyK).

### 6.4 How the application can promise exact state

After every recorded change the application keeps a plain-text snapshot of the case inside the project, with no absolute path in it (TOR-06-xNpQNiR). A large geometry file is stored once however many snapshots include it (TOR-06-rQSTdKm). The snapshots survive a restart and a force-stop (TOR-06-0qWIpUu). History & Trust shows the size of the snapshot store in MB (TOR-06-qWNiC3n); for the wing box this is small, and the geometry file dominates for real bodies.

::: example
**CALC 36.3** · Snapshot store size, order of magnitude `ILLUSTRATIVE`

One geometry stored once, $G$ MB. A case text snapshot of about $s$ MB. After $n$ changes:

$$
\text{store} \approx G + n\,s
$$

For a 50 MB STL, 12 changes and 0.2 MB of case text per snapshot:

$$
50 + 12\times0.2 = 52.4\ \text{MB}
$$

*Assumption: the sizes are invented; read the application's figure. Without single storage of the geometry the store would be $12\times50 = 600$ MB.*
:::

## 7. Operations the application refuses `AVAILABLE`

- **While a job runs** (TOR-06-xudsVCW): during a mesh or solver run, "Roll back to here", "Suppress this change", "Restore this change" and "Undo rollback" are disabled and the case stays unchanged. A notice at the top reads "Suppressing and rolling back are unavailable while a job runs" and "The solver run is running. Stop it on Run & Monitor (S-04) — or wait for it to finish — then try again."
- **After a crash during a rollback** (TOR-06-1nZkFiD): on relaunch the case equals the state before the rollback began, with 0 differences, and no change of the interrupted rollback is partly applied. A banner says "The last session stopped in the middle of a roll-back or suppression. …". The rollback is all-or-nothing.
- **A solve on an out-of-date mesh** (section 5).

## 8. Credibility record at the end of the session `AVAILABLE`

After the session you have a case, a run, and a history. Open **View Credibility Record** (the button then reads "Hide Credibility Record"). The record lists four items, each "Done" or "Not Done" with a reason:

| Item | State in the story | Reason it reads this way |
|---|---|---|
| Mesh convergence (GCI) | Not Done | No convergence study has been run on this case |
| Iterative convergence | Done | The selected run reads Converged |
| Code verification basis | None | No reference library entry has been chosen |
| Validation basis | None | The wing box has no validation data |

: Credibility record of the story {#tbl:hist-cred}

*Source: items and states as the Credibility Record card defines them. The states in this table are those a case in the story's position would show.*

The record is for the reader of the report, who was not at your desk. It states what you have shown and, with equal weight, what you have not. The reference library offers entries with stated tolerances (for example the Roache grid convergence data set, tolerance 1 % on the GCI and the observed order); choosing one is a claim, and the tolerance is displayed beside it.

Click **Attach to Report**. The toast "Credibility record attached to the report." appears, and the record shows in the Report Preview of Post-Processing. A record for results built before a suppression or a rollback that changed the mesh inputs marks them as built on an out-of-date mesh (TOR-06-7j3FtMm).

### 8.1 Project versions are separate from the change history

The change history records edits to the case. Separately, the project keeps recoverable copies of the whole project: the last 10 autosaves and the last 5 explicit saves (**File > Save**, Ctrl+S) can be restored if a session goes wrong. A rollback is the tool for a bad edit; a project version is the tool for a damaged or lost project.

## 9. What if it goes wrong

::: warning
**"Cannot be suppressed: …" on a row you need to remove.** Read the reason. A mesh run or gate override is a decision and cannot be suppressed; a project edit recorded before snapshots existed cannot be rebuilt. Edit the value back instead: the edit is recorded as a new row, and the record keeps both.

**A dependency dialog on a change you thought was independent.** Read the named dependents. If you proceed with **Suppress them all** or **Resolve and Suppress**, the report lists every value that changed. If the list is longer than you expected, Cancel and take the dependents out in the order the dialog shows.

**The case after a suppression differs from the case you expected.** The diff region is the evidence. If a field you did not expect changed, restore the change with **Restore this change** and look for the dependency.

**You cannot find a rolled-back change's control to apply it.** There is none. Section 6.2.

**A run refuses to start after a rollback or suppression.** The mesh is out of date. Click Mesh (section 5).

**The recorded history is not what you remember.** The record shows what the application saw. Edits made to the files of the case by another program are not recorded.
:::

## 10. Variations and exercises

1. **Order of suppression.** Suppress #12, then #10, then restore #12. Write the diff you expect at each step before you read it.
2. **A dependency in the other direction.** Suppress #6 (wing Wall role). Which later changes, if any, apply to the patch `wing`? Does the dialog name #11?
3. **Pick a rollback target.** In the ledger, which change would you roll back to if #9 through #12 were all wrong? What are the cell counts before and after, from CALC 36.1 and the level change?
4. **The audit trail.** After exercise 1, count the rows in the table. Which are suppressions, which are restorations? Why is the number of rows always at least the number of operations you made?
5. **Snapshot cost.** Compute the store size for your own geometry with CALC 36.3.

## Summary

- Every edit is a numbered row with old and new value and time; nothing is deleted; suppression and restoration are rows of their own.
- Suppression rebuilds the case without one change and shows a diff; named dependents are suppressed with it or resolved first. It works for Case Setup and project edits.
- Rollback to change #N keeps later changes for audit; Undo rollback reverses it until the next edit.
- A suppression or rollback that changes mesh inputs marks the mesh out of date, and the solver refuses to run until you re-mesh.
- A credibility record that says "Not Done" is the honest output; the work that turns it to "Done" is mesh convergence, a verification basis and a validation basis.
