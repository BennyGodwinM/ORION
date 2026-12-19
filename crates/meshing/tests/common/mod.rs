//! Shared by the opt-in real-OpenFOAM meshing tests on Linux (`real_msh34_suggested_fix`,
//! `real_msh35_vtk_export`): closed STL bodies made here, and the `wsl.exe` shim and `C:/`
//! paths that let the runner's own WSL2 route run on a Linux machine (see
//! `real_msh18_estimate`, where this came from).
#![allow(dead_code)]

use geometry::mesh::TriangleMesh;
use geometry::patch::{Patch, PatchSet};

pub struct Tris {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

impl Tris {
    pub fn new() -> Self {
        Tris {
            vertices: Vec::new(),
            triangles: Vec::new(),
        }
    }
    pub fn vertex(&mut self, p: [f64; 3]) -> u32 {
        self.vertices.push([p[0] as f32, p[1] as f32, p[2] as f32]);
        (self.vertices.len() - 1) as u32
    }
    pub fn finish(self, name: &str) -> (TriangleMesh, PatchSet) {
        let n = self.triangles.len() as u32;
        (
            TriangleMesh {
                vertices: self.vertices,
                triangles: self.triangles,
            },
            PatchSet {
                patches: vec![Patch {
                    name: name.to_string(),
                    face_indices: (0..n).collect(),
                    kind: Default::default(),
                }],
            },
        )
    }
}

/// A closed prism: the outline `ring` (counter-clockwise in X-Y, around `centre`) extruded from
/// z = 0 to `span`, with fan end caps.
pub fn extrude(ring: &[[f64; 2]], centre: [f64; 2], span: f64) -> (TriangleMesh, PatchSet) {
    let mut t = Tris::new();
    let n = ring.len() as u32;
    for z in [0.0, span] {
        for p in ring {
            t.vertex([p[0], p[1], z]);
        }
    }
    let bottom = t.vertex([centre[0], centre[1], 0.0]);
    let top = t.vertex([centre[0], centre[1], span]);
    for k in 0..n {
        let k1 = (k + 1) % n;
        t.triangles.push([k, k1, n + k1]);
        t.triangles.push([k, n + k1, n + k]);
        t.triangles.push([bottom, k1, k]);
        t.triangles.push([top, n + k, n + k1]);
    }
    t.finish("body")
}

/// The folder the cases go in. The runner only accepts a Windows drive path (`C:/...`, which it
/// hands to WSL2 as `/mnt/c/...`), so on Linux the test makes that name resolve: `/mnt/c` and
/// `/C:` both link to `/` and the working directory is `/`, so `C:/tmp/x` is `/tmp/x` both to
/// this process and to the OpenFOAM programs the shim runs.
pub fn case_root(tag: &str) -> std::path::PathBuf {
    let leaf = format!("orion-real-{tag}-{}", std::process::id());
    #[cfg(unix)]
    {
        for link in ["/mnt/c", "/C:"] {
            if std::fs::symlink_metadata(link).is_err() {
                std::os::unix::fs::symlink("/", link)
                    .unwrap_or_else(|e| panic!("cannot create {link} -> / for the test: {e}"));
            }
        }
        std::env::set_current_dir("/").unwrap();
        std::path::PathBuf::from(format!("C:/tmp/{leaf}"))
    }
    #[cfg(not(unix))]
    {
        std::env::temp_dir().join(leaf)
    }
}

pub fn install_wsl_shim() {
    #[cfg(unix)]
    {
        let dir = std::env::temp_dir().join(format!("orion-wsl-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let on_path = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).any(|d| d.join("wsl.exe").exists()))
            .unwrap_or(false);
        if on_path {
            return;
        }
        let shim = dir.join("wsl.exe");
        std::fs::write(
            &shim,
            "#!/bin/bash\nwhile [ $# -gt 0 ]; do case \"$1\" in -d) shift 2;; --exec|-e) shift; break;; *) break;; esac; done\nexec \"$@\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![dir];
        paths.extend(std::env::split_paths(&path));
        std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
    }
}
