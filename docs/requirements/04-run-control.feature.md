Feature: 4.0 Run Control and Live Monitoring
    As a CFD engineer and a simulation automation engineer
    I want to start, watch, and control a solver run — interactively or headless — and see every run in one history
    So that I always know what is running, why it stopped, and can trust a headless overnight run as much as one I watched myself


# --------------------------------------------------------------------------------------------------
# Starting and Watching a Run
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-04-alxx3vv] The Run & Monitoring screen shall start the solver and update the live residual plot on every solver iteration
    Given a validated case ready to solve
    When the user clicks "Run" on Run & Monitoring (S-04)
    Then the residual plot should add a new point within 1 second of each solver iteration

Scenario: [TOR-04-J9U9MFT] The Run & Monitoring screen shall stop a running solver and leave a restartable state when the user clicks Stop
    Given a solver running at iteration 500
    When the user clicks "Stop"
    Then the solver process should exit within 10 seconds
    And the run should be resumable from its last written time directory

Scenario: [TOR-04-TOXhzlQ] The Run & Monitoring screen shall mark a run Converged once its residuals drop below the configured convergence criterion
    Given a run whose residuals are decreasing toward the convergence criterion
    When the criterion is met
    Then Run & Monitoring (S-04) should mark the run "Converged"
    And Post-Processing (S-05) should open automatically

Scenario: [TOR-04-g5MAzhl] The Run & Monitoring screen shall show the named cause when the solver process stops unexpectedly
    Given the WSL2 distribution hosting the solver becomes unreachable mid-run
    When the solver process stops
    Then Run & Monitoring (S-04) should display "The solver process stopped unexpectedly: WSL2 distribution became unreachable. Open Settings > OpenFOAM to check the distribution."
    And a "Retry" button should be visible

Scenario: [TOR-04-62vW5Nx] The Run & Monitoring screen shall render an empty state offering a Run button before any run exists
    Given a case with no run started yet
    When the user opens Run & Monitoring (S-04)
    Then it should display "No run started yet."
    And a "Run" button should be visible


# --------------------------------------------------------------------------------------------------
# Run History
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-04-5XAwmFI] The Run & Monitoring screen shall list every run — interactive and headless — in a Run History table with its actual log available
    Given 2 headless runs and 1 interactive run have completed
    When the user opens the Run History table on Run & Monitoring (S-04)
    Then all 3 runs should be listed with their start time, status, and source (Interactive or Headless)
    And clicking a row should open that run's actual solver log


# --------------------------------------------------------------------------------------------------
# Headless Overnight Runs
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-04-QSCqMYm] The tool shall validate a sweep script and generate one case variant per combination when invoked with run-script --headless
    Given a sweep script naming a base case and 20 parameter combinations
    When the Tool is Run with 'run-script sweep.toml --headless'
    Then 20 case variant directories should exist on disk, one per combination

Scenario: [TOR-04-UKZ58Gn] The tool shall respect the configured concurrency limit during a headless run, and shall not stop the remaining cases when one fails
    Given a sweep script with a concurrency limit of 2 and 20 queued cases, one of which will fail
    When the Tool is Run with 'run-script sweep.toml --headless'
    Then no more than 2 cases should run at once
    And the 19 non-failing cases should still complete

Scenario: [TOR-04-dOtQK8Z] The tool shall exit 0 when every headless case ran to completion regardless of convergence, exit 1 when any case failed, timed out or was cancelled, and exit 2 on an invalid invocation
    Given a sweep script where all cases run to completion but 2 do not converge
    When the Tool is Run with 'run-script sweep.toml --headless'
    Then the exit code should be 0
    Given a sweep script where one case fails, for example because its mesh fails
    When the Tool is Run with 'run-script sweep.toml --headless'
    Then the exit code should be 1
    Given a sweep script where one case times out
    When the Tool is Run with 'run-script sweep.toml --headless'
    Then the exit code should be 1
    Given a sweep script where one case is cancelled
    When the Tool is Run with 'run-script sweep.toml --headless'
    Then the exit code should be 1
    Given a sweep script whose file does not exist
    When the Tool is Run with 'run-script missing.toml --headless'
    Then the exit code should be 2
    Given an unrecognised flag
    When the Tool is Run with 'run-script sweep.toml --headless --bogus-flag'
    Then the exit code should be 2


