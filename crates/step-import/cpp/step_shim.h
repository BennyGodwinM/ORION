// GEO-02: the narrow C++ interface between the orion-step helper and OpenCASCADE.
#pragma once
#include "rust/cxx.h"

namespace orion_step {
struct Tessellation;
struct Written;

// Reads a STEP file (AP203, AP214 or AP242), tessellates every face with the given linear
// tolerance (millimetres, absolute) and angular tolerance (radians), and measures how far the
// triangles stray from the CAD surfaces.
Tessellation tessellate_step(rust::Str path, double linear_tolerance_mm,
                             double angular_tolerance_rad);

// GEO-03: the same for an IGES file (any IGES 5.x). Shapes come back in millimetres.
Tessellation tessellate_iges(rust::Str path, double linear_tolerance_mm,
                             double angular_tolerance_rad);

// Writes a reference assembly (two instances of a box, a cylinder, a sphere) as STEP in the
// given schema ("AP203", "AP214IS" or "AP242DIS") and length unit ("MM", "M", "INCH").
// Used by the tests and `orion-step --write-reference` to make real CAD input.
Written write_reference_assembly(rust::Str path, rust::Str schema, rust::Str unit);
}  // namespace orion_step
