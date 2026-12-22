---
title: "S-06 History & Trust"
---

# S-06 History & Trust {#sec:s06}

The **History & Trust** tab (page heading `History & Trust`) is the audit trail of the project. It lists every recorded change, lets you suppress a change or roll the case back to an earlier change, runs a mesh-convergence study, and shows a credibility record for each run.

It has these regions, top to bottom: the change history, the **Mesh Convergence / GCI Study**, the **Credibility Record** (with its acceptability criteria, assumptions register, compliance claim and exports), a folded **Handling marking** section and the **Earlier versions** list. The whole screen scrolls, so every control stays reachable at 1024 × 768.

## Purpose

- Show what changed, from what, to what and when.
- Remove the effect of one earlier change without undoing later ones (suppress).
- Return the whole case to the state after an earlier change (roll back), and undo that.
- Quantify discretisation error with a three-mesh study.
- Record how far a run can be trusted, state what the results are for and what they assume, and attach that record to the report.
- Export the evidence behind a run (V&V report, validation and analysis report, evidence package).
- Mark the project with the distribution statement, export-control warning and CUI banner your organisation requires.
- Restore an earlier autosave or save of the project.

## The change history

The tab re-reads the history file every time you open it. The history is stored in `<project>.history.jsonl`. After every recorded change the program keeps a snapshot of the case in `<project>.snapshots/` (Chapter 53). Roll-back and the suppression of project edits rebuild the case from these snapshots.

### States

| State | What you see |
|---|---|
| **Loading** | `Loading change history…`. It resolves within the same frame. |
| **Empty** | `No changes recorded yet for this case.` |
| **Error** | `Could not load the change history: the history log could not be read (<detail>).` / `Open the project folder to check for a lock file.` with **Retry**. |
| **Populated** | `N changes recorded`, the snapshot count and size (for example `10 snapshots · 1.25 MB`), and the table. |

