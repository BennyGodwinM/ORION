Feature: 2.0 Meshing and the Quality Gate
    As a CFD engineer
    I want to generate a mesh and have it automatically checked for quality before I can solve
    So that I never discover a bad mesh only after wasting hours on a solve that was doomed from the start


# --------------------------------------------------------------------------------------------------
# Mesh Generation
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-02-yyvFKQN] The Mesh Workspace shall generate a mesh by running blockMesh then snappyHexMesh, with a live progress indicator
    Given a geometry with named patches and a defined domain
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then a progress indicator should be visible while blockMesh and snappyHexMesh run in sequence
    And on completion the Mesh Check table should be populated

Scenario: [TOR-02-eWkXWt8] The Mesh Workspace shall offer a cancel control once mesh generation exceeds 10 seconds
    Given a mesh generation run in progress for longer than 10 seconds
    When the user looks at the Mesh Workspace (S-02)
    Then a "Cancel" control should be visible
    And clicking it should stop the mesh generation within 3 seconds

Scenario: [TOR-02-8ZWRzWX] The Mesh Workspace shall report the failing stage when mesh generation fails, with a link to the log
    Given a geometry that causes snappyHexMesh to exit with an error
    When the user clicks "Mesh"
    Then the Mesh Workspace (S-02) should show "Mesh generation failed: snappyHexMesh exited with an error. See the log for the failing stage."
    And a "View log" button should open the log at the failing stage


# --------------------------------------------------------------------------------------------------
# Mesh Quality Gate
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-02-O3QQncJ] The Mesh Workspace shall show pass/fail per quality check with the exact measured value and limit
    Given a mesh with known non-orthogonality, skewness, and aspect-ratio values
    When the mesh check completes
    Then the Mesh Check table should list each check with its measured value and limit
    And a check whose value exceeds its limit should be marked failed

Scenario: [TOR-02-Yo3vqyT] The Mesh Workspace shall highlight exactly the cells that failed a selected check when the user clicks it
    Given a mesh with 3 failed checks
    When the user clicks the "Skewness" failed-check row
    Then the 3D viewport should highlight exactly the cells that failed the skewness check, and no others

Scenario: [TOR-02-tJ0k0k0] The Mesh Workspace shall offer a documented suggested fix for a known failure pattern
    Given a mesh failing non-orthogonality near a sharp feature, matching a documented failure pattern
    When the mesh check completes
    Then a "Suggested Fix" card should name the documented remedy
    And an "Apply and Re-mesh" button should apply it and trigger a new mesh run

Scenario: [TOR-02-hE7TqDN] The Mesh Workspace shall keep the Case Setup workflow-bar tab disabled until the mesh passes every check or an override is recorded
    Given a mesh with 1 failed check and no override recorded
    When the user looks at the workflow bar
    Then the "Case Setup" tab should be disabled
    And it should become enabled only once the mesh check passes or an override is recorded

Scenario: [TOR-02-JUj2d4X] The Mesh Workspace shall require a one-line justification to override a failed quality gate whose failed checks do not include the "Named patches" check, and record the override in the change history
    Given a mesh with 1 failed check, which is not the "Named patches" check
    When the user clicks "Override…" and types a justification, then clicks "Override and Solve"
    Then the Case Setup tab should become enabled
    And the change history should contain a new entry recording the override and its justification
    Given a mesh whose failed checks include the "Named patches" check
    When the user looks at the Mesh Workspace (S-02)
    Then the "Override…" button should not be available
    And the "Case Setup" tab on the workflow bar should stay disabled


# --------------------------------------------------------------------------------------------------
# Pre-Mesh Checks and Boundary Layers
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-02-LHT4CV6] The Mesh Workspace shall block mesh generation when the material point lies inside the geometry or outside the domain, naming the problem and the fix
    Given a closed geometry and a domain box whose material point lies inside the geometry
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then the Mesh Workspace (S-02) should show "Cannot mesh: the material point is inside the geometry, so the wrong region would be meshed. Move the material point into the fluid region on the Geometry Workspace (S-01)."
    And no blockMesh or snappyHexMesh process should start
    Given a domain box whose material point lies outside the domain box
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then the Mesh Workspace (S-02) should show "Cannot mesh: the material point is outside the domain. Move the material point inside the domain box on the Geometry Workspace (S-01)."
    And no blockMesh or snappyHexMesh process should start

