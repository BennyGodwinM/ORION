Feature: 1.0 Geometry Import and Preparation
    As a CFD engineer
    I want to import, repair, and prepare geometry — patches, domain, refinement shapes — with no manual file edit
    So that I can move from a CAD export to a mesh-ready model with confidence the geometry is sound before the (much slower) meshing step begins


# --------------------------------------------------------------------------------------------------
# Tool Hygiene & Operability
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-01-uC0G9EH] The application shall display its name and semantic version in an About dialog opened from Help > About
    Given the application is running
    When the user opens the Help menu and activates "About"
    Then a dialog should be visible containing text matching /ORION v\d+\.\d+\.\d+/

Scenario: [TOR-01-SXtfmvw] The tool shall report its name and semantic version to standard output when invoked with --version, exiting with code 0
    Given the user passes the commandline args '--version'
    When the Tool is Run
    Then the standard output should contain a line matching /^orion v\d+\.\d+\.\d+$/
    And the exit code should be 0

Scenario: [TOR-01-L7NStxy] The application shall emit a log line at startup containing its name and semantic version
    Given the application is launched
    When the first log line is read
    Then the log should contain a line matching /ORION v\d+\.\d+\.\d+ starting/

Scenario: [TOR-01-p7EFKC0] The application shall emit log records at DEBUG, INFO, WARN, and ERROR levels as human-readable plain text to stderr
    Given the application is running with logging enabled
    When an event at each of the four declared levels occurs
    Then stderr should contain one plain-text line per event, each beginning with its level name

Scenario: [TOR-01-WdZJz4m] The tool shall exit with code 2 on invalid invocation
    Given the user passes the commandline args '--bogus-flag'
    When the Tool is Run
    Then the exit code should be 2
    And the standard error should contain the string "Try 'orion --help' for usage."

Scenario: [TOR-01-wCJb3Tc] The tool shall write parseable automation output to standard output and diagnostics to standard error
    Given the user passes the commandline args 'run-script sweep.toml --headless'
    When the Tool is Run
    Then standard output should contain only the run results, with no log or diagnostic lines
    And standard error should contain the progress and diagnostic lines

Scenario: [TOR-01-zunCHHB] The application shall display user-facing error messages on screen that name the problem AND the next user action
    Given the WSL2 distribution configured for OpenFOAM is not reachable
    When the user attempts to start a solver run
    Then the screen should display text matching /WSL2 distribution .* was not found\. Open Settings > OpenFOAM/

Scenario: [TOR-01-3Vko3rn] The tool shall emit user-facing error messages to standard error that name the problem AND the next user action
    Given the user passes the commandline args 'run-script missing.toml --headless'
    When the Tool is Run
    Then the standard error should contain the string "sweep file not found"
    And the standard error should contain the string "Check the path and try again."


# --------------------------------------------------------------------------------------------------
# UX Baseline
# --------------------------------------------------------------------------------------------------
# Note: reference screens — Geometry Workspace (S-01), New Project (Dialog on S-01)

Scenario: [TOR-01-5d8QhcF] The application shall render an explicit loading, empty, error, and populated state on every data-bearing screen, each distinguishable by visible text
    Given the Geometry Workspace (S-01) has no geometry imported
    When the user opens the Geometry Workspace (S-01)
    Then the main content region should contain visible text "No geometry imported yet."
    And the region should contain an "Import Geometry…" button

Scenario: [TOR-01-21o2j3S] The application shall allow every interactive control to be reached and operated by keyboard alone with no keyboard trap, show a visible focus indicator not obscured by sticky UI, and move focus into a modal dialog on open, keep Tab within it, and return focus to the invoking control on close
    Given the Geometry Workspace (S-01) is open
    When the user tabs from the first control to the last reachable control, then opens the "New Project" Dialog
    Then every control, including inside the dialog, should receive visible focus in turn with no trap
    And closing the dialog should return focus to the "New Project" button

Scenario: [TOR-01-KWk35x0] The application shall associate a label with every form field, identify an invalid field in text naming the problem and the fix, and move focus to the first invalid field on a failed submission
    Given the "New Project" Dialog is open
    When the user leaves the project name empty and activates the "Create" button
    Then the name field should have aria-invalid="true"
    And text next to the field should read "Enter a project name."
    And focus should be on the name field

