mod common;

use std::{fs, path::Path};

use common::{
    BAND_LINE, PADDING, block, default_band, install_fixture_fonts, lavapipe, logs, session,
    start_with,
};
use rappel_harness::Frame;

const FONTS: [&str; 3] = [
    "AdwaitaMono-Regular.ttf",
    "NotoSansHebrew-Subset.ttf",
    "NotoSansArabic-Subset.ttf",
];
const OLAM: &str = "\u{5e2}\u{5d5}\u{5dc}\u{5dd}";
const BTN_LEFT: u32 = 0x110;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_C: u32 = 46;
const KEY_LEFT: u32 = 105;

fn pixels(frame: &Frame, [x, y, width, height]: [i32; 4]) -> Vec<[u8; 4]> {
    (y..y + height)
        .flat_map(|row| (x..x + width).map(move |col| (col, row)))
        .map(|(col, row)| frame.pixel(col as u32, row as u32))
        .collect()
}

// Exercises right-to-left text that a program prints through the PTY, and
// the pointer and the keys over it: Hebrew shows from right to left,
// Arabic letters show joined, a double click selects the word that shows
// under the pointer, and Left sends what Right sends in a paragraph set
// right to left.
// Simulates a program that prints a full block, two Hebrew words, the same
// letters in the order of the screen with BDSM reset, an Arabic word, its
// letters in the order of the screen with BDSM reset, a blank row after
// each, then sets the next paragraph right to left with SCP and reads a
// key in raw mode; the session has the fixture fonts alone and Adwaita
// Mono 13 as the monospace font of the desktop.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_selects_and_moves_through_right_to_left_text() {
    logs();
    let mut session = session(1);
    install_fixture_fonts(&session, &FONTS);
    session
        .set_setting(
            "org.gnome.desktop.interface",
            "monospace-font-name",
            "Adwaita Mono 13",
        )
        .unwrap();
    // Start the program as the shell of the band.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/right-to-left.sh");
    let log = session.dir().join("right-to-left");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("RTL_LOG", log.clone().into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    // Wait until it printed and the block and the last Arabic letter show;
    // the block fills its cell, which gives the size of a cell.
    let [x, y, width, _] = default_band(&session);
    let origin = (x + BAND_LINE + PADDING, y + PADDING);
    let printed = log.with_extension("printed");
    let cells = |cell: &common::Cell, row: i32, first: i32, count: i32| {
        [
            origin.0 + first * cell.width,
            origin.1 + row * cell.height,
            count * cell.width,
            cell.height,
        ]
    };
    let cell = session
        .wait_for("the text to show", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            if !printed.exists() {
                return Ok(None);
            }
            let frame = session.frame()?;
            let Some(cell) = block(&frame, origin, x + width - 10) else {
                return Ok(None);
            };
            let blank = frame.pixel(origin.0 as u32, origin.1 as u32);
            let last = pixels(&frame, cells(&cell, 7, 3, 1));
            Ok(last.iter().any(|&pixel| pixel != blank).then_some(cell))
        })
        .unwrap();
    let frame = session.frame().unwrap();
    let shown = |row, first, count| pixels(&frame, cells(&cell, row, first, count));
    // The Hebrew words show as their letters printed in the order of the
    // screen do.
    assert_eq!(shown(1, 0, 9), shown(3, 0, 9));
    // The meem shows alone at the left in both rows, and the alef, the lam
    // and the seen show joined in the first, where the second shows each
    // alone.
    assert_eq!(shown(5, 0, 1), shown(7, 0, 1));
    for col in 1..4 {
        assert_ne!(shown(5, col, 1), shown(7, col, 1), "column {col}");
    }
    // A double click on the first column of the Hebrew words, which shows
    // the last letter of the second word, selects that word; Ctrl+Shift+C
    // copies it.
    let [left, top, _, _] = cells(&cell, 1, 0, 1);
    let at = (
        f64::from(left + cell.width / 2),
        f64::from(top + cell.height / 2),
    );
    session.move_pointer(at.0, at.1).unwrap();
    for _ in 0..2 {
        session.hold_button(BTN_LEFT).unwrap();
        session.release_button(BTN_LEFT).unwrap();
    }
    session.hold_key(KEY_LEFTCTRL).unwrap();
    session.hold_key(KEY_LEFTSHIFT).unwrap();
    session.press_key(KEY_C).unwrap();
    session.release_key(KEY_LEFTSHIFT).unwrap();
    session.release_key(KEY_LEFTCTRL).unwrap();
    session
        .wait_for("the second word in the clipboard", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let copied = session.clipboard().is_ok_and(|text| text == OLAM);
            Ok(copied.then_some(()))
        })
        .unwrap();
    // Left, with the cursor in the paragraph set right to left, sends what
    // Right sends.
    session.press_key(KEY_LEFT).unwrap();
    let key = log.with_extension("key");
    let sent = session
        .wait_for("the key to reach the program", |_| {
            assert!(!rappel.has_exited(), "rappel exited");
            let sent = fs::read(&key).unwrap_or_default();
            Ok((sent.len() == 3).then_some(sent))
        })
        .unwrap();
    assert_eq!(sent, b"\x1b[C");
}
