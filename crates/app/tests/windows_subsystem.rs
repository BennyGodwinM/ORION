//! The Windows build of `orion.exe` is a GUI-subsystem program (no console window on a
//! double-click) that still prints to the terminal it was started from (`console_attach`).

/// Reads the PE header of the built binary: the optional header's Subsystem field is 2 for a
/// Windows GUI program and 3 for a console program.
#[cfg(windows)]
#[test]
fn test_the_windows_binary_is_a_gui_subsystem_program() {
    let bytes = std::fs::read(env!("CARGO_BIN_EXE_orion")).unwrap();
    let pe = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    assert_eq!(&bytes[pe..pe + 4], b"PE\0\0");
    let optional = pe + 24;
    let subsystem = u16::from_le_bytes(bytes[optional + 68..optional + 70].try_into().unwrap());
    assert_eq!(
        subsystem, 2,
        "orion.exe opens a console window on a double-click"
    );
}

/// Started from a test (output piped), the GUI-subsystem binary still prints to its pipes.
#[cfg(windows)]
#[test]
fn test_the_windows_binary_still_prints_to_a_pipe() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_orion"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("orion v"));
}