# --------------------------------------------------------------------------------------------------
# Force Monitoring, Monitored-Quantity Convergence, and Parallel Runs
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-04-PAzJ5Rl] The Run & Monitoring screen shall plot the lift, drag, and moment coefficients live against iteration
    Given a validated case with force-coefficient output enabled on its wall patches
    When the user clicks "Run" on Run & Monitoring (S-04)
    Then the force-coefficient plot should add a Cl, a Cd, and a Cm point within 1 second of each solver iteration
    And when the run ends, the last plotted Cl, Cd, and Cm values should equal the last row of the forceCoeffs output file in the case's postProcessing directory

Scenario: [TOR-04-vLvHbD1] The Run & Monitoring screen shall mark a run Converged and stop it with a final write when a monitored quantity varies by less than the user's tolerance over the user's iteration window
    Given a running case with a convergence criterion on Cd of 0.1 percent over the last 100 iterations, and residuals still above their convergence criterion
    When the spread between the largest and smallest Cd over the last 100 iterations falls below 0.1 percent of their mean
    Then Run & Monitoring (S-04) should mark the run "Converged" and name "Cd" as the criterion that was met
    And the solver should stop with a final write that leaves the run resumable from its last written time directory

Scenario: [TOR-04-RGQuJRC] The Run & Monitoring screen shall run the solver in parallel on a user-chosen core count, defaulting to the number of physical cores minus one, and reconstruct the result
    Given a validated case on a machine with 8 physical cores
    When the user opens the run settings on Run & Monitoring (S-04)
    Then the core count field should show 7
    When the user sets the core count to 4 and clicks "Run"
    Then the case should be decomposed into 4 processor directories before the solver starts
    And when the run ends, the final time directory should be reconstructed at the case root


# --------------------------------------------------------------------------------------------------
# Choosing the OpenFOAM Installation (Settings > OpenFOAM)
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-04-pSBKRkN] The Settings > OpenFOAM screen (S-07) shall list each installed WSL2 distribution and every OpenFOAM installation found in it at the standard install locations of OpenFOAM v2406 and OpenFOAM 11, with its version, without the user typing a path
    Given the WSL2 distribution "Ubuntu" has OpenFOAM v2406 installed at "/usr/lib/openfoam/openfoam2406" and OpenFOAM 11 installed at "/opt/openfoam11"
    When the user opens Settings > OpenFOAM (S-07)
    Then the screen should list the distribution "Ubuntu"
    And under "Ubuntu" it should list "OpenFOAM v2406" at "/usr/lib/openfoam/openfoam2406" and "OpenFOAM 11" at "/opt/openfoam11"

Scenario: [TOR-04-bUeOlDv] The application shall choose the OpenFOAM installation automatically whenever installations are detected — at startup or on "Refresh" — and exactly one is found while none is chosen, so that meshing, runs, and headless runs use it without the user opening Settings > OpenFOAM
    Given no OpenFOAM installation is chosen yet
    And the only OpenFOAM installation in any WSL2 distribution is OpenFOAM v2406 at "/usr/lib/openfoam/openfoam2406" in "Ubuntu"
    When the application starts and the user meshes a validated case without opening Settings > OpenFOAM (S-07)
    Then the meshing log should report OpenFOAM version "v2406" in its header
    And Settings > OpenFOAM (S-07) should show "OpenFOAM v2406" in "Ubuntu" as the chosen installation
    And a run of 'run-script sweep.toml --headless' should report OpenFOAM version "v2406" in the case's meshing log header

