mod common;

use common::dump;
use insta::assert_snapshot;
use rappel_vt::{SelectionKind, Snapshot, Terminal};

type Change = (&'static str, fn(&mut Terminal));

fn term(cols: u16, rows: u16, input: &str) -> Terminal {
    let mut term = Terminal::new(cols, rows);
    term.advance(input.as_bytes());
    term
}

fn shown(term: &mut Terminal) -> String {
    let mut out = dump(term);
    out.push_str(&format!("text {:?}\n", term.selection_text()));
    out
}

// Exercises a selection by cells: it runs from the anchor to the pointer in
// reading order, whichever comes first, and its text joins the rows with a
// newline and drops the blanks at their ends.
// Simulates dragging over two lines of a listing, down and then up.
#[test]
fn cells_run_in_reading_order() {
    let mut term = term(10, 3, "one  two\r\nthree four");
    let mut out = String::new();
    // Drag from "two" down to "three".
    term.select(0, 5, SelectionKind::Cells);
    term.extend_selection(1, 2);
    out.push_str(&shown(&mut term));
    // Drag from "four" up to "two": the selection still reads forward.
    term.select(1, 8, SelectionKind::Cells);
    term.extend_selection(0, 6);
    out.push_str(&shown(&mut term));
    assert_snapshot!(out);
}

// Exercises the text of rows that wrap: they join without a newline, and the
// blanks a line ends with are dropped, not those between words.
// Simulates copying a long command that wrapped and the line after it.
#[test]
fn wrapped_rows_join_in_the_text() {
    let mut term = term(6, 4, "echo hello  x\r\nok");
    term.select(0, 0, SelectionKind::Cells);
    term.extend_selection(3, 5);
    assert_snapshot!(shown(&mut term));
}

// Exercises the selection by words: letters, digits and VTE's word
// punctuation make a word; any other character is selected alone.
// Simulates double clicks on a path, on a parenthesis and on a blank.
#[test]
fn words_follow_the_word_characters_of_vte() {
    let mut out = String::new();
    for col in [5, 23, 24, 26] {
        let mut term = term(30, 1, "ls ~/src/rappel-vt_1.0 (x)  y");
        term.select(0, col, SelectionKind::Words);
        out.push_str(&format!("click at {col}: {:?}\n", term.selection_text()));
    }
    assert_snapshot!(out);
}

// Exercises words over a soft wrap and over wide characters: a word goes on
// in the next row, past a wrap pad, and the halves of a wide character are
// one.
// Simulates a double click on a long word that wrapped, and on CJK text.
#[test]
fn words_cross_soft_wraps_and_wide_characters() {
    let mut term = term(5, 4, "a abcdefg\r\nxy\u{4e2d}\u{6587} z");
    let mut out = String::new();
    // Click on the "b" of the wrapped word.
    term.select(0, 3, SelectionKind::Words);
    out.push_str(&shown(&mut term));
    // Click on the right half of the wide character after the wrap pad.
    term.select(3, 1, SelectionKind::Words);
    out.push_str(&shown(&mut term));
    assert_snapshot!(out);
}

// Exercises a drag after a double click: the selection grows by whole words
// at both ends.
// Simulates a double click and a drag to the next line.
#[test]
fn a_drag_by_words_takes_whole_words() {
    let mut term = term(12, 2, "alpha beta\r\ngamma delta");
    term.select(0, 7, SelectionKind::Words);
    term.extend_selection(1, 2);
    assert_snapshot!(shown(&mut term));
}

// Exercises the selection by lines: a triple click takes the whole line,
// every row it wrapped to, and the newline at its end, as in VTE.
// Simulates a triple click on the second row of a wrapped command.
#[test]
fn lines_take_every_wrapped_row_and_the_newline() {
    let mut term = term(5, 3, "$ make all\r\nok");
    term.select(1, 1, SelectionKind::Lines);
    assert_snapshot!(shown(&mut term));
}

// Exercises a selection in the scrollback: it is made in the view, keeps its
// lines while output scrolls them, and stays when the view moves.
// Simulates selecting old output while a program keeps printing.
#[test]
fn a_selection_stays_on_its_lines() {
    let mut term = term(6, 2, "one\r\ntwo\r\nthree");
    let mut out = String::new();
    // Scroll back one row and select "two", which is on the screen.
    term.scroll_view_up(1);
    term.select(1, 0, SelectionKind::Lines);
    out.push_str(&shown(&mut term));
    // Print two more lines: "two" goes to the scrollback with the selection.
    term.advance(b"\r\nfour\r\nfive");
    out.push_str(&shown(&mut term));
    // Go to the bottom: the selection is above the view.
    term.scroll_view_to_bottom();
    out.push_str(&shown(&mut term));
    assert_snapshot!(out);
}

// Exercises a selection over joined text: the same cluster written again
// keeps it, also after the terminal collected the joined text that cells
// lost, and another mark in its place clears it.
// Simulates an accented word redrawn by a prompt while a program redraws
// combining marks on another row.
#[test]
fn the_same_cluster_written_again_keeps_the_selection() {
    let mut term = term(10, 3, "cafe\u{301}");
    term.select(0, 0, SelectionKind::Cells);
    term.extend_selection(0, 3);
    // Write the same accented e again.
    term.advance("\x1b[1;4He\u{301}".as_bytes());
    assert_eq!(term.selection_text().as_deref(), Some("cafe\u{301}"));
    // Redraw a cell of the last row 400 times, which drops 168 KB of joined
    // text, past the first limit of 64 KiB, and write the e again.
    let marks = "\u{301}".repeat(20);
    for _ in 0..400 {
        term.advance(format!("\x1b[3;1Hx{marks}").as_bytes());
    }
    term.advance("\x1b[1;4He\u{301}".as_bytes());
    assert_eq!(term.selection_text().as_deref(), Some("cafe\u{301}"));
    // A grave accent in place of the acute one clears it.
    term.advance("\x1b[1;4He\u{300}".as_bytes());
    assert_eq!(term.selection_text(), None);
}

// Exercises what clears a selection: output into a selected cell, an erase,
// a scroll of a region through it, a row leaving the scrollback, a resize,
// a switch of screens, RIS, and ED 3 over a selection in the scrollback.
// Simulates the screen changing under text the user selected.
#[test]
fn changes_under_the_selection_clear_it() {
    let cases: [Change; 8] = [
        ("print", |t| t.advance(b"\x1b[1;2Hx")),
        ("erase", |t| t.advance(b"\x1b[2;1H\x1b[K")),
        ("region scroll", |t| t.advance(b"\x1b[2;3r\x1b[3;1H\n")),
        ("eviction", |t| t.set_scrollback_limit(0)),
        ("resize", |t| t.resize(7, 3)),
        ("alternate screen", |t| t.advance(b"\x1b[?1049h")),
        ("reset", |t| t.advance(b"\x1bc")),
        ("ed 3", |t| t.advance(b"\x1b[3J")),
    ];
    for (name, change) in cases {
        let mut term = term(6, 3, "zero\r\none\r\ntwo\r\nthree");
        // Select from "zero", now in the scrollback, to "two".
        term.scroll_view_up(1);
        term.select(0, 0, SelectionKind::Cells);
        term.extend_selection(2, 1);
        term.scroll_view_to_bottom();
        change(&mut term);
        assert_eq!(term.selection_text(), None, "{name}");
    }
}

// Exercises changes that leave a selection: output in other rows, output
// beside the selected cells that wraps the row, the same text written over
// them, a full scroll that moves their rows into the scrollback, and ED 3
// when the selection is on the screen.
// Simulates a shell printing around the text the user selected.
#[test]
fn changes_elsewhere_keep_the_selection() {
    let cases: [Change; 5] = [
        ("print below", |t| t.advance(b"\x1b[3;1Hx")),
        ("print beside", |t| t.advance(b"\x1b[1;5Hxyz")),
        ("same text", |t| t.advance(b"\x1b[1;1Hzer")),
        ("scroll", |t| t.advance(b"\x1b[3;1H\n\n")),
        ("ed 3", |t| t.advance(b"\x1b[3J")),
    ];
    for (name, change) in cases {
        let mut term = term(6, 3, "zero\r\none");
        term.select(0, 0, SelectionKind::Cells);
        term.extend_selection(0, 2);
        change(&mut term);
        assert_eq!(term.selection_text().as_deref(), Some("zer"), "{name}");
    }
}

// Exercises a soft wrap that appears at the end of a selected row that the
// selection continues past: no cell changes, but the text would join the
// two rows, so the selection clears.
// Simulates a program writing the same text again without the line break.
#[test]
fn a_new_soft_wrap_in_the_selection_clears_it() {
    let mut term = term(6, 3, "abcdef\r\nxy");
    term.select(0, 0, SelectionKind::Cells);
    term.extend_selection(1, 1);
    assert_eq!(term.selection_text().as_deref(), Some("abcdef\nxy"));
    // Write the same last cell, and wrap onto the same first cell below.
    term.advance(b"\x1b[1;6Hfx");
    assert_eq!(term.selection_text(), None);
}

// Exercises the damage of a selection: the rows whose selected cells change
// are copied again by the next snapshot, and the others are not.
// Simulates a drag that grows the selection by one row.
#[test]
fn a_changed_selection_damages_its_rows() {
    let mut term = term(6, 3, "one\r\ntwo\r\nthree");
    let mut snap = Snapshot::default();
    term.select(0, 0, SelectionKind::Cells);
    term.snapshot(&mut snap);
    // Extend the selection to the second row and take the next snapshot.
    term.extend_selection(1, 1);
    term.snapshot(&mut snap);
    let damaged: Vec<bool> = snap.rows().iter().map(|row| row.damaged()).collect();
    assert_eq!(damaged, [true, true, false]);
}

// Exercises the spaces at the end of a selection: those before more text on
// the row are copied, and those that run to the end of the row are not, as
// in VTE.
// Simulates selecting a word with the space after it, and then the last
// word of a line with the blanks after it.
#[test]
fn spaces_before_more_text_are_copied() {
    let mut term = term(10, 2, "foo bar");
    // Select "foo" and the space before "bar".
    term.select(0, 0, SelectionKind::Cells);
    term.extend_selection(0, 3);
    assert_eq!(term.selection_text().as_deref(), Some("foo "));
    // Select "bar" and the blanks after it.
    term.select(0, 4, SelectionKind::Cells);
    term.extend_selection(0, 8);
    assert_eq!(term.selection_text().as_deref(), Some("bar"));
}
