Feature: 6.0 Change History and Rollback
    As a CFD engineer
    I want every edit recorded and any one of them removable without redoing unrelated work
    So that I can trust the exact provenance of a case and undo a specific mistake with confidence


# --------------------------------------------------------------------------------------------------
# Recording Changes
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-06-euXu5ZG] The History & Trust screen shall record every edit in order with its old value, new value, and timestamp
    Given 50 scripted edits have been made to a case
    When the user opens the Change History table on History & Trust (S-06)
    Then it should list all 50 edits in order
    And each row should show the field, old value, new value, and timestamp

Scenario: [TOR-06-4WlJ8AX] The History & Trust screen shall render an empty state when no changes have been recorded yet
    Given a case with zero recorded changes
    When the user opens History & Trust (S-06)
    Then it should display "No changes recorded yet for this case."


# --------------------------------------------------------------------------------------------------
# Suppression and Rollback with Replay
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-06-iTPXv3J] The History & Trust screen shall rebuild the case by replaying every change except the suppressed one, and show the resulting diff
    Given 50 recorded changes with no dependency on change #37
    When the user clicks "Suppress this change" on change #37
    Then the case should be rebuilt as if change #37 had never been made
    And the diff shown should list exactly the fields that changed as a result

Scenario: [TOR-06-XJQfbcf] The History & Trust screen shall detect and name a dependency before suppressing a change it is depended on
    Given change #41 references a patch created by change #37
    When the user clicks "Suppress this change" on change #37
    Then a dialog should name change #41 as depending on #37
    And suppression should not proceed until the user resolves it

Scenario: [TOR-06-yOALijI] The History & Trust screen shall apply a suppression once the user resolves a named dependency conflict
    Given the dependency-conflict dialog for change #37 is open
    When the user clicks "Resolve and Suppress"
    Then change #37 should be suppressed
    And change #41 should be updated consistently with the resolution

Scenario: [TOR-06-gIrS165] The History & Trust screen shall record the suppression itself as a new entry in the change history
    Given change #37 has just been suppressed
    When the user reopens the Change History table
    Then it should contain a new entry recording the suppression of change #37


# --------------------------------------------------------------------------------------------------
# Rollback to Any Point
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-06-emazp5M] The History & Trust screen shall roll the case back to the state after any chosen change, with zero differences from that state
    Given a case with 10 recorded changes
    When the user clicks "Roll back to here" on change #4 and confirms
    Then the case should equal the state it had right after change #4, with a state comparison finding 0 differences
    And changes #5 to #10 should stay listed, each marked "Rolled back" and not applied

Scenario: [TOR-06-9hxOvqI] The History & Trust screen shall keep rolled-back changes for audit only, add a new edit after the rollback entry, and offer no way to re-apply one of them on its own
    Given the case was rolled back to change #4 of 10
    When the user makes a new edit
    Then the new edit should be recorded after the rollback entry in the Change History table
    And changes #5 to #10 should still be listed and marked "Rolled back"
    And no row marked "Rolled back" should offer a control that applies it by itself

Scenario: [TOR-06-nwapp4B] The History & Trust screen shall record each rollback as its own entry in the change history
    Given the user has just rolled the case back to change #4
    When the user reopens the Change History table
    Then it should contain a new entry reading "Rolled back to change #4" with the time of the rollback

Scenario: [TOR-06-q2GCtyK] The History & Trust screen shall undo a rollback and restore the exact state from before it
    Given the case was rolled back to change #4 of 10
    When the user clicks "Undo rollback"
    Then the case should equal the state it had immediately before the rollback, with a state comparison finding 0 differences
    And changes #5 to #10 should no longer be marked "Rolled back"
    And the Change History table should contain a new entry recording the undo


# --------------------------------------------------------------------------------------------------
# Suppression of Every Kind of Change
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-06-sbcGu8z] The History & Trust screen shall suppress a geometry import or replacement and rebuild the case as if it had never been made
    Given 10 recorded changes of which change #3 imports or replaces the geometry and no later change depends on it
    When the user clicks "Suppress this change" on change #3
    Then the case should equal a case built by hand from the other 9 changes, with a state comparison finding 0 differences
    And the diff shown should list exactly the fields that changed as a result

Scenario: [TOR-06-tMERj3f] The History & Trust screen shall suppress a patch creation, rename, or deletion and rebuild the case as if it had never been made
    Given 10 recorded changes of which change #3 creates, renames, or deletes a patch and no later change depends on it
    When the user clicks "Suppress this change" on change #3
    Then the case should equal a case built by hand from the other 9 changes, with a state comparison finding 0 differences
    And the diff shown should list exactly the fields that changed as a result

Scenario: [TOR-06-iTokSQT] The History & Trust screen shall suppress a domain, refinement box, or material point change and rebuild the case as if it had never been made
    Given 10 recorded changes of which change #3 edits the domain, a refinement box, or the material point and no later change depends on it
    When the user clicks "Suppress this change" on change #3
    Then the case should equal a case built by hand from the other 9 changes, with a state comparison finding 0 differences
    And the diff shown should list exactly the fields that changed as a result

