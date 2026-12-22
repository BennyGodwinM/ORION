"""Starts the virtual display and ORION for a recording (see README.md)."""
import os, pathlib, subprocess, time


def env_vars(work):
    work = pathlib.Path(work)
    home = work / "home"
    cfg = home / ".config"
    (cfg / "xdg-desktop-portal").mkdir(parents=True, exist_ok=True)
    (cfg / "xdg-desktop-portal" / "portals.conf").write_text("[preferred]\ndefault=gtk\n")
    (work / "Documents").mkdir(parents=True, exist_ok=True)
    (cfg / "user-dirs.dirs").write_text(f'XDG_DOCUMENTS_DIR="{work / "Documents"}"\n')
    e = dict(os.environ, XDG_DOCUMENTS_DIR=str(work / "Documents"), DISPLAY=":99", HOME=str(home), XDG_CONFIG_HOME=str(cfg),
             VK_ICD_FILENAMES="/opt/lavapipe/lvp_icd.json",
             OMPI_ALLOW_RUN_AS_ROOT="1", OMPI_ALLOW_RUN_AS_ROOT_CONFIRM="1",
             OMPI_MCA_rmaps_base_oversubscribe="1")
    return e


def cleanup():
    """Stops everything a previous recording left running (ORION, portals, bus, ffmpeg, display)."""
    for pat in ("orion --app-data", "xdg-desktop-portal", "dbus-daemon", "ffmpeg -v error -y -f x11grab"):
        subprocess.run(["pkill", "-f", pat], check=False)
    subprocess.run(["pkill", "-x", "Xvfb"], check=False)
    time.sleep(1.5)


def start_display(size="1600x900x24"):
    subprocess.run(["pkill", "-x", "Xvfb"], check=False)
    time.sleep(0.5)
    subprocess.Popen(["Xvfb", ":99", "-screen", "0", size, "-nolisten", "tcp"],
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    time.sleep(1.5)


def launch_orion(work, orion_bin, cwd=None, extra_env=None):
    """ORION on :99 under its own session bus with the file-dialog portal. Returns the window id."""
    work = pathlib.Path(work)
    e = env_vars(work)
    if extra_env:
        e.update(extra_env)
    app_data = work / "appdata"
    import shutil
    shutil.rmtree(app_data, ignore_errors=True)
    subprocess.run(["pkill", "-f", "orion --app-data"], check=False)
    time.sleep(0.5)
    cmd = ("/usr/libexec/xdg-desktop-portal-gtk & /usr/libexec/xdg-desktop-portal & sleep 1; "
           f"exec {orion_bin} --app-data {app_data}")
    log = open(work / "orion.log", "w")
    subprocess.Popen(["dbus-run-session", "--", "bash", "-c", cmd], env=e, cwd=cwd or work,
                     stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
    for _ in range(60):
        time.sleep(0.5)
        r = subprocess.run(["xdotool", "search", "--name", "ORION"], env=e, capture_output=True, text=True)
        if r.stdout.split():
            wid = r.stdout.split()[0]
            time.sleep(2)
            subprocess.run(["xdotool", "windowmove", wid, "0", "0", "windowsize", wid, "1600", "900",
                            "windowfocus", wid], env=e)
            time.sleep(2)
            return wid
    raise RuntimeError("ORION window did not appear; see orion.log")
