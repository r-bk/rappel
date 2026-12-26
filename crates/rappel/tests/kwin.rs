mod common;

use std::{fs, path::Path};

use common::{
    APP_ID, Band, focused, foreground, kwin_session, lavapipe, logged_line, logs, reference_client,
    rgb, start, start_with, wait_for_hotkey,
};
use rappel_harness::{Session, Window, reference};

const KEY_ESC: u32 = 1;
const KEY_ENTER: u32 = 28;
const KEY_A: u32 = 30;
const KEY_F12: u32 = 88;
const ABOUT: i32 = 3;
const ABOUT_TITLE: &str = "About rappel";
const MEDIUM: i32 = 2;

fn areas(session: &Session, title: &str) -> Option<[[i32; 4]; 3]> {
    session
        .eval(&format!(
            "const window = workspace.stackingOrder.find(window => window.caption === {title:?});
            const area = rect => [rect.x, rect.y, rect.width, rect.height].map(Math.round);
            window === undefined ? null : [
                area(window.frameGeometry),
                area(window.clientGeometry),
                area(window.bufferGeometry),
            ]"
        ))
        .unwrap()
}

fn click_below(session: &Session, window: &Window) {
    let x = window.x + window.width / 2;
    let y = window.y + window.height - 10;
    session.click(f64::from(x), f64::from(y)).unwrap();
}

// Exercises the hotkey through the GlobalShortcuts portal on KWin.
// Simulates a user of Plasma who confirmed rappel's F12 shortcut before,
// hides the band with it, shows it again, moves to another window and
// presses F12 once more.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn toggles_the_band_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"80%\"", "") else {
        return;
    };
    // The band shows at the top centre of the work area, with the focus.
    let mut band = Band::start(&mut session);
    // F12 hides it, and F12 again shows it with the focus.
    session.press_key(KEY_F12).unwrap();
    band.wait_hidden(&mut session);
    session.press_key(KEY_F12).unwrap();
    band.wait_shown(&mut session);
    // Another window takes the focus, and F12 gives it back to the band.
    let (client, _) = reference_client(&mut session);
    session.press_key(KEY_F12).unwrap();
    session
        .wait_for("rappel to get the focus back", |session| {
            assert!(!band.rappel.has_exited(), "rappel exited");
            assert!(!client.is_finished(), "the reference client stopped");
            focused(session, APP_ID)
        })
        .unwrap();
}

// Exercises the keyboard of the band on KWin.
// Simulates a user who types a letter and Enter into the shell.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn types_into_the_band_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"80%\"", "") else {
        return;
    };
    // The shell of the band writes the line that it reads to a file.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed.sh");
    let typed = session.dir().join("typed");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("TYPED_LOG", typed.clone().into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    wait_for_hotkey(&mut session, &mut rappel);
    session
        .wait_for("the shell to read", |_| {
            Ok(typed.with_extension("ready").exists().then_some(()))
        })
        .unwrap();
    // The letter reaches it.
    session.press_key(KEY_A).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    session
        .wait_for("the shell to write the line", |_| {
            let line = fs::read_to_string(&typed).unwrap_or_default();
            Ok((line == "a\n").then_some(()))
        })
        .unwrap();
}

// Exercises the wheel over the band on KWin.
// Simulates a user who turns the wheel one notch down and two up over a
// program that asked for reports of the mouse.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn reports_the_notches_of_the_wheel_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"80%\"", "") else {
        return;
    };
    // The program turns the reports on, prints the block that the band is
    // found by, and writes the line that it reads to a file.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wheel.sh");
    let typed = session.dir().join("typed");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("TYPED_LOG", typed.clone().into_os_string()),
    ];
    let band = Band::start_with(&mut session, vars);
    // The wheel turns over the band, and Enter ends the line.
    let (x, y) = band.block;
    session.move_pointer(f64::from(x), f64::from(y)).unwrap();
    session.scroll(1).unwrap();
    session.scroll(-2).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    let line = session
        .wait_for("the program to write the reports", |_| {
            let line = fs::read_to_string(&typed).unwrap_or_default();
            Ok(line.ends_with('\n').then_some(line))
        })
        .unwrap();
    // Each notch is a report of its own: button 65 is down, 64 is up.
    let count = |report: &str| line.matches(report).count();
    assert_eq!((count("\x1b[<65;"), count("\x1b[<64;")), (1, 2), "{line:?}");
}