Scenario: [TOR-02-Ioz8qju] The Mesh Workspace shall calculate the first boundary-layer thickness for a target y-plus from the freestream speed, the reference length, and the fluid properties
    Given the y-plus calculator on the Mesh Workspace (S-02) with a freestream speed of 50 m/s, a reference length of 1 m, a density of 1.225 kg/m^3, a kinematic viscosity of 1.5e-5 m^2/s, and a target y-plus of 1
    When the user clicks "Calculate"
    Then the first-layer thickness field should show a value within 1 percent of 7.69e-6 m
    And the calculator should state that it uses the flat-plate skin-friction estimate Cf = 0.026 Re^(-1/7)

Scenario: [TOR-02-u3UOhXx] The Mesh Workspace shall report, for each wall patch, the achieved boundary-layer thickness as a percentage of the requested thickness, equal to the snappyHexMesh layer report
    Given a mesh generated with layer addition enabled on the wall patches "wing" and "fuselage"
    When mesh generation completes
    Then the Mesh Workspace (S-02) should show a Layer Coverage row for "wing" and for "fuselage" with the average number of layers and the achieved overall layer thickness as a percentage of the requested thickness
    And each value should equal the value for that patch in the snappyHexMesh layer-addition log


# --------------------------------------------------------------------------------------------------
# Parallel Meshing
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-02-beIdTso] The Mesh Workspace shall run snappyHexMesh in parallel on the project's core count and reconstruct the mesh before the quality check
    Given a geometry with named patches and a defined domain, and a project core count of 4
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then the case should be decomposed into 4 processor directories before snappyHexMesh starts
    And the snappyHexMesh log should report 4 processes
    And the reconstructed mesh should exist at the case root before the Mesh Check table is populated


# --------------------------------------------------------------------------------------------------
# Mesh Resolution: Base Cell Size and Surface Refinement
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-02-92ZLqEt] The Mesh Workspace shall build the background mesh from a global base cell size that the user sets, dividing each domain axis into the domain length divided by the base cell size rounded up, and show the achieved background cell size along each axis
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md)
    When the user enters 250 mm in the "Base cell size" field on the Mesh Workspace (S-02) and clicks "Mesh"
    Then the background mesh should have 124 cells along X, 81 along Y, and 81 along Z
    And the Mesh Workspace (S-02) should show an achieved background cell size of 250.0 mm along X, 248.1 mm along Y, and 249.4 mm along Z
    And no background-mesh cell edge should be longer than 250 mm

Scenario: [TOR-02-uCWaKpo] The Mesh Workspace shall fill the base cell size and each named patch's surface refinement levels with defaults derived from the geometry that resolve every named patch, shown as editable values before meshing and recorded in the change history when a mesh run uses them
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with no mesh setting changed by the user
    When the user opens the Mesh Workspace (S-02)
    Then the "Base cell size" field and the "Min level" and "Max level" fields for "wing" should show values, each labelled as derived from the geometry
    When the user clicks "Mesh" without changing any value
    Then the generated mesh should contain the patch "wing" with more than 0 faces
    And in the castellated mesh, before snapping, every cell that intersects the "wing" surface should have a refinement level in the snappyHexMesh cellLevel field that gives an edge length of at most 10 mm, one tenth of the patch's smallest bounding-box extent
    And the change history should contain an entry for the mesh run recording the base cell size and the "wing" levels used, each marked as a geometry-derived default

Scenario: [TOR-02-YcWdTQp] The Mesh Workspace shall reject an invalid base cell size or surface refinement level with an error next to the field that names the problem and the fix, and start no mesh process
    Given the Mesh Workspace (S-02) for the wing box reference case (docs/requirements/fixtures/wing-box.md)
    When the user enters 0 in the "Base cell size" field and clicks "Mesh"
    Then the text "Base cell size must be greater than 0. Enter a positive size." should be shown next to the "Base cell size" field
    And focus should move to the "Base cell size" field
    And no blockMesh or snappyHexMesh process should start
    When the user enters a "Min level" of 6 and a "Max level" of 4 for "wing" and clicks "Mesh"
    Then the text "Min level for 'wing' is above its Max level. Set a Min level of at most 4." should be shown next to the "Min level" field for "wing"
    And no blockMesh or snappyHexMesh process should start
    When the user enters a "Max level" of 11 for "wing" and clicks "Mesh"
    Then the text "Refinement level for 'wing' must be from 0 to 10. Enter a level from 0 to 10." should be shown next to the "Max level" field for "wing"
    And no blockMesh or snappyHexMesh process should start

