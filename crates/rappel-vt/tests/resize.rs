mod common;

use common::dump;
use insta::assert_snapshot;
use rappel_vt::Terminal;

enum Step<'a> {
    Print(&'a str),
    Resize(u16, u16),
    ScrollBack(usize),
}

use Step::{Print, Resize, ScrollBack};

fn steps(cols: u16, rows: u16, steps: &[Step]) -> String {
    let mut term = Terminal::new(cols, rows);
    let mut out = String::new();
    for step in steps {
        match step {
            Print(input) => {
                term.advance(input.as_bytes());
                out.push_str(&format!("after {input:?}\n"));
            }
            Resize(cols, rows) => {
                term.resize(*cols, *rows);
                out.push_str(&format!("after resizing to {cols}x{rows}\n"));
            }
            ScrollBack(rows) => {
                term.scroll_view_up(*rows);
                out.push_str(&format!("after scrolling back {rows}\n"));
            }
        }
        out.push_str(&dump(&mut term));
    }
    out
}

// Exercises reflow to fewer and more columns: long lines wrap at the new
// width and join again, and the cursor stays after the last character.
// Simulates a window made narrower, then wider again, under a shell prompt.
#[test]
fn lines_rewrap_at_the_new_width() {
    assert_snapshot!(steps(
        10,
        4,
        &[
            Print("abcdefgh\r\n$ ls"),
            Resize(5, 4),
            Resize(10, 4),
            Resize(20, 4),
        ]
    ));
}

// Exercises reflow of wide characters: one that no longer fits at the end
// of a row leaves a pad and moves to the next row, and the pad goes away
// when the row is wide enough again.
// Simulates CJK text in a window that gets narrower.
#[test]
fn wide_characters_move_whole() {
    assert_snapshot!(steps(
        6,
        3,
        &[Print("ab\u{4e2d}\u{6587}"), Resize(3, 3), Resize(6, 3),]
    ));
}

// Exercises the pending wrap through a resize: after a full row, the cursor
// waits at the last column; a wider screen puts it after the last character,
// and a screen as narrow as the text keeps it waiting.
// Simulates a resize right after a program filled a row.
#[test]
fn the_pending_wrap_follows_the_text() {
    assert_snapshot!(steps(
        4,
        3,
        &[
            Print("abcd"),
            Resize(6, 3),
            Print("x"),
            Resize(2, 4),
            Print("y"),
        ]
    ));
}

// Exercises fewer rows: blank rows below the cursor go first, then the top
// rows move into the scrollback.
// Simulates a short prompt and a full screen in a window made shorter.
#[test]
fn fewer_rows_drop_blank_rows_first() {
    assert_snapshot!(steps(
        6,
        5,
        &[
            Print("one\r\ntwo"),
            Resize(6, 3),
            Print("\r\nthree\r\nfour"),
            Resize(6, 2),
            ScrollBack(10),
        ]
    ));
}

// Exercises more rows: with the cursor on the last row the scrollback comes
// back onto the screen; with the cursor higher up, blank rows are added below.
// Simulates a window made taller under a prompt at the bottom and under a
// program that moved the cursor to the top.
#[test]
fn more_rows_pull_back_the_scrollback_only_under_the_cursor() {
    let at_bottom = steps(6, 2, &[Print("one\r\ntwo\r\nthree\r\nfour"), Resize(6, 4)]);
    let higher_up = steps(
        6,
        2,
        &[Print("one\r\ntwo\r\nthree\r\nfour\x1b[H"), Resize(6, 4)],
    );
    assert_snapshot!(format!("{at_bottom}{higher_up}"));
}

// Exercises reflow of the scrollback: its lines rewrap like those on the
// screen, and a view scrolled back stays on the line it showed at its top.
// Simulates the user reading old output while resizing the window.
#[test]
fn the_scrollback_reflows_with_the_view() {
    assert_snapshot!(steps(
        8,
        2,
        &[
            Print("aaaaaa\r\nbbbbbb\r\ncccccc\r\ndd"),
            ScrollBack(2),
            Resize(4, 2),
            Resize(8, 2),
        ]
    ));
}

// Exercises a resize on the alternate screen: it is cut or padded, never
// reflowed, while the primary screen behind it reflows and its saved cursor
// follows the text.
// Simulates a window resized while vim runs, then vim quitting.
#[test]
fn the_alternate_screen_is_cut_not_reflowed() {
    assert_snapshot!(steps(
        6,
        3,
        &[
            Print("abcdef$ "),
            Print("\x1b[?1049h\x1b[3;1Hvimvim"),
            Resize(4, 2),
            Print("\x1b[?1049l"),
        ]
    ));
}

// Exercises a resize that cuts a cluster that grew from one cell to two on
// the alternate screen: it keeps its first cell.
// Simulates a full-screen program with a Hindi word in its last columns
// when the window narrows.
#[test]
fn a_cut_keeps_the_first_cell_of_a_cluster_that_grew() {
    assert_snapshot!(steps(
        6,
        1,
        &[Print("\x1b[?1049habc\u{915}\u{93e}"), Resize(4, 1),]
    ));
}

// Exercises tab stops on a wider screen: the stops of the old columns stay,
// and the new columns get one every eight.
// Simulates a custom stop set by a program, then a wider window.
#[test]
fn new_columns_get_default_tab_stops() {
    assert_snapshot!(steps(
        10,
        1,
        &[
            Print("\x1b[3g\x1b[4G\x1bH\r"),
            Resize(20, 1),
            Print("\tA\tB\tC"),
        ]
    ));
}

// Exercises a resize that keeps the width: only the rows change, the view
// stays on its lines, and rows the screen gives up or takes back move
// between it and the scrollback.
// Simulates a window made shorter and then taller while the user reads the
// scrollback.
#[test]
fn a_resize_of_the_rows_keeps_the_view_on_its_lines() {
    assert_snapshot!(steps(
        6,
        3,
        &[
            Print("1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8"),
            ScrollBack(4),
            Resize(6, 2),
            Resize(6, 5),
        ]
    ));
}

// Exercises a cursor above the rows that a shorter screen keeps: its row
// moves into the scrollback with the text above it, and the cursor goes to
// the top-left corner, as in Ghostty.
// Simulates a program that left the cursor at the top of a full screen
// when the window gets shorter.
#[test]
fn a_cursor_whose_row_leaves_goes_to_the_top_left() {
    assert_snapshot!(steps(
        6,
        5,
        &[
            Print("one\r\ntwo\r\nthree\r\nfour\r\nfive\x1b[1;3H"),
            Resize(6, 2),
            ScrollBack(3),
        ]
    ));
}

// Exercises the margins after a resize: they cover the whole new screen, so
// a line feed on the last row scrolls the screen and keeps the top row.
// Simulates a program that set a scroll region before the window grew.
#[test]
fn a_resize_resets_the_margins() {
    assert_snapshot!(steps(
        6,
        3,
        &[
            Print("a\r\nb\r\nc\x1b[1;2r"),
            Resize(6, 4),
            Print("\x1b[4;1Hd\n"),
        ]
    ));
}
