mod common;

use std::{
    fs,
    os::unix::net::UnixStream,
    path::Path,
    thread::{self, JoinHandle},
};

use common::{
    APP_ID, close, configure, default_band, focused, kwin_session, labwc_session, launch, lavapipe,
    logs, rgb, session,
};
use rappel_harness::{
    Client, Error, Session,
    reference::{self, ACCEPTED_COLOR, DRAGGED_COLOR, Dragged, IDLE_COLOR},
};
use wayland_client::Connection;

const BTN_LEFT: u32 = 0x110;
const KEY_A: u32 = 30;
const KEY_ESC: u32 = 1;
const KEY_D: u32 = 32;
const KEY_F: u32 = 33;
const KEY_E: u32 = 18;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const FILES: Dragged = Dragged {
    mime: "text/uri-list",
    content: "file:///tmp/a%20b\r\nfile:///c\r\n",
};
const TEXT: Dragged = Dragged {
    mime: "text/plain;charset=utf-8",
    content: "echo $HOME",
};
const IMAGE: Dragged = Dragged {
    mime: "image/png",
    content: "",
};

// A window that a drag starts from. Its color tells how far the drag got.
struct Source {
    client: JoinHandle<Result<(), Error>>,
    at: (u32, u32),
}

impl Source {
    #[track_caller]
    fn start(session: &mut Session, dragged: Dragged) -> Source {
        let socket = session.wayland_socket();
        let client = thread::spawn(move || {
            let stream = UnixStream::connect(socket).unwrap();
            reference::drag(&Connection::from_socket(stream).unwrap(), dragged)
        });
        // The band covers the upper part of the window, so the lowest row
        // of its color is the place to press.
        let at = session
            .wait_for("the window to drag from", |session| {
                assert!(!client.is_finished(), "the client stopped");
                let frame = session.frame()?;
                let shows = |x, y| close(rgb(frame.pixel(x, y)), IDLE_COLOR);
                Ok((0..frame.height).rev().find_map(|y| {
                    let mut row = (0..frame.width).filter(|&x| shows(x, y));
                    let first = row.next()?;
                    Some(((first + row.next_back()?) / 2, y - 10))
                }))
            })
            .unwrap();
        Source { client, at }
    }

    #[track_caller]
    fn wait_color(&self, session: &mut Session, color: [u8; 3]) {
        let (x, y) = self.at;
        session
            .wait_for("the drag to go on", |session| {
                assert!(!self.client.is_finished(), "the client stopped");
                let shown = rgb(session.frame()?.pixel(x + 60, y));
                Ok(close(shown, color).then_some(()))
            })
            .unwrap();
    }

    #[track_caller]
    fn drag(&self, session: &mut Session, to: (f64, f64)) {
        let (x, y) = self.at;
        session.move_pointer(f64::from(x), f64::from(y)).unwrap();
        session.hold_button(BTN_LEFT).unwrap();
        self.wait_color(session, DRAGGED_COLOR);
        session.move_pointer(to.0 + 5.0, to.1).unwrap();
        session.move_pointer(to.0, to.1).unwrap();
    }

    #[track_caller]
    fn drop_on(self, session: &mut Session, to: (f64, f64)) {
        self.drag(session, to);
        self.wait_color(session, ACCEPTED_COLOR);
        session.release_button(BTN_LEFT).unwrap();
        // The client ends once rappel tells that it took the drop.
        session
            .wait_for("the drag to finish", |_| {
                Ok(self.client.is_finished().then_some(()))
            })
            .unwrap();
        self.client.join().unwrap().unwrap();
    }
}

fn chord(session: &Session, key: u32) {
    session.hold_key(KEY_LEFTCTRL).unwrap();
    session.hold_key(KEY_LEFTSHIFT).unwrap();
    session.press_key(key).unwrap();
    session.release_key(KEY_LEFTSHIFT).unwrap();
    session.release_key(KEY_LEFTCTRL).unwrap();
}

fn typed(session: &Session, pane: u32) -> Option<String> {
    fs::read_to_string(session.dir().join(format!("drops.{pane}/typed"))).ok()
}

