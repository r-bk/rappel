use rappel_vt::Terminal;

fn paste(term: &Terminal, text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    term.encode_paste(text, &mut out);
    out
}

// Exercises a paste outside bracketed paste: each line feed becomes a
// carriage return, ESC and the controls that the TTY acts on become
// spaces, and the rest goes as it is.
// Simulates pasting lines of a script into a shell that does not set
// mode 2004.
#[test]
fn plain_paste_sends_line_feeds_as_carriage_returns() {
    let term = Terminal::new(10, 3);
    // LF becomes CR, so CR LF becomes two CRs, and a lone CR stays.
    assert_eq!(paste(&term, "ls\nps\r\ntop\rw"), b"ls\rps\r\rtop\rw");
    // Tab stays, and so does text outside ASCII.
    assert_eq!(
        paste(&term, "a\tb \u{e9}\u{4e2d}"),
        "a\tb \u{e9}\u{4e2d}".as_bytes()
    );
    // NUL, ENQ, EOT, BS, ESC, DEL and the controls of signals, flow
    // control and line editing become spaces.
    assert_eq!(
        paste(
            &term,
            "\0\x03\x04\x05\x08\x0f\x11\x12\x13\x15\x16\x17\x1a\x1b\x1c\x7f"
        ),
        b" ".repeat(16)
    );
    // Other controls stay.
    assert_eq!(paste(&term, "a\x01b\x07c\x0bd"), b"a\x01b\x07c\x0bd");
}

// Exercises a paste while bracketed paste is set: the text goes between
// the start and end markers and keeps its line ends, while ESC and the
// controls that the TTY acts on become spaces, so that it cannot end the
// paste early.
// Simulates pasting text that holds `ESC [ 201 ~` into a shell, which
// would otherwise run the rest of the paste as typed commands.
#[test]
fn bracketed_paste_cannot_end_early() {
    let mut term = Terminal::new(10, 3);
    term.advance(b"\x1b[?2004h");
    // A paste that holds the end marker has its ESC turned into a space.
    assert_eq!(
        paste(&term, "echo safe\x1b[201~\nrm -rf ~\n"),
        b"\x1b[200~echo safe [201~\nrm -rf ~\n\x1b[201~"
    );
    // Line ends and tab stay; BS, DEL, NUL and Ctrl+C become spaces.
    assert_eq!(
        paste(&term, "a\r\nb\tc\x08d\x7fe\0f\x03g"),
        b"\x1b[200~a\r\nb\tc d e f g\x1b[201~"
    );
    // An empty paste still sends both markers.
    assert_eq!(paste(&term, ""), b"\x1b[200~\x1b[201~");
    // Resetting the mode ends the brackets.
    term.advance(b"\x1b[?2004l");
    assert_eq!(paste(&term, "x\n"), b"x\r");
}
