use rappel_vt::{
    CopyMove, CursorShape, Query, SearchOptions, SearchState, SelectionKind, Snapshot, Terminal,
};

const PROMPT: &str = "\x1b]133;A\x07";
const OUTPUT: &str = "\x1b]133;C\x07";
const DONE: &str = "\x1b]133;D;0\x07";

fn term(cols: u16, rows: u16, input: &str) -> Terminal {
    let mut term = Terminal::new(cols, rows);
    term.advance(input.as_bytes());
    term
}

// The view offset, and the row and the column of the cursor of copy mode
// in the view, or None when it is out of the view.
fn at(term: &mut Terminal) -> (usize, Option<(u16, u16)>) {
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    assert!(snap.in_copy_mode());
    let cursor = snap.cursor();
    assert_eq!(cursor.shape, CursorShape::Block);
    let shown = cursor.visible.then_some((cursor.row, cursor.col));
    (term.view_offset(), shown)
}

fn go(term: &mut Terminal, moves: &[CopyMove]) {
    for &motion in moves {
        term.move_copy_cursor(motion);
    }
}

// Exercises the moves by cell, by word and to the ends of a line: words
// are those that a double click selects, a word move crosses rows, and a
// wide character takes one step.
// Simulates a line of words with punctuation, a line with a wide
// character between two letters, and the cursor of the shell below them.
#[test]
fn moves_by_cell_word_and_line() {
    let mut term = term(20, 4, "foo bar.baz  qux\r\na\u{4e2d}b\r\n");
    // Copy mode starts at the cursor of the shell.
    term.start_copy_mode();
    assert_eq!(at(&mut term), (0, Some((2, 0))));
    // Up twice, then forward by word: "bar.baz" is one word.
    go(
        &mut term,
        &[CopyMove::Up, CopyMove::Up, CopyMove::WordForward],
    );
    assert_eq!(at(&mut term), (0, Some((0, 4))));
    go(&mut term, &[CopyMove::WordForward]);
    assert_eq!(at(&mut term), (0, Some((0, 13))));
    // The next word is on the next row.
    go(&mut term, &[CopyMove::WordForward]);
    assert_eq!(at(&mut term), (0, Some((1, 0))));
    // Back by word: to the start of the word before, across the row.
    go(&mut term, &[CopyMove::WordBack]);
    assert_eq!(at(&mut term), (0, Some((0, 13))));
    // From inside a word, back goes to its start.
    go(
        &mut term,
        &[CopyMove::Left, CopyMove::Left, CopyMove::WordBack],
    );
    assert_eq!(at(&mut term), (0, Some((0, 4))));
    // The end of the line is its last letter, and its start the first cell.
    go(&mut term, &[CopyMove::LineEnd]);
    assert_eq!(at(&mut term), (0, Some((0, 15))));
    go(&mut term, &[CopyMove::LineStart]);
    assert_eq!(at(&mut term), (0, Some((0, 0))));
    // Left stops at the first cell.
    go(&mut term, &[CopyMove::Left]);
    assert_eq!(at(&mut term), (0, Some((0, 0))));
    // On the next row, Right steps over the wide character at once, and
    // Left comes back to its first cell.
    go(&mut term, &[CopyMove::Down, CopyMove::Right]);
    assert_eq!(at(&mut term), (0, Some((1, 1))));
    go(&mut term, &[CopyMove::Right]);
    assert_eq!(at(&mut term), (0, Some((1, 3))));
    go(&mut term, &[CopyMove::Left]);
    assert_eq!(at(&mut term), (0, Some((1, 1))));
    // Down onto the second cell of the wide character lands on its first.
    go(&mut term, &[CopyMove::Up, CopyMove::Right, CopyMove::Down]);
    assert_eq!(at(&mut term), (0, Some((1, 1))));
}

