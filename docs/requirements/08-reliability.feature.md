Feature: 8.0 Reliability: Autosave, Crash Recovery, and Project Integrity
    As a CFD engineer
    I want to create, save, edit, undo, crash, and recover with no meaningful loss
    So that a power cut or a bad edit never costs me more than a minute of work


# --------------------------------------------------------------------------------------------------
# Autosave and Crash Recovery
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-08-EV9wIAO] The application shall autosave the project silently at the set interval (60 seconds by default, REL-01) with no interruption to the user
    Given the user is actively editing a case
    When 60 seconds elapse with the default interval
    Then an autosave should be written to disk
    And no modal, dialog, or UI freeze should occur as a result

Scenario: [TOR-08-fGp7jsF] The application shall autosave only unsaved changes, and only to recovery copies, never over the saved project
    Given an open project with no unsaved changes
    When the autosave interval elapses
    Then no recovery copy should be written
    Given the user has made an edit and not saved it
    When the autosave interval elapses
    Then a recovery copy should hold the edit
    And the project file should be unchanged

Scenario: [TOR-08-9pSr1Ek] The application shall detect an unclean shutdown and show a Recover Project? prompt within 3 seconds of relaunch
    Given the application was force-stopped mid-edit
    When the application is relaunched
    Then a "Recover Project?" prompt should be visible within 3 seconds

Scenario: [TOR-08-jXiRL4l] The application shall recover a project to within 60 seconds of its state before a crash
    Given 100 random edits were made and the process was then force-stopped
    When the user clicks "Recover"
    Then the recovered project should lose no more than the last 60 seconds of edits

Scenario: [TOR-08-LkkHBWw] The application shall name on a banner what, if anything, could not be recovered
    Given a recovery where the final autosave segment was itself corrupted
    When recovery completes
    Then a banner should name what could not be recovered


# --------------------------------------------------------------------------------------------------
# Project Integrity
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-08-YN7t1Kz] The application shall save and reopen a project with zero differences in state
    Given a project with a non-trivial case, change history, and run history
    When the user saves it, closes the application, and reopens the project
    Then a state comparison between before and after should find zero differences

Scenario: [TOR-08-gt80cPn] The application shall show an unsaved-changes marker in the title bar and ask Save, Discard, or Cancel before closing or leaving a project with unsaved changes
    Given an open project
    When the user makes an edit
    Then the window title should begin with "*" and the project file should be unchanged
    When the user presses Ctrl+S
    Then the project file should hold the edit and the "*" should be gone
    Given a project with unsaved changes
    When the user closes the window, opens another project, or starts a new project
    Then a prompt should offer exactly Save, Discard, and Cancel, with Cancel focused and Escape cancelling
    And Save should save the project before going on, Discard should go on with the project file unchanged, and Cancel should keep the project open with its edits

Scenario: [TOR-08-iKPL4lA] The application shall save a copy of the open project under a new name with File > Save As and switch to it
    Given an open project with unsaved edits, a case folder, a change history, and a run history
    When the user chooses File > Save As and enters a new name
    Then a project of the new name should hold the state on screen, a copy of the case folder, the change history, and the run history
    And it should be the open project with no unsaved changes
    And the original project should keep its last saved state
    When the user enters a name already used in that folder
    Then Save As should be refused with a message naming the fix

Scenario: [TOR-08-DCa18VD] The application shall return to the exact matching state after undoing and redoing a sequence of edits
    Given 100 scripted edits have been made
    When the user undoes all 100 and then redoes all 100
    Then the state should match the state recorded at each corresponding step

Scenario: [TOR-08-4IgNFBl] The application shall leave no half-written project file after a simulated power cut during a save
    Given 1,000 simulated power cuts are triggered during a save, one per trial
    When each trial is inspected afterward
    Then no trial should leave a half-written project file

Scenario: [TOR-08-HqCeiax] The application shall refuse to re-run or delete a locked run
    Given a run that has been locked
    When the user attempts to re-run or delete it
    Then the action should be refused
    And the reason "this run is locked" should be shown

# --------------------------------------------------------------------------------------------------
# Autosave Interval Setting
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-08-UzI6Vgm] The application shall autosave at the interval of 1 to 60 seconds set in Settings > General and keep that interval after a restart
    Given the user sets "Autosave interval (seconds)" to 45 in Settings > General (S-08), activates "Save", and relaunches the application
    When the user edits the case and then makes no further edit
    Then no autosave should be written 20 seconds after the edit
    And an autosave should be written within 55 seconds of the edit
    And Settings > General should still show an autosave interval of 45 seconds

Scenario: [TOR-08-etZNIuv] The Settings > General screen shall refuse an autosave interval that is not a whole number of seconds from 1 to 60, naming the problem and the fix next to the field
    Given Settings > General (S-08) is open with an autosave interval of 30 seconds
    When the user enters "0", and then "61", in "Autosave interval (seconds)" and activates "Save" each time
    Then each time text next to the field should name the problem and the allowed range of 1 to 60 seconds
    And focus should move to the "Autosave interval (seconds)" field
    And the saved autosave interval should still be 30 seconds