Scenario: [TOR-06-feyOd4Z] The History & Trust screen shall suppress a mesh-setting change and rebuild the case as if it had never been made
    Given 10 recorded changes of which change #3 edits a mesh setting and no later change depends on it
    When the user clicks "Suppress this change" on change #3
    Then the case should equal a case built by hand from the other 9 changes, with a state comparison finding 0 differences
    And the diff shown should list exactly the fields that changed as a result

Scenario: [TOR-06-kfpL0JN] The History & Trust screen shall name every later change that depends on a geometry import before suppressing it, and drop nothing without a message
    Given change #3 imports the geometry, change #5 creates a patch on it, and change #8 sets a boundary condition on that patch
    When the user clicks "Suppress this change" on change #3
    Then a dialog should name changes #5 and #8 as depending on #3
    And suppression should not proceed until the user resolves it
    And no change should be removed or altered without a message that names it

Scenario: [TOR-06-saEGFwr] The History & Trust screen shall name every mesh-setting change that depends on a refinement box before suppressing the box
    Given change #4 creates a refinement box and change #6 sets the refinement level of that box
    When the user clicks "Suppress this change" on change #4
    Then a dialog should name change #6 as depending on #4
    And suppression should not proceed until the user resolves it

Scenario: [TOR-06-cBTXGNl] The History & Trust screen shall state in visible text, for every row, whether the change can be suppressed and why not when it cannot
    Given a Change History table with one change of each recorded kind and one change that a later change depends on
    When the user opens History & Trust (S-06)
    Then every row should show either "Can be suppressed" or "Cannot be suppressed: " followed by a reason
    And a reason should name a dependent change, or a running mesher or solver run, and never be left blank


# --------------------------------------------------------------------------------------------------
# Snapshots Behind the Rollback
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-06-xNpQNiR] The application shall keep a plain-text snapshot of the case after every recorded change inside the project, with no absolute path in it
    Given a project with 10 recorded changes
    When the project folder is inspected
    Then it should contain 10 snapshots, one for each change
    And every snapshot should be plain text and contain no absolute file path

Scenario: [TOR-06-rQSTdKm] The application shall store a large geometry file once however many snapshots include it
    Given a 40 MB geometry file is part of all 10 snapshots of a project
    When the project folder is inspected
    Then it should hold exactly one copy of that file, identified by its content hash
    And the snapshot store should have grown by less than 1 MB for each snapshot after the first

Scenario: [TOR-06-0qWIpUu] The application shall keep every snapshot across a restart and a force-stop so that rollback still works afterwards
    Given a project with 10 recorded changes whose process was force-stopped
    When the application is relaunched and the user rolls back to change #4
    Then the case should equal the state after change #4, with a state comparison finding 0 differences

Scenario: [TOR-06-qWNiC3n] The History & Trust screen shall show the size of the snapshot store
    Given a project with 10 snapshots
    When the user opens History & Trust (S-06)
    Then it should display the number of snapshots and the size of the snapshot store in megabytes
    And the size shown should equal the size of the snapshot folder on disk


# --------------------------------------------------------------------------------------------------
# Numerical Trust After a Rollback or Suppression
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-06-7j3FtMm] The application shall mark the existing mesh and every result built on it as out of date when a rollback or suppression changes what they were built from
    Given a meshed case with a finished run
    When the user suppresses or rolls back a change that alters the geometry, patches, domain, refinement boxes, material point, or mesh settings
    Then the Mesh Workspace (S-02), Run & Monitoring (S-04), and Post-Processing (S-05) should each show visible text stating that the mesh is out of date and naming the change
    And the credibility record should mark the results as built on an out-of-date mesh

Scenario: [TOR-06-CGM1u0g] The application shall refuse to run the solver on an out-of-date mesh and name the change and the next action
    Given the mesh is marked out of date because change #4 was suppressed
    When the user clicks "Run" on Run & Monitoring (S-04)
    Then no solver run should start
    And a message should name change #4 and give the next action as: click "Mesh" on the Mesh Workspace (S-02)

Scenario: [TOR-06-EA4pCRv] The application shall clear the out-of-date mark only when a state comparison shows the case equals the state the mesh was built from
    Given the mesh is marked out of date after a rollback
    When a further rollback returns the case to the state the mesh was built from
    Then the out-of-date mark should clear only if a state comparison finds 0 differences from that state
    And if the comparison finds even one difference, the mesh should stay marked out of date


# --------------------------------------------------------------------------------------------------
# A Rollback Never Leaves the Case Half Changed
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-06-xudsVCW] The History & Trust screen shall refuse a rollback or suppression while the mesher or solver is running and name the running job and how to stop it
    Given a solver run is in progress
    When the user clicks "Roll back to here" or "Suppress this change"
    Then the action should be refused and the case should stay unchanged
    And a message should name the running job and say how to stop it before trying again

Scenario: [TOR-06-1nZkFiD] The application shall recover a rollback that was interrupted by a crash to the state before the rollback
    Given a rollback is in progress and the process is force-stopped before it finishes
    When the application is relaunched
    Then the case should equal the state it had before the rollback began, with a state comparison finding 0 differences
    And no change of the interrupted rollback should be partly applied
