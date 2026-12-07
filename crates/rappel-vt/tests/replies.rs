use rappel_vt::{ColorScheme, Colors, Terminal};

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

// Exercises the reports of the size in pixels: CSI 14 t gives the text
// area and CSI 16 t the cell, once the binary has set the size of a cell,
// and both follow a resize. Other window operations get no reply.
// Simulates a program that sizes the images it sends to the cells, as the
// kitty graphics protocol tells programs to.
#[test]
fn size_reports_give_the_pixels_of_the_cells() {
    let mut term = Terminal::new(10, 3);
    // Ask before the binary has set the size of a cell: no reply.
    assert_eq!(replies(&mut term, "\x1b[14t\x1b[16t"), "");
    // Set cells of 9 by 18 pixels, then ask again.
    term.set_cell_size(9, 18);
    assert_eq!(replies(&mut term, "\x1b[14t"), "\x1b[4;54;90t");
    assert_eq!(replies(&mut term, "\x1b[16t"), "\x1b[6;18;9t");
    // Grow the terminal: the text area grows with it.
    term.resize(20, 5);
    assert_eq!(replies(&mut term, "\x1b[14t"), "\x1b[4;90;180t");
    // The window size, the size in characters and other operations get
    // no reply, nor does a report with a second parameter.
    assert_eq!(replies(&mut term, "\x1b[14;2t\x1b[18t\x1b[t\x1b[22;0t"), "");
    // A size of 0 forgets the size of a cell.
    term.set_cell_size(0, 18);
    assert_eq!(replies(&mut term, "\x1b[16t"), "");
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
    // Mode 40 reports whether DECCOLM may act, and DECCOLM stays reset,
    // since the width never switches to 132 columns.
    assert_eq!(
        replies(&mut term, "\x1b[?40$p\x1b[?40h\x1b[?3h\x1b[?40$p\x1b[?3$p"),
        "\x1b[?40;2$y\x1b[?40;1$y\x1b[?3;2$y"
    );
    // DECSTR keeps mode 40, and RIS resets it.
    assert_eq!(replies(&mut term, "\x1b[!p\x1b[?40$p"), "\x1b[?40;1$y");
    assert_eq!(replies(&mut term, "\x1bc\x1b[?40$p"), "\x1b[?40;2$y");
}

const DARK: Colors = Colors {
    foreground: [0xd0, 0xcf, 0xcc],
    background: [0x17, 0x14, 0x21],
    palette: [
        [0x2e, 0x34, 0x36],
        [0xcc, 0x00, 0x00],
        [0x4e, 0x9a, 0x06],
        [0xc4, 0xa0, 0x00],
        [0x34, 0x65, 0xa4],
        [0x75, 0x50, 0x7b],
        [0x06, 0x98, 0x9a],
        [0xd3, 0xd7, 0xcf],
        [0x55, 0x57, 0x53],
        [0xef, 0x29, 0x29],
        [0x8a, 0xe2, 0x34],
        [0xfc, 0xe9, 0x4f],
        [0x72, 0x9f, 0xcf],
        [0xad, 0x7f, 0xa8],
        [0x34, 0xe2, 0xe2],
        [0xee, 0xee, 0xec],
    ],
    scheme: ColorScheme::Dark,
};

// Exercises OSC 10 and 11 queries: they get the default colors once the
// binary has set them, in 16 bits per channel, ended as the query was;
// requests to change the colors are dropped.
// Simulates vim and neovim, which ask for the background to pick a dark or
// a light color scheme.
#[test]
fn color_queries_give_the_default_colors() {
    let mut term = Terminal::new(10, 3);
    // Before the binary sets the colors, nothing is known.
    assert_eq!(replies(&mut term, "\x1b]11;?\x07"), "");
    term.set_colors(DARK);
    assert_eq!(
        replies(&mut term, "\x1b]10;?\x07\x1b]11;?\x1b\\"),
        "\x1b]10;rgb:d0d0/cfcf/cccc\x07\x1b]11;rgb:1717/1414/2121\x1b\\"
    );
    assert_eq!(replies(&mut term, "\x1b]10;#ffffff\x07\x1b]10;?;?\x07"), "");
}

