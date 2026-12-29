use std::{
    fs,
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rappel_harness::{Error, Session, SessionOptions, Window, reference};
use rappel_linux::{
    Caret, Event, InputPurpose, Placement, Platform, PlatformOptions, PointerEvent, PointerKind,
    Selection, TextInput, Watch,
};
use rappel_render::{Acquired, Correction, Instance, RendererOptions, WindowRenderer};
use rappel_ui::{Rgba, Scene};
use rappel_vt::{Key, KeyAction, KeyEvent, ModifierKey, Mods, MouseButton};
use wayland_client::Connection;

const APP_ID: &str = "io.rbk.rappel";
const BAND_COLOR: Rgba = Rgba::opaque(0x30, 0xa0, 0x50);
const TRANSLUCENT: Rgba = Rgba {
    r: 0x30,
    g: 0xa0,
    b: 0x50,
    a: 0x80,
};
const BAND_HEIGHT: f64 = 0.3;
const KEY_A: u32 = 30;
const KEY_EQUAL: u32 = 13;
const KEY_E: u32 = 18;
const KEY_LEFTSHIFT: u32 = 42;
const BTN_LEFT: u32 = 0x110;
const BTN_SIDE: u32 = 0x113;

fn logs() {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_test_writer()
        .try_init();
}

struct Band {
    stop: Arc<AtomicBool>,
    frames: Arc<AtomicU32>,
    configures: Arc<AtomicU32>,
    focused: Arc<AtomicBool>,
    keys: Arc<Mutex<Vec<KeyEvent>>>,
    pointer: Arc<Mutex<Vec<PointerEvent>>>,
    requests: Arc<Mutex<Vec<Request>>>,
    pasted: Arc<Mutex<Vec<String>>>,
    composed: Arc<Mutex<Vec<String>>>,
    waited: Arc<Mutex<Option<Duration>>>,
    thread: Option<JoinHandle<()>>,
}

enum Request {
    Copy(Selection, &'static str),
    Paste(Selection),
    PasteAndWait(Selection),
    Map,
    Unmap,
    Title(&'static str),
    TextInput(Option<TextInput>),
}

impl Band {
    fn start(socket: PathBuf, color: Rgba, opaque: bool) -> Band {
        Band::run(socket, color, opaque, None)
    }

    fn window(socket: PathBuf, color: Rgba, size: (u32, u32)) -> Band {
        Band::run(socket, color, true, Some(size))
    }

    fn run(socket: PathBuf, color: Rgba, opaque: bool, window: Option<(u32, u32)>) -> Band {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let frames = Arc::new(AtomicU32::new(0));
        let counted = frames.clone();
        let configures = Arc::new(AtomicU32::new(0));
        let configured = configures.clone();
        let focused = Arc::new(AtomicBool::new(false));
        let focus = focused.clone();
        let keys = Arc::new(Mutex::new(Vec::new()));
        let read = keys.clone();
        let pointer = Arc::new(Mutex::new(Vec::new()));
        let pointed = pointer.clone();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let requested = requests.clone();
        let pasted = Arc::new(Mutex::new(Vec::new()));
        let paste = pasted.clone();
        let composed = Arc::new(Mutex::new(Vec::new()));
        let compose = composed.clone();
        let waited = Arc::new(Mutex::new(None));
        let wait = waited.clone();
        let thread = thread::spawn(move || {
            let options = PlatformOptions {
                app_id: APP_ID.to_owned(),
                title: "rappel".to_owned(),
                placement: Placement {
                    width: 1.0,
                    height: BAND_HEIGHT,
                    ..Placement::default()
                },
                window: window.is_some(),
                hidden: false,
            };
            let mut platform = Platform::connect_to(&socket, &options).unwrap();
            if let Some((width, height)) = window {
                platform.set_window_size(width, height);
            }
            let renderer_options = RendererOptions {
                software: true,
                correction: Correction::NONE,
            };
            let mut renderer = WindowRenderer::new(
                &Instance::default(),
                renderer_options,
                platform.surface_handle().unwrap(),
                || {},
            )
            .unwrap();
            assert!(color.a == u8::MAX || renderer.draws_translucent());
            platform.set_opaque(opaque);
            let mut wanted: Option<Scene> = None;
            while !stopped.load(Ordering::Relaxed) {
                let mut timeout = Duration::from_millis(10);
                for request in requested.lock().unwrap().drain(..) {
                    match request {
                        Request::Copy(selection, text) => platform.copy(selection, text.to_owned()),
                        Request::Paste(selection) => platform.paste(selection),
                        Request::PasteAndWait(selection) => {
                            platform.paste(selection);
                            timeout = Duration::from_secs(5);
                        }
                        Request::Map => platform.map(),
                        Request::Unmap => platform.unmap(),
                        Request::Title(title) => platform.set_title(title),
                        Request::TextInput(input) => platform.set_text_input(input),
                    }
                }
                let start = Instant::now();
                let events = platform.dispatch(Some(timeout)).unwrap();
                if timeout > Duration::from_millis(10) {
                    *wait.lock().unwrap() = Some(start.elapsed());
                }
                for event in events {
                    match event {
                        Event::Configure {
                            width,
                            height,
                            scale,
                            ..
                        } => {
                            configured.fetch_add(1, Ordering::Relaxed);
                            wanted = Some(Scene {
                                width: (f64::from(width) * scale).round() as u32,
                                height: (f64::from(height) * scale).round() as u32,
                                background: color,
                                ..Default::default()
                            });
                        }
                        Event::Frame => {
                            counted.fetch_add(1, Ordering::Relaxed);
                        }
                        Event::Focus(has) => focus.store(has, Ordering::Relaxed),
                        Event::Key(event) => read.lock().unwrap().push(event),
                        Event::Pointer(event) => pointed.lock().unwrap().push(event),
                        Event::Paste(text) => paste.lock().unwrap().push(text),
                        Event::Preedit(preedit) => compose.lock().unwrap().push(match preedit {
                            Some(preedit) => format!("preedit {}", preedit.text),
                            None => "no preedit".to_owned(),
                        }),
                        Event::Committed(text) => {
                            compose.lock().unwrap().push(format!("commit {text}"));
                        }
                        Event::Close
                        | Event::Request { .. }
                        | Event::Quit { .. }
                        | Event::Restart { .. }
                        | Event::Drop { .. }
                        | Event::Wake
                        | Event::OpenAbout { .. }
                        | Event::About(_)
                        | Event::Desktop(_)
                        | Event::FileChanged
                        | Event::NoticeClicked(_) => {}
                    }
                }
                if let Some(scene) = &wanted
                    && renderer.acquire(scene.width, scene.height).unwrap() == Acquired::Ready
                {
                    platform.request_frame();
                    renderer.present(scene).unwrap();
                    wanted = None;
                }
            }
            drop(renderer);
        });
        Band {
            stop,
            frames,
            configures,
            focused,
            keys,
            pointer,
            requests,
            pasted,
            composed,
            waited,
            thread: Some(thread),
        }
    }
}

impl Band {
    fn keys(&self, action: KeyAction) -> Vec<KeyEvent> {
        self.keys
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.action == action)
            .cloned()
            .collect()
    }

    fn request(&self, request: Request) {
        self.requests.lock().unwrap().push(request);
    }

    fn pasted(&self) -> Vec<String> {
        self.pasted.lock().unwrap().clone()
    }

    fn composed(&self) -> Vec<String> {
        self.composed.lock().unwrap().clone()
    }

    fn pointer(&self) -> Vec<PointerEvent> {
        self.pointer.lock().unwrap().clone()
    }

    fn check(&self) {
        assert!(
            self.thread
                .as_ref()
                .is_some_and(|thread| !thread.is_finished()),
            "the band thread stopped"
        );
    }
}

impl Drop for Band {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
            && !thread::panicking()
        {
            panic!("the band thread panicked");
        }
    }
}

struct Reference {
    thread: JoinHandle<Result<(), Error>>,
}

impl Reference {
    fn start(socket: PathBuf) -> Reference {
        let thread = thread::spawn(move || {
            let stream = UnixStream::connect(socket).unwrap();
            let connection = Connection::from_socket(stream).unwrap();
            reference::run(&connection)
        });
        Reference { thread }
    }

    fn check(&self) {
        assert!(!self.thread.is_finished(), "the reference client stopped");
    }
}

fn focused(session: &Session, app_id: &str) -> Result<Option<Window>, Error> {
    Ok(session
        .windows()?
        .into_iter()
        .find(|window| window.app_id == app_id && window.focused))
}

// Exercises the surfaces of the band on GNOME Shell.
// Simulates rappel opening its band over another window: the toplevel
// covers the work area, the band shows at its top, and the rest of the
// toplevel lets both the picture and the clicks through, while the band
// takes its clicks. The band's own frame callback reports when its frame
// was shown, rappel learns when it loses and regains the focus, and it
// reads a key typed into it with its release, a key held down, and a key
// typed with Shift.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_band_over_a_click_through_toplevel() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start a reference client, which the band will cover in part, and
    // note what the desktop shows below the band, beside that client.
    let client = Reference::start(session.wayland_socket());
    let below = session
        .wait_for("the reference client", |session| {
            client.check();
            focused(session, reference::APP_ID)
        })
        .unwrap();
    let desktop = (40, 700);
    let before = session.frame().unwrap().pixel(desktop.0, desktop.1);
    // Start rappel and wait until it has the focus.
    let band = Band::start(session.wayland_socket(), BAND_COLOR, false);
    let toplevel = session
        .wait_for("rappel to get the focus", |session| {
            band.check();
            focused(session, APP_ID)
        })
        .unwrap();
    // rappel learns that it has the focus.
    session
        .wait_for("rappel to see the focus", |_| {
            band.check();
            Ok(band.focused.load(Ordering::Relaxed).then_some(()))
        })
        .unwrap();
    // The toplevel covers the work area of the monitor.
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    assert_eq!(
        [toplevel.x, toplevel.y, toplevel.width, toplevel.height],
        area
    );
    // The band shows at the top of the toplevel, and the desktop shows
    // through the rest of it.
    let band_height = (f64::from(area[3]) * BAND_HEIGHT).round() as u32;
    let in_band = (
        (area[0] + area[2] / 2) as u32,
        area[1] as u32 + band_height / 2,
    );
    let frame = session
        .wait_for("the band on screen", |session| {
            band.check();
            let frame = session.frame()?;
            let color = frame.pixel(in_band.0, in_band.1);
            Ok((color == [BAND_COLOR.r, BAND_COLOR.g, BAND_COLOR.b, 255]).then_some(frame))
        })
        .unwrap();
    assert_eq!(frame.pixel(desktop.0, desktop.1), before);
    // The frame callback that rappel asked for with the band's frame came.
    session
        .wait_for("the frame callback of the band", |_| {
            band.check();
            Ok((band.frames.load(Ordering::Relaxed) > 0).then_some(()))
        })
        .unwrap();
    // A click on the reference client below the band reaches it.
    let target = (
        f64::from(below.x + below.width / 2),
        f64::from(below.y + below.height - 10),
    );
    assert!(target.1 > f64::from(area[1]) + f64::from(band_height));
    session.click(target.0, target.1).unwrap();
    session
        .wait_for("the reference client to get the focus back", |session| {
            client.check();
            focused(session, reference::APP_ID)
        })
        .unwrap();
    // rappel learns that it lost the focus.
    session
        .wait_for("rappel to see the focus go", |_| {
            band.check();
            Ok((!band.focused.load(Ordering::Relaxed)).then_some(()))
        })
        .unwrap();
    // A click in the band reaches rappel.
    session
        .click(f64::from(in_band.0), f64::from(in_band.1))
        .unwrap();
    session
        .wait_for("rappel to get the focus back", |session| {
            band.check();
            focused(session, APP_ID)
        })
        .unwrap();
    // rappel learns that it has the focus again.
    session
        .wait_for("rappel to see the focus come", |_| {
            band.check();
            Ok(band.focused.load(Ordering::Relaxed).then_some(()))
        })
        .unwrap();
    // A key typed now reaches rappel with its text, and its release
    // follows.
    session.press_key(KEY_A).unwrap();
    let a = KeyEvent {
        key: Key::Char('a'),
        action: KeyAction::Press,
        mods: Mods::default(),
        consumed: Mods::SHIFT | Mods::CAPS_LOCK,
        text: "a".to_owned(),
        base: Some('a'),
    };
    session
        .wait_for("rappel to read the key and its release", |_| {
            band.check();
            Ok((!band.keys(KeyAction::Release).is_empty()).then_some(()))
        })
        .unwrap();
    assert_eq!(band.keys(KeyAction::Press), std::slice::from_ref(&a));
    // A key held down reaches rappel again each time GNOME Shell repeats
    // it, with the text of its press.
    session.hold_key(KEY_A).unwrap();
    let repeats = session
        .wait_for("rappel to read the repeated key", |_| {
            band.check();
            let repeats = band.keys(KeyAction::Repeat);
            Ok((repeats.len() > 1).then_some(repeats))
        })
        .unwrap();
    session.release_key(KEY_A).unwrap();
    let repeat = KeyEvent {
        action: KeyAction::Repeat,
        ..a.clone()
    };
    assert!(repeats.iter().all(|event| *event == repeat));
    // With Shift held, the key gives its shifted text, with Shift among
    // its modifiers, and Shift itself comes as a key with its modifier.
    band.keys.lock().unwrap().clear();
    session.hold_key(KEY_LEFTSHIFT).unwrap();
    session.press_key(KEY_A).unwrap();
    session.release_key(KEY_LEFTSHIFT).unwrap();
    session
        .wait_for("rappel to read the release of Shift", |_| {
            band.check();
            Ok((band.keys(KeyAction::Release).len() > 1).then_some(()))
        })
        .unwrap();
    let shift = KeyEvent {
        key: Key::Modifier(ModifierKey::LeftShift),
        action: KeyAction::Press,
        mods: Mods::SHIFT,
        consumed: Mods::default(),
        text: String::new(),
        base: None,
    };
    let shifted = KeyEvent {
        mods: Mods::SHIFT,
        text: "A".to_owned(),
        ..a
    };
    assert_eq!(band.keys(KeyAction::Press), [shift, shifted]);
}