// Exercises the moves by prompt, by page and to the ends of the
// scrollback, and the view that follows the cursor of copy mode.
// Simulates four prompts with a line of output after the first three, in
// a terminal of three rows, so that four lines are in the scrollback.
#[test]
fn moves_by_prompt_and_page_and_the_view_follows() {
    let input = format!("{PROMPT}$ a\r\nx\r\n{PROMPT}$ b\r\ny\r\n{PROMPT}$ c\r\nz\r\n{PROMPT}$ d");
    let mut term = term(10, 3, &input);
    term.start_copy_mode();
    assert_eq!(at(&mut term), (0, Some((2, 3))));
    // The prompt above is on the screen, so the view stays.
    go(&mut term, &[CopyMove::PreviousPrompt]);
    assert_eq!(at(&mut term), (0, Some((0, 0))));
    // The next ones are in the scrollback: the view takes each to its top.
    go(&mut term, &[CopyMove::PreviousPrompt]);
    assert_eq!(at(&mut term), (2, Some((0, 0))));
    go(&mut term, &[CopyMove::PreviousPrompt]);
    assert_eq!(at(&mut term), (4, Some((0, 0))));
    // No prompt is left above.
    go(&mut term, &[CopyMove::PreviousPrompt]);
    assert_eq!(at(&mut term), (4, Some((0, 0))));
    // The next prompt is in the view, which stays.
    go(&mut term, &[CopyMove::NextPrompt]);
    assert_eq!(at(&mut term), (4, Some((2, 0))));
    // The bottom is the last row of the screen, and the top the oldest
    // line.
    go(&mut term, &[CopyMove::Bottom]);
    assert_eq!(at(&mut term), (0, Some((2, 0))));
    go(&mut term, &[CopyMove::Top]);
    assert_eq!(at(&mut term), (4, Some((0, 0))));
    // A page is the height of the terminal, and the view moves only as far
    // as it takes to show the cursor.
    go(&mut term, &[CopyMove::PageDown]);
    assert_eq!(at(&mut term), (3, Some((2, 0))));
    go(&mut term, &[CopyMove::PageDown]);
    assert_eq!(at(&mut term), (0, Some((2, 0))));
    go(&mut term, &[CopyMove::PageUp]);
    assert_eq!(at(&mut term), (1, Some((0, 0))));
}

// Exercises the view while copy mode lasts: output that arrives does not
// move it, at the bottom too, and leaving copy mode takes it back to the
// bottom only when it was there at the start.
// Simulates a shell that prints two lines after copy mode starts, then a
// view scrolled back before copy mode starts.
#[test]
fn holds_the_view_while_output_arrives() {
    let mut term = term(10, 3, "a\r\nb\r\nc");
    term.start_copy_mode();
    // Two lines arrive: the view keeps showing a, b and c.
    term.advance(b"\r\nd\r\ne");
    assert_eq!(at(&mut term), (2, Some((2, 1))));
    // Leaving copy mode goes back to the bottom.
    term.end_copy_mode();
    assert_eq!(term.view_offset(), 0);
    assert!(!term.in_copy_mode());
    // Scrolled back, the cursor of the shell is out of the view, so copy
    // mode starts on the last row of the view.
    term.scroll_view_up(2);
    term.start_copy_mode();
    assert_eq!(at(&mut term), (2, Some((2, 0))));
    // Leaving copy mode keeps the view where it is.
    go(&mut term, &[CopyMove::Up]);
    term.end_copy_mode();
    assert_eq!(term.view_offset(), 2);
}

// Exercises the selections of copy mode: a selection follows the cursor,
// switches between cells and lines with its anchor kept, and ends when
// its kind is chosen again. Leaving copy mode clears it.
// Simulates two lines of text and the cursor of copy mode on the second.
#[test]
fn selections_follow_the_cursor() {
    let mut term = term(10, 3, "foo bar\r\nbaz");
    term.start_copy_mode();
    // Select the cells of "baz".
    go(&mut term, &[CopyMove::LineStart]);
    term.toggle_copy_selection(SelectionKind::Cells);
    go(&mut term, &[CopyMove::Right, CopyMove::Right]);
    assert_eq!(term.selection_text().as_deref(), Some("baz"));
    // Up: the selection grows back from its anchor.
    go(&mut term, &[CopyMove::Up]);
    assert_eq!(term.selection_text().as_deref(), Some("o bar\nb"));
    // Lines: the same anchor, whole lines.
    term.toggle_copy_selection(SelectionKind::Lines);
    assert_eq!(term.selection_text().as_deref(), Some("foo bar\nbaz\n"));
    // Lines again ends the selection.
    term.toggle_copy_selection(SelectionKind::Lines);
    assert_eq!(term.selection_text(), None);
    assert!(!term.has_selection());
    // A selection does not outlive copy mode.
    term.toggle_copy_selection(SelectionKind::Cells);
    term.end_copy_mode();
    assert_eq!(term.selection_text(), None);
}