#[track_caller]
fn wait_typed(session: &mut Session, rappel: &mut Client, pane: u32, text: &str) {
    session
        .wait_for("the pane to read", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok((typed(session, pane).as_deref() == Some(text)).then_some(()))
        })
        .unwrap();
}

// Drops two files on the left one of two panes, then text on the right one,
// and drags an image over the band, which takes none.
fn drops(session: &mut Session, focuses: bool) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/drops.sh");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("DROPS_LOG", session.dir().join("drops").into_os_string()),
    ];
    let mut rappel = launch(session, &[], vars);
    // A key that reaches the pane tells that the band has the focus.
    session
        .wait_for("the band to take the keys", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            session.press_key(KEY_A)?;
            Ok(typed(session, 1).filter(|typed| !typed.is_empty()))
        })
        .unwrap();
    // Split the tab, which gives the new pane on the right the focus.
    chord(session, KEY_E);
    wait_typed(session, &mut rappel, 2, "");
    let mut taken = typed(session, 1).unwrap();
    let [x, y, width, _] = default_band(session).map(f64::from);
    let left = (x + width / 5.0, y + 40.0);
    let right = (x + width * 4.0 / 5.0, y + 40.0);
    // The files go to the pane under the pointer as quoted paths, in one
    // paste, and not to the one with the focus.
    Source::start(session, FILES).drop_on(session, left);
    taken.push_str("\u{1b}[200~'/tmp/a b' /c \u{1b}[201~");
    wait_typed(session, &mut rappel, 1, &taken);
    assert_eq!(typed(session, 2).as_deref(), Some(""));
    // That pane has the focus now, so once the band is active again it
    // takes the keys.
    if focuses {
        session
            .wait_for("the band to get the focus", |session| {
                focused(session, APP_ID)
            })
            .unwrap();
        session.press_key(KEY_A).unwrap();
        taken.push('a');
        wait_typed(session, &mut rappel, 1, &taken);
    }
    // The text goes to the other pane as it is.
    let text = "\u{1b}[200~echo $HOME\u{1b}[201~";
    Source::start(session, TEXT).drop_on(session, right);
    wait_typed(session, &mut rappel, 2, text);
    // rappel takes no image: the release cancels the drag, and neither pane
    // reads anything more.
    let image = Source::start(session, IMAGE);
    image.drag(session, left);
    session.release_button(BTN_LEFT).unwrap();
    image.wait_color(session, IDLE_COLOR);
    assert_eq!(typed(session, 1), Some(taken));
    assert_eq!(typed(session, 2).as_deref(), Some(text));
    if focuses {
        // The D key ends the client, and the band gets the focus back.
        session.press_key(KEY_D).unwrap();
        session
            .wait_for("the band to get the focus", |session| {
                focused(session, APP_ID)
            })
            .unwrap();
        // With the search open the drop goes into its field, and the pane
        // reads only the key after Escape closes the search.
        chord(session, KEY_F);
        Source::start(session, TEXT).drop_on(session, right);
        session
            .wait_for("the band to get the focus", |session| {
                focused(session, APP_ID)
            })
            .unwrap();
        session.press_key(KEY_ESC).unwrap();
        session.press_key(KEY_A).unwrap();
        wait_typed(session, &mut rappel, 2, &format!("{text}a"));
    }
    assert!(!rappel.has_exited(), "rappel exited");
}

// Exercises drag and drop on GNOME Shell.
// Simulates a user who drags two files from a file manager onto a pane
// without the focus, types there, drags selected text onto the other pane,
// drags an image over the band, and drags text while the search is open.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn pastes_what_is_dropped() {
    logs();
    let mut session = session(1);
    configure(&session, "appearance {\n    placement height=\"50%\"\n}\n");
    drops(&mut session, true);
}

// Exercises drag and drop on KWin.
// Simulates the same drags on Plasma, where the band is in a layer surface.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn pastes_what_is_dropped_on_kwin() {
    logs();
    if let Some(mut session) = kwin_session(1, "height=\"50%\"", "") {
        drops(&mut session, false);
    }
}

// Exercises drag and drop on labwc.
// Simulates the same drags on Budgie, where the band is in a layer surface.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn pastes_what_is_dropped_on_labwc() {
    logs();
    if let Some(mut session) = labwc_session(1, "height=\"50%\"", "") {
        drops(&mut session, false);
    }
}