// Exercises the configure of a new toplevel on GNOME Shell.
// Simulates rappel hiding the band by destroying its toplevel and showing
// it in a new one of the same size: the new toplevel reports its size
// again, as the first one did, so that rappel draws the band into it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn reports_the_size_of_every_new_toplevel() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start rappel and wait until its toplevel has the focus and has
    // reported its size.
    let band = Band::start(session.wayland_socket(), BAND_COLOR, false);
    let first = session
        .wait_for("rappel to get the focus", |session| {
            band.check();
            focused(session, APP_ID)
        })
        .unwrap();
    session
        .wait_for("the size of the first toplevel", |_| {
            band.check();
            Ok((band.configures.load(Ordering::Relaxed) > 0).then_some(()))
        })
        .unwrap();
    // Unmap the band, which destroys its toplevel, and count the sizes
    // reported until then.
    band.request(Request::Unmap);
    session
        .wait_for("the toplevel to go", |session| {
            band.check();
            let windows = session.windows()?;
            Ok((!windows.iter().any(|window| window.app_id == APP_ID)).then_some(()))
        })
        .unwrap();
    let configured = band.configures.load(Ordering::Relaxed);
    // Map it again: a new toplevel, with the size of the first, takes the
    // focus and reports its size.
    band.request(Request::Map);
    let second = session
        .wait_for("the new toplevel to get the focus", |session| {
            band.check();
            Ok(focused(session, APP_ID)?.filter(|window| window.id != first.id))
        })
        .unwrap();
    assert_eq!(
        (second.x, second.y, second.width, second.height),
        (first.x, first.y, first.width, first.height)
    );
    session
        .wait_for("the size of the new toplevel", |_| {
            band.check();
            let count = band.configures.load(Ordering::Relaxed);
            Ok((count > configured).then_some(()))
        })
        .unwrap();
}

