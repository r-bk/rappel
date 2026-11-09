use std::{
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use rappel_harness::{Error, Session, SessionOptions, Window, reference};
use rappel_linux::{Event, Platform, PlatformOptions};
use rappel_render::{Correction, RendererOptions, WindowRenderer};
use rappel_ui::{Rgba, Scene};
use rappel_vt::{Key, KeyAction, KeyEvent, ModifierKey, Mods};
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
const KEY_LEFTSHIFT: u32 = 42;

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
    focused: Arc<AtomicBool>,
    keys: Arc<Mutex<Vec<KeyEvent>>>,
    thread: Option<JoinHandle<()>>,
}

impl Band {
    fn start(socket: PathBuf, color: Rgba, opaque: bool) -> Band {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let frames = Arc::new(AtomicU32::new(0));
        let counted = frames.clone();
        let focused = Arc::new(AtomicBool::new(false));
        let focus = focused.clone();
        let keys = Arc::new(Mutex::new(Vec::new()));
        let read = keys.clone();
        let thread = thread::spawn(move || {
            let options = PlatformOptions {
                app_id: APP_ID.to_owned(),
                title: "rappel".to_owned(),
                band_height: BAND_HEIGHT,
                monitor: None,
            };
            let mut platform = Platform::connect_to(&socket, &options).unwrap();
            let renderer_options = RendererOptions {
                software: true,
                correction: Correction::NONE,
            };
            let mut renderer =
                WindowRenderer::new(renderer_options, platform.band_handle().unwrap()).unwrap();
            assert!(color.a == u8::MAX || renderer.draws_translucent());
            platform.set_opaque(opaque);
            while !stopped.load(Ordering::Relaxed) {
                let events = platform.dispatch(Some(Duration::from_millis(10))).unwrap();
                for event in events {
                    match event {
                        Event::Configure {
                            width,
                            height,
                            scale,
                        } => {
                            let scene = Scene {
                                width: (f64::from(width) * scale).round() as u32,
                                height: (f64::from(height) * scale).round() as u32,
                                background: color,
                                ..Default::default()
                            };
                            platform.request_frame();
                            renderer.present(&scene).unwrap();
                        }
                        Event::Frame => {
                            counted.fetch_add(1, Ordering::Relaxed);
                        }
                        Event::Focus(has) => focus.store(has, Ordering::Relaxed),
                        Event::Key(event) => read.lock().unwrap().push(event),
                        Event::Close | Event::Hotkey { .. } | Event::Wake => {}
                    }
                }
            }
            drop(renderer);
        });
        Band {
            stop,
            frames,
            focused,
            keys,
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
        band_height: BAND_HEIGHT,
        monitor: None,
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
