//! ADV-29: conjugate heat transfer with a solid region. A heated plate (solid) under a layer of
//! still air (fluid), solved together by OpenFOAM's `chtMultiRegionSimpleFoam` with the
//! `turbulentTemperatureCoupledBaffleMixed` interface condition, against the analytic 1D
//! conduction result.
//!
//! A uniform heat flux `q` enters the bottom of the plate (thickness `ts`, conductivity `ks`);
//! the top of the air layer (thickness `tf`, conductivity `kf`) is held at `Tc`. With no flow and
//! no gravity the heat crosses both layers by conduction, so the plate's top surface (the
//! fluid-solid interface) is at `Tc + q tf / kf` and its heated bottom at
//! `Tc + q (tf / kf + ts / ks)`.
//!
//! Regions come from one `blockMesh` with two named blocks, split with
//! `splitMeshRegions -cellZones -overwrite` (interface patches `solid_to_fluid` and
//! `fluid_to_solid`).

use serde::{Deserialize, Serialize};
use std::path::Path;

/// The heated plate case (SI units).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeatedPlateSpec {
    pub solid_thickness_m: f64,
    pub solid_conductivity: f64,
    pub solid_density: f64,
    pub solid_cp: f64,
    pub fluid_thickness_m: f64,
    /// Air: Cp, viscosity and density; conductivity is `Cp mu / Pr`.
    pub fluid_conductivity: f64,
    pub heat_flux_w_m2: f64,
    pub cold_temperature_k: f64,
    pub solid_cells: usize,
    pub fluid_cells: usize,
    pub iterations: usize,
}

impl Default for HeatedPlateSpec {
    fn default() -> Self {
        HeatedPlateSpec {
            solid_thickness_m: 0.01,
            solid_conductivity: 1.0,
            solid_density: 2500.0,
            solid_cp: 800.0,
            fluid_thickness_m: 0.002,
            fluid_conductivity: 0.0263,
            heat_flux_w_m2: 1000.0,
            cold_temperature_k: 300.0,
            solid_cells: 20,
            fluid_cells: 20,
            iterations: 2000,
        }
    }
}

/// Air properties of the fluid layer.
const AIR_CP: f64 = 1005.0;
const AIR_MU: f64 = 1.8e-5;
const AIR_RHO: f64 = 1.177;

impl HeatedPlateSpec {
    /// The analytic temperature of the plate's top surface (the interface), K.
    pub fn surface_temperature_k(&self) -> f64 {
        self.cold_temperature_k
            + self.heat_flux_w_m2 * self.fluid_thickness_m / self.fluid_conductivity
    }
    /// The analytic temperature of the plate's heated bottom, K.
    pub fn heated_face_temperature_k(&self) -> f64 {
        self.surface_temperature_k()
            + self.heat_flux_w_m2 * self.solid_thickness_m / self.solid_conductivity
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if ![
            self.solid_thickness_m,
            self.fluid_thickness_m,
            self.solid_conductivity,
            self.fluid_conductivity,
            self.solid_density,
            self.solid_cp,
            self.cold_temperature_k,
        ]
        .into_iter()
        .all(pos)
        {
            out.push(
                ui_text::tr!("case_writer.heated_plate.thicknesses_conductivities_density_cp_and")
                    .into(),
            );
        }
        if !self.heat_flux_w_m2.is_finite() {
            out.push(ui_text::tr!("case_writer.heated_plate.the_heat_flux_must_be_a").into());
        }
        if self.solid_cells < 4 || self.fluid_cells < 4 || self.iterations == 0 {
            out.push(ui_text::tr!("case_writer.heated_plate.use_at_least_4_cells_across").into());
        }
        out
    }
}

fn header(class: &str, object: &str, location: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    location    \"{location}\";\n    object      {object};\n}}\n\n"
    )
}