Scenario: [TOR-01-lC7e5HY] The application shall require an explicit confirmation before every irreversible action, with the safe option as the default and Escape cancelling
    Given the Geometry Workspace (S-01) shows an unclean-shutdown "Recover Project?" AlertDialog
    When the user presses Escape
    Then the dialog should close without discarding the recoverable project
    And the default-focused option on open should be "Recover", not "Discard"

Scenario: [TOR-01-1Dpr8YH] The application shall show a visible progress indicator within 1 second of starting any operation longer than 1 second, and offer a cancel control for any operation longer than 10 seconds
    Given the user clicks "Import Geometry…" on a 10-million-triangle STL
    When the import exceeds 1 second
    Then a progress indicator should be visible within 1 second of the click
    And once the import exceeds 10 seconds, a cancel control should be visible

Scenario: [TOR-01-4yTl4vG] The application shall keep every control visible and usable at the declared minimum window size of 1024x768, and refuse to resize the window below it
    Given the main window is open
    When the user attempts to resize it below 1024x768
    Then the window should stop shrinking at 1024x768
    And no control on the Geometry Workspace (S-01) should be clipped at that size

Scenario: [TOR-01-BFxMmJO] The application shall render body text at a contrast ratio of at least 4.5:1 and control boundaries and focus indicators at least 3:1 against adjacent colors
    Given the Geometry Workspace (S-01) is rendered in its default theme
    When the body text and control-boundary colors are measured
    Then body text contrast should be at least 4.5:1
    And control-boundary and focus-indicator contrast should be at least 3:1

Scenario: [TOR-01-xluKxx4] The application shall disable or replace with an instant transition all non-essential animation when the OS reduce-motion preference is set
    Given the OS reduce-motion preference is enabled
    When the user switches the workflow-bar tab
    Then no animated transition longer than one frame should play

Scenario: [TOR-01-x9cOO3y] The application shall give every window a unique title, exactly one visible H1 matching it, and a primary navigation whose current item is marked
    Given the user is on the Geometry Workspace (S-01)
    When the window title and the page heading are read
    Then the window title should contain "Geometry Workspace"
    And the page should have exactly one H1 reading "Geometry Workspace"
    And the workflow bar's "Geometry" item should be marked as the current item

Scenario: [TOR-01-pjmjYL8] The application shall provide a menu bar with the platform's standard menus and standard roles for Undo, Redo, Cut, Copy, Paste, Select All, Close, Minimize, and Quit
    Given the application is running
    When the menu bar is inspected
    Then it should contain File, Edit, View, Window, and Help menus
    And Edit should contain Undo, Redo, Cut, Copy, Paste, and Select All with their standard roles

Scenario: [TOR-01-i2wX5oD] The application shall bind each primary command to the platform's standard CmdOrCtrl accelerator and display the accelerator on its menu item
    Given the menu bar is open
    When the Edit menu is inspected
    Then "Undo" should display its platform accelerator
    And activating that accelerator should perform Undo

Scenario: [TOR-01-vMMxqON] The application shall restore the main window's last size, position, and maximized state on relaunch, clamped to a visible display
    Given the user resizes and moves the main window, then closes the application
    When the application is relaunched
    Then the main window should reopen at the same size and position
    And if the remembered position is off-screen, it should be clamped to a visible display

Scenario: [TOR-01-mT5p854] The application shall focus and restore the running window when launched a second time instead of starting a second instance
    Given the application is running with its main window minimized
    When the user launches the application executable again
    Then within 2 seconds the second launch should have exited and exactly one main window should exist
    And the main window should be restored from minimized

Scenario: [TOR-01-3pa5mhK] The application shall use the platform's native file dialog with file-type filters for Open, Save, and Export
    Given the user clicks "Import Geometry…" on the Geometry Workspace (S-01)
    When the file dialog opens
    Then it should be the platform's native file dialog
    And it should filter to STL and STEP files


