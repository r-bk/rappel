use rappel_vt::{CommandEnd, CommandOutcome, CommandState, Snapshot, Terminal};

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

const OUTPUT: &str = "\x1b]133;C\x07";

fn end(status: &str) -> String {
    format!("\x1b]133;D;{status}\x07")
}

fn failed_rows(term: &mut Terminal) -> Vec<String> {
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    let mut failed = Vec::new();
    for row in snap.rows().iter().filter(|row| row.failed()) {
        let mut text = String::new();
        for col in 0..row.cells().len() {
            row.push_text(col, &mut text);
        }
        failed.push(text.trim_end().to_owned());
    }
    failed
}

// Exercises the state of the last command: C starts one, D ends it with
// its status, a D after no C ends nothing, and A or C ends a command that
// no D ended, with no status.
// Simulates a shell that sends D before every prompt, a command cancelled
// while its line was edited, and a shell that sends no D after a blank
// Enter.
#[test]
fn commands_start_at_c_and_end_at_d() {
    let mut term = Terminal::new(20, 5);
    let ended = |outcome, code| Some(CommandEnd { outcome, code });
    // Before any command, and after a D that follows no C: nothing runs.
    term.advance(format!("{}{PROMPT}$ ", end("0")).as_bytes());
    assert_eq!(term.command(), CommandState::default());
    // C starts the first command, and D ends it with its code.
    term.advance(format!("false\r\n{OUTPUT}").as_bytes());
    assert_eq!(
        term.command(),
        CommandState {
            started: 1,
            end: None
        }
    );
    assert!(term.command().running());
    term.advance(format!("{}{PROMPT}$ ", end("1")).as_bytes());
    let failed = ended(CommandOutcome::Failed, Some(1));
    assert_eq!(
        term.command(),
        CommandState {
            started: 1,
            end: failed
        }
    );
    // A cancelled line sends D without C: the last command keeps its end.
    term.advance(format!("^C\r\n{}{PROMPT}$ ", end("130")).as_bytes());
    assert_eq!(
        term.command(),
        CommandState {
            started: 1,
            end: failed
        }
    );
    // A command that no D ends ends with no status at the next A, and one
    // at the next C.
    term.advance(format!("\r\n{OUTPUT}\r\n{PROMPT}$ ").as_bytes());
    let unknown = ended(CommandOutcome::Ended, None);
    assert_eq!(
        term.command(),
        CommandState {
            started: 2,
            end: unknown
        }
    );
    term.advance(format!("a\r\n{OUTPUT}b\r\n{OUTPUT}").as_bytes());
    assert_eq!(
        term.command(),
        CommandState {
            started: 4,
            end: None
        }
    );
    // Ctrl+C ends the command with 130, which is not a failure.
    term.advance(format!("{}{PROMPT}$ ", end("130")).as_bytes());
    let interrupted = ended(CommandOutcome::Ended, Some(130));
    assert_eq!(
        term.command(),
        CommandState {
            started: 4,
            end: interrupted
        }
    );
}

// Exercises the mark of a failed command: its prompt row carries it, in
// the scrollback too, while the prompts of commands that succeeded, ended
// without a status or were interrupted do not.
// Simulates a shell session with a command that fails among others.
#[test]
fn the_prompt_of_a_failed_command_is_marked() {
    let mut term = Terminal::new(20, 4);
    let mut session = String::new();
    for (command, status) in [("true", "0"), ("false", "1"), ("sleep", "130"), ("x", "")] {
        session.push_str(&format!(
            "{PROMPT}$ {command}\r\n{OUTPUT}out\r\n{}",
            end(status)
        ));
    }
    session.push_str(&format!("{PROMPT}$ "));
    term.advance(session.as_bytes());
    // The prompt of false is in the scrollback.
    assert_eq!(failed_rows(&mut term), Vec::<String>::new());
    term.scroll_view_up(10);
    assert_eq!(failed_rows(&mut term), ["$ false"]);
    // err= takes precedence over the code.
    term.scroll_view_to_bottom();
    term.advance(format!("ok\r\n{OUTPUT}{}{PROMPT}$ ", end("0;err=CANCEL")).as_bytes());
    assert_eq!(failed_rows(&mut term), ["$ ok"]);
}

