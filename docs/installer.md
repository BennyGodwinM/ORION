# Windows installer (VER-08)

ORION ships as a per-user Inno Setup 6 installer, `orion-<version>-setup.exe`, built from
[`installer/orion.iss`](../installer/orion.iss) by the
[Windows installer workflow](../.github/workflows/installer.yml).

## What it installs

`%LOCALAPPDATA%\Programs\ORION` (no administrator rights, MIL-15; an administrator can pick an
all-users install in the first dialog):

| File | What |
| --- | --- |
| `orion.exe` | the application (every resource, help page and icon is compiled into it, ARC-01) |
| `OPENFOAM-NOTICE.txt` | the OpenFOAM licence and non-endorsement notice, also shown before installing (INT-20) |
| `help\` | the offline help wiki (UIX-19): HTML pages, one style sheet and two scripts for the browser, built by `cargo run -p wiki -- build target\help` before the installer is compiled |
| `THIRD-PARTY-LICENCES.txt` | the licence list the About window shows |
| `RELEASE-NOTES.md` | `CHANGELOG.md` |
| `unins000.exe`, `unins000.dat` | the uninstaller |

plus a Start menu shortcut (and a desktop shortcut when chosen) and a per-user Apps & features
entry. OpenFOAM and WSL2 are not installed (ARC-02 excludes them); the notice page says how to get
them.

**Example cases** (UIX-21) are an optional component, selected by default in a full
installation. Setup unpacks them into the `examples` folder of the installation from the pack file
`orion-examples-<version>.7z` that ships beside the setup program; without that file the
installation goes on without examples. The workflow builds the pack from `docs/examples/pack/`,
checks it (`cargo run -p example-pack -- check`), and compares the installed files with it. Building
the installer needs Inno Setup 6.5 or later (`extractarchive`).

The uninstaller removes exactly those files. Projects, cases and `%APPDATA%\ORION` (settings,
logs, recovery files) stay on the disk (VER-08).

## Building it

- **On GitHub:** run the "Windows installer" workflow (Actions > Windows installer > Run
  workflow), or push a tag `v<version>` matching `Cargo.toml`. A tag also publishes a GitHub
  release. The workflow also runs for non-draft pull requests that change `installer/`.
- **Locally on Windows:**
  `cargo build --release -p app --bin orion`, then
  `iscc /DAppVersion=0.1.0 installer\orion.iss` (the version `orion --version` prints). The
  installer is written to `target\installer`.

## What the workflow checks

| Requirement | Check |
| --- | --- |
| ARC-01 | `spec-check dependency-scan` on the setup folder and on the installed folder: no Python, .NET, Java or Electron file, no managed (.NET) executable, no executable importing a runtime DLL |
| ARC-02, UIX-38 | `spec-check install-size` on the installed folder |
| MIL-15 | silent `/CURRENTUSER` install with no elevation; per-user uninstall entry |
| VER-08 | the installed `orion.exe --version` matches; the installed ORION writes a real pipe case into Documents; silent uninstall leaves no program file, shortcut or uninstall entry, and the case and `%APPDATA%\ORION` are unchanged |
| MIL-14 | `orion version-description` of the installer and `orion.exe`, plus `SHA256SUMS.txt`, in the `orion-installer` artifact |
| VER-21 | builds an update package (`orion-<v>-update.zip`) and a signed manifest (`orion-<v>-manifest.json` + `.sig`) in the same run, verifies the signature with the public key only, and compares every manifest hash with the file's SHA-256 by an independent tool |
| VER-16 | signs `orion.exe` and the installer when the `WINDOWS_CERT_PFX` (base64 PFX) and `WINDOWS_CERT_PASSWORD` repository secrets are set; no certificate exists yet, so builds are unsigned and SmartScreen will warn |

`cargo test -p spec-check --test installer_script` checks the script and the workflow on every
platform (notice text equals the About window's, no administrator-only paths, no
`[UninstallDelete]`, every source file exists, the version is never typed into the script).

## Not done yet

- Code signing (VER-16): needs a certificate.
- The uninstaller (`unins000.exe`) is not signed even with a certificate; that needs Inno's
  `SignTool` setting.
- The release signing key: create it once with `cargo run -p release-update -- keygen`, store the
  `secret=` value as the repository secret `ORION_RELEASE_KEY`, and keep the `public=` value for
  the key built into ORION. Without the secret, a tag release fails on purpose and other runs sign
  with a throwaway key (the step summary says so).
- The update check and install are in the application (Help > About > Check for Updates,
  VER-22..24). The release build reads the public key from `ORION_UPDATE_PUBLIC_KEY`, which the
  installer workflow derives from `ORION_RELEASE_KEY`; a build without it trusts no update. An
  in-app install on a real Windows installation has not been tried, and a per-machine install
  needs write access to the install folder.
- The clean-machine MIL-15 run with a file-system monitor.