/// Writes the case into `dir`; nothing is written on invalid input. Run `blockMesh`,
/// `splitMeshRegions -cellZones -overwrite` and `chtMultiRegionSimpleFoam` afterwards.
pub fn write_heated_plate(dir: &Path, spec: &HeatedPlateSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let (ts, tf) = (spec.solid_thickness_m, spec.fluid_thickness_m);
    let top = ts + tf;
    let w = ts / spec.solid_cells as f64;
    let (ns, nf) = (spec.solid_cells, spec.fluid_cells);
    let tc = spec.cold_temperature_k;
    let t0 = spec.surface_temperature_k();
    let pr = AIR_CP * AIR_MU / spec.fluid_conductivity;
    let empty = "    sides { type empty; }\n";
    let t_field = |inner: &str| {
        format!("dimensions [0 0 0 1 0 0 0];\ninternalField uniform {t0};\nboundaryField\n{{\n{inner}{empty}}}\n")
    };
    let solid_t = t_field(&format!(
        "    bottom {{ type externalWallHeatFluxTemperature; mode flux; q uniform {q}; kappaMethod solidThermo; value uniform {t0}; }}\n\
         \x20   top {{ type zeroGradient; }}\n\
         \x20   solid_to_fluid {{ type compressible::turbulentTemperatureCoupledBaffleMixed; Tnbr T; kappaMethod solidThermo; value uniform {t0}; }}\n",
        q = spec.heat_flux_w_m2
    ));
    let fluid_t = t_field(&format!(
        "    bottom {{ type zeroGradient; }}\n\
         \x20   top {{ type fixedValue; value uniform {tc}; }}\n\
         \x20   fluid_to_solid {{ type compressible::turbulentTemperatureCoupledBaffleMixed; Tnbr T; kappaMethod fluidThermo; value uniform {t0}; }}\n"
    ));
    // not-ui-text-block: OpenFOAM field file
    let fluid_walls = |wall: &str| {
        format!(
            "    bottom {{ {wall} }}\n    top {{ {wall} }}\n    fluid_to_solid {{ {wall} }}\n{empty}"
        )
    };
    let p = 1e5;
    // not-ui-text-block: OpenFOAM case files
    let files: Vec<(&str, &str, String)> = vec![
        (
            "system/blockMeshDict",
            "dictionary",
            format!(
                "scale 1;\nvertices\n(\n    (0 0 0) ({w} 0 0) ({w} {ts} 0) (0 {ts} 0) (0 0 {w}) ({w} 0 {w}) ({w} {ts} {w}) (0 {ts} {w})\n    ({w} {top} 0) (0 {top} 0) ({w} {top} {w}) (0 {top} {w})\n);\n\
                 blocks\n(\n    hex (0 1 2 3 4 5 6 7) solid (1 {ns} 1) simpleGrading (1 1 1)\n    hex (3 2 8 9 7 6 10 11) fluid (1 {nf} 1) simpleGrading (1 1 1)\n);\n\
                 boundary\n(\n    bottom {{ type wall; faces ((0 1 5 4)); }}\n    top {{ type wall; faces ((9 11 10 8)); }}\n\
                 \x20   sides {{ type empty; faces ((0 3 2 1) (4 5 6 7) (0 4 7 3) (1 2 6 5) (3 9 8 2) (7 6 10 11) (3 7 11 9) (2 8 10 6)); }}\n);\n"
            ),
        ),
        (
            "system/controlDict",
            "dictionary",
            format!(
                "application chtMultiRegionSimpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime {it};\ndeltaT 1;\n\
                 writeControl timeStep;\nwriteInterval {it};\nwriteFormat ascii;\nwritePrecision 10;\ntimeFormat general;\n",
                it = spec.iterations
            ),
        ),
        (
            "system/fvSchemes",
            "dictionary",
            "ddtSchemes {}\ngradSchemes {}\ndivSchemes {}\nlaplacianSchemes {}\ninterpolationSchemes {}\nsnGradSchemes {}\n".into(),
        ),
        ("system/fvSolution", "dictionary", String::new()),
        (
            "system/fluid/fvSchemes",
            "dictionary",
            "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
             divSchemes { default none; div(phi,U) bounded Gauss upwind; div(phi,K) bounded Gauss upwind; div(phi,h) bounded Gauss upwind; div(((rho*nuEff)*dev2(T(grad(U))))) Gauss linear; }\n\
             laplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n"
                .into(),
        ),
        (
            "system/fluid/fvSolution",
            "dictionary",
            "solvers\n{\n    p_rgh { solver PCG; preconditioner DIC; tolerance 1e-10; relTol 0.01; }\n    \"(U|h)\" { solver PBiCGStab; preconditioner DILU; tolerance 1e-12; relTol 0.1; }\n}\n\
             SIMPLE { momentumPredictor off; nNonOrthogonalCorrectors 0; pRefCell 0; pRefValue 100000; }\n\
             relaxationFactors { fields { rho 1; p_rgh 0.7; } equations { U 0.5; h 0.9; } }\n"
                .into(),
        ),
        (
            "system/solid/fvSchemes",
            "dictionary",
            "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\ndivSchemes { default none; }\n\
             laplacianSchemes { default none; laplacian(alpha,h) Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n"
                .into(),
        ),
        (
            "system/solid/fvSolution",
            "dictionary",
            "solvers\n{\n    h { solver PCG; preconditioner DIC; tolerance 1e-12; relTol 0.1; }\n}\n\
             SIMPLE { nNonOrthogonalCorrectors 0; }\nrelaxationFactors { equations { h 0.9; } }\n"
                .into(),
        ),
        (
            "constant/regionProperties",
            "dictionary",
            "regions\n(\n    fluid (fluid)\n    solid (solid)\n);\n".into(),
        ),
        (
            "constant/g",
            "uniformDimensionedVectorField",
            "dimensions [0 1 -2 0 0 0 0];\nvalue (0 0 0);\n".into(),
        ),
        (
            "constant/fluid/turbulenceProperties",
            "dictionary",
            "simulationType laminar;\n".into(),
        ),
        (
            "constant/fluid/thermophysicalProperties",
            "dictionary",
            format!(
                "thermoType\n{{\n    type heRhoThermo;\n    mixture pureMixture;\n    transport const;\n    thermo hConst;\n    equationOfState rhoConst;\n    specie specie;\n    energy sensibleEnthalpy;\n}}\n\
                 mixture\n{{\n    specie {{ molWeight 28.96; }}\n    equationOfState {{ rho {AIR_RHO}; }}\n    thermodynamics {{ Cp {AIR_CP}; Hf 0; }}\n    transport {{ mu {AIR_MU:e}; Pr {pr}; }}\n}}\n"
            ),
        ),
        (
            "constant/solid/thermophysicalProperties",
            "dictionary",
            format!(
                "thermoType\n{{\n    type heSolidThermo;\n    mixture pureMixture;\n    transport constIso;\n    thermo hConst;\n    equationOfState rhoConst;\n    specie specie;\n    energy sensibleEnthalpy;\n}}\n\
                 mixture\n{{\n    specie {{ molWeight 50; }}\n    transport {{ kappa {}; }}\n    thermodynamics {{ Hf 0; Cp {}; }}\n    equationOfState {{ rho {}; }}\n}}\n",
                spec.solid_conductivity, spec.solid_cp, spec.solid_density
            ),
        ),
        ("0/solid/T", "volScalarField", solid_t),
        (
            "0/solid/p",
            "volScalarField",
            format!("dimensions [1 -1 -2 0 0 0 0];\ninternalField uniform {p};\nboundaryField\n{{\n    \"(bottom|top|solid_to_fluid)\" {{ type calculated; value uniform {p}; }}\n{empty}}}\n"),
        ),
        ("0/fluid/T", "volScalarField", fluid_t),
        (
            "0/fluid/U",
            "volVectorField",
            format!("dimensions [0 1 -1 0 0 0 0];\ninternalField uniform (0 0 0);\nboundaryField\n{{\n{}}}\n", fluid_walls("type noSlip;")),
        ),
        (
            "0/fluid/p",
            "volScalarField",
            format!("dimensions [1 -1 -2 0 0 0 0];\ninternalField uniform {p};\nboundaryField\n{{\n{}}}\n", fluid_walls(&format!("type calculated; value uniform {p};"))),
        ),
        (
            "0/fluid/p_rgh",
            "volScalarField",
            format!("dimensions [1 -1 -2 0 0 0 0];\ninternalField uniform {p};\nboundaryField\n{{\n{}}}\n", fluid_walls(&format!("type fixedFluxPressure; value uniform {p};"))),
        ),
    ];
    for (rel, class, body) in files {
        let path = dir.join(rel);
        let object = path.file_name().unwrap().to_string_lossy().into_owned();
        let location = Path::new(rel)
            .parent()
            // path-ok: the relative location written in the file header
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        std::fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| {
                std::fs::write(
                    &path,
                    format!("{}{body}", header(class, &object, &location)),
                )
            })
            .map_err(|e| {
                vec![ui_text::tr!(
                    "case_writer.heated_plate.could_not_write_choose_a_folder",
                    rel = rel,
                    e = e
                )]
            })?;
    }
    Ok(())
}