// Exercises a band that starts hidden on GNOME Shell.
// Simulates the resident rappel started with the session: it shows no
// window until it maps one, and knows the size that the band will have
// from the monitor and the placement, so that its shell can start at once.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn starts_hidden_until_it_maps() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Connect hidden, with a band as wide as the monitor.
    let options = PlatformOptions {
        app_id: APP_ID.to_owned(),
        title: "rappel".to_owned(),
        placement: Placement {
            width: 1.0,
            height: BAND_HEIGHT,
            ..Placement::default()
        },
        window: false,
        hidden: true,
    };
    let mut platform = Platform::connect_to(&session.wayland_socket(), &options).unwrap();
    // The band takes the whole width of the monitor of 1280 by 800
    // logical pixels at scale 1, and 30% of its height.
    assert_eq!(platform.band_size(), Some((1280, 240, 1.0)));
    // While events pass, no window of rappel shows and none is configured.
    let mut configured = false;
    for _ in 0..5 {
        let events = platform.dispatch(Some(Duration::from_millis(100))).unwrap();
        configured |= events
            .iter()
            .any(|event| matches!(event, Event::Configure { .. }));
    }
    assert!(!configured);
    let windows = session.windows().unwrap();
    assert!(windows.iter().all(|window| window.app_id != APP_ID));
    // Mapping the band creates its window, which is configured.
    platform.map();
    session
        .wait_for("rappel's window to show", |session| {
            let events = platform.dispatch(Some(Duration::from_millis(20))).unwrap();
            configured |= events
                .iter()
                .any(|event| matches!(event, Event::Configure { .. }));
            let shown = session
                .windows()?
                .iter()
                .any(|window| window.app_id == APP_ID);
            Ok((shown && configured).then_some(()))
        })
        .unwrap();
}

