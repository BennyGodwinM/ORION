Feature: 5.0 Post-Processing
    As a CFD engineer
    I want to inspect a finished run's fields and export a short report
    So that I can read off the numbers I need without leaving the application or hand-parsing solver output


# --------------------------------------------------------------------------------------------------
# Field Reading and Export
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-05-jOrfkkV] Post-Processing shall open and read the results of a run the application did not start
    Given a completed OpenFOAM case run from a plain WSL terminal, not through the application
    When the user opens that case's project in Post-Processing (S-05)
    Then the final time directory's fields should be readable and displayed

Scenario: [TOR-05-z7SkUGs] Post-Processing shall add a cut plane and report the field value at a user-picked point
    Given a converged run open in Post-Processing (S-05)
    When the user clicks "Add Cut Plane" then clicks a point on it in the 3D viewport
    Then the point readout should display the field value at that exact point

Scenario: [TOR-05-7Bqk6Wh] Post-Processing shall export a report containing the case values and metadata
    Given a converged run with at least one cut plane
    When the user clicks "Export Report…"
    Then a report file should be produced containing the case name, mesh cell count, and the displayed field values

Scenario: [TOR-05-QgkX7gX] Post-Processing shall render an empty state linking back to Run & Monitoring before any converged run exists
    Given no run has converged yet
    When the user opens Post-Processing (S-05)
    Then it should display "No converged run to inspect yet."
    And a link to Run & Monitoring (S-04) should be visible

Scenario: [TOR-05-NdYX1ws] Post-Processing shall show a named error and a retry control when the result time directory is incomplete
    Given a run whose final time directory is still being written
    When the user opens Post-Processing (S-05) for that run
    Then it should display "Could not read the result fields: the time directory is incomplete. Wait for the run to finish writing, then retry."
    And a "Retry" button should be visible


# --------------------------------------------------------------------------------------------------
# Derived Quantities and Force Breakdown
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-05-qfryvEN] Post-Processing shall compute total pressure, vorticity, Q-criterion, wall shear stress, and y-plus as fields the user can display
    Given a converged 10-cell reference case with a known analytic velocity and pressure field, open in Post-Processing (S-05)
    When the user opens the field selector
    Then "Total pressure", "Vorticity", "Q-criterion", "Wall shear stress", and "y+" should be listed
    And each of those fields, when displayed, should equal the analytic value in every cell (or wall face) within 0.1 percent

Scenario: [TOR-05-vVxfHwY] Post-Processing shall report force and moment totals for each named patch and for the whole model, split into pressure and viscous parts, for a run solved with force and moment monitoring on
    Given a converged run with the wall patches "wing" and "fuselage", solved with force and moment monitoring switched on in Case Setup, open in Post-Processing (S-05)
    When the user opens the Force Breakdown table
    Then the table should list "wing", "fuselage", and "Total", each with pressure, viscous, and total force components and moments about the moment centre set in Case Setup
    And each value should equal the matching value in the case's forces output within 0.01 percent


# --------------------------------------------------------------------------------------------------
# Moments and Coefficients About the User's Moment Centre and Axes
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-05-V23A6L9] Post-Processing shall report each patch's moments about the moment centre set in Case Setup, as OpenFOAM's forces output computes them about that centre, equal to the moments about the origin transferred by M' = M - r x F
    Given two converged runs of the same metre-project case on the same mesh with the Wall patch "wing" and force and moment monitoring on, identical except that the Case Setup moment centre is (0, 0, 0) m in the first and (0.25, 0, 0.05) m in the second
    When the user opens the Force Breakdown table on Post-Processing (S-05) for each run
    Then the second run's table should name its moment centre as (0.25, 0, 0.05) m
    And both runs' forces and forceCoeffs output files should carry at least 12 significant digits per value
    And for "wing" and for "Total", the second run's force vector F2 should satisfy |F2 - F1| <= 1e-9 x |F1|, where F1 is the first run's
    And for "wing" and for "Total", the second run's moment vector M2 should satisfy |M2 - (M1 - r x F1)| <= 1e-9 x (|M1| + |r| x |F1|), with r = (0.25, 0, 0.05) m and M1 the first run's moment about the origin
    And the second run's last pitching-moment coefficient in its forceCoeffs output should differ from (M2 . p) / (0.5 rhoInf magUInf^2 Aref lRef) by at most 1e-9 x (|M1| + |r| x |F1|) / (0.5 rhoInf magUInf^2 Aref lRef), where p is the Case Setup pitch axis (lift x drag)

Scenario: [TOR-05-iCIHWPF] Post-Processing shall report each patch's drag, lift, and pitching moment along the drag direction, lift direction, and pitch axis set in Case Setup
    Given a converged metre-project run with the Wall patch "wing" whose Case Setup drag direction is (1, 0, 0) and lift direction (0, 0, 1), so its pitch axis is lift x drag = (0, 1, 0)
    When the user opens the Force Breakdown table on Post-Processing (S-05)
    Then the "wing" and "Total" rows should each show a Drag, a Lift, and a Pitching moment column
    And each row's Drag should equal F . (1, 0, 0) and its Lift F . (0, 0, 1) to within 1e-9 x |F|, where F is that row's total force vector
    And each row's Pitching moment should equal M . (0, 1, 0) to within 1e-9 x |M|, where M is that row's total moment vector about the moment centre

Scenario: [TOR-05-38fDxPS] Post-Processing shall show an explicit empty state in the Force Breakdown table for a run solved with force and moment monitoring off, naming how to get forces
    Given a converged run with the wall patch "wing", solved with force and moment monitoring switched off in Case Setup, open in Post-Processing (S-05)
    When the user opens the Force Breakdown table
    Then the table area should show "Force and moment monitoring was off for this run. Turn it on in Case Setup and solve again."
    And no force or moment value, and no "Total" row, should be shown

Scenario: [TOR-05-OmeMQqU] Post-Processing shall give an incompressible run's Force Breakdown forces in N and moments in N·m whatever freestream density Case Setup set, including exactly 1 kg/m^3
    Given two converged steady incompressible (simpleFoam) runs of the same case with the wall patch "wing" and force and moment monitoring on, identical except that the Case Setup freestream density is 1.225 kg/m^3 in the first and exactly 1 kg/m^3 in the second
    When the user opens the Force Breakdown table on Post-Processing (S-05) for each run
    Then both tables should label forces in N and moments in N·m, with no "per unit density" label
    And both runs' forces output files should carry at least 12 significant digits per value
    And the first run's "wing" force vector F1 should satisfy |F1 - 1.225 x F2| <= 1e-9 x |F1|, where F2 is the second run's
    And the first run's "wing" moment vector M1 should satisfy |M1 - 1.225 x M2| <= 1e-9 x |M1|, where M2 is the second run's