/// The solved case's temperature on the plate's top surface (the interface) and on its heated
/// bottom, K, read from the solid region's `T` at time `time`.
pub fn plate_temperatures(dir: &Path, time: &str) -> Result<(f64, f64), String> {
    let path = dir.join(time).join("solid").join("T");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        ui_text::tr!(
            "case_writer.heated_plate.could_not_read_solid_t_run",
            time = time,
            e = e
        )
    })?;
    let patch_value = |name: &str| -> Result<f64, String> {
        let b = text.find("boundaryField").ok_or(ui_text::tr!(
            "case_writer.heated_plate.t_has_no_boundaryfield"
        ))?;
        let start = text[b..]
            .find(&format!("{name}\n"))
            .map(|i| b + i)
            .ok_or(ui_text::tr!(
                "case_writer.heated_plate.t_has_no_patch",
                name = name
            ))?;
        let block = &text[start..];
        let end = block.find('}').unwrap_or(block.len());
        let line = block[..end]
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("value "))
            .ok_or(ui_text::tr!(
                "case_writer.heated_plate.has_no_value",
                name = name
            ))?;
        let rest = line["value".len()..].trim_start();
        let rest = rest.strip_prefix("uniform").unwrap_or(rest).trim_start();
        rest.split(|c: char| c.is_whitespace() || c == ';')
            .find(|s| !s.is_empty())
            .and_then(|s| s.parse().ok())
            .ok_or(ui_text::tr!(
                "case_writer.heated_plate.value_is_not_a_single_number",
                name = name
            ))
    };
    Ok((patch_value("solid_to_fluid")?, patch_value("bottom")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_29_analytic_temperatures() {
        let s = HeatedPlateSpec::default();
        // 1000 * 0.002 / 0.0263 = 76.05 K across the air, 1000 * 0.01 / 1 = 10 K across the plate.
        assert!((s.surface_temperature_k() - (300.0 + 2.0 / 0.0263)).abs() < 1e-9);
        assert!((s.heated_face_temperature_k() - s.surface_temperature_k() - 10.0).abs() < 1e-9);
        assert!(s.problems().is_empty());
    }

    #[test]
    fn adv_29_case_has_both_regions_and_the_coupled_interface() {
        let dir = std::env::temp_dir().join(format!("orion-adv29-unit-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_heated_plate(&dir, &HeatedPlateSpec::default()).unwrap();
        let bm = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(bm.contains(") solid (1 20 1)") && bm.contains(") fluid (1 20 1)"));
        let st = std::fs::read_to_string(dir.join("0/solid/T")).unwrap();
        assert!(st.contains("externalWallHeatFluxTemperature; mode flux; q uniform 1000;"));
        assert!(st.contains(
            "solid_to_fluid { type compressible::turbulentTemperatureCoupledBaffleMixed;"
        ));
        let rp = std::fs::read_to_string(dir.join("constant/regionProperties")).unwrap();
        assert!(rp.contains("fluid (fluid)") && rp.contains("solid (solid)"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The interface patch writes `refValue` before `value`; the reader takes `value`.
    #[test]
    fn adv_29_reader_takes_value_not_ref_value() {
        let dir = std::env::temp_dir().join(format!("orion-adv29-read-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("5/solid")).unwrap();
        std::fs::write(
            dir.join("5/solid/T"),
            "internalField uniform 300;\nboundaryField\n{\n    bottom\n    {\n        refValue        uniform 293.15;\n        value           uniform 385.8;\n    }\n    solid_to_fluid\n    {\n        refValue        uniform 373.9;\n        valueFraction   uniform 0.1;\n        value           uniform 375.85;\n    }\n}\n",
        )
        .unwrap();
        assert_eq!(plate_temperatures(&dir, "5").unwrap(), (375.85, 385.8));
        assert!(plate_temperatures(&dir, "6")
            .unwrap_err()
            .contains("chtMultiRegionSimpleFoam"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_29_bad_inputs_are_refused() {
        let s = HeatedPlateSpec {
            solid_conductivity: 0.0,
            fluid_cells: 2,
            ..HeatedPlateSpec::default()
        };
        assert_eq!(s.problems().len(), 2);
        let dir = std::env::temp_dir().join(format!("orion-adv29-bad-{}", std::process::id()));
        assert!(write_heated_plate(&dir, &s).is_err());
        assert!(!dir.exists());
    }
}
