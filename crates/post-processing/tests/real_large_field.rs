//! PST-16 (opt-in, `ORION_LARGE_FIELD=<file>`): reads one large ASCII field file and prints the
//! time and the number of values, to be run under `/usr/bin/time -v` for the peak memory.
use post_processing::field_reader::read_field_file;

#[test]
#[ignore = "needs a large field file (ORION_LARGE_FIELD)"]
fn read_a_large_field() {
    let path = std::env::var("ORION_LARGE_FIELD").expect("set ORION_LARGE_FIELD");
    let started = std::time::Instant::now();
    let (data, _) = read_field_file(std::path::Path::new(&path)).unwrap();
    let Some(count) = data.count() else {
        panic!("a uniform field");
    };
    eprintln!(
        "read {count} values in {:.2} s",
        started.elapsed().as_secs_f64()
    );
}
