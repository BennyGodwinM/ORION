---
title: "Standards, Credibility and Evidence"
summary: "How ORION records the evidence behind a result: credibility record, acceptability criteria, assumptions, handling marking, V&V and validation reports, evidence packages, version descriptions and the compliance aids around them."
status: DRAFT
---

# Standards, Credibility and Evidence {#ch:standards-credibility}

This chapter covers the parts of ORION that help you show *why a result can be trusted* and *who may see it*. They support the paperwork of defence and certification work: a record of what was done, a set of reports in standard layouts, a package someone else can check and rerun, and a few aids for the load cases and atmospheres those programs use.

::: important
**ORION supports these workflows. It does not certify anything.** It does not choose a means of compliance, does not qualify itself for any program, and does not decide that a result is acceptable. Every report names the standard whose layout it follows; following a layout is not the same as meeting the standard. The hazard log is preliminary and has not been reviewed by a system safety engineer. You, your quality organisation and your authority decide what the evidence is worth.
:::

Most of this chapter lives on the **History & Trust** tab ([S-06](25-s06-history-trust.md)), in the **Credibility Record** card and the folded **Handling marking** section. Press **View Credibility Record** to open the card. The numerical methods behind the mesh and iteration items are in [Numerical Trust](15-numerical-trust.md).

## The credibility record

The credibility record is a short table for one run, chosen from the run list at the top of the card. By default ORION selects the latest converged run. The table has four items, each either done (with a one-line detail) or marked **Not Done** with the reason:

| Item | Done when |
| --- | --- |
| Mesh convergence (GCI) | A completed convergence study covers this case. |
| Iterative convergence | The run met its convergence criteria. |
| Code verification basis | You chose a reference from the library in the **Code verification basis** list. |
| Validation basis | You chose a reference from the **Validation basis** list. |

The two basis lists name entries of the built-in reference library; the record cites the entry you pick. If the mesh has changed since the study, the record carries a text warning that it was built on an out-of-date mesh, and the same line goes into the report.

**Attach to Report** adds the record's lines to the report on the Post-Processing tab. The card also shows the other sections described below.

## Intended use and acceptability criteria

A result is only acceptable *for something*. Under **Intended use and acceptability criteria**:

1. Type the **Intended use** (for example "cruise drag of the baseline wing for trade studies"). It is saved when the field loses focus.
2. Add one or more criteria. Choose the **Quantity** (CL, CD or Cm), type the **Reference value** and the **Tolerance**, choose the **Tolerance unit** (`% of reference` or `absolute`) and click **Add criterion**.
3. Each criterion is judged against the run's settled force coefficients and shown as `PASS — ...` or `FAIL — ...` with the measured value, for example `FAIL — CD within 2 % of 0.03: measured 0.0312`. **Remove** deletes a criterion.

A missing or non-numeric reference or tolerance gets a message beside that field and focus moves to the first bad field. The criteria are stored with the project, not with the run, so they apply to every run you select.

## Assumptions and limitations register

The **Assumptions and limitations** register lists what the result depends on. ORION fills it from Case Setup and the mesh: steady or transient flow, incompressible or compressible, the RANS model and whether wall functions are used, and each symmetry plane. These entries change when the setup changes. If Case Setup is not finished, the register says so.

Add your own with the **Add assumption** field (for example "Landing gear and antennas are not modelled"). Your entries are tagged as added by you and follow the automatic ones. An empty entry or a duplicate is refused with a message. Each entry has a remove control.

## Compliance claim

The **Compliance claim** form links a run to a claim in a certification plan. It has four labelled fields: **14 CFR section and paragraph**, **Means of compliance**, **Plan or checklist item** and **Statement**. Click **Link run to claim** to save it for the selected run, **Remove claim** to clear it. The section, plan item and statement are required. The claim appears in the V&V report, the validation and analysis report and the evidence package. ORION does not check that the paragraph or the means are the right ones for your program.

## Handling marking

Open the folded **Handling marking** section on History & Trust. Its heading shows the saved banner (or `none`). The marking has three independent parts:

| Part | What it adds |
| --- | --- |
| **Distribution statement** | `None`, or Statement A to F. The full statement text is built for you. |
| **Export-controlled (DoDD 5230.25 warning)** | The export-control warning paragraph. |
| **Controlled unclassified information (CUI banner)** | A `CUI` banner at the top and bottom. |