Scenario: [TOR-04-YAONFMQ] The Settings > OpenFOAM screen shall find an OpenFOAM installation added after it was opened when the user activates "Refresh"
    Given Settings > OpenFOAM (S-07) is open and lists only OpenFOAM v2406 in "Ubuntu"
    When OpenFOAM 11 is installed at "/opt/openfoam11" in "Ubuntu" and the user activates "Refresh"
    Then the screen should list "OpenFOAM 11" at "/opt/openfoam11" under "Ubuntu"

Scenario: [TOR-04-Vu65wfm] The Settings > OpenFOAM screen shall add an OpenFOAM installation from a non-standard location chosen with "Browse…" in the native folder dialog, reading the WSL2 distribution and the Linux path from the dialog's \\wsl.localhost path
    Given the WSL2 distribution "Ubuntu" has an OpenFOAM 11 installation at "/home/cfd/OpenFOAM/OpenFOAM-11", outside the standard install locations
    When the user activates "Browse…" on Settings > OpenFOAM (S-07) and chooses the folder "\\wsl.localhost\Ubuntu\home\cfd\OpenFOAM\OpenFOAM-11" in the native folder dialog
    Then the screen should list "OpenFOAM 11" at "/home/cfd/OpenFOAM/OpenFOAM-11" under "Ubuntu"

Scenario: [TOR-04-N2PnXRl] The Settings > OpenFOAM screen shall refuse a folder chosen with "Browse…" that has no etc/bashrc, naming the problem and the fix
    Given Settings > OpenFOAM (S-07) is open
    When the user chooses the folder "\\wsl.localhost\Ubuntu\home\cfd\notes" with "Browse…", which has no "etc/bashrc"
    Then nothing should be added
    And the screen should show "That folder is not an OpenFOAM installation: it has no etc/bashrc. Choose the folder that contains etc/bashrc."

Scenario: [TOR-04-ADOwizv] The Settings > OpenFOAM screen shall refuse a folder chosen with "Browse…" that is not inside a WSL2 distribution, naming the problem and the fix
    Given Settings > OpenFOAM (S-07) is open
    When the user chooses the Windows folder "C:\OpenFOAM" with "Browse…"
    Then nothing should be added
    And the screen should show "That folder is not inside a WSL2 distribution. Choose a folder under \\wsl.localhost\<distribution>\."

Scenario: [TOR-04-jhW5K1V] The application shall pass an OpenFOAM installation path to the WSL2 shell exactly as written, so that shell characters in it are never run as commands
    Given the WSL2 distribution "Ubuntu" has a folder "/tmp/sf-inj/OF$(id>/tmp/orion-injected)/OpenFOAM-11" containing an "etc/bashrc", added with "Browse…" and chosen in Settings > OpenFOAM (S-07)
    And the file "/tmp/orion-injected" has been deleted from "Ubuntu" before the test
    When the user starts meshing a validated case
    Then the file "/tmp/orion-injected" should not exist in "Ubuntu", whether or not meshing succeeds
    And the file "/tmp/orion-injected" is deleted from "Ubuntu" after the test

Scenario: [TOR-04-tELvvgt] The application shall open the Settings > OpenFOAM screen from the File > Settings… menu item, which shows no accelerator
    Given the application is open on any workflow tab
    When the user chooses File > Settings…
    Then Settings > OpenFOAM (S-07) should open
    And the File > Settings… menu item should show no accelerator, as Windows has no standard accelerator for Settings

Scenario: [TOR-04-WPrADCJ] The application shall open the Settings > OpenFOAM screen from the "Open Settings" action of every error that names Settings > OpenFOAM
    Given an error banner that names "Settings > OpenFOAM" is shown
    When the user activates its "Open Settings" action
    Then Settings > OpenFOAM (S-07) should open

