mod common;

use common::{dump, screen};
use insta::assert_snapshot;
use rappel_vt::{Cell, Snapshot, Terminal};

fn run(cols: u16, rows: u16, input: &str) -> String {
    screen(cols, rows, input.as_bytes())
}

fn steps(cols: u16, rows: u16, inputs: &[&str]) -> String {
    let mut term = Terminal::new(cols, rows);
    let mut out = String::new();
    for input in inputs {
        term.advance(input.as_bytes());
        out.push_str(&format!("after {input:?}\n"));
        out.push_str(&dump(&mut term));
    }
    out
}

// Exercises mode 1049: it saves the cursor, switches to a cleared alternate
// screen, and on leaving shows the primary screen and restores the cursor.
// Simulates vim or less starting and quitting.
#[test]
fn alternate_screen_1049() {
    assert_snapshot!(steps(
        6,
        3,
        &[
            // Print on the primary screen and set a red bold pen.
            "shell\r\n$ ls\x1b[1;31m",
            // Enter the alternate screen and print on it.
            "\x1b[?1049h\x1b[Hvim",
            // Leave it: the primary screen and its cursor come back.
            "\x1b[?1049l",
            // Enter again: the alternate screen is cleared.
            "\x1b[?1049h",
        ]
    ));
}

// Exercises the binary's view of which screen is active: the alternate
// screen of modes 47, 1047 and 1049, and the primary screen after each.
// Simulates vim or less starting and quitting, which the binary needs to
// know to turn the wheel into cursor keys.
#[test]
fn tells_whether_the_alternate_screen_is_active() {
    let mut term = Terminal::new(6, 3);
    // A new terminal shows the primary screen.
    assert!(!term.alternate_screen());
    for mode in ["47", "1047", "1049"] {
        // Setting the mode shows the alternate screen.
        term.advance(format!("\x1b[?{mode}h").as_bytes());
        assert!(term.alternate_screen(), "mode {mode} set");
        // Resetting it shows the primary screen again.
        term.advance(format!("\x1b[?{mode}l").as_bytes());
        assert!(!term.alternate_screen(), "mode {mode} reset");
    }
}

// Exercises mode 47: the alternate screen keeps its content between uses and
// the cursor is not saved.
// Simulates old programs that use the xterm 47 mode.
#[test]
fn alternate_screen_47_keeps_its_content() {
    assert_snapshot!(steps(
        5,
        2,
        &[
            // Print on the primary screen.
            "main",
            // Enter the alternate screen and print on its second row.
            "\x1b[?47h\x1b[2;1Halt",
            // Leave it, then enter it again to find the text still there.
            "\x1b[?47l",
            "\x1b[?47h",
        ]
    ));
}

// Exercises mode 1047: the alternate screen is cleared on leaving it.
// Simulates programs that use the xterm 1047 mode.
#[test]
fn alternate_screen_1047_clears_on_leave() {
    assert_snapshot!(steps(
        5,
        2,
        &[
            // Print on the alternate screen.
            "\x1b[?1047halt",
            // Leave it, then enter it again to find it cleared.
            "\x1b[?1047l",
            "\x1b[?1047h",
        ]
    ));
}

// Exercises the saved cursor per screen: DECSC on the alternate screen does
// not overwrite the one saved on the primary screen, and mode 1048 saves and
// restores like DECSC.
// Simulates a program that saves the cursor on both screens.
#[test]
fn each_screen_has_its_own_saved_cursor() {
    assert_snapshot!(steps(
        5,
        4,
        &[
            // Save at 2,2 on the primary screen and at 3,3 on the alternate
            // one, then restore there and print.
            "\x1b[2;2H\x1b7\x1b[?47h\x1b[3;3H\x1b7\x1b[H\x1b8a",
            // Back on the primary screen, restore through mode 1048 and
            // print.
            "\x1b[?47l\x1b[4;4H\x1b[?1048lb",
        ]
    ));
}

// Exercises DECSCNM, which the snapshot reports for the whole screen.
// Simulates the reverse video test of vttest.
#[test]
fn reverse_video() {
    assert_snapshot!(run(5, 1, "\x1b[?5hx"));
}