# --------------------------------------------------------------------------------------------------
# Project Creation and Units
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-01-SSU1p1F] The application shall create a new project with the chosen name and unit system from the New Project dialog
    Given the user opens the "New Project" dialog on the Geometry Workspace (S-01)
    When the user enters a project name, selects millimeters as the unit, and activates "Create"
    Then a project file should exist with that name
    And every subsequently entered length should be interpreted in millimeters


# --------------------------------------------------------------------------------------------------
# STL Import and Watertight Check
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-01-YJ2wc3w] The Geometry Workspace shall import a binary STL file and display its triangle count and a watertight-check result
    Given a binary STL file with 1,000,000 triangles
    When the user imports it on the Geometry Workspace (S-01)
    Then the geometry tree should display "1,000,000 triangles"
    And a watertight-check result should be shown alongside it

Scenario: [TOR-01-aTvQGp0] The Geometry Workspace shall report the exact count of open-edge loops found by the watertight check
    Given an STL with 5 injected holes
    When the user imports it on the Geometry Workspace (S-01)
    Then the watertight-check result should read "5 open-edge loops"

Scenario: [TOR-01-Qok6h54] The Geometry Workspace shall repair open-edge loops and report the count fixed and the resulting volume change
    Given an imported STL reporting 5 open-edge loops
    When the user clicks "Repair"
    Then the watertight-check result should read "0 open-edge loops"
    And the panel should report the count fixed and the volume change as a percentage

Scenario: [TOR-01-UcNx2Rb] The Geometry Workspace shall reject an unsupported file format with a named problem and a retry action
    Given a file with an extension the Geometry Workspace does not parse
    When the user attempts to import it
    Then the Geometry Workspace (S-01) should show "Could not import this file: unsupported format. Choose an STL or STEP file."
    And a "Retry" button should be visible

Scenario: [TOR-01-Hq4vS8e] The Geometry Workspace shall import STEP files (AP203, AP214, AP242) through OpenCASCADE, tessellated at a tolerance the user sets (GEO-02)
    Given a reference STEP assembly of 16 faces written in each of AP203, AP214 and AP242
    And the "STEP tolerance" field on the Geometry Workspace (S-01) is set to 0.1 mm
    When the user imports each file
    Then the panel should report "16 CAD faces", the face count of the CAD source
    And the largest distance of the imported triangles from the CAD surfaces should be less than 0.1 mm
    And the surface should be read in the file's own length unit and converted to the project's unit
    Given a STEP file and no STEP reader installed beside ORION, or a ".step" file that is not STEP data
    When the user imports it
    Then the Geometry Workspace (S-01) should show an error that names the problem and the fix


# --------------------------------------------------------------------------------------------------
# Patches, Domain, and Refinement
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-01-38BVSPM] The Geometry Workspace shall name a selected face group as a patch via the right-click context menu
    Given an imported geometry with a selected face
    When the user right-clicks and chooses "Name as patch," entering "inlet"
    Then the patch list should contain "inlet" with the selected face count

Scenario: [TOR-01-HVR247g] The Geometry Workspace shall support box-select to name multiple faces as one patch in a single action
    Given an imported geometry
    When the user box-selects a region of faces and names them as a patch
    Then the patch list should show that patch with exactly the box-selected face count

Scenario: [TOR-01-g7DEJr1] The Geometry Workspace shall let the user give each named patch a type of wall, inlet, outlet, or symmetry, used by meshing and Case Setup (GEO-08)
    Given an imported geometry with patches named "wing", "inflow", "outflow", and "mirror"
    When the user sets their types to wall, inlet, outlet, and symmetry and meshes
    Then snappyHexMeshDict should give "wing" type wall, "inflow" and "outflow" type patch, and "mirror" type symmetry
    And only "wing" should get boundary layers
    And a patch whose type was never set should be a wall
    When the user starts Case Setup
    Then "wing" should start with the Wall role, "inflow" with Inlet, and "outflow" with Outlet

Scenario: [TOR-01-Mni3Uff] The Geometry Workspace shall define a domain box using chord multiples upstream and downstream of the geometry
    Given an imported geometry with a known chord length
    When the user sets upstream to 10 chords and downstream to 20 chords
    Then the domain box dimensions should equal 10 and 20 times the chord length respectively