// Exercises OSC 4 queries: each `?` gets the color that the binary draws
// for its index, once the binary has set the colors, ended as the query
// was; requests to change a color are dropped, and an index that is not a
// number up to 255, or a pair without a color, ends the sequence.
// Simulates OpenTUI, which asks for color 0 to learn whether the terminal
// answers color queries, and opencode, which reads the 16 named colors to
// build its system theme.
#[test]
fn palette_queries_give_the_colors_of_the_indexes() {
    let mut term = Terminal::new(10, 3);
    // Before the binary sets the colors, nothing is known.
    assert_eq!(replies(&mut term, "\x1b]4;0;?\x07"), "");
    term.set_colors(DARK);
    // A named color, ended as the query was.
    assert_eq!(
        replies(&mut term, "\x1b]4;0;?\x07\x1b]4;15;?\x1b\\"),
        "\x1b]4;0;rgb:2e2e/3434/3636\x07\x1b]4;15;rgb:eeee/eeee/ecec\x1b\\"
    );
    // Several pairs get a reply each, in order: a named color, a color of
    // the cube and a gray. The request between them changes nothing.
    assert_eq!(
        replies(
            &mut term,
            "\x1b]4;1;?;21;#ffffff;67;?;255;?\x07\x1b]4;21;?\x07"
        ),
        concat!(
            "\x1b]4;1;rgb:cccc/0000/0000\x07",
            "\x1b]4;67;rgb:5f5f/8787/afaf\x07",
            "\x1b]4;255;rgb:eeee/eeee/eeee\x07",
            "\x1b]4;21;rgb:0000/0000/ffff\x07",
        )
    );
    // An index past 255 or that is not a number ends the sequence, after
    // the replies to the pairs before it.
    assert_eq!(
        replies(&mut term, "\x1b]4;2;?;256;?;3;?\x07"),
        "\x1b]4;2;rgb:4e4e/9a9a/0606\x07"
    );
    assert_eq!(replies(&mut term, "\x1b]4;x;?;3;?\x07"), "");
    assert_eq!(replies(&mut term, "\x1b]4;-1;?\x07\x1b]4;;?\x07"), "");
    // A pair without a color asks nothing.
    assert_eq!(replies(&mut term, "\x1b]4;3\x07\x1b]4\x07"), "");
}

// Exercises mode 2031 and the query of the color scheme: the query is
// answered whenever the scheme is known, and a change of scheme is
// reported only while the mode is set.
// Simulates a program that follows the dark and light preference of the
// desktop while the user switches it.
#[test]
fn color_scheme_reports_follow_mode_2031() {
    let mut term = Terminal::new(10, 3);
    let light = Colors {
        scheme: ColorScheme::Light,
        ..DARK
    };
    // The scheme is unknown, then dark.
    assert_eq!(replies(&mut term, "\x1b[?996n"), "");
    term.set_colors(DARK);
    assert_eq!(replies(&mut term, "\x1b[?996n"), "\x1b[?997;1n");
    // Without the mode, a switch to light is not reported.
    term.set_colors(light);
    assert_eq!(replies(&mut term, "\x1b[?2031$p"), "\x1b[?2031;2$y");
    // With it, a switch to dark is, and new colors in the same scheme are
    // not.
    assert_eq!(
        replies(&mut term, "\x1b[?2031h\x1b[?2031$p"),
        "\x1b[?2031;1$y"
    );
    term.set_colors(DARK);
    term.set_colors(Colors {
        background: [0, 0, 0],
        ..DARK
    });
    assert_eq!(replies(&mut term, ""), "\x1b[?997;1n");
}

// Exercises mode 1004: while it is set, each change of focus is reported,
// and setting it reports the focus at once.
// Simulates an editor that checks its files for changes when it gets the
// focus back, while the user hides and shows the band.
#[test]
fn focus_events_follow_mode_1004() {
    let mut term = Terminal::new(10, 3);
    // Without the mode, a change of focus is not reported.
    term.set_focus(false);
    assert_eq!(replies(&mut term, "\x1b[?1004$p"), "\x1b[?1004;2$y");
    // Setting the mode reports the focus as it is now.
    assert_eq!(replies(&mut term, "\x1b[?1004h"), "\x1b[O");
    // A change is reported once, a repeated state not at all.
    term.set_focus(true);
    term.set_focus(true);
    assert_eq!(replies(&mut term, ""), "\x1b[I");
    // Reset the mode: changes are not reported any more.
    term.advance(b"\x1b[?1004l");
    term.set_focus(false);
    assert_eq!(replies(&mut term, ""), "");
}