Scenario: [TOR-04-WjjeUwT] The Settings > OpenFOAM screen shall save the chosen WSL2 distribution and OpenFOAM installation, and the application shall keep using it after a restart
    Given Settings > OpenFOAM (S-07) lists OpenFOAM v2406 and OpenFOAM 11 in "Ubuntu", with OpenFOAM v2406 chosen
    When the user chooses OpenFOAM 11 and saves
    And the user closes and relaunches the application
    Then Settings > OpenFOAM (S-07) should show OpenFOAM 11 in "Ubuntu" as the chosen installation

Scenario: [TOR-04-YpbpMsh] The application shall mesh and run the solver with the OpenFOAM installation chosen in Settings > OpenFOAM, for interactive runs and convergence-study runs alike
    Given OpenFOAM 11 at "/opt/openfoam11" in "Ubuntu" is chosen in Settings > OpenFOAM (S-07)
    When the user meshes a validated case and runs it from Run & Monitoring (S-04)
    Then the meshing log and the solver log should each report OpenFOAM version "11" in their header
    When the user chooses OpenFOAM v2406 instead and runs a mesh-convergence study
    Then every study mesh's log and every study run's log should report OpenFOAM version "v2406" in their header

Scenario: [TOR-04-MVwrYN1] The tool shall run a headless script with the OpenFOAM installation chosen in Settings > OpenFOAM when no --openfoam option is given
    Given OpenFOAM 11 at "/opt/openfoam11" in "Ubuntu" is chosen in Settings > OpenFOAM (S-07)
    And a sweep script "sweep.toml" naming one base case
    When the Tool is Run with 'run-script sweep.toml --headless'
    Then the case's meshing log and solver log should report OpenFOAM version "11" in their header

Scenario: [TOR-04-b7idm8a] The tool shall run a headless script with the OpenFOAM installation named by the --openfoam option instead of the one chosen in Settings > OpenFOAM
    Given OpenFOAM 11 and OpenFOAM v2406 are installed in "Ubuntu", with OpenFOAM 11 chosen in Settings > OpenFOAM (S-07)
    And a sweep script "sweep.toml" naming one base case
    When the Tool is Run with 'run-script sweep.toml --headless --openfoam Ubuntu:v2406'
    Then the case's meshing log and solver log should report OpenFOAM version "v2406" in their header

Scenario: [TOR-04-xubz6h0] The tool shall exit with code 2 and start nothing when the --openfoam option names an installation that does not exist
    Given OpenFOAM v2406 and OpenFOAM 11 are the only installations in "Ubuntu"
    And a sweep script "sweep.toml" naming one base case
    When the Tool is Run with 'run-script sweep.toml --headless --openfoam Ubuntu:12'
    Then no mesher or solver should start
    And the exit code should be 2
    And standard error should contain "Error: OpenFOAM installation 'Ubuntu:12' was not found. Use one of: Ubuntu:v2406, Ubuntu:11."

Scenario: [TOR-04-LbVVre3] The tool shall exit with code 1 and start nothing when several OpenFOAM installations are found, none is chosen, and no --openfoam option is given
    Given OpenFOAM v2406 and OpenFOAM 11 are installed in "Ubuntu" and neither is chosen in Settings > OpenFOAM (S-07)
    And a sweep script "sweep.toml" naming one base case
    When the Tool is Run with 'run-script sweep.toml --headless'
    Then no mesher or solver should start
    And the exit code should be 1
    And standard error should contain "Error: no OpenFOAM installation is chosen. Pass --openfoam <distribution>:<version>, or choose one in Settings > OpenFOAM."

Scenario: [TOR-04-8860YfY] The tool shall exit with code 1 and start nothing when no OpenFOAM installation is found in any WSL2 distribution
    Given no OpenFOAM installation exists in any WSL2 distribution
    And a sweep script "sweep.toml" naming one base case
    When the Tool is Run with 'run-script sweep.toml --headless'
    Then no mesher or solver should start
    And the exit code should be 1
    And standard error should contain "Error: no OpenFOAM installation was found in any WSL2 distribution. Install OpenFOAM v2406 or OpenFOAM 11 in WSL2, then run again."

