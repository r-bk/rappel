mod common;

use common::screen;
use insta::assert_snapshot;

fn run(cols: u16, rows: u16, input: &str) -> String {
    screen(cols, rows, input.as_bytes())
}

const FILLED: &str = "\x1b#8";

// Exercises ED 0: the rest of the cursor row and the rows below are erased.
// Simulates `clear` below a prompt.
#[test]
fn erase_below() {
    assert_snapshot!(run(5, 3, &format!("{FILLED}\x1b[2;3H\x1b[J")));
}

// Exercises ED 1: the rows above and the cursor row up to the cursor are
// erased.
// Simulates a program erasing what it drew above the cursor.
#[test]
fn erase_above() {
    assert_snapshot!(run(5, 3, &format!("{FILLED}\x1b[2;3H\x1b[1J")));
}

// Exercises ED 2: the whole screen is erased and the cursor stays.
// Simulates `clear`.
#[test]
fn erase_all() {
    assert_snapshot!(run(5, 3, &format!("{FILLED}\x1b[2;3H\x1b[2J")));
}

// Exercises EL 0, 1 and 2 on three rows.
// Simulates a line editor clearing parts of a line.
#[test]
fn erase_in_line() {
    assert_snapshot!(run(
        5,
        3,
        &format!("{FILLED}\x1b[1;3H\x1b[K\x1b[2;3H\x1b[1K\x1b[3;3H\x1b[2K")
    ));
}

// Exercises the background color erase: erased cells and rows scrolled in
// take the background of the pen, and nothing else of it.
// Simulates a program that paints a blue background with ED, as the bce
// capability of xterm-256color allows, and scrolls in a magenta row.
#[test]
fn erasing_uses_the_background_color() {
    assert_snapshot!(run(4, 3, "\x1b[1;4;44m\x1b[2J\x1b[45m\x1b[3;1H\n"));
}

// Exercises ECH: cells are erased in place and the rest of the row stays.
// Simulates the ECH test of vttest.
#[test]
fn erase_characters() {
    assert_snapshot!(run(8, 1, "abcdefgh\x1b[1;3H\x1b[3X"));
}

// Exercises ICH and DCH: the rest of the row shifts right or left and blanks
// fill the gap.
// Simulates a line editor inserting and deleting characters.
#[test]
fn insert_and_delete_characters() {
    assert_snapshot!(run(
        6,
        2,
        concat!(
            // Insert two blanks at the second column of the first row.
            "abcdef\x1b[1;2H\x1b[2@",
            // Delete two characters at the second column of the second row.
            "\x1b[2;1Habcdef\x1b[2;2H\x1b[2P",
        )
    ));
}

// Exercises erasing, inserting and deleting at half of a wide character: the
// other half becomes a blank.
// Simulates edits at odd columns over CJK text.
#[test]
fn edits_split_wide_characters() {
    assert_snapshot!(run(
        6,
        3,
        concat!(
            // Erase to the end of the row from the tail of the second
            // character.
            "\u{4e2d}\u{6587}\u{5b57}\x1b[1;4H\x1b[K",
            // Insert a blank at the tail of the first character.
            "\x1b[2;1H\u{4e2d}\u{6587}\u{5b57}\x1b[2;2H\x1b[@",
            // Delete the tail of the first character.
            "\x1b[3;1H\u{4e2d}\u{6587}\u{5b57}\x1b[3;2H\x1b[P",
        )
    ));
}

// Exercises IL and DL inside a scroll region: rows shift within the region
// only, and the cursor goes to the first column.
// Simulates an editor inserting and deleting lines with a status line below.
#[test]
fn insert_and_delete_lines_in_the_region() {
    assert_snapshot!(run(
        3,
        5,
        concat!(
            // Fill five rows and set the region to rows 2 to 4.
            "a\r\nb\r\nc\r\nd\r\ne\x1b[2;4r",
            // Insert a line at row 2, then delete two at row 3 and print.
            "\x1b[2;2H\x1b[L\x1b[3;3H\x1b[2Mx",
        )
    ));
}

// Exercises IL and DL outside the scroll region: they do nothing.
// Simulates a program that edits a line outside the region it set.
#[test]
fn insert_and_delete_lines_outside_the_region() {
    assert_snapshot!(run(
        3,
        4,
        "a\r\nb\r\nc\r\nd\x1b[2;3r\x1b[1;1H\x1b[L\x1b[4;1H\x1b[M"
    ));
}

// Exercises a line feed at the bottom margin: only the scroll region scrolls.
// Simulates a pager with a fixed status line.
#[test]
fn linefeed_at_the_bottom_margin_scrolls_the_region() {
    assert_snapshot!(run(3, 5, "a\r\nb\r\nc\r\nd\r\ne\x1b[2;4r\x1b[4;1H\nx"));
}

// Exercises RI at the top margin: the region scrolls down.
// Simulates scrolling back up in a pager.
#[test]
fn reverse_index_at_the_top_margin_scrolls_down() {
    assert_snapshot!(run(3, 5, "a\r\nb\r\nc\r\nd\r\ne\x1b[2;4r\x1b[2;1H\x1bMx"));
}

// Exercises SU and SD: the region scrolls and the cursor stays; SD with more
// than one parameter is xterm's mouse tracking request and is ignored.
// Simulates programs that scroll without moving the cursor.
#[test]
fn scroll_up_and_down() {
    assert_snapshot!(run(
        3,
        5,
        "a\r\nb\r\nc\r\nd\r\ne\x1b[2;4r\x1b[1;1H\x1b[2S\x1b[1T\x1b[1;2;3;4;5T"
    ));
}

// Exercises DECSTBM with a bad region: it is ignored, and a good one moves
// the cursor home.
// Simulates a program sending margins for a smaller terminal.
#[test]
fn bad_margins_are_ignored() {
    assert_snapshot!(run(3, 4, "\x1b[3;3H\x1b[3;2rA\x1b[2;3rB\x1b[4;1H\nC"));
}
