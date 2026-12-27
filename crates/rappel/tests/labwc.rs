mod common;

use std::{
    fs,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use common::{close, default_band, foreground, labwc_session, launch, lavapipe, logs, rgb, run};
use rappel_harness::{Client, Error, Frame, Session, reference};
use wayland_client::Connection;

const KEY_A: u32 = 30;
const KEY_F12: u32 = 88;
const ABOUT: i32 = 3;
const ABOUT_TITLE: &str = "About rappel";
const REFERENCE: [[u8; 3]; 2] = [[0x20, 0x60, 0xc0], [0xe0, 0xa0, 0x20]];

// labwc lists no layer surface, so the tests find the band by the block that
// its shell prints, and its focus by the keys that reach that shell.
struct Band {
    rappel: Client,
    monitor: usize,
    block: (u32, u32),
    desktop: [u8; 3],
    typed: PathBuf,
}

impl Band {
    #[track_caller]
    fn start(session: &mut Session, monitor: usize) -> Band {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/keys.sh");
        let typed = session.dir().join("typed");
        let [x, y, ..] = default_band(session);
        let block = ((x + 3) as u32, (y + 3) as u32);
        let desktop = session.frame_of(monitor).unwrap();
        let vars = [
            ("VK_DRIVER_FILES", lavapipe()),
            ("SHELL", script.into_os_string()),
            ("TYPED_LOG", typed.clone().into_os_string()),
        ];
        let mut band = Band {
            rappel: launch(session, &[], vars),
            monitor,
            block,
            desktop: rgb(desktop.pixel(block.0, block.1)),
            typed,
        };
        assert_ne!(band.desktop, foreground());
        band.wait_focused(session);
        band
    }

    fn typed(&self) -> usize {
        fs::read(&self.typed).map_or(0, |typed| typed.len())
    }

    fn color(&self, session: &Session) -> Result<[u8; 3], Error> {
        let frame = session.frame_of(self.monitor)?;
        Ok(rgb(frame.pixel(self.block.0, self.block.1)))
    }

    #[track_caller]
    fn wait_focused(&mut self, session: &mut Session) {
        let before = self.typed();
        session
            .wait_for("the band to show and to take the keys", |session| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                if self.color(session)? != foreground() {
                    return Ok(None);
                }
                session.press_key(KEY_A)?;
                Ok((self.typed() > before).then_some(()))
            })
            .unwrap();
    }

    #[track_caller]
    fn wait_gone(&mut self, session: &mut Session, behind: &[[u8; 3]]) {
        session
            .wait_for("the band to go", |session| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                let color = self.color(session)?;
                Ok(behind.iter().any(|&one| close(color, one)).then_some(()))
            })
            .unwrap();
    }
}

#[track_caller]
fn open_reference(session: &mut Session) -> JoinHandle<Result<(), Error>> {
    let socket = session.wayland_socket();
    let client = thread::spawn(move || {
        let stream = UnixStream::connect(socket).unwrap();
        reference::run(&Connection::from_socket(stream).unwrap())
    });
    wait_reference(session, false);
    client
}

#[track_caller]
fn wait_reference(session: &mut Session, fullscreen: bool) {
    session
        .wait_for("the reference client to get the focus", |session| {
            Ok(session
                .toplevels()?
                .iter()
                .any(|toplevel| {
                    toplevel.app_id == reference::APP_ID
                        && toplevel.focused
                        && toplevel.fullscreen == fullscreen
                })
                .then_some(()))
        })
        .unwrap();
}

fn is_reference(frame: &Frame, (x, y): (u32, u32)) -> bool {
    REFERENCE.contains(&rgb(frame.pixel(x, y)))
}

fn points(frame: &Frame) -> impl DoubleEndedIterator<Item = (u32, u32)> + use<> {
    let width = frame.width;
    (0..frame.height * width).map(move |at| (at % width, at / width))
}

#[track_caller]
fn click_reference(session: &mut Session, fullscreen: bool) {
    let frame = session.frame().unwrap();
    let (x, y) = points(&frame)
        .rev()
        .find(|&at| is_reference(&frame, at))
        .expect("a part of the reference client shows");
    session.click(f64::from(x), f64::from(y)).unwrap();
    wait_reference(session, fullscreen);
}

