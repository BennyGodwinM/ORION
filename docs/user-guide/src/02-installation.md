---
title: Installation
---

# Installation {#sec:installation}

ORION needs three things on the same computer: Windows, a WSL2 distribution, and an OpenFOAM installation inside that distribution. This chapter takes you from a clean Windows machine to the point where ORION shows your OpenFOAM installation in **Settings > OpenFOAM**.

::: note
ORION ships as a per-user Windows installer, `orion-<version>-setup.exe`. The installer is not code-signed yet, so Windows SmartScreen may warn when you run it. OpenFOAM and WSL2 are not part of the installer: you install them yourself (steps 1 and 2).
:::

## What you need

| Requirement | Detail |
|---|---|
| Operating system | Windows 10 version 2004 (build 19041) or later, or Windows 11, 64-bit, with WSL2 available. The installer refuses older builds. |
| Display | At least 1024 by 768 pixels. The window refuses to shrink below this size. A GPU with DirectX 12 or Vulkan support draws the 3D view. |
| WSL2 distribution | A WSL2 distribution such as Ubuntu. WSL version 1 distributions are not supported; ORION lists WSL2 distributions only. |
| OpenFOAM | OpenFOAM v2406 or OpenFOAM 11, installed inside the distribution. Other releases are detected but rejected with the message `That folder holds <version>, which ORION does not drive. Choose an OpenFOAM v2406 or OpenFOAM 11 installation.` |
| MPI | An MPI runtime (`mpirun`) in the distribution, if you want to mesh or solve on more than one core. OpenFOAM packages normally pull it in. |
| Disk space | A few gigabytes for OpenFOAM, and room for cases. Meshes of tens of millions of cells need many gigabytes per run. |
| Network | Needed only to download Windows features, the distribution and OpenFOAM. ORION itself never uses the network. |
| Administrator rights | None for ORION. The installer installs for the current user. Installing WSL2 itself may need them once. |

