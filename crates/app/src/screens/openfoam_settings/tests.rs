//! Settings > OpenFOAM driven through real `egui::Context` frames and the fixture probe
//! (`stub_backend::FixtureProbe`, the same `InstallationProbe` interface as the real `wsl.exe`
//! one). Real-WSL2 detection is covered by `crates/wsl2-bridge/tests/real_wsl.rs`.

use super::*;
use stub_backend::FixtureProbe;
use wsl2_bridge::OpenFoamVersion;

const SCREEN: egui::Vec2 = egui::vec2(1280.0, 900.0);

fn screen_with(probe: &FixtureProbe, choice: OpenFoamChoice) -> OpenFoamSettings {
    OpenFoamSettings::new(Arc::new(probe.clone()), choice)
}

fn frame(
    ctx: &egui::Context,
    s: &mut OpenFoamSettings,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, SettingsAction) {
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
        events,
        ..Default::default()
    };
    s.filter_modal_input(&mut input);
    let mut action = SettingsAction::default();
    let output = ctx.run(input, |ctx| {
        action = s.render(ctx);
    });
    (output, action)
}

fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
    match shape {
        egui::Shape::Text(t) => out.push((
            t.galley.text().to_string(),
            t.galley.rect.translate(t.pos.to_vec2()),
        )),
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
        _ => {}
    }
}

fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    let mut out = Vec::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, &mut out);
    }
    out
}

fn text_list(output: &egui::FullOutput) -> Vec<String> {
    texts(output).into_iter().map(|(t, _)| t).collect()
}

fn shows(output: &egui::FullOutput, text: &str) -> bool {
    text_list(output).iter().any(|t| t == text)
}

/// Runs frames until the background work is done and the window has settled; returns the last
/// frame and whether any frame reported a choice change.
fn settle(ctx: &egui::Context, s: &mut OpenFoamSettings) -> (egui::FullOutput, bool) {
    let mut changed = false;
    for _ in 0..400 {
        let (_, action) = frame(ctx, s, vec![]);
        changed |= action.choice_changed;
        if !s.is_busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!s.is_busy(), "background work never finished");
    // Frames until two in a row paint the same texts at the same places: a window that just
    // grew (and re-centred) has finished laying out, so a click lands where it was aimed.
    let mut last = frame(ctx, s, vec![]);
    for _ in 0..50 {
        let next = frame(ctx, s, vec![]);
        changed |= next.1.choice_changed;
        let same = texts(&next.0) == texts(&last.0);
        last = next;
        if same {
            break;
        }
    }
    (last.0, changed)
}

