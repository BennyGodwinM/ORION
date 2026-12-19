//! ARC-01: the dependency scan of the installer. "A dependency scan of the installer finds no
//! Python, .NET, Java, or Electron component."
//!
//! Scans a folder (an installed ORION, or the folder holding the setup program) and reports every
//! file that is, or needs, one of those runtimes:
//!
//! - by name: Python files and DLLs (`*.py`, `*.pyc`, `*.pyd`, `*.pyz`, `python*.dll`,
//!   `python*.exe`), Java (`*.jar`, `*.class`, `jvm.dll`, `java.exe`, `javaw.exe`), Electron and
//!   Chromium-embedding files (`electron.exe`, `*.asar`, `libcef.dll`, `node.dll`), and .NET
//!   host files (`*.runtimeconfig.json`, `*.deps.json`, `hostfxr.dll`, `coreclr.dll`,
//!   `mscorlib.dll`);
//! - by content, for every Windows executable or DLL (a PE file, found by its `MZ`/`PE` headers,
//!   whatever its name): a .NET assembly (the PE has a CLR runtime header), and an import or
//!   delay-load import of one of the runtime DLLs above or of `mscoree.dll`.
//!
//! Symbolic links are not followed.

use std::path::{Path, PathBuf};

/// The runtime a finding belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    Python,
    DotNet,
    Java,
    Electron,
}

impl Runtime {
    pub fn label(self) -> &'static str {
        match self {
            Runtime::Python => "Python",
            Runtime::DotNet => ".NET",
            Runtime::Java => "Java",
            Runtime::Electron => "Electron",
        }
    }
}

/// One forbidden component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// The file's path inside the scanned folder, with `/` separators.
    pub file: String,
    pub runtime: Runtime,
    pub reason: String,
}

/// The result of a scan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub files: usize,
    pub executables: usize,
    pub findings: Vec<Finding>,
}

impl Report {
    /// Plain-text report for stdout.
    pub fn render(&self) -> String {
        let mut out = format!(
            "ARC-01 dependency scan: {} files, {} Windows executables or DLLs, {} forbidden components.\n",
            self.files,
            self.executables,
            self.findings.len()
        );
        for f in &self.findings {
            out.push_str(&format!(
                "{}: {} ({})\n",
                f.file,
                f.runtime.label(),
                f.reason
            ));
        }
        out
    }
}

/// Classifies a file by its name alone.
pub fn runtime_of_name(name: &str) -> Option<Runtime> {
    let n = name.to_ascii_lowercase();
    let ext = n.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if matches!(ext, "py" | "pyc" | "pyd" | "pyz")
        || (n.starts_with("python") && (n.ends_with(".dll") || n.ends_with(".exe")))
    {
        return Some(Runtime::Python);
    }
    if matches!(ext, "jar" | "class") || matches!(n.as_str(), "jvm.dll" | "java.exe" | "javaw.exe")
    {
        return Some(Runtime::Java);
    }
    if ext == "asar" || matches!(n.as_str(), "electron.exe" | "libcef.dll" | "node.dll") {
        return Some(Runtime::Electron);
    }
    if n.ends_with(".runtimeconfig.json")
        || n.ends_with(".deps.json")
        || matches!(
            n.as_str(),
            "hostfxr.dll" | "coreclr.dll" | "mscorlib.dll" | "mscoree.dll"
        )
    {
        return Some(Runtime::DotNet);
    }
    None
}

