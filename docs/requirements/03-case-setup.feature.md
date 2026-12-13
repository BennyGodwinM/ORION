Feature: 3.0 Case Setup Wizard
    As a CFD engineer
    I want to configure the solver family, boundary conditions, and numerics through a validated wizard
    So that I never write or hand-edit an OpenFOAM dictionary, and never discover a setup mistake only after the solver has started


# --------------------------------------------------------------------------------------------------
# Wizard Flow and Validation
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-03-gpGbgWg] The Case Setup Wizard shall show an empty state offering a solver-family selector until one is chosen
    Given the Case Setup Wizard (S-03) has no solver family chosen
    When the user opens the wizard
    Then it should display "Choose a solver family to begin."
    And a solver-family selector should be visible

Scenario: [TOR-03-tJKl1WO] The Case Setup Wizard shall identify a required field left empty, naming the problem and the unit, and move focus to it
    Given the wizard is on the boundary-conditions step
    When the user leaves "Inlet velocity" empty and clicks "Next"
    Then the field should show "Inlet velocity is required. Enter a value in m/s."
    And focus should move to the Inlet velocity field

Scenario: [TOR-03-IKDRVS2] The Case Setup Wizard shall accept a default turbulence model and numerical schemes when the user does not override them
    Given the user has set only the inlet velocity and turbulence intensity
    When the user clicks "Solve" without changing the scheme defaults
    Then the written case should use the wizard's declared default schemes and turbulence model

Scenario: [TOR-03-sQ3UyPe] The Case Setup Wizard shall keep "Solve" disabled until every required field across every wizard step passes validation
    Given the wizard has one invalid field on an earlier step
    When the user navigates to the final step
    Then the "Solve" button should remain disabled
    And it should become enabled only once every required field validates


# --------------------------------------------------------------------------------------------------
# No Manual File Edits
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-03-2PuprqL] The Case Setup Wizard shall write a complete, valid OpenFOAM case from the wizard's entered values with no manual dictionary edit required
    Given a mesh that has passed the quality gate
    When the user completes the wizard for a steady incompressible RANS case and clicks "Solve"
    Then the generated case directory should contain valid controlDict, fvSchemes, fvSolution, and boundary-condition files
    And none of those files should require manual editing before the solver can run

Scenario: [TOR-03-uvQrkP0] The Case Setup Wizard shall block saving a case whose boundary-condition fields are incomplete, naming the missing patch and field
    Given a case with one boundary patch missing a required field
    When the user attempts to proceed past the boundary-conditions step
    Then the wizard should display the missing patch name and field name
    And no case file should be written until it is resolved


# --------------------------------------------------------------------------------------------------
# Force and Moment References
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-03-U7VCOFp] The Case Setup Wizard shall keep force and moment monitoring off until the user switches it on, and with it off shall require none of its inputs and write no forces or forceCoeffs function object
    Given a case whose mesh has the Wall patch "wing"
    When the user opens the Boundary Conditions step of the Case Setup Wizard (S-03)
    Then the "Monitor forces and moments" checkbox should be unchecked and none of its input fields should be shown
    When the user sets only the inlet velocity and turbulence intensity, accepts the default schemes, and reaches the Review step
    Then the Review step should state "Force and moment monitoring: off"
    And the "Solve" button should be enabled
    When the user clicks "Solve"
    Then the written system/controlDict should contain no forces function object and no forceCoeffs function object

Scenario: [TOR-03-N4s1gMg] The Case Setup Wizard shall, with force and moment monitoring switched on, require a moment centre, a freestream density, a reference length, a reference area, and drag and lift directions, show every one of them empty with no prefilled value, and name a missing value and its unit
    Given a millimetre project whose mesh has the Wall patch "wing", on the Boundary Conditions step of the Case Setup Wizard (S-03)
    When the user checks "Monitor forces and moments"
    Then the "Moment centre" X, Y, and Z, "Freestream density", "Reference length", "Reference area", "Drag direction", and "Lift direction" fields should be shown, every one of them empty
    When the user fills every one of them except "Moment centre" Z and clicks "Next"
    Then the field should show "Moment centre Z is required. Enter a value in mm."
    And focus should move to the Moment centre Z field
    And the "Solve" button should stay disabled while the error stands

Scenario: [TOR-03-Wd0rSt2] The Case Setup Wizard shall refuse a freestream density that is not greater than zero, naming the problem and the unit
    Given force and moment monitoring is switched on in the Case Setup Wizard (S-03) and every one of its other inputs is valid
    When the user sets "Freestream density" to 0 and clicks "Next"
    Then the field should show "Freestream density must be greater than 0. Enter a value in kg/m^3."
    And focus should move to the Freestream density field
    And the "Solve" button should stay disabled while the error stands