Scenario: [TOR-02-lPT1Yub] The Mesh Workspace shall refine each named patch's surface cells to its set level, giving a castellated cell edge equal to the achieved base cell size divided by 2 to the power of the level within 1 percent
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with a base cell size of 250 mm, and a "Min level" and "Max level" of 5 for "wing"
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then in the castellated mesh, before snapping, every cell that intersects the "wing" surface should have level 5 in the cellLevel field written by snappyHexMesh -writeLevel
    And each of those cells should have an edge length within 1 percent of the achieved background cell size on that axis divided by 32 (7.8125 mm along X, 7.7546 mm along Y, 7.7932 mm along Z)


# --------------------------------------------------------------------------------------------------
# Refinement Zones
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-02-MJCfHfs] The Mesh Workspace shall refine the cells inside each refinement zone (box, sphere, cylinder, or closed surface) to the zone's own level, leaving cells outside the transition buffer at the base cell size
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md), with nCellsBetweenLevels 3, a base cell size of 250 mm, the "wing" levels at 0, and these refinement zones added with the "Add Zone" button on the Mesh Workspace (S-02):
      | Shape          | Definition                                                         | Level |
      | Box            | min (3000 -1000 -1000) mm, max (5000 1000 1000) mm                 | 2     |
      | Sphere         | centre (-3000 0 0) mm, radius 1000 mm                              | 3     |
      | Cylinder       | axis from (8000 0 0) mm to (10000 0 0) mm, radius 800 mm           | 2     |
      | Closed surface | a closed 2000 mm cube STL centred on (14000 0 0) mm                | 1     |
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then the cells whose centres lie inside each zone should have an edge length within 1 percent of the achieved background cell size divided by 2 to the power of that zone's level
    And every cell whose centre lies more than 1000 mm (4 base cells) from every zone and from the "wing" surface should have the achieved background cell size on each axis

Scenario: [TOR-02-5mrbAla] The Mesh Workspace shall list each refinement box added on the Geometry Workspace (S-01) as a box refinement zone whose level is shown as an editable value, labelled as the default until the user changes it
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) and one refinement box added with "Add Refinement Box" on the Geometry Workspace (S-01)
    When the user opens the Mesh Workspace (S-02)
    Then the Refinement Zones list should contain a "Box" zone with that box's bounds and an editable "Level" field showing 2 with the label "Default: 2"
    When the user sets that zone's "Level" to 3 and clicks "Mesh"
    Then the "Default" label should no longer be shown for that zone
    And the cells whose centres lie inside the box should have an edge length within 1 percent of the achieved background cell size on each axis divided by 8

Scenario: [TOR-02-vxorSeC] The Mesh Workspace shall reject a refinement zone that cannot be meshed, naming the problem and the fix, and start no mesh process
    Given the Mesh Workspace (S-02) for the wing box reference case (docs/requirements/fixtures/wing-box.md)
    When the user sets the "Level" of a "Box" zone named "Box 1" to 11 and clicks "Mesh"
    Then the text "Refinement level for zone 'Box 1' must be from 0 to 10. Enter a level from 0 to 10." should be shown next to that zone's "Level" field
    And no blockMesh or snappyHexMesh process should start
    When the user adds a "Sphere" zone with a radius of 0 mm and clicks "Mesh"
    Then the text "Sphere radius must be greater than 0. Enter a positive radius." should be shown next to the sphere's "Radius" field
    And no blockMesh or snappyHexMesh process should start
    When the user adds a "Closed surface" zone from an STL with open edges and clicks "Mesh"
    Then the Mesh Workspace (S-02) should show "Cannot use this surface as a refinement zone: it is not closed. Repair it on the Geometry Workspace (S-01) or choose a closed surface."
    And no blockMesh or snappyHexMesh process should start
    When the user adds a "Box" zone that lies wholly outside the domain and clicks "Mesh"
    Then the Mesh Workspace (S-02) should show "This refinement zone lies outside the domain, so it would refine no cells. Move it inside the domain box or remove it."
    And no blockMesh or snappyHexMesh process should start