// Exercises the selection of the output of the command under the cursor
// of copy mode: from a row of the output or from the prompt of the
// command, none for a command without output, and up to the cursor of
// the shell for a command that still runs.
// Simulates a shell that sends the marks of OSC 133 for `ls`, `true` and
// a command that has printed a part of its output.
#[test]
fn selects_the_output_of_the_command_under_the_cursor() {
    let input = format!(
        "{PROMPT}$ ls\r\n{OUTPUT}file1\r\nfile2\r\n{DONE}{PROMPT}$ true\r\n{OUTPUT}{DONE}{PROMPT}$ cat\r\n{OUTPUT}part"
    );
    let mut term = term(20, 8, &input);
    term.start_copy_mode();
    // From the second row of the output of ls.
    go(&mut term, &[CopyMove::Top, CopyMove::Down, CopyMove::Down]);
    assert!(term.select_command_output());
    assert_eq!(term.selection_text().as_deref(), Some("file1\nfile2"));
    // The cursor is at the end of the output now.
    assert_eq!(at(&mut term), (0, Some((2, 4))));
    // From the prompt of ls.
    term.clear_selection();
    go(&mut term, &[CopyMove::Top]);
    assert!(term.select_command_output());
    assert_eq!(term.selection_text().as_deref(), Some("file1\nfile2"));
    // true printed nothing.
    term.clear_selection();
    go(&mut term, &[CopyMove::Top, CopyMove::NextPrompt]);
    assert!(!term.select_command_output());
    assert_eq!(term.selection_text(), None);
    // cat still runs: its output ends at the cursor of the shell.
    go(&mut term, &[CopyMove::NextPrompt, CopyMove::Down]);
    assert!(term.select_command_output());
    assert_eq!(term.selection_text().as_deref(), Some("part"));
}

// Exercises the search in copy mode: the cursor of copy mode goes to the
// start of the match that shows, and only when asked.
// Simulates a search for "foo" over three lines while copy mode runs.
#[test]
fn goes_to_the_match_of_a_search() {
    let mut term = term(10, 3, "a foo\r\nb\r\nc");
    term.start_copy_mode();
    let options = SearchOptions {
        match_case: false,
        whole_words: false,
        regex: false,
    };
    let query = Query::new("foo", options).expect("the query compiles");
    let mut state = term.search(query);
    while state == SearchState::Searching {
        state = term.continue_search();
    }
    assert_eq!(state, SearchState::Found);
    // The search alone does not move the cursor of copy mode.
    assert_eq!(at(&mut term), (0, Some((2, 1))));
    term.move_copy_cursor_to_match();
    term.end_search();
    assert_eq!(at(&mut term), (0, Some((0, 2))));
}

// Exercises the ends of copy mode that the terminal decides: a switch of
// screens, a resize and a reset. Also the cursor of copy mode on a line
// that leaves the scrollback, which takes it to the oldest line.
// Simulates a program that enters the alternate screen, a resize of the
// window, a reset, and a scrollback that shrinks.
#[test]
fn ends_when_the_screen_changes() {
    let mut term = term(10, 3, "a\r\nb\r\nc\r\nd\r\ne");
    // A switch to the alternate screen ends it, and so does the switch
    // back.
    term.start_copy_mode();
    term.advance(b"\x1b[?1049h");
    assert!(!term.in_copy_mode());
    term.start_copy_mode();
    term.advance(b"\x1b[?1049l");
    assert!(!term.in_copy_mode());
    // A resize ends it, and so does a reset.
    term.start_copy_mode();
    term.resize(12, 3);
    assert!(!term.in_copy_mode());
    term.start_copy_mode();
    term.advance(b"\x1bc");
    assert!(!term.in_copy_mode());
    // Lines that leave the scrollback take the cursor to the oldest line.
    let mut term = Terminal::new(10, 2);
    for line in 0..200 {
        term.advance(format!("line {line}\r\n").as_bytes());
    }
    term.start_copy_mode();
    go(&mut term, &[CopyMove::Top]);
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    let before = snap.cursor().line;
    term.set_scrollback_limit(1);
    term.snapshot(&mut snap);
    assert!(snap.cursor().line > before);
    go(&mut term, &[CopyMove::Top]);
    let mut top = Snapshot::default();
    term.snapshot(&mut top);
    assert_eq!(top.cursor().line, snap.cursor().line);
}
