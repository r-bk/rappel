mod common;

use common::dump;
use insta::assert_snapshot;
use rappel_vt::{Cell, SelectionKind, Snapshot, Terminal};

fn lines(term: &mut Terminal, n: usize) {
    for i in 0..n {
        if i > 0 {
            term.advance(b"\r\n");
        }
        term.advance(format!("line {i}").as_bytes());
    }
}

// Exercises the scrollback: rows that leave the top of the screen are kept,
// and scrolling the view back shows them above the screen, without the
// cursor, which is below the view.
// Simulates a command that prints more lines than the screen holds, and the
// user scrolling back.
#[test]
fn lines_scrolled_off_the_top_are_kept() {
    let mut term = Terminal::new(8, 3);
    let mut out = String::new();
    lines(&mut term, 6);
    out.push_str(&dump(&mut term));
    // Scroll back two rows, then past the oldest row, then down again.
    for scroll in [2_i32, 10, -1] {
        let rows = scroll.unsigned_abs() as usize;
        if scroll > 0 {
            term.scroll_view_up(rows);
        } else {
            term.scroll_view_down(rows);
        }
        out.push_str(&format!("after scrolling {scroll}\n"));
        out.push_str(&dump(&mut term));
    }
    assert_snapshot!(out);
}

// Exercises the view while output arrives: scrolled back, it stays on the
// same lines; at the bottom, it follows the output.
// Simulates the user reading the scrollback while a program keeps printing.
#[test]
fn the_view_stays_on_its_lines_while_output_arrives() {
    let mut term = Terminal::new(8, 3);
    lines(&mut term, 4);
    // Scroll back one row, then print two more lines.
    term.scroll_view_up(1);
    term.advance(b"\r\nmore\r\nmore");
    let mut out = dump(&mut term);
    // Go to the bottom and print again: the view follows.
    term.scroll_view_to_bottom();
    term.advance(b"\r\nlast");
    out.push_str(&dump(&mut term));
    assert_snapshot!(out);
}

// Exercises the damage of a scrolled view: one row scrolled into view is new
// to the snapshot, and the rows that only moved are not copied again.
// Simulates the mouse wheel moving the view by one row.
#[test]
fn scrolling_the_view_copies_only_the_rows_scrolled_in() {
    let mut term = Terminal::new(8, 3);
    lines(&mut term, 6);
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    // Scroll back one row and take the next snapshot: the row below the
    // view was the last row of the screen, so it is not new either.
    term.scroll_view_up(1);
    term.snapshot(&mut snap);
    let damaged: Vec<bool> = snap.rows().iter().map(|row| row.damaged()).collect();
    assert_eq!(damaged, [true, false, false, false]);
}

// Exercises which scrolls keep their rows: a region whose top is the first
// row sends its rows to the scrollback and keeps the rows below it; a region
// lower down, the alternate screen and the reverse scroll keep none.
// Simulates a status line under a scrolling region, a pager's region in the
// middle of the screen, and a full screen program.
#[test]
fn only_scrolls_from_the_top_row_keep_their_rows() {
    let mut out = String::new();
    for (name, input) in [
        (
            "bottom margin",
            "\x1b[1;2rone\r\ntwo\r\nthree\x1b[3;1Hstatus\x1b[2;1H\n",
        ),
        ("region below the top", "one\x1b[2;3r\x1b[3;1H\n\n"),
        ("alternate screen", "\x1b[?1049h\n\n\n\n"),
        ("scroll up", "one\r\ntwo\x1b[2S"),
        ("scroll down", "one\x1b[2T"),
    ] {
        let mut term = Terminal::new(6, 3);
        term.advance(input.as_bytes());
        out.push_str(&format!("{name}\n"));
        out.push_str(&dump(&mut term));
        // Scroll back as far as the scrollback goes.
        term.scroll_view_up(10);
        out.push_str(&dump(&mut term));
    }
    assert_snapshot!(out);
}