// Exercises window mode on GNOME Shell.
// Simulates rappel opening a window that it draws into itself, rather
// than a band on a maximized toplevel: the window takes the size that
// rappel asks for, shows what rappel draws over all of it, paces the
// frames with its own frame callbacks, passes rappel the pointer at its
// place in the window, stays mapped when rappel asks to unmap it, and
// takes the titles that rappel gives it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn draws_straight_into_a_window() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start rappel in window mode and wait until it has the focus.
    let band = Band::window(session.wayland_socket(), BAND_COLOR, (400, 300));
    let window = session
        .wait_for("rappel to get the focus", |session| {
            band.check();
            focused(session, APP_ID)
        })
        .unwrap();
    // The window has the size that rappel asked for, rather than the
    // work area that a maximized window would cover.
    assert_eq!((window.width, window.height), (400, 300));
    // What rappel draws covers the window, up to its corners.
    let corners = [
        (window.x, window.y),
        (window.x + 399, window.y),
        (window.x, window.y + 299),
        (window.x + 399, window.y + 299),
    ];
    session
        .wait_for("the window on screen", |session| {
            band.check();
            let frame = session.frame()?;
            Ok(corners
                .iter()
                .all(|&(x, y)| {
                    frame.pixel(x as u32, y as u32)
                        == [BAND_COLOR.r, BAND_COLOR.g, BAND_COLOR.b, 255]
                })
                .then_some(()))
        })
        .unwrap();
    // The frame callback that rappel asked for with its frame came.
    session
        .wait_for("the frame callback of the window", |_| {
            band.check();
            Ok((band.frames.load(Ordering::Relaxed) > 0).then_some(()))
        })
        .unwrap();
    // Moving the mouse in the window reaches rappel at the place of the
    // pointer in the window. The pointer may have been in the window as
    // it opened, so the move comes as an enter or as a motion.
    let (left, top) = (f64::from(window.x), f64::from(window.y));
    session.move_pointer(left + 100.0, top + 50.0).unwrap();
    let moved = session
        .wait_for("the pointer to move", |_| {
            band.check();
            Ok(band
                .pointer()
                .into_iter()
                .find(|event| (event.x, event.y) == (100.0, 50.0)))
        })
        .unwrap();
    assert!(matches!(
        moved.kind,
        PointerKind::Enter | PointerKind::Motion
    ));
    assert_eq!(moved.mods, Mods::default());
    // A request to unmap keeps the window, whose surface wgpu draws into,
    // where the band would lose its toplevel and the focus with it. A move
    // of the pointer once rappel took the request shows that rappel has
    // handled what the request did.
    band.request(Request::Unmap);
    session
        .wait_for("rappel to take the request", |_| {
            band.check();
            Ok(band.requests.lock().unwrap().is_empty().then_some(()))
        })
        .unwrap();
    session.move_pointer(left + 120.0, top + 60.0).unwrap();
    session
        .wait_for("the pointer to move again", |_| {
            band.check();
            Ok(band
                .pointer()
                .iter()
                .any(|event| (event.x, event.y) == (120.0, 60.0))
                .then_some(()))
        })
        .unwrap();
    assert!(focused(&session, APP_ID).unwrap().is_some());
    assert!(band.focused.load(Ordering::Relaxed));
    // A new title shows as the title of the window.
    assert_eq!(window.title, "rappel");
    band.request(Request::Title("vim notes.txt"));
    session
        .wait_for("the new title", |session| {
            band.check();
            Ok(focused(session, APP_ID)?.filter(|window| window.title == "vim notes.txt"))
        })
        .unwrap();
}