fn click(ctx: &egui::Context, s: &mut OpenFoamSettings, last: &egui::FullOutput, label: &str) {
    let pos = texts(last)
        .into_iter()
        .find(|(t, _)| t == label)
        .unwrap_or_else(|| panic!("{label:?} not on screen: {:?}", text_list(last)))
        .1
        .center();
    frame(ctx, s, vec![egui::Event::PointerMoved(pos)]);
    // One idle frame, as a person's press never follows their pointer's arrival at once: the
    // button's tooltip takes its place beside the button in it.
    frame(ctx, s, vec![]);
    for pressed in [true, false] {
        frame(
            ctx,
            s,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
}

fn row(version: &str, path: &str) -> String {
    format!("{version}   {path}")
}

fn chosen_row(version: &str, path: &str) -> String {
    format!("{version}   {path}   (chosen)")
}

/// TOR-04-pSBKRkN: with v2406 at /usr/lib/openfoam/openfoam2406 and 11 at /opt/openfoam11 in
/// "Ubuntu", opening S-07 lists "Ubuntu" and, under it, both installations with their
/// versions — no path typed. It shows "Looking for…" while it looks.
#[test]
fn test_tor_04_psbkrkn_lists_distribution_and_both_installations() {
    let probe = FixtureProbe::reference();
    // WSL2 takes a moment to answer: the loading state shows meanwhile.
    probe.set_delay(std::time::Duration::from_millis(400));
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    let ctx = egui::Context::default();
    s.open_screen(None);
    let loading = (0..5).any(|_| shows(&frame(&ctx, &mut s, vec![]).0, LOADING_TEXT.get()));
    assert!(loading, "the loading state shows while detection runs");
    assert!(s.is_busy());
    let (out, _) = settle(&ctx, &mut s);
    let painted = text_list(&out);
    assert!(shows(&out, SETTINGS_TITLE.get()), "{painted:?}");
    let ubuntu = texts(&out)
        .into_iter()
        .find(|(t, _)| t == "Ubuntu")
        .unwrap()
        .1;
    for expected in [
        row("OpenFOAM v2406", "/usr/lib/openfoam/openfoam2406"),
        row("OpenFOAM 11", "/opt/openfoam11"),
    ] {
        let (_, rect) = texts(&out)
            .into_iter()
            .find(|(t, _)| *t == expected)
            .unwrap_or_else(|| panic!("{expected:?} not listed: {painted:?}"));
        assert!(
            rect.min.y > ubuntu.min.y,
            "{expected} is listed under Ubuntu"
        );
    }
}

/// TOR-04-YAONFMQ: S-07 open with only v2406; OpenFOAM 11 is then installed and "Refresh"
/// finds it.
#[test]
fn test_tor_04_yaonfmq_refresh_finds_a_new_installation() {
    let probe =
        FixtureProbe::new().with_install("Ubuntu", "/usr/lib/openfoam/openfoam2406", "v2406");
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    assert!(!shows(&out, &row("OpenFOAM 11", "/opt/openfoam11")));

    probe.install("Ubuntu", "/opt/openfoam11", "11");
    click(&ctx, &mut s, &out, REFRESH_LABEL.get());
    let (out, _) = settle(&ctx, &mut s);
    assert!(
        shows(&out, &row("OpenFOAM 11", "/opt/openfoam11")),
        "{:?}",
        text_list(&out)
    );
}

/// TOR-04-Vu65wfm: "Browse…" on \\wsl.localhost\Ubuntu\home\cfd\OpenFOAM\OpenFOAM-11 adds
/// "OpenFOAM 11" at /home/cfd/OpenFOAM/OpenFOAM-11 under "Ubuntu".
#[test]
fn test_tor_04_vu65wfm_browse_adds_a_non_standard_installation() {
    let probe =
        FixtureProbe::reference().with_install("Ubuntu", "/home/cfd/OpenFOAM/OpenFOAM-11", "11");
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    s.folder_picker = Box::new(|| {
        Some(PathBuf::from(
            r"\\wsl.localhost\Ubuntu\home\cfd\OpenFOAM\OpenFOAM-11",
        ))
    });
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    assert!(!shows(
        &out,
        &row("OpenFOAM 11", "/home/cfd/OpenFOAM/OpenFOAM-11")
    ));
    click(&ctx, &mut s, &out, BROWSE_LABEL.get());
    let (out, _) = settle(&ctx, &mut s);
    let added = texts(&out)
        .into_iter()
        .find(|(t, _)| *t == row("OpenFOAM 11", "/home/cfd/OpenFOAM/OpenFOAM-11"))
        .unwrap_or_else(|| panic!("not listed: {:?}", text_list(&out)));
    let ubuntu = texts(&out)
        .into_iter()
        .find(|(t, _)| t == "Ubuntu")
        .unwrap()
        .1;
    assert!(added.1.min.y > ubuntu.min.y);
    assert_eq!(
        s.pending,
        Some(OpenFoamInstallation::new(
            "Ubuntu",
            "/home/cfd/OpenFOAM/OpenFOAM-11",
            OpenFoamVersion::V11
        ))
    );
}

/// TOR-04-N2PnXRl: a folder with no etc/bashrc is refused with the named problem and fix, and
/// nothing is added.
#[test]
fn test_tor_04_n2pnxrl_browse_refuses_a_folder_without_bashrc() {
    let probe = FixtureProbe::reference();
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    s.folder_picker = Box::new(|| Some(PathBuf::from(r"\\wsl.localhost\Ubuntu\home\cfd\notes")));
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    let before = s.listed_installations();
    click(&ctx, &mut s, &out, BROWSE_LABEL.get());
    let (out, _) = settle(&ctx, &mut s);
    assert!(shows(&out, NO_BASHRC_TEXT.get()), "{:?}", text_list(&out));
    assert_eq!(
        NO_BASHRC_TEXT,
        "That folder is not an OpenFOAM installation: it has no etc/bashrc. Choose the folder \
         that contains etc/bashrc."
    );
    assert_eq!(s.listed_installations(), before, "nothing added");
    assert!(s.pending_added.is_empty());
}

/// TOR-04-ADOwizv: a Windows folder (C:\OpenFOAM) is refused with the named problem and fix,
/// and nothing is added.
#[test]
fn test_tor_04_adowizv_browse_refuses_a_windows_folder() {
    let probe = FixtureProbe::reference();
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    s.folder_picker = Box::new(|| Some(PathBuf::from(r"C:\OpenFOAM")));
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    let before = s.listed_installations();
    click(&ctx, &mut s, &out, BROWSE_LABEL.get());
    let (out, _) = settle(&ctx, &mut s);
    assert!(shows(&out, NOT_IN_WSL_TEXT.get()), "{:?}", text_list(&out));
    assert_eq!(
        NOT_IN_WSL_TEXT,
        r"That folder is not inside a WSL2 distribution. Choose a folder under \\wsl.localhost\<distribution>\."
    );
    assert_eq!(s.listed_installations(), before);
}

/// TOR-04-jhW5K1V (screen half): a folder whose Linux name holds shell characters (shown by
/// WSL as U+F03E for `>`) is added with its exact Linux path — the same string the bridge
/// later passes as a positional parameter.
#[test]
fn test_tor_04_jhw5k1v_browse_keeps_the_exact_linux_path() {
    let hostile = "/tmp/sf-inj/OF$(id>/tmp/orion-injected)/OpenFOAM-11";
    let probe = FixtureProbe::reference().with_install("Ubuntu", hostile, "11");
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    s.folder_picker = Box::new(|| {
        Some(PathBuf::from(
            "\\\\wsl.localhost\\Ubuntu\\tmp\\sf-inj\\OF$(id\u{F03E}\\tmp\\orion-injected)\\OpenFOAM-11",
        ))
    });
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    click(&ctx, &mut s, &out, BROWSE_LABEL.get());
    settle(&ctx, &mut s);
    assert_eq!(s.pending.as_ref().unwrap().path, hostile);
    assert!(s.save());
    assert_eq!(
        s.choice.chosen.as_ref().unwrap().bashrc(),
        format!("{hostile}/etc/bashrc")
    );
}

/// TOR-04-AIcOrC3: no WSL2 distribution — the screen says what is missing and what to do, and
/// shows "Refresh".
#[test]
fn test_tor_04_aicorc3_no_distribution() {
    let probe = FixtureProbe::new();
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    assert!(shows(
        &out,
        "No WSL2 distribution was found. Install a WSL2 distribution such as Ubuntu and \
         OpenFOAM in it, then choose Refresh."
    ));
    assert!(shows(&out, REFRESH_LABEL.get()));
}

/// TOR-04-egM57yq: a distribution with no OpenFOAM — named, with the fix, and "Refresh".
#[test]
fn test_tor_04_egm57yq_distribution_without_openfoam() {
    let probe = FixtureProbe::new().with_distribution("Ubuntu");
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    assert!(
        shows(
            &out,
            "No OpenFOAM installation was found in WSL2 distribution 'Ubuntu'. Install \
             OpenFOAM v2406 or OpenFOAM 11 in it, then choose Refresh."
        ),
        "{:?}",
        text_list(&out)
    );
    assert!(shows(&out, REFRESH_LABEL.get()));
}

/// TOR-04-wjEjkTu: 11 was chosen and has been removed while v2406 remains — S-07 names it
/// missing, at startup and after Refresh, and never shows v2406 as chosen.
#[test]
fn test_tor_04_wjejktu_missing_chosen_is_named_and_not_replaced() {
    let probe =
        FixtureProbe::new().with_install("Ubuntu", "/usr/lib/openfoam/openfoam2406", "v2406");
    let eleven = OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11);
    let mut s = screen_with(
        &probe,
        OpenFoamChoice {
            chosen: Some(eleven.clone()),
            added: Vec::new(),
        },
    );
    let ctx = egui::Context::default();
    // "When the application starts": detection runs before the screen is opened.
    s.start_detection();
    let (_, changed) = settle(&ctx, &mut s);
    assert!(!changed);
    s.open_screen(None);
    for pass in ["start", "refresh"] {
        let (out, changed) = settle(&ctx, &mut s);
        assert!(!changed, "{pass}");
        assert!(
            shows(
                &out,
                "The chosen OpenFOAM installation 'Ubuntu:11' at /opt/openfoam11 is missing. \
                 Choose another installation."
            ),
            "{pass}: {:?}",
            text_list(&out)
        );
        assert!(!shows(
            &out,
            &chosen_row("OpenFOAM v2406", "/usr/lib/openfoam/openfoam2406")
        ));
        assert_eq!(s.choice.chosen, Some(eleven.clone()), "{pass}");
        if pass == "start" {
            click(&ctx, &mut s, &out, REFRESH_LABEL.get());
        }
    }
}

/// TOR-04-bUeOlDv (screen half): with nothing chosen and exactly one installation found,
/// detection chooses it and reports the change; with two found, nothing is chosen.
#[test]
fn test_tor_04_bueoldv_single_installation_is_chosen_automatically() {
    let probe =
        FixtureProbe::new().with_install("Ubuntu", "/usr/lib/openfoam/openfoam2406", "v2406");
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    let ctx = egui::Context::default();
    assert_eq!(s.usable(), Err(Refusal::StillLooking));
    s.start_detection();
    let (_, changed) = settle(&ctx, &mut s);
    assert!(changed);
    let v2406 = OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    assert_eq!(s.choice.chosen, Some(v2406.clone()));
    assert_eq!(s.usable(), Ok(v2406));
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    assert!(shows(
        &out,
        &chosen_row("OpenFOAM v2406", "/usr/lib/openfoam/openfoam2406")
    ));

    let mut two = screen_with(&FixtureProbe::reference(), OpenFoamChoice::default());
    two.start_detection();
    let (_, changed) = settle(&ctx, &mut two);
    assert!(!changed);
    assert_eq!(two.choice.chosen, None);
    assert_eq!(two.usable(), Err(Refusal::NoneChosen));
}

/// TOR-04-WjjeUwT (screen half): choosing OpenFOAM 11 and saving makes it the chosen
/// installation and reports the change for the app to persist (the relaunch half is in
/// `gui/tests.rs`).
#[test]
fn test_tor_04_wjjeuwt_choose_and_save() {
    let v2406 = OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    let mut s = screen_with(
        &FixtureProbe::reference(),
        OpenFoamChoice {
            chosen: Some(v2406),
            added: Vec::new(),
        },
    );
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    assert!(shows(
        &out,
        &chosen_row("OpenFOAM v2406", "/usr/lib/openfoam/openfoam2406")
    ));
    click(&ctx, &mut s, &out, &row("OpenFOAM 11", "/opt/openfoam11"));
    let (out, _) = settle(&ctx, &mut s);
    let mut saved = false;
    let pos = texts(&out)
        .into_iter()
        .find(|(t, _)| t == SAVE_LABEL)
        .unwrap()
        .1
        .center();
    frame(&ctx, &mut s, vec![egui::Event::PointerMoved(pos)]);
    frame(&ctx, &mut s, vec![]);
    for pressed in [true, false] {
        let (_, action) = frame(
            &ctx,
            &mut s,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        saved |= action.choice_changed;
    }
    assert!(saved);
    assert_eq!(
        s.choice.chosen,
        Some(OpenFoamInstallation::new(
            "Ubuntu",
            "/opt/openfoam11",
            OpenFoamVersion::V11
        ))
    );
}

/// UX Baseline "Keyboard & focus": focus moves into the dialog (Close, the safe control), Tab
/// stays inside it, and Escape closes it and returns focus to the control that opened it.
#[test]
fn test_settings_dialog_focus_and_escape() {
    let mut s = screen_with(&FixtureProbe::reference(), OpenFoamChoice::default());
    let ctx = egui::Context::default();
    let invoker = egui::Id::new("invoker");
    s.open_screen(Some(invoker));
    settle(&ctx, &mut s);
    let focused = ctx.memory(|m| m.focused());
    assert!(focused.is_some(), "focus moved into the dialog");
    for _ in 0..10 {
        frame(
            &ctx,
            &mut s,
            vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(
            ctx.memory(|m| m.focused()).is_some(),
            "Tab never leaves the dialog"
        );
    }
    frame(
        &ctx,
        &mut s,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(!s.open);
    assert_eq!(ctx.memory(|m| m.focused()), Some(invoker));
}

/// TOR-04-b66ezBU / oIYjuop / GAvLFt0: the refusal banners carry the exact TOR sentences and
/// the "Open Settings" action.
#[test]
fn test_refusal_banner_texts() {
    assert_eq!(
        Refusal::NoneChosen.banner().display_text(),
        "No OpenFOAM installation is chosen. Open Settings > OpenFOAM to choose one."
    );
    assert_eq!(
        Refusal::NoneFound.banner().display_text(),
        "No OpenFOAM installation was found in WSL2. Open Settings > OpenFOAM to add one."
    );
    let eleven = OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11);
    assert_eq!(
        Refusal::ChosenMissing(eleven).banner().display_text(),
        "The chosen OpenFOAM installation 'Ubuntu:11' is missing. Open Settings > OpenFOAM to \
         choose another."
    );
    for r in [
        Refusal::NoneChosen,
        Refusal::NoneFound,
        Refusal::StillLooking,
    ] {
        assert!(r.banner().opens_settings());
    }
}

/// A distribution that cannot be looked inside (its disk is missing) is named with the next
/// action; the others are still listed.
#[test]
fn test_failing_distribution_is_named() {
    let probe = FixtureProbe::reference();
    probe.fail_distribution("OpenFOAM", "Failed to attach disk");
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    assert!(shows(
        &out,
        "Could not look inside WSL2 distribution 'OpenFOAM' (Failed to attach disk). Start it \
         with 'wsl -d OpenFOAM' in a terminal to see why, then choose Refresh."
    ));
    assert!(shows(&out, &row("OpenFOAM 11", "/opt/openfoam11")));
}

/// TOR-04-Vu65wfm through Save (review fix): an installation added with Browse… and saved is
/// the chosen, present installation at once — `usable()` gives it, nothing names it missing —
/// and after a relaunch (a fresh screen re-checking it where it was added) it still is; once
/// its folder is gone, it is named missing.
#[test]
fn test_tor_04_vu65wfm_browsed_and_saved_installation_is_usable() {
    let browsed = OpenFoamInstallation::new(
        "Ubuntu",
        "/home/cfd/OpenFOAM/OpenFOAM-11",
        OpenFoamVersion::V11,
    );
    let probe =
        FixtureProbe::reference().with_install("Ubuntu", "/home/cfd/OpenFOAM/OpenFOAM-11", "11");
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    s.folder_picker = Box::new(|| {
        Some(PathBuf::from(
            r"\\wsl.localhost\Ubuntu\home\cfd\OpenFOAM\OpenFOAM-11",
        ))
    });
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    click(&ctx, &mut s, &out, BROWSE_LABEL.get());
    let (out, _) = settle(&ctx, &mut s);
    click(&ctx, &mut s, &out, SAVE_LABEL.get());
    let (out, _) = settle(&ctx, &mut s);
    assert_eq!(s.choice.chosen, Some(browsed.clone()));
    assert_eq!(s.choice.added, vec![browsed.clone()]);
    assert_eq!(s.chosen_missing(), None);
    assert_eq!(s.usable(), Ok(browsed.clone()));
    assert!(shows(
        &out,
        &chosen_row("OpenFOAM 11", "/home/cfd/OpenFOAM/OpenFOAM-11")
    ));

    // Relaunch: the saved choice, re-checked where it was added.
    let mut relaunched = screen_with(&probe, s.choice.clone());
    relaunched.start_detection();
    settle(&ctx, &mut relaunched);
    assert_eq!(relaunched.usable(), Ok(browsed.clone()));

    // The folder is removed: named missing, never silently replaced.
    probe.uninstall("Ubuntu", "/home/cfd/OpenFOAM/OpenFOAM-11");
    let mut gone = screen_with(&probe, s.choice.clone());
    gone.start_detection();
    settle(&ctx, &mut gone);
    assert_eq!(gone.usable(), Err(Refusal::ChosenMissing(browsed)));
}

/// Review fix (listing failure): when listing the WSL2 distributions fails, an installation
/// Browse… finds is still listed, and once saved it is the usable choice — not "missing" because
/// the failed listing could not show it.
#[test]
fn test_tor_04_vu65wfm_browse_works_when_listing_distributions_fails() {
    let browsed = OpenFoamInstallation::new(
        "Ubuntu",
        "/home/cfd/OpenFOAM/OpenFOAM-11",
        OpenFoamVersion::V11,
    );
    let probe =
        FixtureProbe::reference().with_install("Ubuntu", "/home/cfd/OpenFOAM/OpenFOAM-11", "11");
    probe.set_wsl_missing(true);
    let mut s = screen_with(&probe, OpenFoamChoice::default());
    s.folder_picker = Box::new(|| {
        Some(PathBuf::from(
            r"\\wsl.localhost\Ubuntu\home\cfd\OpenFOAM\OpenFOAM-11",
        ))
    });
    let ctx = egui::Context::default();
    s.open_screen(None);
    let (out, _) = settle(&ctx, &mut s);
    assert!(matches!(s.detection, DetectionState::Done(Err(_))));
    click(&ctx, &mut s, &out, BROWSE_LABEL.get());
    let (out, _) = settle(&ctx, &mut s);
    assert!(shows(
        &out,
        &row("OpenFOAM 11", "/home/cfd/OpenFOAM/OpenFOAM-11")
    ));
    click(&ctx, &mut s, &out, SAVE_LABEL.get());
    settle(&ctx, &mut s);
    assert_eq!(s.choice.chosen, Some(browsed.clone()));
    assert_eq!(s.chosen_missing(), None);
    assert_eq!(s.usable(), Ok(browsed));
}