Scenario: [TOR-03-vR41Xtr] The Case Setup Wizard shall write the moment centre the user enters, in the project's length unit, into every forces and forceCoeffs function object as the centre of rotation in metres
    Given a millimetre project whose mesh has the Wall patch "wing", with force and moment monitoring switched on in the Case Setup Wizard (S-03)
    When the user enters a moment centre of X 250, Y 0, Z 50 and completes the wizard with "Solve"
    Then the Review step should have shown the moment centre as (250, 0, 50) mm
    And in the written system/controlDict, the "wing" forces function object and the forceCoeffs function object should each have the centre of rotation CofR (0.25 0 0.05)

Scenario: [TOR-03-M4puXO2] The Case Setup Wizard shall write the reference length and reference area the user enters, in the project's length unit and its square, into the forceCoeffs function object as lRef in metres and Aref in square metres, with magUInf equal to the inlet speed
    Given a millimetre project whose mesh has the Wall patch "wing", with an inlet velocity of 20 m/s and force and moment monitoring switched on in the Case Setup Wizard (S-03)
    When the user enters a reference length of 1000 and a reference area of 200000 and completes the wizard with "Solve"
    Then the Review step should have shown reference length 1000 mm, reference area 200000 mm^2, and freestream speed 20 m/s (the inlet speed)
    And the written forceCoeffs function object should have lRef 1, Aref 0.2, and magUInf 20

Scenario: [TOR-03-CalFuzr] The Case Setup Wizard shall, for an incompressible solver, write the freestream density the user enters into every forces and forceCoeffs function object as rhoInf with rho rhoInf, so that the kinematic pressure is scaled to newtons
    Given a steady incompressible (simpleFoam) case whose mesh has the Wall patch "wing", with force and moment monitoring switched on in the Case Setup Wizard (S-03)
    When the user enters a freestream density of 1.225 and completes the wizard with "Solve"
    Then the Review step should have shown the freestream density as 1.225 kg/m^3
    And in the written system/controlDict, the "wing" forces function object and the forceCoeffs function object should each have "rho rhoInf;" and "rhoInf 1.225;"

Scenario: [TOR-03-PgMEjaV] The Case Setup Wizard shall write the drag and lift directions the user enters into the forceCoeffs function object as unit vectors, with the pitch axis derived as lift x drag, so that OpenFOAM v2406 and OpenFOAM 11 report the same pitching moment
    Given a case whose mesh has the Wall patch "wing", with force and moment monitoring switched on in the Case Setup Wizard (S-03)
    When the user enters a drag direction of (2, 0, 0) and a lift direction of (0, 0, 1) and completes the wizard with "Solve"
    Then the Review step should have shown drag direction (1, 0, 0), lift direction (0, 0, 1), and pitch axis (0, 1, 0) as lift x drag
    And the written forceCoeffs function object should have dragDir (1 0 0), liftDir (0 0 1), and pitchAxis (0 1 0)
    And after one run on OpenFOAM v2406 and one on OpenFOAM 11, the coefficient output header of each should report pitch axis (0 1 0)

Scenario: [TOR-03-hwXMIep] The Case Setup Wizard shall refuse a drag or lift direction whose length is below 1e-9, naming the problem and the fix
    Given force and moment monitoring is switched on in the Case Setup Wizard (S-03) with a drag direction of (1, 0, 0)
    When the user enters a lift direction of (0, 0, 0) and clicks "Next"
    Then the field should show "Lift direction cannot be zero. Enter a direction at 90 degrees to the drag direction."
    And focus should move to the Lift direction field
    When the user enters a lift direction of (0, 0, 0.00000001) and clicks "Next"
    Then the wizard should accept the direction and move to the Numerics step
    When the user goes back, enters a drag direction of (0, 0, 0), and clicks "Next"
    Then the field should show "Drag direction cannot be zero. Enter the direction of the freestream flow."
    And focus should move to the Drag direction field
    When the user enters a drag direction of (0.00000001, 0, 0) and clicks "Next"
    Then the wizard should accept the direction and move to the Numerics step

Scenario: [TOR-03-96e74mF] The Case Setup Wizard shall refuse a lift direction whose unit vector has a dot product with the drag direction's unit vector greater than 1e-6 in magnitude, naming the problem and the fix
    Given force and moment monitoring is switched on in the Case Setup Wizard (S-03) with a drag direction of (1, 0, 0)
    When the user enters a lift direction of (0.5, 0, 1) and clicks "Next"
    Then the field should show "Lift direction must be perpendicular to the drag direction. Enter a direction at 90 degrees to it."
    And focus should move to the Lift direction field
    When the user enters a lift direction of (0.0000005, 0, 1) and clicks "Next"
    Then the wizard should accept the direction and move to the Numerics step
