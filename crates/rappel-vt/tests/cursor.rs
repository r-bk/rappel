mod common;

use common::screen;
use insta::assert_snapshot;
use rappel_vt::{CursorBlink, CursorShape, Snapshot, Terminal};

fn run(cols: u16, rows: u16, input: &str) -> String {
    screen(cols, rows, input.as_bytes())
}

// Exercises CUP and the relative moves CUU, CUD, CUF and CUB: each letter
// marks where the cursor went, and moves past an edge stop at it.
// Simulates a full-screen program placing text.
#[test]
fn moves_stop_at_the_screen_edges() {
    assert_snapshot!(run(
        10,
        5,
        "\x1b[3;4HA\x1b[2AB\x1b[10BC\x1b[20CD\x1b[30DE\x1b[99;99HF"
    ));
}

// Exercises CHA, HPA, HPR, VPA, VPR, CNL and CPL, and a parameter of 0,
// which counts as 1.
// Simulates the column and row addressing that ncurses uses.
#[test]
fn absolute_and_relative_column_and_row_moves() {
    assert_snapshot!(run(
        10,
        5,
        "\x1b[5GA\x1b[2`B\x1b[3aC\x1b[4dD\x1b[0eE\x1b[2FF\x1b[1EG\x1b[0;0HH"
    ));
}

// Exercises CUP with subparameters: each parameter moves the cursor by its
// first number.
// Simulates a program that writes colons where CUP takes semicolons.
#[test]
fn cup_reads_the_first_number_of_each_parameter() {
    assert_eq!(run(5, 4, "\x1b[2:5;3:1HA"), run(5, 4, "\x1b[2;3HA"));
}

// Exercises the default tab stops every eight columns, HT at the last stop,
// and CHT and CBT.
// Simulates `ls` output in columns.
#[test]
fn default_tab_stops() {
    assert_snapshot!(run(
        20,
        3,
        concat!(
            // Tab across the first row; past the last stop HT goes to the
            // last column.
            "a\tb\tc\td\r\n",
            // CHT two stops forward, then CBT one back over the x.
            "\x1b[2Ix\x1b[Zy\r\n",
            // CBT three stops back from the last column of the first row.
            "\x1b[1;20H\x1b[3Zz",
        )
    ));
}

// Exercises HTS, TBC 0 and 3, and DECST8C, which brings back the default
// stops.
// Simulates the tab tests of vttest.
#[test]
fn custom_tab_stops() {
    assert_snapshot!(run(
        20,
        4,
        concat!(
            // Clear every stop and set two, at columns 4 and 11.
            "\x1b[3g\x1b[1;4H\x1bH\x1b[1;11H\x1bH",
            // Tab to both stops.
            "\r\ta\tb\r\n",
            // Clear the stop at column 11 and tab twice on the second row.
            "\x1b[1;11H\x1b[0g\r\n\ta\tb\r\n",
            // Bring back the default stops and tab once.
            "\x1b[?5W\ta",
        )
    ));
}

// Exercises DECSC and DECRC: they save and restore the position, the pen and
// the character sets.
// Simulates a program that draws a status line and returns to its text.
#[test]
fn save_and_restore_the_cursor() {
    // Set a position, red bold, and line drawing; save them; reset all three
    // and print; then restore and print again.
    assert_snapshot!(run(
        8,
        3,
        "\x1b[2;3H\x1b[1;31m\x1b(0\x1b7\x1b[H\x1b[0m\x1b(Bq\x1b8q"
    ));
}

// Exercises DECRC after autowrap was turned off: the pending wrap saved with
// the cursor does not come back, so the next character overwrites the last
// column.
// Simulates a program that saves the cursor at the end of a row and then
// turns autowrap off.
#[test]
fn restore_drops_the_pending_wrap_without_autowrap() {
    assert_snapshot!(run(5, 2, "abcde\x1b7\x1b[?7l\x1b8X"));
}

// Exercises DECRC with nothing saved: the cursor goes home with the default
// pen.
// Simulates a program that restores before it ever saves.
#[test]
fn restore_without_save_goes_home() {
    assert_snapshot!(run(5, 3, "\x1b[3;3H\x1b[1m\x1b8x"));
}

