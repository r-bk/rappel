mod common;

use common::{logged, logs, session, start, start_with};
use rappel_harness::{Client, Error, Frame, Session};

const BAND_HEIGHT: f64 = 0.5;
const WHITE: [u8; 3] = [255, 255, 255];
const KEY_A: u32 = 30;
const KEY_B: u32 = 48;
const EDGE_WIDTH: i32 = 40;

struct Points {
    block: (u32, u32),
    background: (u32, u32),
    edge: [u32; 4],
}

fn points(session: &Session) -> Points {
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    let band_height = (f64::from(area[3]) * BAND_HEIGHT).round() as i32;
    Points {
        block: ((area[0] + 3) as u32, (area[1] + 3) as u32),
        background: (
            (area[0] + area[2] - 20) as u32,
            (area[1] + band_height / 2) as u32,
        ),
        edge: [
            area[0] as u32,
            area[1] as u32,
            (area[0] + EDGE_WIDTH) as u32,
            (area[1] + band_height) as u32,
        ],
    }
}

fn crop(frame: &Frame, [left, top, right, bottom]: [u32; 4]) -> Vec<[u8; 3]> {
    (top..bottom)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .map(|(x, y)| rgb(frame.pixel(x, y)))
        .collect()
}

fn rgb(pixel: [u8; 4]) -> [u8; 3] {
    [pixel[0], pixel[1], pixel[2]]
}

fn wait_for_band(session: &mut Session, rappel: &mut Client, points: &Points, background: [u8; 3]) {
    session
        .wait_for("the sample on screen", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            let block = rgb(frame.pixel(points.block.0, points.block.1));
            let shown = rgb(frame.pixel(points.background.0, points.background.1));
            let close = (0..3).all(|c| shown[c].abs_diff(background[c]) <= 2);
            Ok((block == WHITE && close).then_some(()))
        })
        .unwrap();
}

// Exercises the rappel binary at its default opacity on GNOME Shell.
// Simulates rappel started without options: the band shows the sample in
// white on an opaque black background at the top of the work area.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_sample_on_an_opaque_band() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Start rappel and wait until it has the focus.
    let mut rappel = start(&mut session, &[]);
    // The sample's top-left full block is white, and the band's background
    // right of the sample is black.
    wait_for_band(&mut session, &mut rappel, &points, [0, 0, 0]);
    // rappel drew with lavapipe, as the test asked.
    assert!(logged(session.dir(), "software=true"));
}

// Exercises the GPU that the rappel binary draws with on GNOME Shell.
// Simulates Mesa's device-select layer listing lavapipe first among all
// the Vulkan devices of the machine, as it lists first the GPU that GNOME
// Shell composites on. On a machine with a GPU, wgpu would rank that GPU
// above lavapipe if rappel asked it for a power preference.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn draws_with_the_gpu_that_mesa_lists_first() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Start rappel with every Vulkan driver, and lavapipe listed first.
    let mut rappel = start_with(&mut session, &[], ("MESA_VK_DEVICE_SELECT", "cpu".into()));
    // The band shows the sample.
    wait_for_band(&mut session, &mut rappel, &points, [0, 0, 0]);
    // rappel drew with lavapipe.
    assert!(logged(session.dir(), "software=true"));
}

// Exercises the rappel binary with a translucent band on GNOME Shell.
// Simulates rappel started with --opacity 0.8: the sample stays opaque
// white, while the band's black background lets a fifth of the desktop
// through.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_sample_on_a_translucent_band() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Note the desktop where the band's background will be, and check that
    // it is bright enough to tell a translucent band from an opaque one.
    let desktop = rgb(session
        .frame()
        .unwrap()
        .pixel(points.background.0, points.background.1));
    assert!(desktop.iter().any(|&c| c >= 32), "the desktop is too dark");
    // Start rappel at 80 percent opacity, which is an alpha of 204.
    let mut rappel = start(&mut session, &["--opacity", "0.8"]);
    // The sample's top-left full block is white, and the background shows
    // the desktop scaled by 1 - 204 / 255.
    let through = desktop.map(|c| (f64::from(c) * 51.0 / 255.0).round() as u8);
    wait_for_band(&mut session, &mut rappel, &points, through);
    // rappel drew with lavapipe, as the test asked.
    assert!(logged(session.dir(), "software=true"));
}

// Exercises drawing a typed key into the band on GNOME Shell.
// Simulates a user who types a key while rappel has the focus, and then
// another one: each shows at the band's left edge below the sample, in
// place of the one before.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn draws_the_typed_key() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Start rappel and wait until the band shows the sample.
    let mut rappel = start(&mut session, &[]);
    wait_for_band(&mut session, &mut rappel, &points, [0, 0, 0]);
    let mut edge = |session: &Session| -> Result<Vec<[u8; 3]>, Error> {
        assert!(!rappel.has_exited(), "rappel exited");
        Ok(crop(&session.frame()?, points.edge))
    };
    let before = edge(&session).unwrap();
    // Typing a changes the band's left edge.
    session.press_key(KEY_A).unwrap();
    let typed = session
        .wait_for("the a on screen", |session| {
            let now = edge(session)?;
            Ok((now != before).then_some(now))
        })
        .unwrap();
    // Typing b changes it again.
    session.press_key(KEY_B).unwrap();
    session
        .wait_for("the b on screen", |session| {
            let now = edge(session)?;
            Ok((now != typed && now != before).then_some(()))
        })
        .unwrap();
}