// Exercises the pointer over the band on GNOME Shell.
// Simulates a user who moves the mouse into the band, drags with the left
// button, clicks a side button with Shift held, turns the wheel down one
// notch and up two, and scrolls down with two fingers on a touchpad:
// rappel reads each event at its place in the band, with the modifiers
// held, the wheel in whole steps and the touchpad in logical pixels.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn reads_the_pointer_over_the_band() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start rappel and wait until it has the focus and its band shows.
    let band = Band::start(session.wayland_socket(), BAND_COLOR, false);
    session
        .wait_for("rappel to get the focus", |session| {
            band.check();
            focused(session, APP_ID)
        })
        .unwrap();
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    let (left, top) = (f64::from(area[0]), f64::from(area[1]));
    session
        .wait_for("the band on screen", |session| {
            band.check();
            let color = session
                .frame()?
                .pixel(area[0] as u32 + 100, area[1] as u32 + 50);
            Ok((color == [BAND_COLOR.r, BAND_COLOR.g, BAND_COLOR.b, 255]).then_some(()))
        })
        .unwrap();
    let wait = |session: &mut Session, what: &str, count: usize| {
        session
            .wait_for(what, |_| {
                band.check();
                Ok((band.pointer().len() >= count).then_some(()))
            })
            .unwrap();
    };
    let event = |kind, x, y, mods| PointerEvent { kind, x, y, mods };
    let none = Mods::default();
    // Moving the mouse into the band enters it at the place of the pointer.
    session.move_pointer(left + 100.0, top + 50.0).unwrap();
    wait(&mut session, "the pointer to enter", 1);
    assert_eq!(
        band.pointer()[0],
        event(PointerKind::Enter, 100.0, 50.0, none)
    );
    // A drag gives the press, the motion and the release, each at its
    // place.
    band.pointer.lock().unwrap().clear();
    session.hold_button(BTN_LEFT).unwrap();
    session.move_pointer(left + 160.0, top + 70.0).unwrap();
    session.release_button(BTN_LEFT).unwrap();
    wait(&mut session, "the drag", 3);
    let left_button = MouseButton::Left;
    assert_eq!(
        band.pointer(),
        [
            event(PointerKind::Press(left_button), 100.0, 50.0, none),
            event(PointerKind::Motion, 160.0, 70.0, none),
            event(PointerKind::Release(left_button), 160.0, 70.0, none),
        ]
    );
    // A side button clicked with Shift held is the back button, with Shift.
    band.pointer.lock().unwrap().clear();
    session.hold_key(KEY_LEFTSHIFT).unwrap();
    session.hold_button(BTN_SIDE).unwrap();
    session.release_button(BTN_SIDE).unwrap();
    session.release_key(KEY_LEFTSHIFT).unwrap();
    wait(&mut session, "the side button", 2);
    let back = MouseButton::Back;
    assert_eq!(
        band.pointer(),
        [
            event(PointerKind::Press(back), 160.0, 70.0, Mods::SHIFT),
            event(PointerKind::Release(back), 160.0, 70.0, Mods::SHIFT),
        ]
    );
    // A notch down is one step down, and two notches up are two steps up.
    band.pointer.lock().unwrap().clear();
    session.scroll(1).unwrap();
    session.scroll(-2).unwrap();
    session
        .wait_for("the wheel", |_| {
            band.check();
            let steps: i32 = band
                .pointer()
                .iter()
                .map(|event| match event.kind {
                    PointerKind::Wheel { x: 0, y } => y.abs(),
                    _ => 0,
                })
                .sum();
            Ok((steps >= 3).then_some(()))
        })
        .unwrap();
    let wheel = |y| event(PointerKind::Wheel { x: 0, y }, 160.0, 70.0, none);
    let steps: Vec<PointerEvent> = band.pointer();
    assert_eq!(steps[0], wheel(1));
    assert!(steps[1..] == [wheel(-2)] || steps[1..] == [wheel(-1), wheel(-1)]);
    // The touchpad gives the distance of the fingers.
    band.pointer.lock().unwrap().clear();
    session.scroll_by(12.5).unwrap();
    wait(&mut session, "the touchpad", 1);
    let swipe = PointerKind::Scroll { x: 0.0, y: 12.5 };
    assert_eq!(band.pointer(), [event(swipe, 160.0, 70.0, none)]);
}