: What you need. {#tbl:02-1-what-you-need}

::: warning
The WSL2 and OpenFOAM steps below follow Microsoft's standard WSL procedure and the OpenFOAM projects' package instructions as of this writing. If a vendor page differs from this chapter, follow the vendor page.
:::

## Step 1: Install WSL2 and a distribution

1. Open **Windows Terminal** or **Command Prompt** as a normal user.
2. Install WSL with Ubuntu:

   ```
   wsl --install -d Ubuntu
   ```

3. Restart Windows if the installer asks you to.
4. Start **Ubuntu** from the Start menu once. It asks for a Linux user name and password. Choose any; they are only used inside the distribution.
5. Confirm that the distribution runs as WSL version 2:

   ```
   wsl --list --verbose
   ```

   The `VERSION` column must show `2` for the distribution.

If the column shows `1`, convert it with `wsl --set-version Ubuntu 2`.

**How you know it worked.** `wsl --list --verbose` lists your distribution with version 2. If WSL is not installed at all, ORION later reports `WSL is not installed on this computer, so no OpenFOAM installation can be found...` and the headless command prints a similar line.

## Step 2: Install OpenFOAM in the distribution

Install the OpenFOAM release you want inside Ubuntu (not in Windows). You may install both releases side by side; ORION lets you choose between them.

Open the Ubuntu terminal and follow the instructions of the OpenFOAM project that publishes the release:

- **OpenFOAM v2406** (ESI/OpenCFD): use the apt repository described at `openfoam.com` and install the package `openfoam2406-default`. The usual result is a folder `/usr/lib/openfoam/openfoam2406`.
- **OpenFOAM 11** (OpenFOAM Foundation): use the apt repository described at `openfoam.org` and install the package `openfoam11`. The usual result is a folder `/opt/openfoam11`.

ORION searches exactly these places inside every WSL2 distribution:

- `/usr/lib/openfoam/openfoam*`
- `/opt/openfoam*`

In each folder it reads `etc/bashrc` and asks OpenFOAM for its `WM_PROJECT_VERSION`. Only the versions `v2406` and `11` are accepted. If you installed OpenFOAM somewhere else, for example in your home folder, use **Browse…** in Settings > OpenFOAM (@sec:settings-openfoam).

**How you know it worked.** In the Ubuntu terminal, source the environment file and run a solver with `-help`:

```
source /usr/lib/openfoam/openfoam2406/etc/bashrc
simpleFoam -help
```

For OpenFOAM 11 use `source /opt/openfoam11/etc/bashrc` and `foamRun -help`. Both print usage text and return to the prompt.

::: tip
You do not need to source `etc/bashrc` yourself for ORION. The application sources it for every program it starts. The commands above are only a check.
:::

## Step 3: Install ORION

Run `orion-<version>-setup.exe`. The wizard has these pages:

1. **Install mode.** The first dialog asks for whom to install. Choose the current-user option: it installs into `%LOCALAPPDATA%\Programs\ORION` and needs no administrator rights. The all-users option asks for administrator rights.
2. **Destination.** The folder to install into. Keep the default unless you have a reason.
3. **Information.** The OpenFOAM licence and non-endorsement notice is shown before anything is copied. It is the same text as in **Help > About ORION**.
4. **Tasks.** One optional task: a desktop shortcut (off by default). A Start menu shortcut is always made.
5. **Finish.** A check box starts ORION.

The installer copies these files and nothing else:

| File | What it is |
|---|---|
| `orion.exe` | The application. Every resource, help page and icon is inside it. |
| `orion-step.exe` | The STEP reader (OpenCASCADE), a separate program that `orion.exe` starts when you import a STEP file. A crash on a bad STEP file cannot take the window down. |
| `OPENFOAM-NOTICE.txt` | The OpenFOAM notice. |
| `THIRD-PARTY-LICENCES.txt` | The licence list that the About window shows. |
| `RELEASE-NOTES.md` | The changelog. |
| `unins000.exe`, `unins000.dat` | The uninstaller. |

: What the installer installs. {#tbl:02-3-installer-files}

There is no Python, .NET, Java or Electron runtime to install.

For a managed deployment, the installer takes the standard Inno Setup switches. For example, `orion-0.1.0-setup.exe /CURRENTUSER /VERYSILENT /NORESTART` installs for the current user with no pages.

::: note
Building from source is for developers: `cargo build --release` produces `target\release\orion.exe`. A STEP import needs `orion-step.exe` beside it, built with `cargo build --release -p step-import --features occt --bin orion-step`. That compiles OpenCASCADE and takes 30 to 60 minutes the first time.
:::

## Step 4: Start ORION

Start ORION from the Start menu (or the desktop shortcut).

On the first start:

1. A window titled `ORION — Geometry Workspace` opens on the **Geometry** tab, and a five-card tour (**Tour: step 1 of 5**) walks through the six steps. **Next** and **Back** move through it, **Skip tour** or Escape ends it, and it never shows again once it has ended.
2. In the background, ORION looks for OpenFOAM installations in every WSL2 distribution. This takes a few seconds. While it runs, **Settings > OpenFOAM** shows `Looking for WSL2 distributions and OpenFOAM installations…`.
3. If exactly one installation is found, ORION chooses it for you. If several are found, you choose one yourself (below).
4. If none is found, a dialog **Set up OpenFOAM** opens (below).

Only one ORION window can run at a time. Starting it a second time brings the existing window to the front and restores it. If the existing window is frozen, the second start reports `ORION is already running, but its window did not respond.` and tells you to close the first copy (end it in Task Manager if no window is open) and start again.

## Step 5: The first-run check

ORION checks the prerequisites by itself. When the search at start-up finishes with no OpenFOAM installation, the dialog **Set up OpenFOAM** opens over the window. It says what is missing (WSL2 or a distribution; or OpenFOAM v2406 or OpenFOAM 11 in the distributions), lists the steps to fix it, and has three buttons.

If a project is already open or waiting to be recovered, the dialog does not open by itself, so that it does not take the keyboard. It opens the first time you try to mesh or run, and you can open it at any time with **Help > Set Up OpenFOAM…**.

The buttons:

| Button | What it does |
|---|---|
| **Check again** | Runs the search again. The dialog closes by itself once an installation is found. |
| **Choose a folder in Settings** | Opens **Settings > OpenFOAM**, where **Browse…** adds an installation in another folder. |
| **Not now** | Closes the dialog. This is the safe default and Escape does the same. |

![The OpenFOAM check on first run, showing the installations that were found.](img/screens/first-run-check-dark.png){#fig:first-run-check width=90%}

ORION installs nothing and downloads nothing for you: the dialog names the commands and the official pages, and you run them.

You can also run the check at any time:

1. Choose **File > Settings…**.
2. Wait for the list to finish loading.
3. Read the result.

| What the dialog shows | Meaning | What to do |
|---|---|---|
| A row such as `OpenFOAM v2406   /usr/lib/openfoam/openfoam2406   (chosen)` under your distribution | The installation was found and chosen. | Click **Close**. You are ready. |
| Rows without `(chosen)` | Found, but not chosen because there is more than one. | Select the one you want and click **Save**. |
| `No WSL2 distribution was found. Install a WSL2 distribution such as Ubuntu and OpenFOAM in it, then choose Refresh.` | WSL has no distribution. | Do Step 1, then click **Refresh**. |
| `No OpenFOAM installation was found in WSL2 distribution '<d>'. Install OpenFOAM v2406 or OpenFOAM 11 in it, then choose Refresh.` | The distribution exists but has no OpenFOAM in a standard place. | Do Step 2, or use **Browse…**, then click **Refresh**. |
| `WSL is not installed on this computer, so no OpenFOAM installation can be found...` | `wsl.exe` is missing. | Install WSL (Step 1). |

: Step 5: The first-run check. {#tbl:02-2-step-4-the-first-run-check}

If you try to mesh or run before an installation is chosen, the screen shows a banner with an **Open Settings** button instead. The four banners are:

- `No OpenFOAM installation is chosen.` / `Open Settings > OpenFOAM to choose one.`
- `No OpenFOAM installation was found in WSL2.` / `Open Settings > OpenFOAM to add one.`
- `The chosen OpenFOAM installation '<key>' is missing.` / `Open Settings > OpenFOAM to choose another.`
- `ORION is still looking for OpenFOAM installations in WSL2.` / `Try again in a moment, or open Settings > OpenFOAM to choose one.`

The banner disappears by itself once a usable installation is chosen. You do not need to restart.

::: note
The check proves that OpenFOAM is installed and can be found. It does not run a test simulation. The 15-minute run in Chapter 3 is the practical end-to-end test.
:::

## Choosing between two installations

If both OpenFOAM v2406 and OpenFOAM 11 are installed, both appear in the list. Each installation has a key of the form `<distribution>:<version>`, for example `Ubuntu:v2406` or `Ubuntu:11`. The choice is stored in the application state file and used by:

- meshing,
- solver runs,
- the mesh-convergence study,
- headless runs (unless you override it with `--openfoam`, @sec:headless).

The two releases are driven differently. The reconstruct step after meshing is `reconstructParMesh -constant` on v2406 and `reconstructPar -constant` on OpenFOAM 11. The case files are written in each release's own layout (for example `transportProperties` for v2406 and `physicalProperties` for OpenFOAM 11). You do not have to know this, but it explains why a case written for one release does not run unchanged on the other. Re-run **Solve** after changing the chosen installation.

## Working offline

After installation, ORION works with the network disconnected. It has no update check, no licence check and no telemetry. The only external processes it starts are `wsl.exe`, programs inside your WSL2 distribution, `orion-step.exe` (for a STEP import), and Notepad (to show a log file when you click **View log**). A second launch talks to the first window over a loopback socket on your own machine, and to nothing else.

Everything it writes goes to files on your own disk (@sec:projects).

## Where ORION keeps its own files

Everything ORION keeps for itself is in your user profile:

| Location | What |
|---|---|
| `%APPDATA%\ORION\app-state.json` (and `.bak`) | Window position and size, docking layout, your OpenFOAM choice, **Settings > General** values, recent projects, saved layouts, and whether the first-start tour is done. |
| `%APPDATA%\ORION\settings.txt`, `theme.txt`, `shortcuts.txt` | The text files behind **Settings > All settings**, **Settings > Theme** and **Settings > Shortcuts** (Chapter 27). They exist once you save one of those pages. |
| `%APPDATA%\ORION\logs\orion.log` | The diagnostics log, rotated, at most 100 MB in total. |
| Your project folders (default: `Documents`) | Projects and their OpenFOAM cases (Chapter 26). |
| `%TEMP%` | The single-instance lock and the scratch case of a project that is not saved yet. |

: Where ORION writes. {#tbl:02-4-where-orion-writes}

Your projects are not stored in `%APPDATA%\ORION`. Deleting `app-state.json` resets the window and the settings to defaults and does not delete any project. ORION also reads, once, the state folder of its earlier name (`%APPDATA%\StokesFOAM`) so that an old window layout carries over.

## Uninstalling

Use **Settings > Apps > Installed apps** (**Apps & features** on Windows 10), choose **ORION v<version>** and uninstall, or run `unins000.exe` in the install folder. The uninstaller removes exactly the files the installer wrote, the Start menu entry and the desktop shortcut. It does not touch your projects, your cases or `%APPDATA%\ORION`: delete those yourself if you want them gone.

Removing ORION does not remove WSL2 or OpenFOAM. To remove them, use `wsl --unregister <distribution>` (this deletes the whole distribution and everything in it) or remove the OpenFOAM packages inside the distribution.

::: warning
`wsl --unregister` deletes the distribution's entire file system, including any OpenFOAM cases you stored inside it. Back up what you need first.
:::

## Checking the version

From a command prompt:

```
orion --version
```

prints `orion v0.1.0` and exits with code 0. The same version appears on the **ORION v0.1.0** button at the right end of the workflow bar. Clicking it opens **About ORION**, which shows the version, the current theme, the OpenFOAM licence notice, the OpenCASCADE notice and the list of open-source libraries with their licences. Press Escape or click **Close** to leave it. The first line ORION writes to its log is `ORION v0.1.0 starting`.

## If something does not work

Chapter 50 lists the messages you may see, with a cause and a fix for each. The most common installation problems are:

- OpenFOAM installed in Windows rather than in WSL2: ORION cannot use it.
- OpenFOAM installed in a non-standard folder: use **Browse…**.
- A WSL1 distribution: convert it with `wsl --set-version`.
- WSL not started: run any `wsl` command once, or open the Ubuntu app, and click **Refresh**.
- Windows SmartScreen warns about the installer: it is not code-signed yet. Check the file's SHA-256 against `SHA256SUMS.txt` that comes with the release, then choose **More info** and **Run anyway**.