Scenario: [TOR-04-uNb7Htu] The tool shall exit with code 1 and start nothing when the OpenFOAM installation chosen in Settings > OpenFOAM no longer exists
    Given OpenFOAM 11 at "/opt/openfoam11" in "Ubuntu" was chosen in Settings > OpenFOAM (S-07) and has since been removed from "Ubuntu"
    And a sweep script "sweep.toml" naming one base case
    When the Tool is Run with 'run-script sweep.toml --headless'
    Then no mesher or solver should start
    And the exit code should be 1
    And standard error should contain "Error: the chosen OpenFOAM installation 'Ubuntu:11' at /opt/openfoam11 no longer exists. Choose another in Settings > OpenFOAM, or pass --openfoam <distribution>:<version>."

Scenario: [TOR-04-FYjFDY2] The application shall run a case to completion on OpenFOAM v2406 and on OpenFOAM 11 from the same case definition, matching that case run by hand with each version's own solver
    Given a validated case set up once in the Case Setup Wizard (S-03)
    When the user meshes and runs it with OpenFOAM v2406 chosen in Settings > OpenFOAM (S-07), and again with OpenFOAM 11 chosen
    Then each run's solver should exit with status 0 and its log should end with "End"
    And the OpenFOAM v2406 run's log should name the solver "simpleFoam"
    And the OpenFOAM 11 run's log should name "foamRun" and the solver module "incompressibleFluid"
    And each run's p and U fields should differ from those of the same case run by hand with that version's own solver at the same iteration — "simpleFoam" for OpenFOAM v2406, "foamRun -solver incompressibleFluid" for OpenFOAM 11 — by at most 1e-6 in relative L2 norm

Scenario: [TOR-04-AIcOrC3] The Settings > OpenFOAM screen shall show what is missing and what to do next when no WSL2 distribution is installed
    Given no WSL2 distribution is installed
    When the user opens Settings > OpenFOAM (S-07)
    Then the screen should show "No WSL2 distribution was found. Install a WSL2 distribution such as Ubuntu and OpenFOAM in it, then choose Refresh."
    And the screen should show a "Refresh" button

Scenario: [TOR-04-egM57yq] The Settings > OpenFOAM screen shall show what is missing and what to do next when a WSL2 distribution has no OpenFOAM installation
    Given no OpenFOAM installation exists in the WSL2 distribution "Ubuntu"
    When the user opens Settings > OpenFOAM (S-07)
    Then the screen should show "No OpenFOAM installation was found in WSL2 distribution 'Ubuntu'. Install OpenFOAM v2406 or OpenFOAM 11 in it, then choose Refresh."
    And the screen should show a "Refresh" button

Scenario: [TOR-04-b66ezBU] The application shall not start meshing while several OpenFOAM installations are found and none is chosen, and shall say how to choose one
    Given OpenFOAM v2406 and OpenFOAM 11 are installed in "Ubuntu" and neither is chosen in Settings > OpenFOAM (S-07)
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then no mesher should start
    And the screen should show "No OpenFOAM installation is chosen. Open Settings > OpenFOAM to choose one." with an "Open Settings" action

Scenario: [TOR-04-oIYjuop] The application shall not start meshing while no OpenFOAM installation is found, and shall say how to add one
    Given no OpenFOAM installation exists in any WSL2 distribution
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then no mesher should start
    And the screen should show "No OpenFOAM installation was found in WSL2. Open Settings > OpenFOAM to add one." with an "Open Settings" action

