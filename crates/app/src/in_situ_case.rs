//! INT-17: `orion in-situ-case` — make a case write only the data the user chooses (cutting
//! planes of chosen fields every few steps, the full fields once at the end), or put the
//! earlier write settings back with `--off`. The work is in `case_writer::in_situ`.

use case_writer::in_situ::{self, InSituPlan, Slice};
use std::path::Path;

/// Parses `NAME=PX,PY,PZ:NX,NY,NZ` (a point on the plane, then its normal).
pub fn parse_slice(spec: &str) -> Result<Slice, String> {
    let bad = || {
        format!(
            "'{spec}' is not a slice. Write NAME=PX,PY,PZ:NX,NY,NZ (for example mid=0,0,0.005:0,0,1)."
        )
    };
    let (name, rest) = spec.split_once('=').ok_or_else(bad)?;
    let (point, normal) = rest.split_once(':').ok_or_else(bad)?;
    let triple = |t: &str| -> Result<[f64; 3], String> {
        let v: Vec<f64> = t
            .split(',')
            .map(|x| x.trim().parse::<f64>())
            .collect::<Result<_, _>>()
            .map_err(|_| bad())?;
        <[f64; 3]>::try_from(v).map_err(|_| bad())
    };
    Ok(Slice {
        name: name.trim().to_string(),
        point: triple(point)?,
        normal: triple(normal)?,
    })
}

/// What `orion in-situ-case` was asked.
pub struct Request<'a> {
    pub case: &'a Path,
    pub slices: &'a [String],
    pub fields: &'a [String],
    pub every: u32,
    pub full_every: Option<u32>,
    pub off: bool,
}

/// `Err((true, ..))` is an invalid invocation (exit 2), `Err((false, ..))` an operational one.
pub fn run(r: &Request<'_>) -> Result<String, (bool, String)> {
    let control = r.case.join("system/controlDict");
    let text = std::fs::read_to_string(&control).map_err(|_| {
        (
            false,
            "The case has no system/controlDict. Give an OpenFOAM case folder.".to_string(),
        )
    })?;
    let write = |new: &str| {
        project_store::atomic_write::atomic_write(&control, new.as_bytes()).map_err(|e| {
            (
                false,
                format!("Could not write controlDict ({e}). Check that you can write to the case."),
            )
        })
    };
    if r.off {
        return match in_situ::restore(&text) {
            Some(new) => {
                write(&new)?;
                Ok("in-situ-case: removed the in-situ slices and put the earlier write settings back".into())
            }
            None => Ok(
                "in-situ-case: this case has no in-situ slices from ORION. Nothing changed.".into(),
            ),
        };
    }
    let slices = r
        .slices
        .iter()
        .map(|s| parse_slice(s))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| (true, e))?;
    let plan = InSituPlan {
        slices,
        fields: r.fields.to_vec(),
        every_steps: r.every,
        full_field_every: r.full_every,
    };
    in_situ::check(&plan).map_err(|e| (true, e))?;
    let new = in_situ::apply(&text, &plan).map_err(|e| (false, e))?;
    write(&new)?;
    Ok(format!(
        "in-situ-case: {} slice(s) of {} every {} step(s); full fields {}",
        plan.slices.len(),
        plan.fields.join(", "),
        plan.every_steps,
        match plan.full_field_every {
            Some(m) => format!("every {m} step(s)"),
            None => "once, at the end of the run".to_string(),
        }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_int_17_slice_specs_parse_and_refuse() {
        let s = parse_slice("mid=0,0,0.005:0,0,1").unwrap();
        assert_eq!(
            (s.name.as_str(), s.point, s.normal),
            ("mid", [0.0, 0.0, 0.005], [0.0, 0.0, 1.0])
        );
        assert!(parse_slice("mid").is_err());
        assert!(parse_slice("mid=0,0:0,0,1")
            .unwrap_err()
            .contains("PX,PY,PZ"));
        assert!(parse_slice("mid=a,0,0:0,0,1").is_err());
    }

    #[test]
    fn test_int_17_apply_and_off_round_trip_the_control_dict() {
        let d = std::env::temp_dir().join(format!("orion-insitu-{}", std::process::id()));
        std::fs::create_dir_all(d.join("system")).unwrap();
        let original = "application icoFoam;\nstartTime 0;\nendTime 1;\ndeltaT 0.01;\nwriteControl timeStep;\nwriteInterval 10;\npurgeWrite 0;\n";
        std::fs::write(d.join("system/controlDict"), original).unwrap();
        let slices = vec!["mid=0,0,0:0,0,1".to_string()];
        let fields = vec!["p".to_string()];
        let req = Request {
            case: &d,
            slices: &slices,
            fields: &fields,
            every: 5,
            full_every: None,
            off: false,
        };
        let t = run(&req).unwrap();
        assert!(
            t.contains("1 slice(s) of p every 5 step(s); full fields once"),
            "{t}"
        );
        let now = std::fs::read_to_string(d.join("system/controlDict")).unwrap();
        assert!(now.contains("writeInterval   100;"), "{now}");
        let off = Request { off: true, ..req };
        run(&off).unwrap();
        let back = std::fs::read_to_string(d.join("system/controlDict")).unwrap();
        assert!(
            back.contains("writeInterval   10;") && !back.contains("inSituSlices"),
            "{back}"
        );
        assert!(run(&off).unwrap().contains("Nothing changed"));
        let bad = Request {
            slices: &["x".to_string()],
            off: false,
            ..off
        };
        assert!(run(&bad).unwrap_err().0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