// Exercises the mark of a failed command through a reflow, and its loss
// when ED erases the row of its prompt, before or after the command ends.
// Simulates a long prompt line that a narrower window wraps, and a command
// that clears the screen.
#[test]
fn failed_marks_follow_their_prompt() {
    let mut term = Terminal::new(10, 6);
    // The prompt of a failed command reflows onto two rows: the mark goes
    // with the cell where the prompt starts.
    term.advance(format!("ab{PROMPT}$ cdefg\r\n{OUTPUT}{}{PROMPT}$ ", end("2")).as_bytes());
    assert_eq!(failed_rows(&mut term), ["ab$ cdefg"]);
    term.resize(5, 6);
    assert_eq!(failed_rows(&mut term), ["ab$ c"]);
    term.resize(10, 6);
    assert_eq!(failed_rows(&mut term), ["ab$ cdefg"]);
    // A command that clears the screen erases its own prompt before it
    // fails: no row is marked.
    term.advance(format!("clear\r\n{OUTPUT}\x1b[H\x1b[2J{}{PROMPT}$ ", end("1")).as_bytes());
    assert_eq!(failed_rows(&mut term), Vec::<String>::new());
    // A command starts after a long line, and a narrower window moves its
    // prompt down by the rows that the long line gains: the mark still
    // finds the prompt when the command fails.
    let input = format!("echo\r\n{OUTPUT}0123456789abcdefghij\r\n{}", end("0"));
    term.advance(format!("{input}{PROMPT}$ make\r\n{OUTPUT}").as_bytes());
    term.resize(4, 6);
    term.advance(format!("{}{PROMPT}$ ", end("2")).as_bytes());
    assert_eq!(failed_rows(&mut term), ["$ ma"]);
}

// Exercises the marks on the alternate screen: a command still ends there,
// its marks show there, and the alternate screen drops them when it ends.
// Simulates a program that left the alternate screen on before the shell
// printed its prompts.
#[test]
fn commands_end_on_the_alternate_screen() {
    let mut term = Terminal::new(20, 4);
    // A command runs a program that switches to the alternate screen and
    // exits without leaving it; the shell prompts there.
    let input = format!(
        "{PROMPT}$ tui\r\n{OUTPUT}\x1b[?1049h{}{PROMPT}$ false\r\n",
        end("0")
    );
    term.advance(input.as_bytes());
    assert!(term.command().end.is_some());
    term.advance(format!("{OUTPUT}{}{PROMPT}$ ", end("1")).as_bytes());
    assert_eq!(failed_rows(&mut term), ["$ false"]);
    // Leaving the alternate screen drops its marks: coming back without a
    // clear shows its rows with no mark.
    term.advance(b"\x1b[?47l\x1b[?47h");
    assert_eq!(failed_rows(&mut term), Vec::<String>::new());
}

// Exercises the text of the last output: from the start of the output of
// the last command whose output holds text to where the next prompt
// starts, without the blank rows at its end, with wrapped lines joined.
// Simulates a shell that runs a command with output, one without output,
// a blank Enter that sends C and A with nothing between them, and output
// without a final newline, as bash leaves it on the row of the prompt.
#[test]
fn the_last_output_is_that_of_the_last_command_with_text() {
    let mut term = Terminal::new(8, 4);
    let run = |term: &mut Terminal, output: &str| {
        let input = format!("\r\n{OUTPUT}{output}{}{PROMPT}$ ", end("0"));
        term.advance(input.as_bytes());
    };
    // No command ran yet.
    term.advance(format!("{PROMPT}$ ").as_bytes());
    assert_eq!(term.last_output(), None);
    // Output of two lines, the first one wrapped, and a blank line at its
    // end, which scroll into the scrollback.
    run(&mut term, "abcdefghij\r\nk\r\n\r\n");
    assert_eq!(term.last_output().as_deref(), Some("abcdefghij\nk"));
    // A command without output and a blank Enter leave it the last one.
    run(&mut term, "");
    run(&mut term, "  \r\n");
    assert_eq!(term.last_output().as_deref(), Some("abcdefghij\nk"));
    // Output without a final newline ends where the prompt starts.
    run(&mut term, "xy");
    assert_eq!(term.last_output().as_deref(), Some("xy"));
}

// Exercises the text of the last output while its command runs: it ends
// at the cursor.
// Simulates a command that printed a line and part of another, and has
// not ended yet.
#[test]
fn the_output_of_a_running_command_ends_at_the_cursor() {
    let mut term = Terminal::new(10, 4);
    // A command prints, and the cursor waits after its last letter, with
    // old text after it on the row.
    term.advance(format!("{PROMPT}$ make\r\n{OUTPUT}one\r\ntwo three\x1b[6D").as_bytes());
    assert_eq!(term.last_output().as_deref(), Some("one\ntwo"));
    // A full row of output leaves the cursor past its last cell.
    term.advance(b"\r\n0123456789");
    assert_eq!(
        term.last_output().as_deref(),
        Some("one\ntwo three\n0123456789")
    );
}