// Exercises DECALN: the screen fills with E, the margins and origin mode are
// reset, the cursor goes home, and the pen keeps only its colors.
// Simulates the screen alignment pattern of vttest.
#[test]
fn alignment_test_fills_the_screen() {
    // Set margins, origin mode and a pen, fill the screen, print at the
    // cursor, then go home and scroll down with RI, which the top margin
    // allows only once it is reset to the first row.
    assert_snapshot!(run(
        4,
        3,
        "\x1b[2;3r\x1b[?6h\x1b[1;31;44m\x1b#8x\x1b[H\x1bM"
    ));
}

// Exercises DECSTR: modes, margins, the pen and the character sets reset,
// while the screen and the cursor position stay.
// Simulates `tput init` after a program left the terminal in a bad state.
#[test]
fn soft_reset_keeps_the_screen() {
    assert_snapshot!(run(
        6,
        3,
        "text\x1b[2;3r\x1b[?6h\x1b[?7l\x1b[4h\x1b[?25l\x1b[3 q\x1b[1;31m\x1b(0\x1b[2;2H\x1b[!pq"
    ));
}

// Exercises DECCOLM: without mode 40 it changes nothing; with mode 40 set,
// setting or resetting it clears the screen, resets the margins and moves
// the cursor home, while the width stays.
// Simulates vttest, which sets mode 40 when it starts and expects DECCOLM
// to clear the screen before its autowrap test.
#[test]
fn deccolm_clears_the_screen_under_mode_40() {
    assert_snapshot!(steps(
        6,
        3,
        &[
            // Print two rows, set margins on rows 2 and 3, and move the
            // cursor away from home.
            "ab\r\ncd\x1b[2;3r\x1b[2;3H",
            // Without mode 40, DECCOLM leaves the screen and the cursor.
            "\x1b[?3h",
            // With it, the screen clears and the cursor goes home.
            "\x1b[?40h\x1b[?3l",
            // A line feed on the last row scrolls the whole screen, so the
            // margins were reset.
            "x\x1b[3;1Hy\n",
        ]
    ));
}

// Exercises RIS: both screens, the modes, the tab stops, the pen and the
// cursor return to their state at start.
// Simulates `reset`.
#[test]
fn full_reset() {
    assert_snapshot!(run(
        12,
        3,
        "text\x1b[?1049halt\x1b[?5h\x1b[?25l\x1b[3g\x1b[1;31m\x1b[?2027l\x1bc\tx\u{2764}\u{fe0f}"
    ));
}

// Exercises the damage of row snapshots: each row is copied when it changed,
// and a scroll moves rows with their ids instead of copying them again.
// Simulates the frames a UI takes while a program prints.
#[test]
fn snapshots_copy_only_damaged_rows() {
    let mut term = Terminal::new(4, 3);
    let mut snap = Snapshot::default();
    let damaged =
        |snap: &Snapshot| -> Vec<bool> { snap.rows().iter().map(|r| r.damaged()).collect() };
    let ids = |snap: &Snapshot| -> Vec<u64> { snap.rows().iter().map(|r| r.id()).collect() };
    // The first snapshot copies every row.
    term.snapshot(&mut snap);
    assert_eq!(damaged(&snap), [true, true, true]);
    let first = ids(&snap);
    // Nothing changed, so the next one copies nothing.
    term.snapshot(&mut snap);
    assert_eq!(damaged(&snap), [false, false, false]);
    // A character on the second row damages that row only.
    term.advance(b"\r\nx");
    term.snapshot(&mut snap);
    assert_eq!(damaged(&snap), [false, true, false]);
    assert_eq!(snap.rows()[1].cells()[0].base(), 'x');
    // A scroll moves the rows up with their ids, and only the new bottom row
    // is damaged.
    term.advance(b"\n\n");
    term.snapshot(&mut snap);
    assert_eq!(damaged(&snap), [false, false, true]);
    assert_eq!(ids(&snap)[..2], first[1..]);
    assert_ne!(ids(&snap)[2], first[2]);
    assert_eq!(snap.rows()[0].cells()[0].base(), 'x');
}

