use rappel_vt::Terminal;

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    let mut out = Vec::new();
    term.take_replies(&mut out);
    String::from_utf8(out).unwrap()
}

// Exercises the three device attribute queries: rappel answers as a VT220
// with ANSI colors and clipboard access, of version 0, with a unit id of
// zeros, and ignores a query with a parameter other than 0.
// Simulates vim, which asks for the secondary attributes at start, and
// vttest, which asks for all three.
#[test]
fn device_attributes_name_a_vt220() {
    let mut term = Terminal::new(10, 3);
    // Ask for the primary attributes, without and with the 0 parameter.
    assert_eq!(
        replies(&mut term, "\x1b[c\x1b[0c"),
        "\x1b[?62;22;52c".repeat(2)
    );
    // Ask for the secondary and the tertiary attributes.
    assert_eq!(replies(&mut term, "\x1b[>c"), "\x1b[>1;0;0c");
    assert_eq!(replies(&mut term, "\x1b[=c"), "\x1bP!|00000000\x1b\\");
    // A parameter other than 0 asks for nothing.
    assert_eq!(replies(&mut term, "\x1b[1c\x1b[>1c\x1b[=1c"), "");
}

// Exercises the status and cursor position reports: the position counts
// from 1, and from the top margin while origin mode is set.
// Simulates a shell that asks where its prompt starts, and a program that
// asks while it draws inside a scroll region.
#[test]
fn status_reports_give_the_cursor_position() {
    let mut term = Terminal::new(10, 6);
    // Ask for the status, then for the position at row 3, column 5.
    assert_eq!(replies(&mut term, "\x1b[5n"), "\x1b[0n");
    assert_eq!(replies(&mut term, "\x1b[3;5H\x1b[6n"), "\x1b[3;5R");
    // Set margins on rows 2 to 5 and origin mode, then move to the second
    // row of the region: the report counts from the top margin.
    assert_eq!(
        replies(&mut term, "\x1b[2;5r\x1b[?6h\x1b[2;4H\x1b[6n"),
        "\x1b[2;4R"
    );
    // A cursor waiting to wrap reports the last column.
    assert_eq!(
        replies(&mut term, "\x1b[?6l\x1b[1;1H0123456789\x1b[6n"),
        "\x1b[1;10R"
    );
    // Other reports are not answered.
    assert_eq!(replies(&mut term, "\x1b[7n\x1b[n"), "");
}

// Exercises DECRQM for the ANSI and the DEC modes: a known mode reports
// whether it is set, and an unknown one that it is not recognized.
// Simulates programs that check for a mode before they use it, such as
// those that look for grapheme clusters through mode 2027.
#[test]
fn mode_requests_report_the_state_of_modes() {
    let mut term = Terminal::new(10, 3);
    // Insert mode is off, then on; mode 2 is not one rappel knows.
    assert_eq!(replies(&mut term, "\x1b[4$p"), "\x1b[4;2$y");
    assert_eq!(replies(&mut term, "\x1b[4h\x1b[4$p"), "\x1b[4;1$y");
    assert_eq!(replies(&mut term, "\x1b[2$p"), "\x1b[2;0$y");
    // Autowrap and grapheme clusters are on, then autowrap is turned off.
    assert_eq!(
        replies(&mut term, "\x1b[?7$p\x1b[?2027$p\x1b[?7l\x1b[?7$p"),
        "\x1b[?7;1$y\x1b[?2027;1$y\x1b[?7;2$y"
    );
    // The three alternate screen modes report the screen in use.
    assert_eq!(
        replies(&mut term, "\x1b[?1049h\x1b[?47$p\x1b[?1047$p\x1b[?1049$p"),
        "\x1b[?47;1$y\x1b[?1047;1$y\x1b[?1049;1$y"
    );
    // A DEC mode that rappel does not know.
    assert_eq!(replies(&mut term, "\x1b[?9$p"), "\x1b[?9;0$y");
}

// Exercises DECREQTPARM: a request of 0 or 1 is answered with the same
// fixed parameters, its own value raised by 2, and other requests are not.
// Simulates the terminal reports of vttest.
#[test]
fn terminal_parameters_answer_requests_0_and_1() {
    let mut term = Terminal::new(10, 3);
    assert_eq!(replies(&mut term, "\x1b[x"), "\x1b[2;1;1;128;128;1;0x");
    assert_eq!(replies(&mut term, "\x1b[1x"), "\x1b[3;1;1;128;128;1;0x");
    assert_eq!(replies(&mut term, "\x1b[2x"), "");
}

// Exercises ENQ: the answerback is empty, so nothing is sent.
// Simulates the answerback test of vttest.
#[test]
fn enq_has_an_empty_answerback() {
    let mut term = Terminal::new(10, 3);
    assert_eq!(replies(&mut term, "a\x05b"), "");
}

// Exercises the queue: replies wait in the order of their queries until
// taken, and a second take finds nothing.
// Simulates the IO thread taking the replies after each read.
#[test]
fn replies_wait_until_taken() {
    let mut term = Terminal::new(10, 3);
    // Two reads with a query each, and nothing taken in between.
    term.advance(b"\x1b[5n");
    term.advance(b"\x1b[6n");
    // Take both replies, in order, after what the buffer already holds.
    let mut out = b"queued:".to_vec();
    term.take_replies(&mut out);
    assert_eq!(out, b"queued:\x1b[0n\x1b[1;1R");
    // The queue is empty now.
    out.clear();
    term.take_replies(&mut out);
    assert!(out.is_empty());
}