# --------------------------------------------------------------------------------------------------
# Mesh Check: Unresolved Patches
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-02-EioUsOx] The Mesh Workspace shall fail the mesh check when any patch named on the Geometry Workspace (S-01) ends up with 0 faces in the mesh, naming the patch, the cause, and the next action, and offer no override for that failure
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with a base cell size of 20000 mm and "wing" levels of 0, so that no cell resolves the wing
    When mesh generation completes and the mesh check runs
    Then the Mesh Check table should show a failed "Named patches" check
    And the Mesh Workspace (S-02) should show "Patch 'wing' has 0 faces: the mesh does not resolve this surface. Reduce the base cell size or raise the refinement level for 'wing' on the Mesh Workspace (S-02), then mesh again."
    And the "Case Setup" tab on the workflow bar should stay disabled
    And the "Override…" button should not be available while a named patch has 0 faces

Scenario: [TOR-02-nR3Jm1M] The Mesh Workspace shall block mesh generation when the domain does not strictly enclose every patch named on the Geometry Workspace (S-01), naming the patch and the fix
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with the domain's upstream distance set to 0 chords on the Geometry Workspace (S-01), so that faces of "wing" lie on the domain boundary, and the material point moved to (5000, 50, 100) mm inside that domain
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then the Mesh Workspace (S-02) should show "Cannot mesh: patch 'wing' lies on or outside the domain boundary, so the mesh would not contain it. Set the upstream and downstream distances above 0 on the Geometry Workspace (S-01) so the domain encloses 'wing'."
    And no blockMesh or snappyHexMesh process should start


# --------------------------------------------------------------------------------------------------
# Distance Refinement Shells
# --------------------------------------------------------------------------------------------------

Scenario: [TOR-02-ejYjM26] The Mesh Workspace shall offer distance-based refinement shells for the geometry surface, off by default, with a "Shell inner distance", a "Growth ratio", and a "Shell count" that the user sets, and shall show the chord, the geometry's X extent, that shell distances are measured against
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with no mesh setting changed by the user
    When the user opens the Mesh Workspace (S-02)
    Then the "Use refinement shells" checkbox should be unchecked and the text "Refinement shells: off" should be shown
    And the text "Chord: 1000 mm (the geometry's X extent)" should be shown in the refinement shells section
    When the user checks "Use refinement shells"
    Then the section should show an empty "Shell inner distance" field in mm, an empty "Growth ratio" field, and an empty "Shell count" field, each with a label
    And the shells apply to the geometry as a whole, with no shell field per named patch

Scenario: [TOR-02-YpaSDLh] The Mesh Workspace shall list each refinement shell's distance, in mm and in chords, and level as the user sets the shell fields, counting down one level per shell from the surface's Max level, and shall keep the automatic near-surface refinement visible as a separate read-only row
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with a base cell size of 250 mm and a "Max level" of 5 for "wing"
    When the user checks "Use refinement shells" and enters a "Shell inner distance" of 100 mm, a "Growth ratio" of 5, and a "Shell count" of 3
    Then the shells list should show "Shell 1: within 100 mm (0.1 chord), level 4", "Shell 2: within 500 mm (0.5 chord), level 3", and "Shell 3: within 2500 mm (2.5 chords), level 2"
    And the read-only row "Near-surface refinement (added automatically so the surface levels are reached)" should still be shown, with no editable field

Scenario: [TOR-02-UBV5rQX] The Mesh Workspace shall write the refinement shells and the automatic near-surface refinement as one distance refinement entry for the geometry, whose level at each distance is the higher of the two
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with a base cell size of 250 mm, a "Min level" and "Max level" of 5 for "wing", and refinement shells with a "Shell inner distance" of 100 mm, a "Growth ratio" of 5, and a "Shell count" of 3
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then the generated system/snappyHexMeshDict should have exactly one refinementRegions entry for the geometry, with mode distance
    And that entry's levels list should contain the pairs (0.1 4), (0.5 3), and (2.5 2), in metres
    And at every distance in that list, the level should be the higher of the level the automatic near-surface refinement asks for at that distance and the level of the shell that reaches that distance

Scenario: [TOR-02-xKYbvAw] The Mesh Workspace shall refine the cells around the geometry to the refinement shell levels, giving cell levels at 0.1, 0.5, and 1.0 chord from the surface that follow the levels the shells set within one refinement level
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with a base cell size of 250 mm, a "Min level" and "Max level" of 5 for "wing", and refinement shells with a "Shell inner distance" of 100 mm, a "Growth ratio" of 5, and a "Shell count" of 3
    When the user clicks "Mesh" on the Mesh Workspace (S-02), on OpenFOAM v2406 and on OpenFOAM 11
    Then in the castellated mesh, before snapping, every cell whose centre lies 90 to 110 mm (0.1 chord) from the "wing" surface should have a level in the cellLevel field written by snappyHexMesh -writeLevel that is within one of level 4
    And every cell whose centre lies 450 to 550 mm (0.5 chord) from the "wing" surface should have a level within one of level 3
    And every cell whose centre lies 900 to 1100 mm (1.0 chord) from the "wing" surface should have a level within one of level 2

