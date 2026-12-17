# Running as a standard user (MIL-15)

ORION installs and runs under a standard Windows user account. After installation it needs no
administrator rights and shows no elevation prompt. Defense and corporate workstations do not give
users administrator rights, so a tool that needs them cannot be deployed there.

## Where ORION writes

| Location | What | Source |
| --- | --- | --- |
| Project folders the user chooses (default: Documents) | cases, `<name>.orion.json`, change history, runs, exports | `dirs::document_dir`, file dialogs |
| `%APPDATA%\ORION` (the user's configuration folder) | settings, window layout, recent projects, logs, recovery files, keymap | `dirs::config_dir` |
| `%TEMP%` (inside the user profile) | the single-instance lock, scratch cases | `std::env::temp_dir` |
| The installation folder | nothing at run time | (the installer writes it once) |

ORION does not write to `Program Files`, `ProgramData`, the Windows folder or the registry's
machine hive, does not install a service or a scheduled task, and does not ask Windows to run
anything as administrator.

## Checks in the repository

`cargo test -p app --test standard_user` scans the shipped source and resources and fails when:

- a line names a location or call that needs administrator rights (`ProgramData`, `Program Files`,
  `System32`, `HKEY_LOCAL_MACHINE`, `requireAdministrator`, `runas`, `CreateService`, `schtasks`,
  `netsh`),
- a `dirs::` base-folder call is not one of the user-profile folders above, or
- a manifest or resource file asks for elevation.

## System test on a clean machine (not yet run)

The pass criterion of MIL-15 is a run on a clean Windows machine: sign in as a standard user,
install ORION, run the pitzDaily workflow with a file-system monitor (for example Sysinternals
Process Monitor, filter: Operation is WriteFile or CreateFile with write access, Process Name is
`orion.exe`) and check that no UAC prompt appears and that no write lands outside the folders in
the table. This needs the installer (VER-08) and a Windows machine, so MIL-15 stays *In progress*
until it has been run.
