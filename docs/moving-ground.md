# Moving ground and ground effect (ADV-16)

For ground effect, mesh the body above a floor patch (a Wall patch, `wall` in the mesh). On
Case Setup > Boundary Conditions, set that patch's Velocity (U) type to `movingGround`. ORION
writes `fixedValue` with the freestream velocity, the same vector as the internal field and the
inflow, so the relative velocity between ground and freestream is zero. Other walls keep
`noSlip`.

- Offered for Wall patches only.
- The angle of attack must be 0, or the freestream would pass through the floor: rotate the body
  in the geometry instead. Sideslip is allowed (the floor is the plane normal to z).
- The floor must lie in a plane that contains the freestream direction. ORION does not check the
  floor's orientation.

Test: `test_adv_16_moving_ground_has_zero_relative_velocity` (case-writer) reads the written
`0/U`. A ground-effect lift comparison against measured data has not been run.
