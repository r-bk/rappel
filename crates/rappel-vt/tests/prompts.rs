use rappel_vt::{Snapshot, Terminal};

const PROMPT: &str = "\x1b]133;A\x07";

fn top(term: &mut Terminal) -> (usize, String) {
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    let mut text = String::new();
    let row = &snap.rows()[0];
    for col in 0..row.cells().len() {
        row.push_text(col, &mut text);
    }
    (term.view_offset(), text.trim_end().to_owned())
}

// Exercises the jumps between prompts: each one moves the view so that the
// nearest prompt above or below its top row becomes the top row, stops at
// the bottom of the scrollback, and stays where it is when no prompt is
// left.
// Simulates a shell that marks each prompt with OSC 133 A, and the user
// going through the output of earlier commands one command at a time.
#[test]
fn jumps_go_from_prompt_to_prompt() {
    let mut term = Terminal::new(10, 3);
    // Four prompts with a line of output after the first three: the last
    // two prompts and the output between them are on the screen.
    let input = format!("{PROMPT}$ a\r\nx\r\n{PROMPT}$ b\r\ny\r\n{PROMPT}$ c\r\nz\r\n{PROMPT}$ d");
    term.advance(input.as_bytes());
    // Go up to the second prompt, then the first, then find nothing more.
    term.scroll_view_to_previous_prompt();
    assert_eq!(top(&mut term), (2, "$ b".to_owned()));
    term.scroll_view_to_previous_prompt();
    assert_eq!(top(&mut term), (4, "$ a".to_owned()));
    term.scroll_view_to_previous_prompt();
    assert_eq!(top(&mut term), (4, "$ a".to_owned()));
    // Go down again: the third prompt is at the top of the screen, and the
    // fourth one cannot move the view below the screen.
    term.scroll_view_to_next_prompt();
    assert_eq!(top(&mut term), (2, "$ b".to_owned()));
    term.scroll_view_to_next_prompt();
    assert_eq!(top(&mut term), (0, "$ c".to_owned()));
    term.scroll_view_to_next_prompt();
    assert_eq!(top(&mut term), (0, "$ c".to_owned()));
}

// Exercises prompt marks through a reflow: the mark stays with the first
// row of its line when the line takes more rows or fewer.
// Simulates a long prompt line that went into the scrollback before the
// window got narrower, then wider.
#[test]
fn prompt_marks_stay_on_their_line_through_a_reflow() {
    let mut term = Terminal::new(6, 3);
    // A prompt line of ten cells takes two rows, and three lines of output
    // push it into the scrollback.
    let input = format!("{PROMPT}$ abcdefgh\r\nout\r\nout\r\nout\r\n");
    term.advance(input.as_bytes());
    // Narrower: the line takes three rows, and the jump finds the first.
    term.resize(4, 3);
    term.scroll_view_to_previous_prompt();
    assert_eq!(top(&mut term), (4, "$ ab".to_owned()));
    // Wider: the line takes one row.
    term.scroll_view_to_bottom();
    term.resize(12, 3);
    term.scroll_view_to_previous_prompt();
    assert_eq!(top(&mut term), (2, "$ abcdefgh".to_owned()));
}

// Exercises the clearing of prompt marks: a row that ED erases loses its
// mark, and a row that EL erases keeps it.
// Simulates clearing the screen, and a shell that erases and redraws its
// prompt line while the user edits the command.
#[test]
fn rows_erased_by_ed_lose_their_prompt_marks() {
    let mut term = Terminal::new(10, 3);
    // Two prompts, then the screen is cleared and three lines push its rows
    // into the scrollback: no prompt is left.
    let input = format!("{PROMPT}$ a\r\n{PROMPT}$ b\x1b[H\x1b[2Jx\r\ny\r\nz\r\nw");
    term.advance(input.as_bytes());
    term.scroll_view_to_previous_prompt();
    assert_eq!(top(&mut term), (0, "y".to_owned()));
    // A prompt line erased by EL and drawn again keeps its mark.
    let input = format!("\r\n{PROMPT}$ c\r\x1b[2K$ cd\r\n1\r\n2\r\n3");
    term.advance(input.as_bytes());
    term.scroll_view_to_previous_prompt();
    assert_eq!(top(&mut term), (1, "$ cd".to_owned()));
}

// Exercises the alternate screen: it has no scrollback, so the jumps leave
// the view alone, even with a prompt in the scrollback of the primary
// screen.
// Simulates a full-screen program that sends prompt marks.
#[test]
fn jumps_do_nothing_on_the_alternate_screen() {
    let mut term = Terminal::new(10, 3);
    let input = format!("{PROMPT}$ a\r\n1\r\n2\r\n3\x1b[?1049h\x1b[H{PROMPT}$ b");
    term.advance(input.as_bytes());
    term.scroll_view_to_previous_prompt();
    assert_eq!(top(&mut term), (0, "$ b".to_owned()));
}