// Exercises the hotkey on labwc, which has no GlobalShortcuts portal.
// Simulates a user who bound F12 to rappel toggle in labwc, hides the band
// with it, shows it again, moves to another window and presses F12 once more.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn toggles_the_band_on_labwc() {
    logs();
    let Some(mut session) = labwc_session(1, "height=\"80%\"", "") else {
        return;
    };
    let mut band = Band::start(&mut session, 0);
    let desktop = [band.desktop];
    // F12 hides the band, and F12 again shows it with the focus.
    session.press_key(KEY_F12).unwrap();
    band.wait_gone(&mut session, &desktop);
    session.press_key(KEY_F12).unwrap();
    band.wait_focused(&mut session);
    // Another window takes the focus, and F12 gives it back to the band.
    let _client = open_reference(&mut session);
    session.press_key(KEY_F12).unwrap();
    band.wait_focused(&mut session);
}

// Exercises F12 held down on labwc, which starts rappel toggle again for
// every repeat of the key and tells nobody when it comes up.
// Simulates a user who hides the band and keeps the key down for longer than
// the 600 ms after which labwc repeats it; then one who presses F12 twice
// with about that time between the presses.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn takes_a_held_hotkey_as_one_press_on_labwc() {
    logs();
    let Some(mut session) = labwc_session(1, "height=\"80%\"", "") else {
        return;
    };
    let mut band = Band::start(&mut session, 0);
    let desktop = [band.desktop];
    // The band hides on the press and stays hidden while the key repeats,
    // and after its release.
    session.hold_key(KEY_F12).unwrap();
    band.wait_gone(&mut session, &desktop);
    let stays_gone = |time: Duration| {
        let start = Instant::now();
        while start.elapsed() < time {
            let color = band.color(&session).unwrap();
            assert!(close(color, band.desktop), "{:?}", start.elapsed());
        }
    };
    stays_gone(Duration::from_millis(1500));
    session.release_key(KEY_F12).unwrap();
    stays_gone(Duration::from_millis(500));
    // The next press shows the band.
    session.press_key(KEY_F12).unwrap();
    band.wait_focused(&mut session);
    // Of two presses that come as far apart as a press and its first repeat
    // both count: the first hides the band and the second shows it.
    let pressed = Instant::now();
    session.press_key(KEY_F12).unwrap();
    band.wait_gone(&mut session, &desktop);
    thread::sleep(Duration::from_millis(600).saturating_sub(pressed.elapsed()));
    session.press_key(KEY_F12).unwrap();
    band.wait_focused(&mut session);
}

// Exercises the layer surface that carries the band on labwc.
// Simulates a user who looks for the band in the window list, and who clicks
// a window that the band covers in part, with hide-on-focus-loss off.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn keeps_the_band_above_windows_on_labwc() {
    logs();
    let Some(mut session) = labwc_session(1, "height=\"50%\"", "") else {
        return;
    };
    let _client = open_reference(&mut session);
    // The first row of the window is in the half of the monitor that the
    // band covers.
    let frame = session
        .wait_for("the window to show", |session| {
            let frame = session.frame()?;
            let shows = points(&frame).any(|at| is_reference(&frame, at));
            Ok(shows.then_some(frame))
        })
        .unwrap();
    let covered = points(&frame).find(|&at| is_reference(&frame, at)).unwrap();
    assert!(covered.1 < frame.height / 2, "{covered:?}");
    let mut band = Band::start(&mut session, 0);
    // The list has the window alone.
    let toplevels = session.toplevels().unwrap();
    assert_eq!(toplevels.len(), 1, "{toplevels:?}");
    // A click on the window below the band gives it the focus, and the band
    // stays above it.
    click_reference(&mut session, false);
    assert_eq!(band.color(&session).unwrap(), foreground());
    assert!(!is_reference(&session.frame().unwrap(), covered));
    // F12 gives the band the focus back.
    session.press_key(KEY_F12).unwrap();
    band.wait_focused(&mut session);
}