: States. {#tbl:25-1-states}

![The Empty state.](img/screens/s06-history-empty-dark.png){#fig:s06-empty width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

![The Populated state with the change table.](img/screens/s06-history-populated-dark.png){#fig:s06-populated width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

### The table

| Column | Content |
|---|---|
| **#** | The ordinal of the entry, from 1. Rows are listed oldest first, so change #1 is at the top. Suppression, restoration and roll-back entries take ordinals too. |
| **Field** | What changed, for example `Inlet velocity (m/s)`. Project edits show a category under the text: `Geometry`, `Patch`, `Domain`, `Refinement box`, `Material point`, `Mesh setting`, `Core count` or `Project`. Entries that record an action show its description, for example `Rolled back to change #4`. |
| **Old → New** | The value before and after. A missing value shows `—`; an empty value `(empty)`. |
| **Time (UTC)** | `YYYY-MM-DD HH:MM:SS`. Hover shows the full timestamp. |
| **Status** | `Rolled back` or `Suppressed` when it applies, then `Can be suppressed` or `Cannot be suppressed: <reason>`. |
| **Actions** | **Suppress this change** or **Restore this change**, and **Roll back to here**. A disabled **Roll back to here** has its reason under it: `Cannot roll back to here: <reason>`. The latest roll-back also has **Undo rollback**. |

: The table. {#tbl:25-2-the-table}

A row marked `Rolled back` has no buttons. It is kept for audit only.

Entries are never rewritten or deleted. Every suppression, restoration, roll-back and undo adds a new entry.

### What the history records

| Source | Field text | Suppressible |
|---|---|---|
| Case Setup | `Patch role (<patch>)`, `Inlet velocity (m/s)`, `Turbulence model`, `Monitor forces and moments` and the other wizard fields (Chapter 22) | Yes |
| Project edits | A description of the edit, with the category Geometry, Patch, Domain, Refinement box, Material point, Mesh setting, Core count or Project. Edits to study parameters and the study matrix are recorded here too and show the category Project | Yes, if a snapshot was kept after it |
| A mesh run | The resolution the run used (Chapter 21) | No: a decision |
| A gate override | `Mesh quality gate overridden`, with your justification | No: a decision |
| Suppression, restoration, roll-back | `Suppression of change #N`, `Restoration of change #N`, `Rolled back to change #N`, `Undid the roll-back to change #N` | No: an action on the history |

: What the history records. {#tbl:s06-sources}

*Source: ORION 0.1.0 change-history kinds (Chapter 53).*

### Why a change cannot be suppressed

The **Status** column gives the reason in the form `Cannot be suppressed: <reason>`:

| Reason | What to do |
|---|---|
| `it records an action on the history, not an edit to the case` | Nothing. Suppression, restoration and roll-back entries are not edits. |
| `it records a decision, not a value that can be rebuilt` | Nothing. Mesh runs and gate overrides are decisions. |
| `it was rolled back (change #R) and is kept for audit only` | Undo roll-back #R first, if you want the change back. |
| `it is already suppressed; restore it instead` | Click **Restore this change**. |
| `it was recorded before the project kept a snapshot of the case after each change, so the case cannot be rebuilt without it` | Nothing. The edit predates snapshots. |
| `<job> is running; stop it, then try again` | Stop the mesh run or the solver run, or wait for it to end. |
| `change #5 depends on it` / `changes #5 and #8 depend on it` | Click **Suppress this change** anyway: a dialog offers to suppress them all (below). |

: Suppressibility reasons. {#tbl:s06-suppress-reasons}

A change depends on an earlier one when it refers to something the earlier one created. For example, an inlet-velocity edit depends on the change that gave a patch the Inlet or Freestream role, and an edit to a refinement box depends on the change that added the box.

### Procedure: suppress a change

1. Open **History & Trust**.
2. In the row of the change, click **Suppress this change**.
3. In the dialog **Suppress change #N?** read: `This rebuilds the case as if change #N (<field: old → new>) had never been made. The suppression is recorded as a new change-history entry; "Restore this change" on its row brings it back.`
4. Click **Suppress**. **Cancel** has focus when the dialog opens, and Escape cancels. Focus returns to the row's button on close.

**Expected result.** A report appears above the table. The row now shows `Suppressed` and the button **Restore this change**. A new row records the suppression.

For a Case Setup edit the report is titled `Change #N suppressed — case rebuilt`. It lists `Fields changed as a result:` in a two-column table (**Field**, **Before → After**), or `No field changed as a result.` It then says what happened to the case:

| Text | Meaning |
|---|---|
| `Case Setup now holds the rebuilt values.` | The wizard values changed. The case files were not yet written, or Solve is still needed. |
| `The case dictionaries were rewritten with the rebuilt values.` | The case had been solved, and its files were rewritten. |
| `The rebuilt case is not valid yet: <problem>` / `Open Case Setup to fix it, then click Solve to write the case.` | The values no longer validate, for example because a role is now missing. |
| `Could not suppress change #N: the case cannot take the rebuilt values (<problem>).` | The suppression was not applied. |

: Case Setup suppression report. {#tbl:25-4-procedure-suppress-a-change}

For a project edit the report is titled `Suppressed change #N.` and lists the changed fields in the same way. The case is rebuilt from the snapshots. If the edit changed the geometry or a mesh setting, the mesh is marked out of date (below).

### Suppressing a change that others depend on

**Project edits.** When later changes depend on the change, **Suppress this change** opens a dialog titled after them, for example `Changes #5 and #8 depend on change #3` (with more than six: `N changes depend on change #3`). The body reads: `Change #3 (<description>) cannot be suppressed on its own: the changes below depend on it. "Suppress them all" suppresses change #3 and each of them, rebuilding the case as if none had been made; each is recorded as its own history entry and can be restored. Nothing is suppressed until you choose.` A list names each dependent change. Click **Suppress them all**, or **Cancel**.

The report reads `Suppressed change #3 together with changes #5 and #8.`, with a line for each dependent: `Change #5 (<description>) was suppressed with it, because it depends on change #3.`

**Case Setup edits.** The dialog is titled `Change #X depends on change #N` (or `Changes #X, #Y depend on change #N`) and says that change #X applies to patch "<p>", whose role was set by change #N. It ends: `"Resolve and Suppress" clears that dependency on change #N, then suppresses it. Resolve this before suppressing.` Click **Resolve and Suppress**, or **Cancel**. The report then says `Change #X no longer depends on change #N.` for each one. Dependent Case Setup edits are kept, not suppressed.

![The dependency dialog.](img/screens/s06-history-dependency-dialog-dark.png){#fig:s06-dependency width=70% fig-alt="History & Trust dependency dialog naming the dependent changes, with Cancel and the confirm button."}

*Source: ORION 0.1.0, dark theme.*

### Procedure: restore a change

1. In the row marked `Suppressed`, click **Restore this change**. No confirmation is asked: a restore is itself the undo of a suppression, and suppressing again undoes it.

**Expected result.** The case is rebuilt with the change in place and a restoration entry is added. The report reads `Change #N restored — case rebuilt` for a Case Setup edit, or `Restored change #N.` for a project edit.

### Procedure: roll back to a change {#sec:s06-rollback}

A roll-back returns the case to the state right after an earlier change. Later changes stay in the list, marked `Rolled back`, and are no longer applied.

1. In the row of the change, click **Roll back to here**.
2. Read the dialog **Roll back to change #N?**: `This returns the case to the state right after change #N (<description>). Changes #a to #b stay listed, marked "Rolled back" and not applied. The roll-back is recorded as a new change-history entry, and "Undo rollback" returns the case to how it is now.`
3. Click **Roll back**. **Cancel** has focus when the dialog opens, and Escape cancels.

**Expected result.** The report reads `Rolled back to change #N.`, lists `Fields changed as a result:`, and says which changes are now marked `Rolled back`: `kept in the list for audit, not applied.` A new row `Rolled back to change #N` is added.

![The roll-back confirmation.](img/screens/s06-history-rollback-dialog-dark.png){#fig:s06-rollback width=70% fig-alt="Roll back to change #N? dialog with Cancel focused and the Roll back button."}

*Source: ORION 0.1.0, dark theme.*

**Roll back to here** is disabled, with `Cannot roll back to here: <reason>` under it, when:

| Reason | Meaning |
|---|---|
| `the case is already in the state after this change` | It is the newest change. |
| `it was rolled back by change #B; undo that roll-back first` | The change was rolled back. |
| `no snapshot of the case was kept after this change, so the case cannot be returned to it` | The change predates snapshots. |
| `no snapshot of the case as it is now exists to go back to` | No snapshot exists to return to afterwards. |
| `<job> is running; stop it, then try again` | A mesh or solver run is in progress. |

: Roll-back refusals. {#tbl:s06-rollback-reasons}

### Procedure: undo a roll-back

**Undo rollback** is on the row of the latest roll-back, as long as no edit has been made after it. Hover text: `Return the case to how it was before roll-back #N`.

1. Click **Undo rollback**. No confirmation is asked.

**Expected result.** The report reads `Undid the roll-back to change #N.`, and the changes it marked are `no longer marked "Rolled back"`. A new row records the undo.

### The mesh after a suppression or roll-back

A suppression or roll-back that changes the geometry, patches, domain, refinement boxes, material point or mesh settings makes the existing mesh out of date. Mesh, Run & Monitor and Post-Processing then show the heading `Mesh out of date` and `The mesh is out of date: change #4 (<description>) was suppressed. Next: click "Mesh" on the Mesh Workspace (S-02).` **Run** is refused with `Cannot run the solver: the mesh is out of date, because change #4 (…) was suppressed.` / `Next: click "Mesh" on the Mesh Workspace (S-02), then click Run again.` The credibility record of results built on that mesh carries `Built on an out-of-date mesh: …`.

The mark clears after a new mesh run, or when the mesh inputs again match those the mesh was built from exactly (for example after you restore the change).

### While a job runs

While a mesh run or the solver runs, a notice at the top reads `Suppressing and rolling back are unavailable while a job runs` and `<job> is running. Stop it on Run & Monitor (S-04) — or wait for it to finish — then try again.` **Suppress this change**, **Restore this change**, **Roll back to here** and **Undo rollback** are disabled.

::: warning
A suppression or roll-back rewrites the case. Results of runs already made do not change, and they no longer match the case. Run again afterwards.
:::

## Mesh Convergence / GCI Study

This region answers: how much does the result change when the mesh gets finer? It meshes and solves the case on three meshes, computes the Grid Convergence Index (GCI), and gives a pass or fail against a tolerance you set.

### Method

With three meshes of cell counts $N_1 > N_2 > N_3$, the representative cell sizes are $h_i = N_i^{-1/3}$ and the refinement ratios $r_{21} = h_2/h_1$ and $r_{32} = h_3/h_2$. The apparent order $p$ is found by fixed-point iteration, the extrapolated value $\phi_\text{ext}$ from the two finest meshes, and

$$\mathrm{GCI}_{21} = \frac{F_s\, e_{a,21}}{r_{21}^{\,p} - 1},\qquad F_s = 1.25,\qquad e_{a,21} = \left|\frac{\phi_1 - \phi_2}{\phi_1}\right|.$$

This follows Celik, Ghia, Roache et al. [@celik2008]. $\phi_i$ is the output quantity (Cd, Cl or Cm) on mesh $i$. In the screen $h_i = N_i^{-1/d}$ with $d = 3$ for a 3D case and $d = 2$ for a 2D case (a case whose front and back patches are `empty` and one cell thick); the formula above is written for $d = 3$. The asymptotic-range check evaluates $\mathrm{GCI}_{32}/(r_{21}^{\,p}\,\mathrm{GCI}_{21})$, which passes when it lies within 0.10 of 1. The verdict passes when $\mathrm{GCI}_{21}$ is at most the tolerance.

### States

Before a study: `No convergence study yet for this case.` and the button **New Convergence Study…**.

### Procedure: run a study

1. Click **New Convergence Study…**.
2. In the form **New Convergence Study** set:

   | Field | Default | Range | Meaning |
   |---|---|---|---|
   | **Refinement ratio** | `√2 (1.41)` | `√2 (1.41)` or `2.0` | Ratio between successive meshes. |
   | **Output quantities** | Cd on | Cd, Cl, Cm | The quantities the study evaluates. |
   | **GCI tolerance (%)** | 3 | greater than 0 and at most 100 | The pass threshold. |

3. Click **Start study** (or **Cancel**).

**Expected result.** `Preparing meshes — copying the case for the three-mesh study…`, then `Running convergence study — mesh N of 3: <stage>`. A table lists each mesh with **Mesh**, **Cells** and **Status**: `Queued`, `Meshing`, `Solving`, `Done` or `Failed — <why>`. **Cancel study** stops it. The study uses the installation chosen in Settings and the core count of the Mesh screen. It works on copies of the case in folders named `convergence-study-<id>`, created beside the base case (Chapter 53).

When it ends, the screen shows `Last study: refinement ratio R · tolerance T%` and each quantity gets a line:

`<Quantity>: GCI = X% · p = Y · Asymptotic range: Pass/Fail (ratio R, band ±10%) · Verdict: Pass/Fail (tolerance T%)`

A line that fails either check is drawn in the error colour. Under the lines are:

- a table of the three meshes with **Mesh**, **Cells**, **Status**, **Mesh version** and **Mesh on disk** (each mesh is linked to the mesh version it was built from, and the screen warns when a mesh no longer matches);
- for each quantity, a plot headed `<Quantity> against cell size (extrapolated to zero cell size)`: the value on each mesh against the cell size $h$, a **GCI error bar** on each point and the **Extrapolated** value at $h = 0$, with the same numbers in a table under it (**Mesh**, **Cells**, **h**, the quantity, **± GCI**).

A study refuses to compute and says why when two meshes give the same value, a value is zero, or the order iteration does not converge.

::: warning
A study meshes and solves three times. On a fine base mesh it can take hours and large disk space. Start from the coarsest mesh that is still meaningful.
:::

## Credibility Record

The card **Credibility Record** summarises how far a run can be trusted. Click **View Credibility Record** (and **Hide Credibility Record**) to show or hide it. With no run, it says `No runs yet — run the solver to create a credibility record.` **Attach to Report** is next to it and is enabled while the record is shown.

The list **Run** picks the run. The record has four items.

| Item | Done when |
|---|---|
| **Mesh convergence (GCI)** | A completed convergence study of this case covers this run. |
| **Iterative convergence** | The run ended `Converged`. |
| **Code verification basis** | You chose a reference case in **Code verification basis**. |
| **Validation basis** | You chose a reference case in **Validation basis**. |

: Credibility Record. {#tbl:25-5-credibility-record}

An item that is missing reads `Not Done — <reason>`, for example `Not Done — no completed convergence study for this case`. The two basis items are chosen per run with the lists **Code verification basis** and **Validation basis**, each offering `None` and the reference library below. A chosen basis reads `Done` followed by `Library: <name> — data source: <source>; tolerance: <tolerance>`. The choice is stored with the project in `<project>.credibility.json`.

The reference library lists benchmark cases with their data source and tolerance: **Roache grid convergence data set** (`roache-gci`), **Flat plate force coefficients** (`flat-plate-forces`), **Flat plate y-plus** (`flat-plate-yplus`), **Laminar pipe flow (wedge mesh)** (`pipe-wedge`) and **Flat plate at Mach 6** (`flat-plate-mach6`). The library names a benchmark; it does not run it for you.

**Attach to Report** adds the record to the Post-Processing report (toast: `Credibility record attached to the report.`). The attached lines include the four items, the acceptability results, the assumptions register and the compliance claim below, and they carry the `Built on an out-of-date mesh` flag when it applies.

::: note
A completed record states what was done. It does not certify that the solution is correct.
:::

### Intended use and acceptability criteria

Under the heading **Intended use and acceptability criteria**:

1. Type what the results are for in **Intended use** (for example `cruise drag of the baseline wing for trade studies`). It is saved when the field loses focus.
2. To add a criterion, choose **Quantity** (CL, CD or Cm), type a **Reference value** and a **Tolerance**, choose **Tolerance unit** (`% of reference` or `absolute`) and click **Add criterion**. A bad value shows its error next to the field and focus moves to it.
3. Each criterion then reads `PASS — CD within 2 % of 0.03: measured 0.0305` or `FAIL — …`. The measured value is the mean of the last 10 % of the run's force-coefficient samples. If the run wrote none, the line says so and reads `NOT JUDGED`. **Remove** deletes a criterion.

### Assumptions and limitations

The register lists what the results assume. Entries written from Case Setup and the mesh are tagged `(from setup)`: steady or transient flow, incompressible or compressible, isothermal, the constant kinematic viscosity, the RANS turbulence model, wall functions or a resolved wall, symmetry planes, a two-dimensional (`empty`) or axisymmetric (`wedge`) mesh. They follow the setup while the record is open. Add your own in **Add assumption** and click **Add** (tagged `(added)`); **Remove** deletes an entry you added. An empty or duplicate entry is refused with the reason next to the field.

### Compliance claim and exports

Under **Compliance claim (FAA-01)** fill in **14 CFR section and paragraph**, **Means of compliance**, **Plan or checklist item** and **Statement**, then click **Link run to claim** to attach the claim to the chosen run. **Remove claim** removes it. Empty required fields are named next to the field. A run with none reads `This run has no compliance claim linked.`

| Control | What it writes |
|---|---|
| **Author (for the V&V report)** | The author named in the V&V report. |
| **Export V&V report…** | A Markdown verification and validation report for the run (default name `vv-report.md`). Message: `Exported the V&V report to <file>.` |
| **Export validation and analysis report…** | A Markdown validation and analysis report for the run (default name `validation-and-analysis-report.md`) with the compliance claim. |
| **Export evidence package…** | A new folder you choose, readable in a text editor: `case/` (the clean case export with `Allrun`), `change-history/`, `logs/`, `credibility/` (the credibility record, the V&V report and the validation and analysis report), a `README.txt` and a `manifest.json` that holds the SHA-256 and size of every file. |

: Exports. {#tbl:s06-exports}

To check a package and rebuild its case, run `orion import-evidence <package> <dest>`. It verifies every file against the manifest and writes the case to the new folder `<dest>`, ready to run again with `./Allrun`. If any hash differs, a file is missing or an extra file is present, nothing is written and each file is named.

The project's **Handling marking** (below) is put on every report and export. When the project is opened, runs made by an ORION version with a known result-affecting problem are named in a banner, with the workaround.

## Handling marking

The folded section **Handling marking — none** (or `— <banner>` when set) holds the markings some programmes require. Expand it and set:

| Field | Meaning |
|---|---|
| **Distribution statement** | `None` or `Statement A` to `Statement F` (DoD distribution statements). B to E also ask for a **Reason**; B to F also ask for a **Date of determination** and a **Controlling office**. |
| **Export-controlled (DoDD 5230.25 warning)** | Adds the export-control warning. |
| **Controlled unclassified information (CUI banner)** | Adds the CUI banner. |

: Handling marking. {#tbl:s06-marking}

Click **Save marking** (enabled while `Unsaved marking changes.` shows). A missing field is named next to it and takes focus; nothing is saved until it is fixed. When saved, the marking is stored in `<project>.marking.json`, shown in a banner above every tab, and put on every exported report and data file. Clearing everything and saving gives `Marking removed: exports carry no marking.`

## Earlier versions

The **Earlier versions** list shows the project's last 10 autosaves and last 5 explicit saves, newest first. **Restore** puts a version on screen exactly as it was written. Restoring is an edit like any other: **Edit > Undo** (Ctrl+Z) goes back, and the project file keeps the restored version only when you save. **Refresh** reads the list again. With none, the list says `No earlier versions yet.` and explains that autosave keeps the last 10 versions.

## Worked example: suppress an inlet velocity edit

You set the inlet velocity to 20 m/s (44.7 mph), solved, ran, then changed the velocity to 30 m/s (67.1 mph) and want to see the case without the second edit.

1. Open **History & Trust**. Find the row `Inlet velocity (m/s)` with `20 → 30`. Suppose it is change #9.
2. Click **Suppress this change** in that row.
3. Read the dialog **Suppress change #9?** and click **Suppress**.
4. Read the report `Change #9 suppressed — case rebuilt`. The table under **Fields changed as a result:** shows `Inlet velocity (m/s)` with `30 → 20`.
5. Because the case had been solved, the report says `The case dictionaries were rewritten with the rebuilt values.`
6. Go to **Run & Monitor** and run again. The earlier run record keeps its own results.

**Expected result.** Case Setup shows 20 m/s. The history gains a row for the suppression, and row #9 shows `Suppressed` with **Restore this change**.

## Worked example: a three-mesh study

Take the drag coefficient on three meshes with $N_1 = 8.0$, $N_2 = 2.83$ and $N_3 = 1.0$ million cells (1 is the finest). The values are $\phi_1 = 0.2800$, $\phi_2 = 0.2850$ and $\phi_3 = 0.2962$. They are illustrative.

1. Representative sizes: $h_i = N_i^{-1/3}$. Here $r_{21} = r_{32} = (8.0/2.83)^{1/3} = 1.41$, which is $\sqrt{2}$.
2. Differences: $\epsilon_{21} = \phi_2 - \phi_1 = 0.0050$ and $\epsilon_{32} = \phi_3 - \phi_2 = 0.0112$.
3. Apparent order for a constant ratio and monotone convergence:

   $$p = \frac{\ln(\epsilon_{32}/\epsilon_{21})}{\ln r} = \frac{\ln(2.24)}{\ln(1.41)} = 2.33$$

4. Relative error: $e_{a,21} = |(\phi_1 - \phi_2)/\phi_1| = 0.0179$.
5. $\mathrm{GCI}_{21} = 1.25 \times 0.0179 / (1.41^{2.33} - 1) = 0.0223 / 1.243 = 1.8\,\%$.

The screen performs the steps and prints the result line. With the default tolerance of 3 %, this study passes. The screen shows the GCI, $p$, the asymptotic ratio and the verdict, not the intermediate values.

*Source: Celik et al. 2008 procedure with $F_s = 1.25$ for three meshes. The cell counts and coefficients are illustrative and not output of a real run. The closed formula for $p$ holds only for a constant $r$ and monotone convergence; the screen uses the general fixed-point iteration.*

## Study form validation

| Message | Cause | Fix |
|---|---|---|
| `Choose at least one output quantity.` | All of Cd, Cl, Cm are unchecked. | Check at least one. |
| `Tolerance must be a number greater than 0 and at most 100.` | The tolerance is empty, 0 or above 100. | Enter a value in (0, 100]. |
| `Cannot start the convergence study: the project has no core count.` | No core count is set. | Enter a core count from 1 to 256 on the Mesh screen. |
| `Cannot start the convergence study: <reason>.` | The base case is not ready, for example no mesh or no run. | Mesh the case, run the base case on Run & Monitor, then start again. |
| `Convergence study failed: <reason>.` | A mesh or solve failed in the study. | Check that force coefficients are on in Case Setup and the case meshes on the Mesh tab. |
| `The convergence study started but could not be saved: <reason>.` | `<project>.convergence.json` is not writable. | Check the project folder. The study results stay on screen. |
| `Could not load the convergence studies: the study file could not be read.` | `<project>.convergence.json` is damaged or locked. | Open the project folder and check the file. |

: Study messages. {#tbl:s06-study-messages}

A study covers the latest run of the base case. The credibility record counts the study only for that run. If you run again afterwards, the item reads `Not Done` with a reason that says the latest study covers an earlier run.

## Reading the credibility record

Each item has one of these forms. A completed study reads `Done — <GCI>% (<quantity>), verdict <Pass or Fail> (tolerance <T>%)`. Any item without evidence reads `Not Done`, or `Not Done — <reason>`. The reasons are written in plain words, for example that no convergence study exists for the case, or that the latest study covers a different run.

The report lines have the form `Credibility record — run <run-id>` followed by one line per item, `<Item label>: <status>`. They are appended to the exported report when you click **Attach to Report** (Chapter 24).

## Keyboard use

- Tab moves through the row buttons, the study button, the credibility button, the criterion, assumption and compliance fields, and the marking and version controls. Disabled row buttons are skipped.
- In every history dialog, Tab stays inside the dialog and Escape picks **Cancel**.
- After a dialog closes, focus returns to the button that opened it.

## Frequently needed answers

| Question | Answer |
|---|---|
| Can I delete an entry? | No. The log is append-only. Suppress the change, or roll back past it. |
| Suppress or roll back? | Suppress removes one change and keeps the later ones. Roll back removes every change after the chosen one. |
| Does a suppression change my geometry? | It can. Suppressing a geometry, patch, domain or mesh-setting edit rebuilds those, and the mesh is then out of date. |
| Does Edit > Undo write to the history? | Undoing an edit re-records it (Chapter 22). Undo works on the edit stack of the session; suppression and roll-back work on the recorded history. |
| Why can my row not be suppressed? | The **Status** column says why (@tbl:s06-suppress-reasons). |

: Quick answers. {#tbl:s06-qa}

## Messages

| Message | Cause | What to do |
|---|---|---|
| `Could not load the change history: the history log could not be read (<detail>).` | A damaged line or a locked file. | Check the project folder for a lock file; click **Retry**. |
| `Project saves are held (change history unwritable)` | The history file cannot be written. | Fix the folder, or click **Save project anyway** (Chapter 26). |
| `Change history is behind the saved project` | Edits exist in the project that the history lacks. | Review, then **Hide for now** or **Discard the record…**. |
| `Could not record the override in the change history: <reason>.` | History not writable at override time. | Fix the folder, retry. |
| `Could not <action>: <job> is running, and the case must not change under it. The case was left unchanged.` | A job started between the click and the action. | Stop the job, or wait, then try again. |
| `Could not <action>: <reason>. The case and its change history were left unchanged.` / `Choose another change in History & Trust (S-06), or reopen the screen so the list is read again.` | The change cannot be suppressed or rolled back to, for the reason named. | Choose another change. |
| `Could not <action>: <reason>. The case and its change history were left unchanged.` / `Check the project folder is writable and the disk is not full, then try again. …` | Writing the case, the history or a snapshot failed. | Fix the folder or free disk space; if it keeps failing, reopen the project. |
| `The change was recorded, but a snapshot of the case could not be kept (<detail>), so the newest change cannot be rolled back to or suppressed.` | The snapshot folder is not writable or the disk is full. | Fix the folder; later changes keep their snapshots once it is. |
| `The last session stopped in the middle of a roll-back or suppression. …` / `Open History & Trust (S-06) and do it again if you still want it.` | The program stopped during an action. On opening, the project, history and snapshots were put back to how they were before it began. | Repeat the action if you still want it. |

: Messages. {#tbl:25-6-messages}

## Tips

- Suppress to ask "what if this edit had not been made", then run again to see the effect.
- Roll back to try a different direction from an earlier state. **Undo rollback** brings the later changes back as long as you have not edited since.
- Use the mesh-convergence study on the final configuration, not on a first guess.
- Attach the credibility record to every report you share, and set the handling marking before you export anything.

## Common mistakes

- Expecting a suppression or roll-back to change an earlier run.
- Running the solver on an out-of-date mesh. The program refuses; mesh again first.
- Reading a Pass verdict as proof. It states the discretisation error estimate only.
- Running a study with a mesh so coarse that the three meshes are not in the asymptotic range.