// Exercises the layer surface that carries the band on KWin.
// Simulates a user who looks for the band in the task manager and the
// switcher, and who clicks a window that the band covers in part, with
// hide-on-focus-loss off.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn keeps_the_band_above_windows_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"50%\"", "") else {
        return;
    };
    let (_client, below) = reference_client(&mut session);
    let band = Band::start(&mut session);
    // Neither the task manager nor the switcher lists the band.
    let skips: [bool; 2] = session
        .eval(
            "const band = workspace.activeWindow;
            [band.skipTaskbar, band.skipSwitcher]",
        )
        .unwrap();
    assert_eq!(skips, [true, true]);
    // A click below the band reaches the window there, which takes the
    // focus.
    click_below(&session, &below);
    session
        .wait_for("the reference client to get the focus", |session| {
            focused(session, reference::APP_ID)
        })
        .unwrap();
    // The band stays above that window.
    let windows = session.windows().unwrap();
    assert_eq!(windows.last().unwrap().id, band.window.id);
    let frame = session.frame().unwrap();
    assert_eq!(rgb(frame.pixel(band.block.0, band.block.1)), foreground());
}

// Exercises the band over a fullscreen window on KWin, which keeps one with
// the focus above layer surfaces.
// Simulates a user who presses F12 while a video plays in fullscreen.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn shows_the_band_over_a_fullscreen_window_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"80%\"", "") else {
        return;
    };
    let mut band = Band::start(&mut session);
    session.press_key(KEY_F12).unwrap();
    band.wait_hidden(&mut session);
    // The reference client gets the focus and fills the monitor.
    let _client = reference_client(&mut session);
    session
        .eval::<()>("workspace.activeWindow.fullScreen = true; null")
        .unwrap();
    // The band shows above it with the focus.
    session.press_key(KEY_F12).unwrap();
    band.wait_shown(&mut session);
}

// Exercises hide-on-focus-loss on KWin, where the band learns the focus
// from the keyboard.
// Simulates a user who clicks a window below the band.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn hides_the_band_on_focus_loss_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"50%\"", "hide-on-focus-loss #true") else {
        return;
    };
    let (_client, below) = reference_client(&mut session);
    let mut band = Band::start(&mut session);
    // The click takes the focus from the band, which hides.
    click_below(&session, &below);
    band.wait_hidden(&mut session);
    // F12 shows it with the focus again.
    session.press_key(KEY_F12).unwrap();
    band.wait_shown(&mut session);
}

// Exercises the focus of the band when KWin guards the focus.
// Simulates a user who set the focus stealing prevention of Plasma to
// Medium, at which a new window does not take the focus, and who presses
// F12 while another window has it.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn takes_the_focus_at_the_medium_level_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"80%\"", "") else {
        return;
    };
    let mut band = Band::start(&mut session);
    session.press_key(KEY_F12).unwrap();
    band.wait_hidden(&mut session);
    let _client = reference_client(&mut session);
    // Write the level and have KWin read it.
    fs::write(
        session.dir().join("config/kwinrc"),
        format!("[Windows]\nFocusStealingPreventionLevel={MEDIUM}\n"),
    )
    .unwrap();
    let command = "call org.kde.KWin /KWin org.kde.KWin reconfigure";
    let _busctl = session
        .spawn(
            "reconfigure",
            "busctl",
            ["--user"].into_iter().chain(command.split(' ')),
        )
        .unwrap();
    session
        .wait_for("KWin to take the level", |session| {
            let level: i32 = session.eval("options.focusStealingPreventionLevel")?;
            Ok((level == MEDIUM).then_some(()))
        })
        .unwrap();
    // The band shows with the focus.
    session.press_key(KEY_F12).unwrap();
    band.wait_shown(&mut session);
}

// Exercises a named monitor on KWin.
// Simulates a user with two monitors who names the second one, while the
// pointer and the focus are on the first.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn shows_the_band_on_a_named_monitor_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(2, "monitor=\"Virtual-1\"", "") else {
        return;
    };
    let vars = [("VK_DRIVER_FILES", lavapipe())];
    let _rappel = start_with(&mut session, &[], vars);
    // The layer surface fills the second monitor, right of the first.
    let window = session
        .wait_for("rappel to get the focus", |session| {
            focused(session, APP_ID)
        })
        .unwrap();
    assert_eq!(
        [window.x, window.y, window.width, window.height],
        [1280, 0, 1280, 800]
    );
}

