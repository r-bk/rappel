mod common;

use std::{fs, path::Path, thread, time::Duration};

use common::{
    BAND_LINE, PADDING, close, configure, default_band, lavapipe, logs, rgb, session, start_with,
};
use rappel_harness::Session;
use rappel_text::RasterKind;
use rappel_ui::{FontSpec, Fonts};

const KEY_LEFTCTRL: u32 = 29;
const BTN_LEFT: u32 = 0x110;
const FAMILY: &str = "Ubuntu Mono";
const POINTS: f64 = 13.0;
const OPENED: &str = "rappel asks the desktop portal to open a link";
const FILE: &str = "rappel asks the desktop portal to open a file";
const TOOK: &str = "the desktop portal took the link";
const TOKEN: &str = "token=true";
const TOOLTIP: [u8; 3] = [6, 6, 11];

fn middle_of(session: &Session, col: u16, row: u16) -> (f64, f64) {
    let mut fonts = Fonts::new(&FontSpec::new(FAMILY, POINTS), RasterKind::default()).unwrap();
    let cell = fonts.cell(1.0).unwrap();
    let [x, y, _, _] = default_band(session);
    let origin = (f64::from(x + BAND_LINE + PADDING), f64::from(y + PADDING));
    (
        origin.0 + (f64::from(col) + 0.5) * f64::from(cell.width),
        origin.1 + (f64::from(row) + 0.5) * f64::from(cell.height),
    )
}

fn count(session: &Session, text: &str) -> usize {
    fs::read_to_string(session.dir().join("log/rappel"))
        .unwrap_or_default()
        .matches(text)
        .count()
}

fn wait_count(session: &mut Session, text: &str, wanted: usize) {
    session
        .wait_for(text, |session| {
            Ok((count(session, text) >= wanted).then_some(()))
        })
        .unwrap();
}

// Counts the pixels of the band in the background of a tooltip, rgb(0, 0, 6)
// at 80% over the dark background of the terminal.
fn tooltip(session: &Session) -> usize {
    let frame = session.frame().unwrap();
    let [x, y, width, height] = default_band(session);
    (y..y + height)
        .flat_map(|row| (x..x + width).map(move |col| (col, row)))
        .filter(|&(col, row)| close(rgb(frame.pixel(col as u32, row as u32)), TOOLTIP))
        .count()
}

fn click(session: &Session, at: (f64, f64)) {
    session.move_pointer(at.0, at.1).unwrap();
    session.hold_button(BTN_LEFT).unwrap();
    session.release_button(BTN_LEFT).unwrap();
}

// Exercises links on GNOME Shell: with Ctrl held, an OSC 8 link shows
// where it leads in a tooltip and opens on a click through the desktop
// portal, with an activation token, as does a bare www host found in the
// text, which shows no tooltip, and a file of this machine; a file link of
// another host opens nothing, and neither does a click without Ctrl.
// Simulates a program that prints an OSC 8 link, a bare host and a file
// link of another host on one line, and a link to a file of its own on
// the next, with the cursor hidden, while the band stays when the focus
// leaves, since the portal may show a dialog.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn opens_links_on_ctrl_click() {
    logs();
    let mut session = session(1);
    configure(&session, "hide-on-focus-loss #false\n");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/links.sh");
    let marker = session.dir().join("links");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("LINKS_LOG", marker.clone().into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    let ready = session.dir().join("links.ready");
    session
        .wait_for("the program to print", |_| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(ready.exists().then_some(()))
        })
        .unwrap();
    // A click without Ctrl on the OSC 8 link opens nothing and shows no
    // tooltip.
    let (gnome, host, file) = (
        middle_of(&session, 2, 0),
        middle_of(&session, 8, 0),
        middle_of(&session, 25, 0),
    );
    click(&session, gnome);
    assert_eq!(tooltip(&session), 0);
    // With Ctrl held over it, the tooltip shows, and a click opens it.
    session.hold_key(KEY_LEFTCTRL).unwrap();
    session.move_pointer(gnome.0 + 1.0, gnome.1).unwrap();
    session
        .wait_for("the tooltip", |session| {
            Ok((tooltip(session) > 50).then_some(()))
        })
        .unwrap();
    click(&session, gnome);
    wait_count(&mut session, OPENED, 1);
    // The bare host found in the text shows no tooltip and opens too.
    session.move_pointer(host.0, host.1).unwrap();
    session
        .wait_for("no tooltip", |session| {
            Ok((tooltip(session) == 0).then_some(()))
        })
        .unwrap();
    click(&session, host);
    wait_count(&mut session, OPENED, 2);
    // The file of this machine opens through the portal too.
    let local = middle_of(&session, 3, 1);
    session.move_pointer(local.0, local.1).unwrap();
    click(&session, local);
    wait_count(&mut session, FILE, 1);
    // The file link of another host opens nothing.
    session.move_pointer(file.0, file.1).unwrap();
    click(&session, file);
    // Back over the OSC 8 link the tooltip shows while Ctrl is held, and
    // goes when Ctrl is released, which tells that rappel took the release
    // before the clicks that follow.
    session.move_pointer(gnome.0, gnome.1).unwrap();
    session
        .wait_for("the tooltip", |session| {
            Ok((tooltip(session) > 50).then_some(()))
        })
        .unwrap();
    session.release_key(KEY_LEFTCTRL).unwrap();
    session
        .wait_for("no tooltip", |session| {
            Ok((tooltip(session) == 0).then_some(()))
        })
        .unwrap();
    // Without Ctrl a click opens nothing more, also after a while.
    click(&session, gnome);
    click(&session, host);
    thread::sleep(Duration::from_millis(500));
    assert!(!rappel.has_exited(), "rappel exited");
    assert_eq!(count(&session, OPENED), 2);
    assert_eq!(count(&session, FILE), 1);
    // The portal took the three links, each with an activation token.
    wait_count(&mut session, TOOK, 3);
    assert_eq!(count(&session, TOKEN), 3);
}