Scenario: [TOR-04-Dlcn7iN] The application shall not start a solver run while several OpenFOAM installations are found and none is chosen, and shall say how to choose one
    Given OpenFOAM v2406 and OpenFOAM 11 are installed in "Ubuntu" and neither is chosen in Settings > OpenFOAM (S-07)
    When the user clicks "Run" on Run & Monitoring (S-04)
    Then no solver should start
    And the screen should show "No OpenFOAM installation is chosen. Open Settings > OpenFOAM to choose one." with an "Open Settings" action

Scenario: [TOR-04-RwbAli4] The application shall not start a solver run while no OpenFOAM installation is found, and shall say how to add one
    Given no OpenFOAM installation exists in any WSL2 distribution
    When the user clicks "Run" on Run & Monitoring (S-04)
    Then no solver should start
    And the screen should show "No OpenFOAM installation was found in WSL2. Open Settings > OpenFOAM to add one." with an "Open Settings" action

Scenario: [TOR-04-wjEjkTu] The Settings > OpenFOAM screen shall name a chosen OpenFOAM installation that no longer exists as missing, and shall not switch the choice to another installation by itself
    Given OpenFOAM 11 at "/opt/openfoam11" in "Ubuntu" was chosen in Settings > OpenFOAM (S-07) and has since been removed, while OpenFOAM v2406 is still installed in "Ubuntu"
    When the application starts, or the user activates "Refresh" on Settings > OpenFOAM (S-07)
    Then Settings > OpenFOAM (S-07) should show "The chosen OpenFOAM installation 'Ubuntu:11' at /opt/openfoam11 is missing. Choose another installation."
    And "OpenFOAM v2406" should not be shown as the chosen installation

Scenario: [TOR-04-GAvLFt0] The application shall start neither meshing nor a solver run while the chosen OpenFOAM installation no longer exists, and shall say how to choose another
    Given OpenFOAM 11 at "/opt/openfoam11" in "Ubuntu" was chosen in Settings > OpenFOAM (S-07) and has since been removed, while OpenFOAM v2406 is still installed in "Ubuntu"
    When the user clicks "Mesh" on the Mesh Workspace (S-02), or "Run" on Run & Monitoring (S-04)
    Then no mesher or solver should start
    And the screen should show "The chosen OpenFOAM installation 'Ubuntu:11' is missing. Open Settings > OpenFOAM to choose another." with an "Open Settings" action

# --------------------------------------------------------------------------------------------------
# Headless pitzDaily on Both OpenFOAM Lines
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-04-3mOGcaL] The tool shall run the pitzDaily tutorial headless to completion on OpenFOAM v2406 and on OpenFOAM 11, each chosen with --openfoam, matching that tutorial run by hand with that version's own solver
    Given a base case folder "pitzDaily" holding a copy of that version's own pitzDaily tutorial — "incompressible/simpleFoam/pitzDaily" for OpenFOAM v2406, "incompressibleFluid/pitzDailySteady" for OpenFOAM 11 — meshed by hand before the run with that version's own "blockMesh" ("blockMesh" for OpenFOAM v2406, "blockMesh -dict $FOAM_TUTORIALS/resources/blockMesh/pitzDaily" for OpenFOAM 11), so the run itself meshes nothing
    And a sweep script "sweep.toml" beside it reading project = "project/PitzDaily.orion.json", base_case = "pitzDaily", concurrency = 1, and exactly one [[combinations]] row that sets no parameter, so the case variant is the tutorial unchanged
    When the Tool is Run with 'run-script sweep.toml --headless --openfoam Ubuntu:v2406' on the OpenFOAM v2406 tutorial, and again with 'run-script sweep.toml --headless --openfoam Ubuntu:11' on the OpenFOAM 11 tutorial
    Then each run should exit with code 0 and print "case-0001: completed" on standard output
    And each case's solver log should end with "End"
    And each run's p and U fields should differ from those of the same tutorial run by hand with that version's own solver at the same iteration — "simpleFoam" for OpenFOAM v2406, "foamRun -solver incompressibleFluid" for OpenFOAM 11 — by at most 1e-6 in relative L2 norm