// Exercises the ways to erase the scrollback: ED 3, RIS and a limit of no
// bytes.
// Simulates `clear`, `reset` and a user who turned the scrollback off.
#[test]
fn the_scrollback_can_be_erased() {
    for erase in [
        |term: &mut Terminal| term.advance(b"\x1b[3J"),
        |term: &mut Terminal| term.advance(b"\x1bc"),
        |term: &mut Terminal| term.set_scrollback_limit(0),
    ] {
        let mut term = Terminal::new(8, 3);
        lines(&mut term, 6);
        term.scroll_view_up(1);
        // Erase it while scrolled back: the view returns to the screen.
        erase(&mut term);
        assert_eq!(term.view_offset(), 0);
        term.scroll_view_up(10);
        assert_eq!(term.view_offset(), 0);
    }
}

// Exercises ED 3 on the alternate screen: the scrollback of the primary
// screen stays.
// Simulates a full screen program that sends ED 3 while it runs.
#[test]
fn ed_3_on_the_alternate_screen_keeps_the_scrollback() {
    let mut term = Terminal::new(8, 3);
    lines(&mut term, 6);
    term.advance(b"\x1b[?1049h\x1b[3J\x1b[?1049l");
    term.scroll_view_up(10);
    assert_eq!(term.view_offset(), 3);
}

// Exercises the cap on the scrollback: lines past it leave from the oldest,
// and a view on them moves to the oldest line left.
// Simulates a long output under a cap that holds a few short lines.
#[test]
fn the_limit_drops_the_oldest_lines() {
    let mut term = Terminal::new(8, 3);
    lines(&mut term, 6);
    term.scroll_view_up(3);
    // Lower the limit to about two short rows: the view moves with them.
    term.set_scrollback_limit(500);
    let kept = term.view_offset();
    assert!(kept < 3);
    term.scroll_view_up(10);
    assert_eq!(term.view_offset(), kept);
    // Print more: the scrollback stays at the same size.
    term.scroll_view_to_bottom();
    term.advance(b"\r\nmore\r\nmore");
    term.scroll_view_up(10);
    assert_eq!(term.view_offset(), kept);
}

fn position(term: &Terminal) -> (usize, f32) {
    (term.view_offset(), term.view_fraction())
}

fn texts(snap: &Snapshot) -> Vec<String> {
    snap.rows()
        .iter()
        .map(|row| {
            let mut text = String::new();
            (0..row.cells().len()).for_each(|col| row.push_text(col, &mut text));
            text.trim_end().to_owned()
        })
        .collect()
}

// Exercises the position of the view in fractions of a row: the view
// takes the whole rows back from the bottom, rounded up, and the fraction
// of a row by which its rows move up, and stops at the bottom and at the
// oldest row.
// Simulates a touchpad that scrolls back a quarter of a row at a time,
// then turns down past the bottom, and then up past the oldest row.
#[test]
fn the_view_moves_by_fractions_of_a_row() {
    let mut term = Terminal::new(8, 3);
    lines(&mut term, 6);
    // A quarter of a row back starts the view one row back, moved up by
    // three quarters.
    term.scroll_view_by(0.25);
    assert_eq!(position(&term), (1, 0.75));
    term.scroll_view_by(0.5);
    assert_eq!(position(&term), (1, 0.25));
    // A whole row back leaves no fraction.
    term.scroll_view_by(0.25);
    assert_eq!(position(&term), (1, 0.0));
    // Turning down past the bottom stops there, without a fraction.
    term.scroll_view_by(-0.75);
    assert_eq!(position(&term), (1, 0.75));
    term.scroll_view_by(-1.0);
    assert_eq!(position(&term), (0, 0.0));
    // Turning up past the oldest row stops on it, without a fraction.
    term.scroll_view_by(2.5);
    assert_eq!(position(&term), (3, 0.5));
    term.scroll_view_by(10.0);
    assert_eq!(position(&term), (3, 0.0));
    // A distance that is not a number moves nothing.
    term.scroll_view_by(f64::NAN);
    assert_eq!(position(&term), (3, 0.0));
}