// Exercises the clipboard and the primary selection on GNOME Shell.
// Simulates rappel copying text after a key press, which gives it the
// serial that Mutter asks for, another client reading that text, a second
// copy before any other input, rappel pasting it back from both
// selections without waiting for an event, pasting text that another
// client copied, and emptying the clipboard after another key press.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn copies_and_pastes_through_the_compositor() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start rappel, wait until it has the focus, and type a key.
    let band = Band::start(session.wayland_socket(), BAND_COLOR, false);
    session
        .wait_for("rappel to get the focus", |session| {
            band.check();
            focused(session, APP_ID)
        })
        .unwrap();
    let typed = |session: &mut Session, count: usize| {
        session.press_key(KEY_A).unwrap();
        session
            .wait_for("rappel to read the key", |_| {
                band.check();
                Ok((band.keys(KeyAction::Release).len() >= count).then_some(()))
            })
            .unwrap();
    };
    typed(&mut session, 1);
    // Text that rappel copies reaches another client of the clipboard.
    band.request(Request::Copy(Selection::Clipboard, "copied by rappel"));
    session
        .wait_for("the copied text", |session| {
            band.check();
            Ok(session
                .clipboard()
                .ok()
                .filter(|text| text == "copied by rappel"))
        })
        .unwrap();
    // A second copy with no input since the first, which Mutter would
    // ignore as a new selection, replaces the text that the clipboard
    // offers.
    band.request(Request::Copy(Selection::Clipboard, "copied again"));
    session
        .wait_for("the text copied again", |session| {
            band.check();
            Ok(session
                .clipboard()
                .ok()
                .filter(|text| text == "copied again"))
        })
        .unwrap();
    // rappel pastes it back from the clipboard, without waiting for the
    // next event of the compositor.
    band.request(Request::PasteAndWait(Selection::Clipboard));
    session
        .wait_for("the pasted text", |_| {
            band.check();
            Ok((band.pasted() == ["copied again"]).then_some(()))
        })
        .unwrap();
    let waited = band.waited.lock().unwrap().unwrap();
    assert!(
        waited < Duration::from_secs(1),
        "the paste waited {waited:?}"
    );
    // Text copied to the primary selection pastes from there at once,
    // before Mutter offers it back.
    band.request(Request::Copy(Selection::Primary, "selected in rappel"));
    band.request(Request::Paste(Selection::Primary));
    session
        .wait_for("the pasted primary selection", |_| {
            band.check();
            Ok((band.pasted().len() == 2).then_some(()))
        })
        .unwrap();
    assert_eq!(band.pasted()[1], "selected in rappel");
    // Text that another client copies pastes into rappel through a pipe,
    // once Mutter has offered it.
    session.set_clipboard("copied elsewhere").unwrap();
    session
        .wait_for("the text of another client", |_| {
            band.check();
            if band.pasted().len() < 3 {
                band.request(Request::Paste(Selection::Clipboard));
            }
            Ok(band.pasted().get(2).cloned())
        })
        .map(|text| assert_eq!(text, "copied elsewhere"))
        .unwrap();
    // Empty text, copied after a new key press, empties the clipboard.
    typed(&mut session, 2);
    band.request(Request::Copy(Selection::Clipboard, ""));
    session
        .wait_for("the clipboard to empty", |session| {
            band.check();
            Ok(session
                .clipboard()
                .is_ok_and(|text| text.is_empty())
                .then_some(()))
        })
        .unwrap();
}