// Exercises the band over a fullscreen window, which labwc shows above the
// top layer.
// Simulates a user who presses F12 while a video plays in fullscreen, clicks
// the video, and comes back with F12 and with a click on a notification,
// which brings an activation token.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn shows_the_band_over_a_fullscreen_window_on_labwc() {
    logs();
    let Some(mut session) = labwc_session(1, "height=\"80%\"", "") else {
        return;
    };
    let mut band = Band::start(&mut session, 0);
    let desktop = [band.desktop];
    session.press_key(KEY_F12).unwrap();
    band.wait_gone(&mut session, &desktop);
    // The reference client fills the monitor.
    let _client = open_reference(&mut session);
    session.set_fullscreen(reference::APP_ID, true).unwrap();
    wait_reference(&mut session, true);
    band.wait_gone(&mut session, &REFERENCE);
    // The band shows above it with the focus.
    session.press_key(KEY_F12).unwrap();
    band.wait_focused(&mut session);
    // A click on the window covers the band, and F12 brings it back.
    click_reference(&mut session, true);
    band.wait_gone(&mut session, &REFERENCE);
    session.press_key(KEY_F12).unwrap();
    band.wait_focused(&mut session);
    // So does a request with a token, which labwc takes for no layer surface.
    click_reference(&mut session, true);
    band.wait_gone(&mut session, &REFERENCE);
    assert!(run(&mut session, "show", &["show"], Some("a-token".to_owned())).success());
    band.wait_focused(&mut session);
    // The window leaves fullscreen, and the band keeps the focus.
    session.set_fullscreen(reference::APP_ID, false).unwrap();
    session
        .wait_for("the window to leave fullscreen", |session| {
            let toplevels = session.toplevels()?;
            Ok((!toplevels.iter().any(|toplevel| toplevel.fullscreen)).then_some(()))
        })
        .unwrap();
    band.wait_focused(&mut session);
}

// Exercises hide-on-focus-loss on labwc.
// Simulates a user who clicks a window below the band.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn hides_the_band_on_focus_loss_on_labwc() {
    logs();
    let Some(mut session) = labwc_session(1, "height=\"50%\"", "hide-on-focus-loss #true") else {
        return;
    };
    let _client = open_reference(&mut session);
    let mut band = Band::start(&mut session, 0);
    let desktop = [band.desktop];
    // The click takes the focus from the band, which hides.
    click_reference(&mut session, false);
    band.wait_gone(&mut session, &desktop);
    // F12 shows it with the focus again.
    session.press_key(KEY_F12).unwrap();
    band.wait_focused(&mut session);
}

// Exercises a named monitor on labwc.
// Simulates a user with two monitors who names the second one, while the
// pointer is on the first.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn shows_the_band_on_a_named_monitor_on_labwc() {
    logs();
    let Some(mut session) = labwc_session(2, "monitor=\"HEADLESS-2\"", "") else {
        return;
    };
    // The band shows on the second monitor, and the first stays empty.
    let band = Band::start(&mut session, 1);
    let first = session.frame_of(0).unwrap();
    assert_eq!(rgb(first.pixel(band.block.0, band.block.1)), band.desktop);
}

// Exercises the About window on labwc, which shows below a layer surface.
// Simulates a click on About in the menu of the icon while the band shows,
// with hide-on-focus-loss off.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn hides_the_band_for_the_about_window_on_labwc() {
    logs();
    let Some(mut session) = labwc_session(1, "height=\"80%\"", "") else {
        return;
    };
    let watcher = session.start_watcher().unwrap();
    let mut band = Band::start(&mut session, 0);
    let desktop = [band.desktop];
    let item = session
        .wait_for("the icon to register", |_| Ok(watcher.items().pop()))
        .unwrap();
    session.click_item_menu(&item, ABOUT, None).unwrap();
    // The About window shows with the focus, and the band goes.
    session
        .wait_for("the About window", |session| {
            let toplevels = session.toplevels()?;
            let about = |title: &str, focused| title == ABOUT_TITLE && focused;
            Ok(toplevels
                .iter()
                .any(|toplevel| about(&toplevel.title, toplevel.focused))
                .then_some(()))
        })
        .unwrap();
    band.wait_gone(&mut session, &desktop);
}