Statement A needs nothing more. Statements B to E need a **Reason** (for example "Critical Technology"), a **Date of determination** and a **Controlling office**. Statement F needs the date and the office. **Save marking** refuses an incomplete statement, names the missing field with the fix, and moves focus to the first one.

Once saved, the marking is stored beside the project (`<project>.marking.json`) and:

- shows as a one-line banner above every tab (for example `CUI · DISTRIBUTION STATEMENT D · EXPORT CONTROLLED`);
- is put on exported reports and on a clean case export. In a case export every text file starts with the marking as comment lines, an `Allrun` has it after its `#!` line, and `MARKING.txt` holds the full text. Binary and surface files cannot hold a marking inside them; the export's message counts them, so keep them with `MARKING.txt`. The evidence package's `README.txt` and the case inside it carry it too;
- is put on the command-line `export-case` copy and on the `export-polar` files when the cases belong to a project that has a marking. If you export a polar from cases whose markings differ, the command refuses and says why. The `export-loads` and `export-alder` files carry the configuration identity (next section) but not the marking, so mark them yourself if your data needs it.

With no marking set, no marking text appears anywhere. ORION does not decide which statement or restriction applies to your data, and it does not check that a marking is correct. Choose it yourself, with your security office.

## Reports

All report buttons are in the Compliance claim area of the Credibility Record card. Type your name in **Author (for the V&V report)** first; it is saved when the field loses focus. Each export needs a run with a record, otherwise the card says to run the solver first.

**Export V&V report…** writes a Markdown file in the layout of MIL-STD-3022 with Change 1 (DID DI-MSSM-81752). It has eight parts: date and author of each activity; application and model versions; intended use; acceptability criteria; activities done; data sources with their dates; results; and limitations, risks and assumptions. A part with nothing to report reads `Not provided.`; ORION does not invent content.

**Export validation and analysis report…** writes a Markdown report in the pattern of AC 20-146A with Change 1 (certification by analysis), made from the same data: the model, the validation tests and results against the acceptance criteria, the limits of the model, and the analysis results with their numerical uncertainty. With no validation basis the report says that no validation comparison was done.

## Evidence package

**Export evidence package…** asks for a new, empty folder outside the case and writes a package that can be read with a text editor:

| Path in the package | Content |
| --- | --- |
| `case/` | The case files and mesh inputs, as in a clean case export, with an `Allrun`. |
| `change-history/` | The project's change history. |
| `logs/` | The case's solver logs and the run's recorded log. |
| `credibility/` | The credibility record, the V&V report and the validation and analysis report. |
| `manifest.json` | The run, the ORION version, and the SHA-256 and size of every other file. |
| `README.txt` | A short description. It carries the marking, if one is set. |

To check a package and rerun it, use the command `orion import-evidence <package> <dest>` ([Command Line](43-command-line.md)). It compares the SHA-256 of every file with the manifest. A changed, missing or unlisted file stops the import, names the file, and writes nothing. When all hashes match, the case is written to `<dest>` and `./Allrun` runs it again. The check shows the package is intact; it does not show the results are right.

## Version description, release notes and known problems

`orion version-description <files> --out <file>` writes a Markdown **software version description** of the build: the version and build identifier, the delivered files with their sizes, this version's section of the release notes, the known problems, the build environment and the SHA-256 of each delivered file. The build identifier comes from `ORION_BUILD_ID` at build time; a build without it says so.

**Release-notes classification.** Every version section of the release notes has a *Result-affecting changes* section. A change is result-affecting if it can change a computed result without an error: the case files written for the solver, a force or moment coefficient, the convergence report, a mesh-convergence or uncertainty value, or the validation comparison. Each entry names the functions it touches, so you can judge whether earlier results, or a tool qualification, need repeating. A release with no such change says so.

**Result-affecting problems.** ORION ships a list of known defects that can change a result with no message. When you open a project, ORION reads the ORION version recorded with each run and, for any run made by an affected version, shows a banner naming the problem, the affected functions and a workaround. Runs made before the version was recorded are not judged. The list works with the network off. As of this guide, the list is empty: no result-affecting problem is known for any released version. If the list in your build cannot be read, ORION says so and asks you to reinstall; it does not show "no problems".

