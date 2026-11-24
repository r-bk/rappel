mod common;

use std::{fs, path::Path, process::Command};

use common::{BAND_LINE, PADDING, default_band, lavapipe, logs, rgb, session, start_with};
use rappel_harness::{Frame, Session};
use rappel_text::{Discovery, Face, FontQuery, HintStyle, RasterKind, Slant, Weight};
use rappel_ui::{FontSpec, Fonts};

const FAMILY: &str = "Ubuntu Mono";
const POINTS: f64 = 13.0;
const COLRV1: &str = "Noto-COLRv1-Subset.ttf";

fn color_emoji_font() -> bool {
    let Ok(discovery) = Discovery::new() else {
        return false;
    };
    let query = FontQuery {
        family: "emoji".to_owned(),
        weight: Weight::REGULAR,
        slant: Slant::Roman,
        points: POINTS,
        dpi: 96.0,
        hint_style: HintStyle::Slight,
    };
    discovery.best(&query).is_ok_and(|found| {
        Face::load(&found.candidate.path, found.candidate.index)
            .is_ok_and(|face| face.has_color_bitmaps() || face.has_color_layers())
    })
}

fn yellow([r, g, b]: [u8; 3]) -> bool {
    r > 200 && g > 120 && b < 100
}

fn red([r, g, b]: [u8; 3]) -> bool {
    r > 160 && g < 100 && b < 100
}

fn count(frame: &Frame, [x, y, width, height]: [i32; 4], wanted: fn([u8; 3]) -> bool) -> usize {
    let mut count = 0;
    for row in y..y + height {
        for col in x..x + width {
            if wanted(rgb(frame.pixel(col as u32, row as u32))) {
                count += 1;
            }
        }
    }
    count
}

// Exercises color emoji in the band: each shows in its own colors inside
// the two cells it takes, and none reaches the cells around it.
// Simulates a program that prints a grinning face and a heart with VS16
// on the first row and hides the cursor, in Ubuntu Mono 13 with the
// desktop's font for emoji; skipped when that font has no color.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn draws_color_emoji_in_their_cells() {
    if !color_emoji_font() {
        eprintln!("skipped: fontconfig finds no color font for emoji");
        return;
    }
    logs();
    let mut session = session(1);
    check_emoji_in_their_cells(&mut session);
}

// Exercises color emoji of a COLRv1 font in the band, which takes the
// cells of a bitmap emoji.
// Simulates a desktop whose font for emoji is the COLRv1 build of Noto
// Color Emoji, as on Fedora: the session installs the subset of the
// fixtures as a font of the user, and fontconfig rejects every other
// build of Noto Color Emoji.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn draws_colr_emoji_in_their_cells() {
    logs();
    let mut session = session(1);
    // Install the subset and the rule that leaves it alone in its family.
    let fonts = session.dir().join("data").join("fonts");
    fs::create_dir_all(&fonts).unwrap();
    let subset = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rappel-text/fixtures/fonts")
        .join(COLRV1);
    fs::copy(subset, fonts.join(COLRV1)).unwrap();
    let config = session.dir().join("config").join("fontconfig");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("fonts.conf"), only(&fonts.join(COLRV1))).unwrap();
    // fontconfig, with the directories of the session, gives the subset
    // for the family emoji.
    let matched = Command::new("fc-match")
        .args(["-f", "%{file}", "emoji"])
        .env("XDG_CONFIG_HOME", session.dir().join("config"))
        .env("XDG_DATA_HOME", session.dir().join("data"))
        .env("XDG_CACHE_HOME", session.dir().join("cache"))
        .output()
        .unwrap();
    let file = String::from_utf8_lossy(&matched.stdout).into_owned();
    assert!(file.ends_with(COLRV1), "{file}");
    check_emoji_in_their_cells(&mut session);
}

fn only(subset: &Path) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n\
         <!DOCTYPE fontconfig SYSTEM \"urn:fontconfig:fonts.dtd\">\n\
         <fontconfig>\n  <selectfont>\n    <rejectfont>\n      \
         <pattern><patelt name=\"family\"><string>Noto Color Emoji</string></patelt></pattern>\n    \
         </rejectfont>\n    <acceptfont>\n      \
         <pattern><patelt name=\"file\"><string>{}</string></patelt></pattern>\n    \
         </acceptfont>\n  </selectfont>\n</fontconfig>\n",
        subset.display()
    )
}

fn check_emoji_in_their_cells(session: &mut Session) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/emoji.sh");
    let log = session.dir().join("emoji");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("EMOJI_LOG", log.clone().into_os_string()),
    ];
    let mut rappel = start_with(session, &[], vars);
    // Find the cells of the first row.
    let cell = Fonts::new(&FontSpec::new(FAMILY, POINTS), RasterKind::default())
        .unwrap()
        .cell(1.0)
        .unwrap();
    let [x, y, _, _] = default_band(session);
    let (left, top) = (x + BAND_LINE + PADDING, y + PADDING);
    let (width, height) = (cell.width as i32, cell.height as i32);
    let cells = |first: i32, count: i32| [left + first * width, top, count * width, height];
    // Wait until the program printed and the face shows.
    let printed = log.with_extension("printed");
    session
        .wait_for("the emoji to show", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let shown = printed.exists() && count(&session.frame()?, cells(0, 2), yellow) > 50;
            Ok(shown.then_some(()))
        })
        .unwrap();
    let frame = session.frame().unwrap();
    // The face is yellow in its two cells, and the heart red in the next
    // two.
    assert!(count(&frame, cells(2, 2), red) > 30);
    // Neither reaches the empty cells after them, the row below, or the
    // line above the band.
    for area in [
        cells(4, 4),
        [left, top + height, 8 * width, height],
        [left, top - PADDING, 8 * width, PADDING],
    ] {
        assert_eq!(count(&frame, area, yellow), 0, "{area:?}");
        assert_eq!(count(&frame, area, red), 0, "{area:?}");
    }
}
