mod common;

use common::{
    configure, default_band, lavapipe, logged, logs, session, start_with, theme, work_area,
};
use rappel_harness::{Client, Session};
use rappel_ui::Theme;
use rappel_vt::ColorScheme;

type Probes = Vec<(u32, u32)>;
type Colored = Vec<((u32, u32), [u8; 3])>;

const INSIDE: i32 = 2;
const OUTSIDE: i32 = 3;

fn rgb(pixel: [u8; 4]) -> [u8; 3] {
    [pixel[0], pixel[1], pixel[2]]
}

fn background() -> [u8; 3] {
    let color = theme().palette.background;
    [color.r, color.g, color.b]
}

fn light_background() -> [u8; 3] {
    let color = Theme::gnome(ColorScheme::Light, None, false)
        .palette
        .background;
    [color.r, color.g, color.b]
}

fn tab_bar() -> [u8; 3] {
    let color = theme().tab_bar.background;
    [color.r, color.g, color.b]
}

fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 2)
}

fn start(session: &mut Session) -> Client {
    let vars = [("VK_DRIVER_FILES", lavapipe()), ("SHELL", "/bin/sh".into())];
    start_with(session, &[], vars)
}

fn band(session: &Session, width: f64, height: f64) -> (i32, i32, [i32; 4]) {
    let area = work_area(session);
    let band_width = (f64::from(area[2]) * width).round() as i32;
    let band_height = (f64::from(area[3]) * height).round() as i32;
    (band_width, band_height, area)
}

// The probes inside the band expect the background of the terminal, but
// the one at its free edge, which lies in the outer margin of the tab bar,
// expects the background of the bar.
fn probes(band: [i32; 4], area: [i32; 4]) -> (Colored, Probes) {
    let [x, y, width, height] = band;
    let (middle_x, middle_y) = (x + width / 2, y + height / 2);
    let [left, top, area_width, area_height] = area;
    let from_top = y - top <= top + area_height - (y + height);
    let (upper, lower) = if from_top {
        (background(), tab_bar())
    } else {
        (tab_bar(), background())
    };
    let inside = [
        ((x + INSIDE, middle_y), background()),
        ((x + width - 1 - INSIDE, middle_y), background()),
        ((middle_x, y + INSIDE), upper),
        ((middle_x, y + height - 1 - INSIDE), lower),
    ];
    let outside = [
        (x - OUTSIDE, middle_y),
        (x + width - 1 + OUTSIDE, middle_y),
        (middle_x, y - OUTSIDE),
        (middle_x, y + height - 1 + OUTSIDE),
    ];
    let in_area = |&(px, py): &(i32, i32)| {
        (left..left + area_width).contains(&px) && (top..top + area_height).contains(&py)
    };
    let inside = inside
        .iter()
        .filter(|(point, _)| in_area(point))
        .map(|&((px, py), color)| ((px as u32, py as u32), color))
        .collect();
    let outside = outside
        .iter()
        .filter(|point| in_area(point))
        .map(|&(px, py)| (px as u32, py as u32))
        .collect();
    (inside, outside)
}

fn wait_for_band(session: &mut Session, rappel: &mut Client, band: [i32; 4]) {
    let (inside, outside) = probes(band, work_area(session));
    session
        .wait_for("the band in its place", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            let filled = inside
                .iter()
                .all(|&((x, y), color)| close(rgb(frame.pixel(x, y)), color));
            let clear = outside
                .iter()
                .all(|&(x, y)| !close(rgb(frame.pixel(x, y)), background()));
            Ok((filled && clear).then_some(()))
        })
        .unwrap();
}

// Exercises the bottom edge, given as a property.
// Simulates a band that rises from the bottom of the work area, 40% high,
// at the default width in the middle.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn places_the_band_at_the_bottom_edge() {
    logs();
    let mut session = session(1);
    // Write the edge and the height as properties of the placement.
    configure(
        &session,
        "appearance {\n    placement edge=\"bottom\" height=\"40%\"\n}\n",
    );
    let (width, height, [x, y, area_width, area_height]) = band(&session, 0.8, 0.4);
    // Start rappel: the band touches the bottom of the work area, and the
    // desktop shows above and beside it.
    let mut rappel = start(&mut session);
    let band = [
        x + (area_width - width) / 2,
        y + area_height - height,
        width,
        height,
    ];
    wait_for_band(&mut session, &mut rappel, band);
}

// Exercises the width and the alignment, given as child nodes.
// Simulates a band half as wide as the work area, on its right, at the
// default height at the top.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn places_a_narrow_band_on_the_right() {
    logs();
    let mut session = session(1);
    // Write the width and the alignment as child nodes of the placement.
    configure(
        &session,
        "appearance {\n    placement {\n        width \"50%\"\n        align \"right\"\n    }\n}\n",
    );
    let (width, height, [x, y, area_width, _]) = band(&session, 0.5, 0.8);
    // Start rappel: the band touches the right edge of the work area, and
    // the desktop shows left of it and below it.
    let mut rappel = start(&mut session);
    let band = [x + area_width - width, y, width, height];
    wait_for_band(&mut session, &mut rappel, band);
}