// Exercises a scroll down after a snapshot: the rows that moved down keep
// their cells and are not damaged, and only the rows scrolled in are.
// Simulates a pager scrolling back up with RI.
#[test]
fn snapshots_keep_rows_that_scrolled_down() {
    let mut term = Terminal::new(4, 6);
    let mut snap = Snapshot::default();
    let damaged =
        |snap: &Snapshot| -> Vec<bool> { snap.rows().iter().map(|r| r.damaged()).collect() };
    // Take a first snapshot of the six rows.
    term.snapshot(&mut snap);
    let first: Vec<u64> = snap.rows().iter().map(|r| r.id()).collect();
    // Scroll down three rows from the top margin: three new rows come in at
    // the top and the old first three move to the bottom.
    term.advance(b"\x1bM\x1bM\x1bM");
    term.snapshot(&mut snap);
    assert_eq!(damaged(&snap), [true, true, true, false, false, false]);
    let ids: Vec<u64> = snap.rows().iter().map(|r| r.id()).collect();
    assert_eq!(ids[3..], first[..3]);
    // Every row still has its cells, and the next snapshot copies nothing.
    term.snapshot(&mut snap);
    assert_eq!(damaged(&snap), [false; 6]);
    assert!(snap.rows().iter().all(|r| r.cells().len() == 4));
}

// Exercises a screen switch: the rows of the other screen are not in the
// last snapshot, so they are copied again even though they did not change.
// Simulates quitting vim back to the shell.
#[test]
fn snapshots_copy_the_rows_of_the_other_screen() {
    let mut term = Terminal::new(4, 2);
    let mut snap = Snapshot::default();
    // Take a snapshot of the primary screen with text on it.
    term.advance(b"sh");
    term.snapshot(&mut snap);
    // Switch to the alternate screen and take a snapshot of it.
    term.advance(b"\x1b[?1049h");
    term.snapshot(&mut snap);
    assert!(snap.rows().iter().all(|r| r.damaged()));
    assert_eq!(snap.rows()[0].cells()[0].base(), ' ');
    // Back on the primary screen, its rows are copied again with their text.
    term.advance(b"\x1b[?1049l");
    term.snapshot(&mut snap);
    assert!(snap.rows().iter().all(|r| r.damaged()));
    assert_eq!(snap.rows()[0].cells()[0].base(), 's');
}

// Exercises the rows that scrolling brings in: they hold only blank cells,
// whatever wrote the rows whose memory they take over, on both screens, at
// the width they had and after the window grows wider.
// Simulates output of every kind scrolled off by line feeds, and scrolled
// back by RI and IL.
#[test]
fn rows_scrolled_in_are_blank() {
    let writers = [
        "abc",
        "\x1b[41m\x1b[K\x1b[m",
        "\x1b#8",
        "ab\x1b[1;1H\x1b[2@",
        "\u{4e00}\u{4e00}",
        "e\u{301}",
        "\u{2764}\u{fe0f}",
        "\x1b[2;6Hx",
    ];
    let scrolls = ["\x1b[2;1H\n\n", "\x1b[1;1H\x1bM\x1bM", "\x1b[1;1H\x1b[2L"];
    for screen in ["", "\x1b[?1049h"] {
        for cols in [6, 9] {
            for writer in writers {
                for scroll in scrolls {
                    let mut term = Terminal::new(6, 2);
                    let mut snap = Snapshot::default();
                    // Write and set the width, then scroll both rows off,
                    // up from the last row or down from the first.
                    term.advance(screen.as_bytes());
                    term.advance(writer.as_bytes());
                    term.resize(cols, 2);
                    term.advance(scroll.as_bytes());
                    // Every cell of the rows that scrolled in is blank.
                    term.snapshot(&mut snap);
                    for row in snap.rows() {
                        assert!(
                            row.cells().iter().all(|cell| *cell == Cell::default()),
                            "{screen:?} {cols} {writer:?} {scroll:?}"
                        );
                    }
                }
            }
        }
    }
}