// Exercises a layer surface that KWin closes.
// Simulates a monitor that goes away with the band on it, for which KWin
// closes the layer surface in the same way as this script does.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn hides_the_band_when_kwin_closes_it() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"80%\"", "") else {
        return;
    };
    let mut band = Band::start(&mut session);
    // The close hides the band, and rappel runs on.
    session
        .eval::<()>("workspace.activeWindow.closeWindow(); null")
        .unwrap();
    band.wait_hidden(&mut session);
    // F12 shows it again.
    session.press_key(KEY_F12).unwrap();
    band.wait_shown(&mut session);
}

// Exercises the About window on KWin, which shows below a layer surface.
// Simulates a click on About in the menu of the icon while the band shows,
// with hide-on-focus-loss off.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn hides_the_band_for_the_about_window_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"80%\"", "") else {
        return;
    };
    let watcher = session.start_watcher().unwrap();
    let _band = Band::start(&mut session);
    let item = session
        .wait_for("the icon to register", |_| Ok(watcher.items().pop()))
        .unwrap();
    session.click_item_menu(&item, ABOUT, None).unwrap();
    // The About window shows with the focus, and the band goes.
    session
        .wait_for("the About window alone", |session| {
            let windows = session.windows()?;
            let [window] = &windows[..] else {
                return Ok(None);
            };
            Ok((window.title == ABOUT_TITLE && window.focused).then_some(()))
        })
        .unwrap();
}

// Exercises how rappel draws text on Plasma, which leaves it to fontconfig.
// Simulates a user who picked BGR subpixels and full hinting on the Fonts
// page of System Settings, which writes them as rules of fontconfig.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn draws_text_by_the_rules_of_fontconfig_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"80%\"", "") else {
        return;
    };
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plasma-fonts.conf");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("FONTCONFIG_FILE", rules.into_os_string()),
    ];
    let _rappel = start_with(&mut session, &[], vars);
    // The terminal and the interface draw by the rules.
    for font in ["the terminal", "the tabs and the About window"] {
        session
            .wait_for("rappel to draw by the rules", |session| {
                let parts = [font, "antialias=Subpixel(Bgr)", "hint_style=Full"];
                Ok(logged_line(session.dir(), &parts).then_some(()))
            })
            .unwrap();
    }
}

// Exercises the frame of the windows of rappel on KWin, which draws one with
// its Breeze style.
// Simulates a user of Plasma who opens the About window from the menu of the
// icon and closes it, and then runs rappel in a window.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn shows_its_windows_in_the_frame_of_kwin() {
    logs();
    let Some(mut session) = kwin_session(1, "height=\"80%\"", "") else {
        return;
    };
    let framed = |session: &mut Session| {
        session
            .wait_for("a window in the frame of KWin", |session| {
                Ok(focused(session, APP_ID)?.and_then(|window| {
                    let areas = areas(session, &window.title)?;
                    (areas[0] != areas[1]).then_some((window.title, areas))
                }))
            })
            .unwrap()
    };
    let watcher = session.start_watcher().unwrap();
    let mut band = Band::start(&mut session);
    let item = session
        .wait_for("the icon to register", |_| Ok(watcher.items().pop()))
        .unwrap();
    session.click_item_menu(&item, ABOUT, None).unwrap();
    // KWin draws its titlebar above the About window, whose surface has no
    // shadow around it.
    let (title, [frame, client, buffer]) = framed(&mut session);
    assert_eq!(title, ABOUT_TITLE);
    assert!(frame[3] > client[3], "{frame:?} {client:?}");
    assert_eq!(client, buffer);
    // Escape closes it, so that only the next window can show in a frame.
    session.press_key(KEY_ESC).unwrap();
    session
        .wait_for("the About window to close", |session| {
            Ok(areas(session, ABOUT_TITLE).is_none().then_some(()))
        })
        .unwrap();
    // rappel in a window of its own shows in such a frame too, which tells
    // the binary to leave out its window buttons.
    let _window = start(&mut session, &["--window"]);
    session
        .wait_for("rappel to leave out its frame", |session| {
            let parts = ["whether it draws the frame", "decorated=true"];
            Ok(logged_line(session.dir(), &parts).then_some(()))
        })
        .unwrap();
    let (_, [frame, client, buffer]) = framed(&mut session);
    assert!(frame[3] > client[3], "{frame:?} {client:?}");
    assert_eq!(client, buffer);
    assert!(!band.rappel.has_exited(), "rappel exited");
}