// Exercises modes 2004 and 2026: both are kept and reported through
// DECRQM, and the binary reads whether bracketed paste is on and whether
// output is synchronized.
// Simulates a shell that turns bracketed paste on for its prompt and off
// for the command, and a program that draws each frame between setting
// and resetting mode 2026.
#[test]
fn paste_and_synchronized_output_modes_are_kept() {
    let mut term = Terminal::new(10, 3);
    assert!(!term.bracketed_paste());
    assert_eq!(
        replies(&mut term, "\x1b[?2004h\x1b[?2004$p\x1b[?2026$p"),
        "\x1b[?2004;1$y\x1b[?2026;2$y"
    );
    assert!(term.bracketed_paste());
    assert!(!term.synchronized_output());
    // The shell runs the command with bracketed paste off.
    term.advance(b"\x1b[?2004l");
    assert!(!term.bracketed_paste());
    // Start a frame: output is synchronized until the frame ends.
    assert_eq!(
        replies(&mut term, "\x1b[?2026h\x1b[?2026$p"),
        "\x1b[?2026;1$y"
    );
    assert!(term.synchronized_output());
    term.advance(b"frame\x1b[?2026l");
    assert!(!term.synchronized_output());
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

fn hex(text: &[u8]) -> String {
    text.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn query(names: &[&str]) -> String {
    let names: Vec<String> = names.iter().map(|name| hex(name.as_bytes())).collect();
    format!("\x1bP+q{}\x1b\\", names.join(";"))
}

fn found(name: &str, value: &[u8]) -> String {
    format!("\x1bP1+r{}={}\x1b\\", hex(name.as_bytes()), hex(value))
}

// Exercises XTGETTCAP: each name of a query, in hex, gets a reply of its
// own with its value from rappel's terminfo entry in hex, a flag a reply
// without a value, and a name the entry lacks a reply with 0.
// Simulates a program on a host without rappel's entry, which asks the
// terminal for its name, its colors and its keys.
#[test]
fn capability_queries_answer_from_the_terminfo_entry() {
    let mut term = Terminal::new(10, 3);
    // The name of the entry, under its termcap and its terminfo name.
    assert_eq!(
        replies(&mut term, "\x1bP+q544E\x1b\\"),
        "\x1bP1+r544E=787465726D2D72617070656C\x1b\\"
    );
    assert_eq!(
        replies(&mut term, &query(&["name"])),
        found("name", b"xterm-rappel")
    );
    // The colors, under both names, as a decimal number.
    assert_eq!(
        replies(&mut term, &query(&["Co", "colors"])),
        found("Co", b"256") + &found("colors", b"256")
    );
    // A flag has no value, and a name the entry lacks answers 0.
    assert_eq!(
        replies(&mut term, &query(&["am", "RGB"])),
        format!("\x1bP1+r{}\x1b\\\x1bP0+r{}\x1b\\", hex(b"am"), hex(b"RGB"))
    );
    // A string without parameters goes out as the bytes it stands for.
    assert_eq!(
        replies(&mut term, &query(&["kbs", "cuu1"])),
        found("kbs", b"\x7f") + &found("cuu1", b"\x1b[A")
    );
    // A string with parameters or a delay goes out in source form.
    assert_eq!(
        replies(&mut term, &query(&["cup", "flash"])),
        found("cup", br"\E[%i%p1%d;%p2%dH") + &found("flash", br"\E[?5h$<100/>\E[?5l")
    );
    // Hex in lower case is read, and the reply repeats the name as sent.
    assert_eq!(
        replies(&mut term, "\x1bP+q616d\x1b\\"),
        "\x1bP1+r616d\x1b\\"
    );
    // A name that is not hex gets no reply, and the names after it do.
    assert_eq!(
        replies(&mut term, "\x1bP+q6;zz;616D\x1b\\"),
        "\x1bP1+r616D\x1b\\"
    );
    // An empty query answers 0 without a name.
    assert_eq!(replies(&mut term, "\x1bP+q\x1b\\"), "\x1bP0+r\x1b\\");
}

// Exercises XTGETTCAP over the whole entry at once.
// Simulates a program that asks for every capability that
// `rappel terminfo` prints in a single query: the query fits the limit,
// and every name is found, in the order asked.
#[test]
fn capability_queries_find_every_capability_of_the_entry() {
    let mut term = Terminal::new(10, 3);
    // Take the names from the source of the entry, one per line after the
    // line of its names.
    let source = rappel_vt::terminfo();
    let names: Vec<&str> = source
        .lines()
        .skip(1)
        .filter_map(|line| line.trim_start().split(['#', '=', ',']).next())
        .collect();
    assert!(names.len() > 250, "{}", names.len());
    // Ask for all of them: each gets a reply with 1, in order.
    let answer = replies(&mut term, &query(&names));
    let answered: Vec<&str> = answer
        .split("\x1bP1+r")
        .skip(1)
        .map(|reply| reply.split(['=', '\x1b']).next().unwrap_or_default())
        .collect();
    let asked: Vec<String> = names.iter().map(|name| hex(name.as_bytes())).collect();
    assert_eq!(answered, asked);
    assert!(!answer.contains("\x1bP0+r"));
}

// Exercises the bound on the replies of XTGETTCAP: once 32 KiB of
// replies wait to be taken, the names after it get none, and taking the
// replies lets queries be answered again.
// Simulates a program that floods the terminal with queries for a long
// capability, each name a few bytes that answer two hundred.
#[test]
fn capability_queries_stop_while_replies_wait() {
    let mut term = Terminal::new(10, 3);
    // Take the reply to sgr alone, then ask for it 100 times in each of
    // 10 queries, in one read.
    let one = replies(&mut term, &query(&["sgr"]));
    assert!(one.len() > 200, "{one:?}");
    let answer = replies(&mut term, &query(&["sgr"; 100]).repeat(10));
    // The replies stop at the first name past 32 KiB, each one whole.
    assert!(answer.len() >= 32 << 10, "{}", answer.len());
    assert!(answer.len() < (32 << 10) + one.len(), "{}", answer.len());
    assert_eq!(answer, one.repeat(answer.len() / one.len()));
    // Once they are taken, a query is answered again.
    assert_eq!(
        replies(&mut term, &query(&["am"])),
        format!("\x1bP1+r{}\x1b\\", hex(b"am"))
    );
}

// Exercises the DCS strings that get no XTGETTCAP reply: a query that CAN
// or SUB cancels, one over 4 KiB, and strings with a parameter or another
// intermediate, while a query split across reads is answered at its end.
// Simulates a program that gives up on a query, a flood of names, DECRQSS,
// and a query that arrives in two reads of the PTY.
#[test]
fn capability_queries_cancelled_or_too_long_get_no_reply() {
    let mut term = Terminal::new(10, 3);
    // CAN and SUB cancel the query.
    assert_eq!(replies(&mut term, "\x1bP+q616D\x18\x1bP+q616D\x1a"), "");
    // A query of 4 KiB is answered, and a longer one is dropped whole.
    let limit = format!("\x1bP+q{}616D61\x1b\\", "616D;".repeat(818));
    assert_eq!(limit.len(), 4 + 4096 + 2);
    let answer = replies(&mut term, &limit);
    assert_eq!(answer.matches("\x1bP1+r616D\x1b\\").count(), 818);
    assert!(answer.ends_with("\x1bP0+r616D61\x1b\\"));
    assert_eq!(replies(&mut term, &query(&["am"; 820])), "");
    // A parameter, or the intermediate of DECRQSS, asks for nothing.
    assert_eq!(
        replies(&mut term, "\x1bP1+q616D\x1b\\\x1bP$q616D\x1b\\"),
        ""
    );
    // A query split across two reads is answered once it ends.
    assert_eq!(replies(&mut term, "\x1bP+q61"), "");
    assert_eq!(replies(&mut term, "6D\x1b\\"), "\x1bP1+r616D\x1b\\");
}

fn unhex(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn request_and_pattern(term: &mut Terminal, names: [&str; 2]) -> (String, regex::Regex) {
    let answer = replies(term, &query(&names));
    let values: Vec<String> = answer
        .split("\x1b\\")
        .filter_map(|reply| reply.split_once('=').map(|(_, value)| unhex(value)))
        .map(|value| String::from_utf8(value).unwrap())
        .collect();
    let [request, pattern] = values.as_slice() else {
        panic!("{answer:?}");
    };
    let pattern = regex::Regex::new(&format!("^{pattern}$")).unwrap();
    (request.clone(), pattern)
}

// Exercises XTVERSION: rappel answers with its name and version, and
// ignores a query with a parameter other than 0. The XR and xr of its
// terminfo entry give the query and a pattern that matches the answer.
// Simulates tmux, which asks for the name of the terminal at start, and a
// program that takes the query and the pattern from terminfo.
#[test]
fn version_query_names_rappel() {
    let mut term = Terminal::new(10, 3);
    // Ask without and with the 0 parameter.
    let reply = format!("\x1bP>|rappel {}\x1b\\", env!("CARGO_PKG_VERSION"));
    assert_eq!(replies(&mut term, "\x1b[>q\x1b[>0q"), reply.repeat(2));
    // A parameter other than 0 asks for nothing.
    assert_eq!(replies(&mut term, "\x1b[>1q"), "");
    // Read XR and xr from the entry through XTGETTCAP.
    let (request, pattern) = request_and_pattern(&mut term, ["XR", "xr"]);
    // Send XR, and match the answer against xr, whole: the version is its
    // first group.
    let answer = replies(&mut term, &request);
    let groups = pattern.captures(&answer).expect(&answer);
    assert_eq!(&groups[1], env!("CARGO_PKG_VERSION"));
}

// Exercises the RV and rv of rappel's terminfo entry: RV asks for the
// secondary attributes, and rv matches the answer.
// Simulates a program that takes the request and the pattern from
// terminfo, as tack does.
#[test]
fn secondary_attributes_match_the_entry() {
    let mut term = Terminal::new(10, 3);
    // Read RV and rv from the entry through XTGETTCAP.
    let (request, pattern) = request_and_pattern(&mut term, ["RV", "rv"]);
    // Send RV, and match the answer against rv, whole.
    let answer = replies(&mut term, &request);
    assert!(pattern.is_match(&answer), "{answer:?}");
}