fn premultiplied(color: Rgba) -> [u8; 3] {
    [color.r, color.g, color.b]
        .map(|c| (f64::from(c) * f64::from(color.a) / f64::from(u8::MAX)).round() as u8)
}

fn over(top: [u8; 3], alpha: u8, below: [u8; 4]) -> [u8; 3] {
    let rest = 1.0 - f64::from(alpha) / f64::from(u8::MAX);
    [0, 1, 2].map(|c| (f64::from(top[c]) + f64::from(below[c]) * rest).round() as u8)
}

fn differs(a: [u8; 3], b: [u8; 3]) -> u8 {
    (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0)
}

// Exercises the opaque region of the band on GNOME Shell.
// Simulates a band that claims to be opaque while it draws a translucent
// color. Mutter paints the opaque region of a surface without blending
// (meta-shaped-texture.c), so wherever the region reaches, the screen shows
// the band's premultiplied color instead of its blend with the desktop.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn paints_the_opaque_region_of_the_band_without_blending() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Pick the middle and the far corner of where the band will be, and
    // check that blending would show there: the desktop below them is not
    // too dark.
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    let band_height = (f64::from(area[3]) * BAND_HEIGHT).round() as i32;
    let points = [
        (area[0] + area[2] / 2, area[1] + band_height / 2),
        (area[0] + area[2] - 2, area[1] + band_height - 2),
    ]
    .map(|(x, y)| (x as u32, y as u32));
    let desktop = session.frame().unwrap();
    let unblended = premultiplied(TRANSLUCENT);
    for (x, y) in points {
        let blended = over(unblended, TRANSLUCENT.a, desktop.pixel(x, y));
        assert!(differs(blended, unblended) >= 16, "the desktop is too dark");
    }
    // Start rappel with a translucent band that has its opaque region.
    let band = Band::start(session.wayland_socket(), TRANSLUCENT, true);
    // Both points show the band's color as it is, without the desktop.
    session
        .wait_for("the band painted without blending", |session| {
            band.check();
            let frame = session.frame()?;
            Ok(points
                .iter()
                .all(|&(x, y)| {
                    let [r, g, b, _] = frame.pixel(x, y);
                    differs([r, g, b], unblended) <= 2
                })
                .then_some(()))
        })
        .unwrap();
}

// Exercises the waker of the event loop.
// Simulates another thread, such as the one that reads the output of the
// shell, waking the event loop twice while it waits for the compositor.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn wakes_the_event_loop_from_another_thread() {
    logs();
    let session = Session::start(SessionOptions::default()).unwrap();
    // Connect to the compositor, make a waker, and let the events of the
    // start-up pass.
    let options = PlatformOptions {
        app_id: APP_ID.to_owned(),
        title: "rappel".to_owned(),
        placement: Placement {
            width: 1.0,
            height: BAND_HEIGHT,
            ..Placement::default()
        },
        window: false,
        hidden: false,
    };
    let mut platform = Platform::connect_to(&session.wayland_socket(), &options).unwrap();
    let waker = platform.waker().unwrap();
    let wakes = |events: Vec<Event>| events.iter().filter(|e| **e == Event::Wake).count();
    while !platform
        .dispatch(Some(Duration::from_millis(200)))
        .unwrap()
        .is_empty()
    {}
    // Two wakes from another thread end the next dispatch with one event.
    thread::spawn(move || {
        waker.wake();
        waker.wake();
    })
    .join()
    .unwrap();
    let events = platform.dispatch(Some(Duration::from_secs(5))).unwrap();
    assert_eq!(wakes(events), 1);
    // Without a wake, the next dispatch gives none.
    let events = platform.dispatch(Some(Duration::from_millis(200))).unwrap();
    assert_eq!(wakes(events), 0);
}