/// What the PE headers of a Windows executable or DLL say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeInfo {
    /// The file is a .NET assembly (its CLR runtime header directory is set).
    pub clr: bool,
    /// The DLLs it imports, normal and delay-loaded, lower case.
    pub imports: Vec<String>,
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Parses a PE file's headers; `None` when the bytes are not a PE file.
pub fn parse_pe(b: &[u8]) -> Option<PeInfo> {
    if b.get(0..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(b, 0x3c)? as usize;
    if b.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let coff = pe + 4;
    let sections = u16_at(b, coff + 2)? as usize;
    let opt_size = u16_at(b, coff + 16)? as usize;
    let opt = coff + 20;
    let (count_at, dirs_at) = match u16_at(b, opt)? {
        0x10b => (opt + 92, opt + 96),
        0x20b => (opt + 108, opt + 112),
        _ => return None,
    };
    let dir_count = u32_at(b, count_at)? as usize;
    let dir = |i: usize| -> (u32, u32) {
        if i >= dir_count {
            return (0, 0);
        }
        (
            u32_at(b, dirs_at + i * 8).unwrap_or(0),
            u32_at(b, dirs_at + i * 8 + 4).unwrap_or(0),
        )
    };
    let table = opt + opt_size;
    let section_list: Vec<(u32, u32, u32, u32)> = (0..sections)
        .filter_map(|i| {
            let s = table + i * 40;
            Some((
                u32_at(b, s + 8)?,  // VirtualSize
                u32_at(b, s + 12)?, // VirtualAddress
                u32_at(b, s + 16)?, // SizeOfRawData
                u32_at(b, s + 20)?, // PointerToRawData
            ))
        })
        .collect();
    let to_offset = |rva: u32| -> Option<usize> {
        section_list.iter().find_map(|&(vsize, va, raw_size, raw)| {
            let span = vsize.max(raw_size);
            (rva >= va && rva < va.checked_add(span)?).then(|| (rva - va) as usize + raw as usize)
        })
    };
    let c_string = |rva: u32| -> Option<String> {
        let start = to_offset(rva)?;
        let rest = b.get(start..)?;
        let end = rest.iter().position(|&c| c == 0)?;
        Some(String::from_utf8_lossy(&rest[..end]).to_ascii_lowercase())
    };

    let mut info = PeInfo {
        clr: dir(14).0 != 0,
        imports: Vec::new(),
    };
    // Directory 1: import descriptors, 20 bytes each, name RVA at +12, ended by a zero entry.
    // Directory 13: delay-load descriptors, 32 bytes each, name RVA at +4.
    for (index, size, name_at) in [(1usize, 20usize, 12usize), (13, 32, 4)] {
        let (rva, _) = dir(index);
        let Some(mut at) = (rva != 0).then(|| to_offset(rva)).flatten() else {
            continue;
        };
        for _ in 0..4096 {
            let Some(entry) = b.get(at..at + size) else {
                break;
            };
            if entry.iter().all(|&c| c == 0) {
                break;
            }
            if let Some(name) = u32_at(b, at + name_at).and_then(c_string) {
                info.imports.push(name);
            }
            at += size;
        }
    }
    Some(info)
}

/// The findings for one file, given its name and bytes.
pub fn check_file(rel: &str, name: &str, bytes: &[u8]) -> (bool, Vec<Finding>) {
    let mut findings = Vec::new();
    if let Some(runtime) = runtime_of_name(name) {
        findings.push(Finding {
            file: rel.to_string(),
            runtime,
            reason: "file name".to_string(),
        });
    }
    let Some(pe) = parse_pe(bytes) else {
        return (false, findings);
    };
    if pe.clr {
        findings.push(Finding {
            file: rel.to_string(),
            runtime: Runtime::DotNet,
            reason: "managed .NET assembly (CLR header)".to_string(),
        });
    }
    for import in &pe.imports {
        if let Some(runtime) = runtime_of_name(import) {
            findings.push(Finding {
                file: rel.to_string(),
                runtime,
                reason: format!("imports {import}"),
            });
        }
    }
    (true, findings)
}

/// Scans every file under `root`.
pub fn scan(root: &Path) -> Result<Report, String> {
    if !root.is_dir() {
        return Err(format!(
            "'{}' is not a folder. Give the installed ORION folder",
            root.file_name().map_or_else(
                || root.to_string_lossy().into_owned(),
                |n| n.to_string_lossy().into_owned()
            )
        ));
    }
    let mut report = Report::default();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir)
            .map_err(|e| format!("could not read a folder in the scan ({})", e.kind()))?;
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let name = entry.file_name().to_string_lossy().into_owned();
            let bytes =
                std::fs::read(&path).map_err(|e| format!("could not read {rel} ({})", e.kind()))?;
            report.files += 1;
            let (is_pe, findings) = check_file(&rel, &name, &bytes);
            report.executables += usize::from(is_pe);
            report.findings.extend(findings);
        }
    }
    report.findings.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal PE32+ file with one section holding the given imports (normal and
    /// delay-loaded), and a CLR header directory when `clr` is set.
    pub fn build_pe(imports: &[&str], delay: &[&str], clr: bool) -> Vec<u8> {
        let pe_at = 0x40usize;
        let opt_size = 240usize; // PE32+ optional header with 16 directories
        let section_table = pe_at + 4 + 20 + opt_size;
        let raw = 0x200usize;
        let va = 0x1000u32;
        // Section content: names, then import descriptors, then delay descriptors.
        let mut data = Vec::new();
        let mut name_rvas = Vec::new();
        for n in imports.iter().chain(delay) {
            name_rvas.push(va + data.len() as u32);
            data.extend_from_slice(n.as_bytes());
            data.push(0);
        }
        while data.len() % 4 != 0 {
            data.push(0);
        }
        let import_rva = va + data.len() as u32;
        for rva in &name_rvas[..imports.len()] {
            let mut d = [0u8; 20];
            d[12..16].copy_from_slice(&rva.to_le_bytes());
            data.extend_from_slice(&d);
        }
        data.extend_from_slice(&[0u8; 20]);
        let delay_rva = va + data.len() as u32;
        for rva in &name_rvas[imports.len()..] {
            let mut d = [0u8; 32];
            d[4..8].copy_from_slice(&rva.to_le_bytes());
            data.extend_from_slice(&d);
        }
        data.extend_from_slice(&[0u8; 32]);

        let mut b = vec![0u8; raw];
        b[0..2].copy_from_slice(b"MZ");
        b[0x3c..0x40].copy_from_slice(&(pe_at as u32).to_le_bytes());
        b[pe_at..pe_at + 4].copy_from_slice(b"PE\0\0");
        let coff = pe_at + 4;
        b[coff..coff + 2].copy_from_slice(&0x8664u16.to_le_bytes());
        b[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes());
        b[coff + 16..coff + 18].copy_from_slice(&(opt_size as u16).to_le_bytes());
        let opt = coff + 20;
        b[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        b[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
        let set_dir = |b: &mut Vec<u8>, i: usize, rva: u32, size: u32| {
            let at = opt + 112 + i * 8;
            b[at..at + 4].copy_from_slice(&rva.to_le_bytes());
            b[at + 4..at + 8].copy_from_slice(&size.to_le_bytes());
        };
        if !imports.is_empty() {
            set_dir(&mut b, 1, import_rva, 20 * (imports.len() as u32 + 1));
        }
        if !delay.is_empty() {
            set_dir(&mut b, 13, delay_rva, 32 * (delay.len() as u32 + 1));
        }
        if clr {
            set_dir(&mut b, 14, va, 72);
        }
        let s = section_table;
        b[s..s + 5].copy_from_slice(b".data");
        b[s + 8..s + 12].copy_from_slice(&(data.len() as u32).to_le_bytes());
        b[s + 12..s + 16].copy_from_slice(&va.to_le_bytes());
        b[s + 16..s + 20].copy_from_slice(&(data.len() as u32).to_le_bytes());
        b[s + 20..s + 24].copy_from_slice(&(raw as u32).to_le_bytes());
        b.extend_from_slice(&data);
        b
    }

    #[test]
    fn parses_imports_delay_imports_and_clr_header() {
        let pe = build_pe(&["KERNEL32.dll", "USER32.dll"], &["python311.dll"], true);
        let info = parse_pe(&pe).unwrap();
        assert!(info.clr);
        assert_eq!(
            info.imports,
            vec!["kernel32.dll", "user32.dll", "python311.dll"]
        );
    }

    #[test]
    fn a_native_exe_has_no_findings() {
        let pe = build_pe(
            &["KERNEL32.dll", "d3d12.dll", "vcruntime140.dll"],
            &[],
            false,
        );
        let (is_pe, findings) = check_file("orion.exe", "orion.exe", &pe);
        assert!(is_pe);
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn finds_each_runtime_by_content_and_name() {
        let managed = build_pe(&["mscoree.dll"], &[], true);
        let (_, f) = check_file("tool.exe", "tool.exe", &managed);
        assert_eq!(f.len(), 2);
        assert!(f.iter().all(|f| f.runtime == Runtime::DotNet));

        let java = build_pe(&[], &["jvm.dll"], false);
        let (_, f) = check_file("launcher.exe", "launcher.exe", &java);
        assert_eq!(f[0].runtime, Runtime::Java);
        assert_eq!(f[0].reason, "imports jvm.dll");

        for (name, runtime) in [
            ("lib/site.py", Runtime::Python),
            ("python3.dll", Runtime::Python),
            ("app.asar", Runtime::Electron),
            ("libcef.dll", Runtime::Electron),
            ("x.jar", Runtime::Java),
            ("orion.runtimeconfig.json", Runtime::DotNet),
        ] {
            assert_eq!(runtime_of_name(name), Some(runtime), "{name}");
        }
        for name in [
            "orion.exe",
            "THIRD-PARTY-LICENCES.txt",
            "OPENFOAM-NOTICE.txt",
            "unins000.exe",
            "unins000.dat",
            "RELEASE-NOTES.md",
        ] {
            assert_eq!(runtime_of_name(name), None, "{name}");
        }
    }

    #[test]
    fn non_pe_and_truncated_files_are_not_executables() {
        assert_eq!(parse_pe(b"hello"), None);
        assert_eq!(parse_pe(b"MZ"), None);
        let pe = build_pe(&["KERNEL32.dll"], &[], false);
        assert_eq!(parse_pe(&pe[..0x50]), None);
    }

    #[test]
    fn scans_a_folder() {
        let dir = std::env::temp_dir().join(format!("orion-dep-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("resources")).unwrap();
        std::fs::write(
            dir.join("orion.exe"),
            build_pe(&["KERNEL32.dll"], &[], false),
        )
        .unwrap();
        std::fs::write(dir.join("OPENFOAM-NOTICE.txt"), "notice").unwrap();
        let clean = scan(&dir).unwrap();
        assert_eq!((clean.files, clean.executables), (2, 1));
        assert!(clean.findings.is_empty());

        std::fs::write(dir.join("resources/app.asar"), "x").unwrap();
        let dirty = scan(&dir).unwrap();
        assert_eq!(dirty.findings.len(), 1);
        assert_eq!(dirty.findings[0].file, "resources/app.asar");
        assert!(dirty.render().contains("1 forbidden components"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(scan(&dir).is_err());
    }
}