// Exercises the gap, given as a property beside a height given as a child
// node.
// Simulates a band that hangs 40 logical pixels below the top of the work
// area, half as high as it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn leaves_a_gap_above_the_band() {
    logs();
    let mut session = session(1);
    // Write the gap as a property, and the height as a child node.
    configure(
        &session,
        "appearance {\n    placement gap=40 {\n        height \"50%\"\n    }\n}\n",
    );
    let (width, height, [x, y, area_width, _]) = band(&session, 0.8, 0.5);
    // Start rappel: the desktop shows in the gap above the band.
    let mut rappel = start(&mut session);
    let band = [x + (area_width - width) / 2, y + 40, width, height];
    wait_for_band(&mut session, &mut rappel, band);
}

// Exercises a config file with a wrong value and a misspelled setting.
// Simulates an opacity out of range and a height misspelled in the
// placement: rappel logs both with the path and the place, and shows an
// opaque band in the default place.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn logs_wrong_settings_and_keeps_the_defaults() {
    logs();
    let mut session = session(1);
    // Write the two mistakes.
    configure(
        &session,
        "appearance opacity=2 {\n    placement heigth=\"50%\"\n}\n",
    );
    let band = default_band(&session);
    // Start rappel: the band is opaque, 80% wide and high, in the middle of
    // the top edge.
    let mut rappel = start(&mut session);
    wait_for_band(&mut session, &mut rappel, band);
    // Each mistake is logged after the path of the file, at its place.
    let path = session.dir().join("config/rappel/config.kdl");
    let path = path.display();
    assert!(logged(
        session.dir(),
        &format!("{path}:1:12: opacity takes a number from 0 to 1")
    ));
    assert!(logged(
        session.dir(),
        &format!("{path}:2:15: heigth is not a setting of placement")
    ));
}

// Exercises the file that --config names.
// Simulates a config file at the XDG path that puts the band at the bottom,
// and a file named on the command line that makes it narrow on the right:
// the named file wins, and the one at the XDG path is not read.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn reads_the_file_that_the_command_line_names() {
    logs();
    let mut session = session(1);
    // Write a file at the XDG path, and name the fixture on the command
    // line.
    configure(
        &session,
        "appearance {\n    placement edge=\"bottom\" height=\"40%\"\n}\n",
    );
    let named = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/narrow.kdl");
    let (width, height, [x, y, area_width, _]) = band(&session, 0.5, 0.8);
    // Start rappel: the band is half as wide, on the right, at the top and
    // at the default height.
    let vars = [("VK_DRIVER_FILES", lavapipe()), ("SHELL", "/bin/sh".into())];
    let mut rappel = start_with(&mut session, &["--config", named], vars);
    let band = [x + area_width - width, y, width, height];
    wait_for_band(&mut session, &mut rappel, band);
}

// Exercises the reload of the config file while the band shows.
// Simulates a user who edits config.kdl: a narrow band on the right, then
// the light theme too, then a save halfway through an edit, which does not
// parse, and at last the removal of the file.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn follows_changes_of_the_config_file() {
    logs();
    let mut session = session(1);
    // Start rappel without a config file: the band takes its default place.
    let mut rappel = start(&mut session);
    let default = default_band(&session);
    wait_for_band(&mut session, &mut rappel, default);
    // Write a narrow band on the right: the band moves there.
    let narrow = "appearance {\n    placement width=\"50%\" align=\"right\"\n";
    configure(&session, &format!("{narrow}}}\n"));
    let (width, height, [x, y, area_width, _]) = band(&session, 0.5, 0.8);
    let band = [x + area_width - width, y, width, height];
    wait_for_band(&mut session, &mut rappel, band);
    // Add the light theme: the terminal takes its background.
    configure(
        &session,
        &format!("{narrow}    theme \"gnome-light\"\n}}\n"),
    );
    let middle = ((band[0] + width / 2) as u32, (band[1] + height / 2) as u32);
    session
        .wait_for("the light theme", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let pixel = rgb(session.frame()?.pixel(middle.0, middle.1));
            Ok(close(pixel, light_background()).then_some(()))
        })
        .unwrap();
    // Save a file that does not parse: rappel says so. A frame of a new
    // screen cast, which starts after the log line, still shows the narrow
    // band on the right in the light theme.
    configure(&session, narrow);
    session
        .wait_for("the file that does not parse to be logged", |session| {
            Ok(logged(session.dir(), "the config file does not parse").then_some(()))
        })
        .unwrap();
    let (inside, outside) = probes(band, work_area(&session));
    let frame = session.frame().unwrap();
    let pixel = rgb(frame.pixel(middle.0, middle.1));
    assert!(close(pixel, light_background()), "{pixel:?}");
    let placed = inside
        .iter()
        .filter(|&&(_, color)| color != tab_bar())
        .all(|&((x, y), _)| close(rgb(frame.pixel(x, y)), light_background()));
    let clear = outside
        .iter()
        .all(|&(x, y)| !close(rgb(frame.pixel(x, y)), light_background()));
    assert!(placed && clear, "the band left its place");
    // Remove the file: the band goes back to its default place and theme.
    std::fs::remove_file(session.dir().join("config/rappel/config.kdl")).unwrap();
    wait_for_band(&mut session, &mut rappel, default);
}