Scenario: [TOR-01-uyJdbzz] The Geometry Workspace shall add a refinement box around the geometry via the "Add Refinement Box" button
    Given a domain is defined
    When the user clicks "Add Refinement Box"
    Then a refinement region should appear in the geometry tree
    And it should be listed under Domain & Refinement on the Geometry Workspace (S-01)


# --------------------------------------------------------------------------------------------------
# Surface Wrap
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-01-puC1MPt] The Geometry Workspace shall replace a surface that Repair cannot close with a watertight wrapped surface at the user's wrap resolution, and report its largest deviation from the original in each direction
    Given an imported STL of two overlapping parts with gaps, which still has 3 open-edge loops after "Repair"
    When the user clicks "Wrap Surface" on the Geometry Workspace (S-01), sets the wrap resolution to 2 mm, and confirms
    Then the watertight check should report 0 open-edge loops for the wrapped surface
    And the panel should report the largest deviation of the wrapped surface from the original, labelled as such
    And the panel should report the largest deviation of the original surface from the wrapped surface, labelled separately
    And the reported largest deviation of the wrapped surface from the original should be no greater than 2 mm
    And each reported deviation should equal an independent point-to-surface measurement within 1 percent

Scenario: [TOR-01-15Ha9W0] The Geometry Workspace shall reject a wrap resolution that is zero or negative, naming the problem and the fix, and run no wrap
    Given the "Wrap Surface" panel is open on the Geometry Workspace (S-01)
    When the user enters a wrap resolution of 0 mm and confirms
    Then the text next to the wrap resolution field should read "Enter a wrap resolution greater than 0 mm."
    And focus should move to the wrap resolution field
    And the geometry should be unchanged

# --------------------------------------------------------------------------------------------------
# About, Settings, and Layout
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-01-6mzIe5M] The About dialog shall show the OpenFOAM licence, state that OpenFOAM runs as a separate program and is not linked into the application, and state that the application is not approved or endorsed by OpenCFD Ltd or by the OpenFOAM Foundation
    Given the application is open
    When the user chooses Help > About
    Then the About dialog should name OpenFOAM and its licence, the GNU General Public License version 3 or later
    And it should state that OpenFOAM runs as a separate program and is not linked into ORION
    And it should state that ORION is not approved or endorsed by OpenCFD Ltd or by the OpenFOAM Foundation

Scenario: [TOR-01-6l9iSS9] The Settings > General screen shall let the user choose the theme Dark, Light, or Follow system, apply the choice with no restart, and keep it after a restart
    Given Settings > General (S-08) is open and the theme is "Dark"
    When the user chooses the theme "Light" and activates "Save"
    Then within 1 second the application should draw in the light theme, with no restart
    And after the user closes and relaunches the application, Settings > General should show the theme "Light" and the application should draw in the light theme

Scenario: [TOR-01-gyEHbsC] The application shall follow the Windows dark or light mode while the theme is set to Follow system, with no restart
    Given the theme in Settings > General (S-08) is "Follow system" and Windows is in dark mode
    When Windows is switched to light mode
    Then within 1 second the application should draw in the light theme
    And when Windows is switched back to dark mode, within 1 second the application should draw in the dark theme

Scenario: [TOR-01-9BmPO3r] The Settings > General screen shall set the default length unit for new projects, which the New Project dialog preselects, and keep it after a restart
    Given the user sets "Default unit for new projects" to "in" in Settings > General (S-08) and activates "Save"
    When the user closes and relaunches the application and opens the New Project dialog
    Then the New Project dialog should have the unit "in" selected
    And a project created earlier in "mm" should still open in "mm"

Scenario: [TOR-01-2br2JLj] The application shall save the docking layout of its panels and restore it on the next start
    Given 10 scripted moves have docked, resized, and tabbed the 3D Viewport, Model Tree, Properties, and Log panels on the Geometry Workspace (S-01)
    When the user closes and relaunches the application
    Then every panel should be in the same dock position as before the restart
    And every panel should be within 1 pixel of its size and position before the restart