Scenario: [TOR-02-K2a4FJF] The Mesh Workspace shall reject an empty or invalid refinement shell setting with an error next to the field that names the problem and the fix, and start no mesh process
    Given the Mesh Workspace (S-02) for the wing box reference case (docs/requirements/fixtures/wing-box.md) with a "Max level" of 4 for "wing" and "Use refinement shells" checked
    When the user leaves the "Shell inner distance" empty and clicks "Mesh"
    Then the text "Shell inner distance is empty. Enter a distance greater than 0." should be shown next to the "Shell inner distance" field
    And focus should move to the "Shell inner distance" field
    And no blockMesh or snappyHexMesh process should start
    When the user enters a "Shell inner distance" of 0 mm and clicks "Mesh"
    Then the text "Shell inner distance must be greater than 0. Enter a positive distance." should be shown next to the "Shell inner distance" field
    And no blockMesh or snappyHexMesh process should start
    When the user enters a "Shell inner distance" of 100 mm and a "Growth ratio" of 1 and clicks "Mesh"
    Then the text "Growth ratio must be greater than 1. Enter a ratio above 1." should be shown next to the "Growth ratio" field
    And no blockMesh or snappyHexMesh process should start
    When the user enters a "Growth ratio" of 5 and a "Shell count" of 6 and clicks "Mesh"
    Then the text "Shell count must be from 1 to 5. Enter a count from 1 to 5." should be shown next to the "Shell count" field
    And no blockMesh or snappyHexMesh process should start
    When the user enters a "Shell count" of 5 and clicks "Mesh"
    Then the text "Shell count 5 needs 'wing' at a Max level of at least 5, because each shell is one level lower. Lower the shell count to 4 or raise the Max level for 'wing'." should be shown next to the "Shell count" field
    And no blockMesh or snappyHexMesh process should start

Scenario: [TOR-02-EOJS2ka] The Mesh Workspace shall refuse to mesh when the estimated cell count of the refinement shells exceeds the case's maximum cell count, naming the estimate, the limit, and the fix, and start no mesh process
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with a base cell size of 250 mm, a "Min level" and "Max level" of 5 for "wing", and refinement shells with a "Shell inner distance" of 3000 mm, a "Growth ratio" of 2, and a "Shell count" of 5
    When the user clicks "Mesh" on the Mesh Workspace (S-02)
    Then the Mesh Workspace (S-02) should show "Cannot mesh: the refinement shells would make about N cells, above this case's limit of 50000000 cells. Use fewer or thinner shells, or a coarser base cell size." where N is a number greater than 50000000
    And no blockMesh or snappyHexMesh process should start

Scenario: [TOR-02-nzsfaB6] The Mesh Workspace shall keep the refinement shell settings with the project, and shall open a project saved without any as "Refinement shells: off"
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with refinement shells with a "Shell inner distance" of 100 mm, a "Growth ratio" of 5, and a "Shell count" of 3
    When the user saves the project, closes it, and opens it again, and opens the Mesh Workspace (S-02)
    Then the "Use refinement shells" checkbox should be checked, and the fields should show 100 mm, 5, and 3
    When the user opens a project that was saved before refinement shells existed
    Then the "Use refinement shells" checkbox should be unchecked and the text "Refinement shells: off" should be shown

Scenario: [TOR-02-WZVw1wj] The Mesh Workspace shall record the refinement shells a mesh run used, or that they were off, in the change history
    Given the wing box reference case (docs/requirements/fixtures/wing-box.md) with refinement shells with a "Shell inner distance" of 100 mm, a "Growth ratio" of 5, and a "Shell count" of 3
    When the user clicks "Mesh" on the Mesh Workspace (S-02) and the run finishes
    Then the change history should contain an entry for the mesh run recording a shell inner distance of 100 mm, a growth ratio of 5, and 3 shells
    When the user unchecks "Use refinement shells" and clicks "Mesh" again
    Then the change history should contain an entry for that mesh run recording "Refinement shells: off"