## Configuration identity on exports

Every export of the command line (`export-polar`, `export-loads`, `export-alder`) carries the same provenance: the ORION version, the OpenFOAM flavour and version that made the results (read from the solver log), whether ORION judged the run converged, and the SHA-256 of each source file the export read. The evidence package's manifest also holds `case_inputs_sha256`, the hash of the original case's input files, so a rerun can be compared with the case the results came from.

## Tool qualification kit

For compliance work, an applicant can show what the tool is required to do and what its tests found. The kit covers four functions: force and moment integration, the convergence report, the mesh convergence study and the validation comparison. For each, it lists the requirement text, its status in the traceability table, the test cases and the result of each from a test run.

The kit is made by the project's developers with a test run and the `spec-check` tool in the source repository (`docs/tool-qualification.md` has the two commands). It is not a feature of the installed application. It fails when a function names a requirement with no test or no result, and tests that need the real solver count as *not run* unless you run them.

The kit is modelled on the tool qualification data of RTCA DO-330. ORION is a ground analysis tool, not airborne software. The kit does not choose a tool qualification level and does not qualify the tool for any program; agree that with your certification authority. The release notes' result-affecting sections tell you whether a qualification needs repeating after an upgrade.

## Hazard log

`docs/hazard-log.md` lists 15 *result-integrity hazards*: ways ORION could give a wrong result that looks credible, such as millimetres read as metres, a wrong reference area, a wrong flow direction, a diverged run shown as usable, or a coefficient quoted with no discretisation error. It follows the method of MIL-STD-882E (software control category 4) and names the requirements that mitigate each hazard. The ratings are the project's engineering judgement, **preliminary**, and not reviewed by a system safety engineer. Review them against your own system, and add a row when you find a new way to get a wrong result.

## Measured-data pedigree

When you compare a study with measured data (Study results, a CSV file of wind-tunnel or flight data), the file can describe itself in `#` comment lines:

```text
# source: NASA Langley 14x22 ft tunnel
# citation: ...
# date: 2019-05
# uncertainty: CL +/- 0.01
# conditions: M 0.15, Re 3e6, tunnel-wall corrected
# distribution: Distribution A
alpha,CL
0,0.02
```

The names `source`, `citation`, `date`, `uncertainty` (or `measurement uncertainty`), `conditions` (or `test conditions`) and `distribution` (or `distribution statement`) are read. Any item that is missing or empty is listed in the mark `Missing pedigree: <items>`, which appears on the plot, in the on-screen note and in the exported difference table. ORION shows the pedigree you give; it cannot verify it.

## MIL-HDBK-310 atmospheres

In Case Setup, the flow calculator has an **Atmosphere model** selector. Its choices are the 1976 US Standard Atmosphere and two non-standard days from MIL-HDBK-310: the 1-percent **hot** and 1-percent **cold** temperature profiles, in geometric altitude from 0 to 80 km. Temperature is interpolated linearly between the handbook's rows. Pressure follows from the hydrostatic equation starting at standard sea-level pressure, because the handbook gives none for these days, and density from the ideal-gas law. Only the hot and cold 1-percent values are offered; the handbook's other atmospheres are not. The calculator names the model it used, so the name goes into the records.

## Flight envelope and load cases

On the Study tab, the Study matrix has a section **Envelope load cases**. Enter the design speeds **V_A**, **V_C** and **V_D** as equivalent airspeed in m/s, the **Positive load factor** and **Negative load factor**, optional **Gust points** and the **Altitudes** in metres. The wing loading, lift slope and zero-lift angle are optional; with them each case also gets the lift coefficient and the angle of attack its load factor needs, from a linear lift curve.

Click **Make load cases**. ORION replaces the study's case list with the corner points of the manoeuvre and gust envelopes at each altitude, each with its speed, Mach number, dynamic pressure and a label such as `Gust B+`. Check the cases, then run the study as usual. The corner points follow the usual layout of a V-n diagram. Whether they are the points your certification basis names is for you to check.

For structural handoff, `orion export-loads` and `orion export-alder` write the surface and sectional pressure loads of a finished case, headed by the load-case label and flight condition ([Command Line](43-command-line.md)).

Every report, package and export is a file you write and move yourself; ORION sends nothing anywhere.