// Exercises the watch of a file through the event loop.
// Simulates an editor that writes the config file three times in quick
// succession: one change is reported, once no write has come for 200 ms.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn reports_a_changed_file_once_it_settles() {
    logs();
    let session = Session::start(SessionOptions::default()).unwrap();
    // Connect to the compositor, watch a file of the session, and let the
    // events of the start-up pass.
    let options = PlatformOptions {
        app_id: APP_ID.to_owned(),
        title: "rappel".to_owned(),
        placement: Placement::default(),
        window: false,
        hidden: true,
    };
    let mut platform = Platform::connect_to(&session.wayland_socket(), &options).unwrap();
    let path = session.dir().join("watched.kdl");
    fs::write(&path, "opacity 1.0\n").unwrap();
    platform.watch(Watch::new(&path).unwrap());
    let changes = |events: Vec<Event>| events.iter().filter(|e| **e == Event::FileChanged).count();
    while !platform
        .dispatch(Some(Duration::from_millis(200)))
        .unwrap()
        .is_empty()
    {}
    // Write the file three times, 50 ms apart: no change is reported yet.
    for opacity in ["0.9", "0.8", "0.7"] {
        fs::write(&path, format!("opacity {opacity}\n")).unwrap();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(changes(platform.dispatch(Some(Duration::ZERO)).unwrap()), 0);
    }
    // One change comes within a second, and no other follows it.
    let written = Instant::now();
    let mut reported = 0;
    while written.elapsed() < Duration::from_secs(1) {
        reported += changes(platform.dispatch(Some(Duration::from_millis(100))).unwrap());
    }
    assert_eq!(reported, 1);
}

// Exercises a new placement of the band while it shows.
// Simulates config.kdl changed to a band half as wide: the band is laid out
// again at once, at half its width, without waiting for the compositor.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn lays_the_band_out_again_for_a_new_placement() {
    logs();
    let session = Session::start(SessionOptions::default()).unwrap();
    // Connect to the compositor and wait for the size of the band.
    let placement = Placement {
        width: 1.0,
        height: BAND_HEIGHT,
        ..Placement::default()
    };
    let options = PlatformOptions {
        app_id: APP_ID.to_owned(),
        title: "rappel".to_owned(),
        placement: placement.clone(),
        window: false,
        hidden: false,
    };
    let mut platform = Platform::connect_to(&session.wayland_socket(), &options).unwrap();
    let width = |events: Vec<Event>| {
        events.into_iter().find_map(|event| match event {
            Event::Configure { width, .. } => Some(width),
            _ => None,
        })
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    let full = loop {
        assert!(Instant::now() < deadline, "the band got no size");
        if let Some(width) = width(platform.dispatch(Some(Duration::from_millis(100))).unwrap()) {
            break width;
        }
    };
    // Half the width: the next dispatch, which does not wait, reports the
    // band at half its width.
    platform.set_placement(Placement {
        width: 0.5,
        ..placement
    });
    let half = width(platform.dispatch(Some(Duration::ZERO)).unwrap());
    assert!(
        half.is_some_and(|half| half.abs_diff(full / 2) <= 1),
        "{half:?} of {full}"
    );
}

// Exercises text from an input method: once rappel enables text input,
// GNOME Shell passes its keys through IBus, which composes a dead key into
// a preedit and then into text, and the keys it takes never reach rappel
// as keys.
// Simulates typing e with an acute accent on a German layout, the way a
// Japanese input method composes text too.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn takes_text_from_the_input_method() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Switch the session to a German layout, which IBus serves.
    let set: bool = session
        .eval(
            "(() => {
                const settings = new Gio.Settings({ schema_id: 'org.gnome.desktop.input-sources' });
                const set = settings.set_value('sources', new GLib.Variant('a(ss)', [['xkb', 'de']]));
                Gio.Settings.sync();
                return set;
            })()",
        )
        .unwrap();
    assert!(set);
    // Start rappel and wait until it has the focus.
    let band = Band::start(session.wayland_socket(), BAND_COLOR, false);
    session
        .wait_for("rappel to get the focus", |session| {
            band.check();
            focused(session, APP_ID)
        })
        .unwrap();
    // Enable text input for the terminal.
    band.request(Request::TextInput(Some(TextInput {
        purpose: InputPurpose::Terminal,
        caret: Caret {
            x: 10,
            y: 10,
            width: 8,
            height: 18,
        },
    })));
    // Type the dead acute until IBus shows it as a preedit: the first
    // presses may come before IBus serves the new layout.
    session
        .wait_for("the preedit of the dead key", |session| {
            band.check();
            if band
                .composed()
                .iter()
                .any(|line| line.starts_with("preedit"))
            {
                return Ok(Some(()));
            }
            session.press_key(KEY_EQUAL)?;
            thread::sleep(Duration::from_millis(200));
            Ok(None)
        })
        .unwrap();
    // Type e: IBus commits the composed letter and ends the preedit.
    let pressed = band.keys(KeyAction::Press).len();
    session.press_key(KEY_E).unwrap();
    session
        .wait_for("the composed letter", |_| {
            band.check();
            let composed = band.composed();
            Ok(composed
                .ends_with(&["commit \u{e9}".to_owned(), "no preedit".to_owned()])
                .then_some(()))
        })
        .unwrap();
    // Neither key reached rappel as a key.
    let keys = band.keys(KeyAction::Press);
    assert!(keys[pressed..].is_empty(), "{keys:?}");
}
