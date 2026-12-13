Feature: 7.0 Numerical Trust: Mesh Convergence and Credibility
    As a CFD engineer and a team lead reviewing a result
    I want every result accompanied by an explicit mesh-convergence estimate and a credibility record
    So that a number is never trusted on faith, and a reviewer sees exactly what was and was not checked


# --------------------------------------------------------------------------------------------------
# Mesh Convergence / GCI Study
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-07-NFsnsuB] The History & Trust screen shall generate two additional meshes at a chosen refinement ratio and queue all three runs for a convergence study
    Given a case and a chosen refinement ratio of √2
    When the user clicks "New Convergence Study…" and confirms the ratio
    Then two additional meshes should be generated at that ratio
    And all three runs (original plus two) should be queued

Scenario: [TOR-07-m4G4lEn] The History & Trust screen shall compute a Grid Convergence Index using Richardson extrapolation for the chosen output quantities once all three runs complete
    Given three completed runs at three mesh refinements in a 2:1 ratio sequence
    When the convergence study completes
    Then a GCI value should be displayed for each chosen output quantity

Scenario: [TOR-07-oj6yD5f] The History & Trust screen shall show a Pass/Fail verdict against a stated tolerance, plus an asymptotic-range check
    Given a completed convergence study and a stated GCI tolerance of 3%
    When the study results are displayed
    Then a Pass or Fail verdict should be shown against that 3% tolerance
    And the asymptotic-range check result should be shown alongside it

Scenario: [TOR-07-96GojK7] The History & Trust screen shall list all four credibility-record items and mark any missing one as Not Done
    Given a run with mesh convergence and iterative convergence complete, but no validation basis recorded
    When the user opens the Credibility Record for that run
    Then it should list mesh convergence, iterative convergence, code verification basis, and validation basis
    And "validation basis" should be marked "Not Done"

Scenario: [TOR-07-6iiNBJ9] The History & Trust screen shall attach the credibility record to the exported report when the user clicks Attach to Report
    Given a credibility record for a converged run
    When the user clicks "Attach to Report"
    Then the Report Preview on Post-Processing (S-05) should include that credibility record

Scenario: [TOR-07-vX3k9qZ] The credibility record shall name the basis and tolerance for every validation-library reference it cites
    Given a credibility record whose code-verification basis cites a library reference case
    When the credibility record is displayed
    Then the cited reference case should show its data source and its stated tolerance