// Exercises SCOSC and SCORC, the CSI forms of save and restore.
// Simulates ANSI.SYS style programs.
#[test]
fn csi_s_and_u_save_and_restore() {
    assert_snapshot!(run(5, 3, "\x1b[2;2H\x1b[s\x1b[Hx\x1b[uy"));
}

// Exercises DECOM: positions count from the top margin and stay inside the
// scroll region until the mode is reset.
// Simulates the origin mode test of vttest.
#[test]
fn origin_mode_addresses_the_scroll_region() {
    assert_snapshot!(run(
        5,
        5,
        "\x1b[2;4r\x1b[?6h\x1b[1;1HA\x1b[10;1HB\x1b[5AC\x1b[?6l\x1b[1;1HD"
    ));
}

// Exercises DECSCUSR and DECTCEM, which the snapshot reports.
// Simulates an editor that switches to a bar cursor and hides it while it
// redraws.
#[test]
fn cursor_shape_and_visibility() {
    assert_snapshot!(run(5, 1, "\x1b[5 q\x1b[?25l"));
}

// Exercises the blinking that DECSCUSR sets, which the snapshot reports
// next to the shape.
// Simulates a program that asks for each style in turn, then for the
// default one, and a full reset after a blinking bar.
#[test]
fn reports_the_blinking_that_decscusr_sets() {
    use CursorBlink::{Off, On};
    use CursorShape::{Bar, Block, Underline};
    let mut terminal = Terminal::new(5, 1);
    let mut snapshot = Snapshot::default();
    let mut style = |input: &str| {
        terminal.advance(input.as_bytes());
        terminal.snapshot(&mut snapshot);
        let cursor = snapshot.cursor();
        (cursor.shape, cursor.blink)
    };
    // The cursor starts as a block that blinks as the desktop says.
    assert_eq!(style(""), (Block, CursorBlink::Default));
    // Odd styles blink, even ones do not.
    for (number, expected) in [
        (1, (Block, On)),
        (2, (Block, Off)),
        (3, (Underline, On)),
        (4, (Underline, Off)),
        (5, (Bar, On)),
        (6, (Bar, Off)),
    ] {
        assert_eq!(style(&format!("\x1b[{number} q")), expected);
    }
    // Style 0 brings the default back, and so does a full reset.
    assert_eq!(style("\x1b[0 q"), (Block, CursorBlink::Default));
    style("\x1b[5 q");
    assert_eq!(style("\x1bc"), (Block, CursorBlink::Default));
}

// Exercises the line of the cursor and DECTCEM, which the snapshot reports
// whatever the view shows.
// Simulates a shell that prints five lines into a terminal of two rows,
// so that three go to the scrollback, a view scrolled back past the
// cursor, a program that hides the cursor, a line feed, and the alternate
// screen.
#[test]
fn reports_the_line_of_the_cursor_whatever_the_view() {
    let mut terminal = Terminal::new(5, 2);
    let mut snapshot = Snapshot::default();
    let mut cursor = |terminal: &mut Terminal| {
        terminal.snapshot(&mut snapshot);
        snapshot.cursor()
    };
    // The cursor is on the fifth line, below three in the scrollback.
    terminal.advance(b"a\r\nb\r\nc\r\nd\r\ne");
    let at = cursor(&mut terminal);
    assert_eq!((at.line, at.row, at.shown, at.visible), (4, 1, true, true));
    // Scrolled back past the cursor, the view no longer shows it, and its
    // line stays.
    terminal.scroll_view_up(3);
    let scrolled = cursor(&mut terminal);
    assert_eq!(
        (scrolled.line, scrolled.shown, scrolled.visible),
        (4, true, false)
    );
    terminal.scroll_view_to_bottom();
    // DECTCEM hides it wherever the view is.
    terminal.advance(b"\x1b[?25l");
    assert!(!cursor(&mut terminal).shown);
    terminal.advance(b"\x1b[?25h");
    // A line feed at the bottom moves it to the next line.
    terminal.advance(b"\r\n");
    assert_eq!(cursor(&mut terminal).line, 5);
    // On the alternate screen the line counts from its top.
    terminal.advance(b"\x1b[?1049h\x1b[2;1H");
    assert_eq!(cursor(&mut terminal).line, 1);
}
