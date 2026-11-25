mod common;

use std::{collections::BTreeSet, fs, path::Path, process::Command};

use common::{
    BAND_LINE, PADDING, close, default_band, foreground, lavapipe, logs, rgb, session, start_with,
    theme,
};
use rappel_harness::{Frame, Session};

const FONTS: [&str; 4] = [
    "AdwaitaMono-Regular.ttf",
    "NotoSansCJKsc-Subset.otf",
    "Noto-COLRv1-Wide-Subset.ttf",
    "NotoSansDevanagari-Subset.ttf",
];
const SHOWN: [(&str, i32, i32); 5] = [
    ("the CJK characters", 0, 4),
    ("the family emoji", 5, 2),
    ("the flag", 8, 2),
    ("the accented letter", 11, 1),
    ("the Hindi cluster", 13, 2),
];
const BLOCK: i32 = 16;

struct Cell {
    left: i32,
    width: i32,
    height: i32,
}

fn background() -> [u8; 3] {
    let color = theme().palette.background;
    [color.r, color.g, color.b]
}

fn ink(frame: &Frame, [x, y, width, height]: [i32; 4]) -> usize {
    let mut count = 0;
    for row in y..y + height {
        for col in x..x + width {
            if !close(rgb(frame.pixel(col as u32, row as u32)), background()) {
                count += 1;
            }
        }
    }
    count
}

fn darker(frame: &Frame, [x, y, width, height]: [i32; 4]) -> usize {
    let red = background()[0].saturating_sub(10);
    (y..y + height)
        .flat_map(|row| (x..x + width).map(move |col| (col, row)))
        .filter(|&(col, row)| frame.pixel(col as u32, row as u32)[0] < red)
        .count()
}

fn lit(frame: &Frame, x: i32, y: i32) -> bool {
    close(rgb(frame.pixel(x as u32, y as u32)), foreground())
}

fn block(frame: &Frame, (left, top): (i32, i32), right: i32) -> Option<Cell> {
    let y = top + 2;
    let end = (left..right).rev().find(|&x| lit(frame, x, y))?;
    let start = (left..end).rev().find(|&x| !lit(frame, x, y))? + 1;
    let height = (top..top + 100).find(|&y| !lit(frame, start, y))? - top;
    (height > 0).then_some(Cell {
        left: start,
        width: end + 1 - start,
        height,
    })
}

fn install_fixture_fonts(session: &Session) {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rappel-text/fixtures/fonts");
    let fonts = session.dir().join("data").join("fonts");
    fs::create_dir_all(&fonts).unwrap();
    for name in FONTS {
        fs::copy(fixtures.join(name), fonts.join(name)).unwrap();
    }
    let config = session.dir().join("config").join("fontconfig");
    fs::create_dir_all(&config).unwrap();
    let rule = format!(
        "<?xml version=\"1.0\"?>\n\
         <!DOCTYPE fontconfig SYSTEM \"urn:fontconfig:fonts.dtd\">\n\
         <fontconfig>\n  <selectfont>\n    \
         <rejectfont><glob>*</glob></rejectfont>\n    \
         <acceptfont><glob>{}/*</glob></acceptfont>\n  \
         </selectfont>\n</fontconfig>\n",
        fonts.display()
    );
    fs::write(config.join("fonts.conf"), rule).unwrap();
    // fontconfig, with the directories of the session, lists the fixture
    // fonts and no other.
    let listed = Command::new("fc-list")
        .args(["-f", "%{file}\n"])
        .env("HOME", session.dir().join("home"))
        .env("XDG_CONFIG_HOME", session.dir().join("config"))
        .env("XDG_DATA_HOME", session.dir().join("data"))
        .env("XDG_CACHE_HOME", session.dir().join("cache"))
        .output()
        .unwrap();
    let listed: BTreeSet<String> = String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(|file| Some(Path::new(file).file_name()?.to_string_lossy().into_owned()))
        .collect();
    let wanted: BTreeSet<String> = FONTS.iter().map(|&name| name.to_owned()).collect();
    assert_eq!(listed, wanted);
}

// Exercises wide characters, emoji sequences and combining marks that a
// program prints through the PTY: each shows inside the cells that
// rappel-vt gives it, and what follows them starts in the column that those
// cells add up to.
// Simulates a program that hides the cursor and prints two CJK characters,
// a family of three joined by U+200D, a flag, a letter with a combining
// accent and the Hindi U+0915 U+093E, each followed by a space, then a full
// block; the session has the fixture fonts alone, installed as fonts of the
// user, so that no font of the machine draws them, and Adwaita Mono 13 as
// the monospace font of the desktop.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn draws_wide_characters_in_their_cells() {
    logs();
    let mut session = session(1);
    install_fixture_fonts(&session);
    session
        .set_setting(
            "org.gnome.desktop.interface",
            "monospace-font-name",
            "Adwaita Mono 13",
        )
        .unwrap();
    // Start the program as the shell of the band.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wide.sh");
    let log = session.dir().join("wide");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("WIDE_LOG", log.clone().into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    // Wait until it printed and the block shows; the block fills its cell,
    // which gives the size of a cell.
    let [x, y, width, _] = default_band(&session);
    let origin = (x + BAND_LINE + PADDING, y + PADDING);
    let printed = log.with_extension("printed");
    let cell = session
        .wait_for("the block to show", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            if !printed.exists() {
                return Ok(None);
            }
            Ok(block(&session.frame()?, origin, x + width - 10))
        })
        .unwrap();
    let frame = session.frame().unwrap();
    let cells = |first: i32, count: i32| {
        [
            origin.0 + first * cell.width,
            origin.1,
            count * cell.width,
            cell.height,
        ]
    };
    // The block lies in the column that the cells before it add up to.
    assert_eq!(cell.left, origin.0 + BLOCK * cell.width);
    // Each shows in its cells, and leaves the middle of the space after it
    // blank.
    for (what, first, count) in SHOWN {
        assert!(ink(&frame, cells(first, count)) > 10, "no ink of {what}");
        let [left, top, width, height] = cells(first + count, 1);
        let middle = [left + 2, top, width - 4, height];
        assert_eq!(ink(&frame, middle), 0, "ink of {what} after their cells");
    }
    // Each CJK character shows in both of its cells, where the box of a
    // missing glyph would take the first alone.
    for col in 0..4 {
        assert!(ink(&frame, cells(col, 1)) > 20, "no ink in column {col}");
    }
    // The flag shows its blue, whose red lies below that of the background,
    // which text in the color of the foreground cannot reach: it comes from
    // the color font, not as the boxes of two missing glyphs. Three such
    // boxes for the family would reach the space after it.
    assert!(darker(&frame, cells(8, 2)) > 20, "the flag has no blue");
    // The headline of the Hindi cluster runs across the line between its
    // two cells, where the boxes of two missing glyphs leave a gap.
    let line = origin.0 + 14 * cell.width;
    let across = |y| (line - 2..line + 3).all(|x| ink(&frame, [x, y, 1, 1]) == 1);
    assert!((origin.1..origin.1 + cell.height).any(across));
    // Nothing shows after the block, or in the row below.
    assert_eq!(ink(&frame, cells(BLOCK + 1, 8)), 0);
    let [left, top, width, height] = cells(0, BLOCK + 1);
    assert_eq!(ink(&frame, [left, top + height, width, height]), 0);
}