// Exercises the row below a view scrolled back: the snapshot holds it
// with its fraction, a selection takes its cells, and the cursor shows in
// it; a view at the bottom has no such row.
// Simulates a touchpad that scrolls back half a row over a shell whose
// cursor sits on the first row of the screen, and a click in the half row
// that shows at the bottom.
#[test]
fn the_view_holds_the_row_below_it() {
    let mut term = Terminal::new(8, 3);
    lines(&mut term, 4);
    term.advance(b"\x1b[1;1H");
    let mut snap = Snapshot::default();
    // At the bottom the snapshot holds the rows of the screen.
    term.snapshot(&mut snap);
    assert_eq!(texts(&snap), ["line 1", "line 2", "line 3"]);
    // Half a row back it holds one row more, moved up by half a row.
    term.scroll_view_by(0.5);
    term.snapshot(&mut snap);
    assert_eq!(texts(&snap), ["line 0", "line 1", "line 2", "line 3"]);
    assert_eq!(snap.fraction(), 0.5);
    // The cursor on the first row of the screen shows in the second.
    let cursor = snap.cursor();
    assert_eq!((cursor.row, cursor.visible), (1, true));
    // A selection in the row below the view takes its cells.
    term.select(3, 0, SelectionKind::Words);
    assert_eq!(term.selection_text().as_deref(), Some("line"));
}

// Exercises the places that drop the fraction of the view: wherever
// rappel-vt sets the view itself, and a move that stops at the bottom or
// at the oldest row. Whole rows and output keep it.
// Simulates a view scrolled back by half a row, then the wheel, output,
// the end key, a resize, ED 3 and a lower scrollback limit.
#[test]
fn setting_the_view_drops_its_fraction() {
    let mut term = Terminal::new(8, 3);
    lines(&mut term, 8);
    // Whole rows keep the fraction, and stop it at either end.
    term.scroll_view_by(1.5);
    term.scroll_view_up(1);
    assert_eq!(position(&term), (3, 0.5));
    term.scroll_view_down(2);
    assert_eq!(position(&term), (1, 0.5));
    term.scroll_view_down(1);
    assert_eq!(position(&term), (0, 0.0));
    term.scroll_view_by(4.5);
    term.scroll_view_up(1);
    assert_eq!(position(&term), (5, 0.0));
    // Output moves the view with its lines and keeps the fraction.
    term.scroll_view_by(-1.5);
    term.advance(b"\r\nmore");
    assert_eq!(position(&term), (5, 0.5));
    // Going to the bottom, a resize and ED 3 drop it.
    term.scroll_view_to_bottom();
    assert_eq!(position(&term), (0, 0.0));
    term.scroll_view_by(2.5);
    term.resize(8, 2);
    assert_eq!(term.view_fraction(), 0.0);
    term.scroll_view_by(0.5);
    term.advance(b"\x1b[3J");
    assert_eq!(position(&term), (0, 0.0));
    // A limit that drops the rows of the view drops it too.
    lines(&mut term, 8);
    term.scroll_view_by(4.5);
    term.set_scrollback_limit(500);
    assert_eq!(term.view_fraction(), 0.0);
}

fn cells(snap: &Snapshot) -> Vec<Vec<Cell>> {
    snap.rows().iter().map(|row| row.cells().to_vec()).collect()
}

// Exercises the rows that scroll into the scrollback: they keep all their
// cells, whatever wrote them, so the view shows them as the screen did.
// Simulates output of every kind scrolled off by line feeds, then the user
// scrolling back to it.
#[test]
fn rows_scrolled_off_keep_their_cells() {
    let writers = [
        "abc",
        "\u{430}\u{431}",
        "\x1b[41m\x1b[K\x1b[m",
        "\x1b#8",
        "ab\x1b[1;1H\x1b[2@",
        "ab\x1b[1;1H\x1b[4hc",
        "\u{4e00}\u{4e00}",
        "e\u{301}",
        "\u{2764}\u{fe0f}",
        "\x1b[2;6Hx",
    ];
    for writer in writers {
        let mut term = Terminal::new(6, 2);
        let mut snap = Snapshot::default();
        // Write, and keep the cells that the screen shows.
        term.advance(writer.as_bytes());
        term.snapshot(&mut snap);
        let shown = cells(&snap);
        // Scroll both rows off from the last row, and the view back to them.
        term.advance(b"\x1b[2;1H\n\n");
        term.scroll_view_up(2);
        // A new snapshot copies the rows from the scrollback, where one
        // kept up to date would keep the cells it copied from the screen.
        let mut snap = Snapshot::default();
        term.snapshot(&mut snap);
        // The view shows the cells that the screen showed, above the row
        // below it that it holds.
        assert_eq!(cells(&snap)[..shown.len()], shown, "{writer:?}");
    }
}
