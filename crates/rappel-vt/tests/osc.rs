use rappel_vt::{Event, Terminal};
use std::{ffi::OsString, os::unix::ffi::OsStringExt, path::PathBuf};

fn events(term: &mut Terminal, input: &[u8]) -> Vec<Event> {
    term.advance(input);
    let mut out = Vec::new();
    term.take_events(&mut out);
    out
}

fn title(text: &str) -> Event {
    Event::Title(text.to_owned())
}

// Exercises OSC 0 and 2: both set the title, ended by BEL or ST, and the
// title keeps its semicolons; OSC 1, the icon name alone, is dropped.
// Simulates a shell that puts the user, the host and the directory in the
// title before each prompt.
#[test]
fn osc_0_and_2_set_the_title() {
    let mut term = Terminal::new(10, 3);
    // OSC 0 ended by BEL, then OSC 2 ended by ST.
    assert_eq!(
        events(&mut term, b"\x1b]0;rafa@host: ~\x07"),
        [title("rafa@host: ~")]
    );
    assert_eq!(events(&mut term, b"\x1b]2;a;b\x1b\\"), [title("a;b")]);
    // OSC 1 names only the icon.
    assert_eq!(events(&mut term, b"\x1b]1;icon\x07"), []);
    // An empty title is a title too; a string without the separator is not.
    assert_eq!(events(&mut term, b"\x1b]2;\x07\x1b]2\x07"), [title("")]);
}

// Exercises the queue of events: a new title replaces one that waits, so
// only the newest is taken.
// Simulates a program that changes the title many times between two takes.
#[test]
fn only_the_newest_title_waits() {
    let mut term = Terminal::new(10, 3);
    // Three titles in one read and one in the next, all before a take.
    term.advance(b"\x1b]2;a\x07\x1b]2;b\x07\x1b]0;c\x07");
    assert_eq!(events(&mut term, b"\x1b]2;d\x07"), [title("d")]);
}

// Exercises the size of a Terminal, which holds the OSC buffer of 64 KiB:
// a debug build creates one on a stack of 512 KiB, a quarter of what std
// gives a new thread.
// Simulates a thread of the binary that creates the terminal of a tab.
#[test]
fn a_terminal_fits_on_a_small_stack() {
    let thread = std::thread::Builder::new()
        .stack_size(512 << 10)
        .spawn(|| {
            // Create a terminal and feed it a title.
            let mut term = Terminal::new(80, 24);
            assert_eq!(events(&mut term, b"\x1b]2;t\x07"), [title("t")]);
        })
        .unwrap();
    thread.join().unwrap();
}

// Exercises the cleaning of titles: controls are dropped, bytes that are
// not UTF-8 become U+FFFD, and other text stays.
// Simulates a program that puts raw bytes of a file name in the title.
#[test]
fn titles_lose_their_controls() {
    let mut term = Terminal::new(10, 3);
    // DEL and the C1 control CSI, then a lone continuation byte, then a
    // letter with an accent.
    assert_eq!(
        events(&mut term, b"\x1b]2;a\x7fb\xc2\x9bc\x80d\xc3\xa9\x07"),
        [title("abc\u{fffd}d\u{e9}")]
    );
}

fn directory(host: &str, path: &[u8]) -> Event {
    Event::WorkingDirectory {
        host: host.to_owned(),
        path: PathBuf::from(OsString::from_vec(path.to_vec())),
    }
}

// Exercises OSC 7: a file URI gives its host and its path, decoded, without
// the query and the fragment; an empty host stays empty, and semicolons
// stay in the path.
// Simulates a shell that reports its directory after each command, as
// VTE's vte.sh makes bash do, with characters that the URI escapes.
#[test]
fn osc_7_gives_the_host_and_the_path() {
    let mut term = Terminal::new(10, 3);
    // Escaped space and accented letters, then a name that is not UTF-8.
    assert_eq!(
        events(
            &mut term,
            b"\x1b]7;file://host/home/a%20b/d%C3%A9j%C3%A0\x07"
        ),
        [directory("host", "/home/a b/d\u{e9}j\u{e0}".as_bytes())]
    );
    assert_eq!(
        events(&mut term, b"\x1b]7;file://host/tmp/%FF\x07"),
        [directory("host", b"/tmp/\xff")]
    );
    // No host, a scheme in capitals, a query and a fragment.
    assert_eq!(
        events(&mut term, b"\x1b]7;FILE:///srv?x=1#top\x07"),
        [directory("", b"/srv")]
    );
    // A semicolon, which vte takes as a separator of parameters.
    assert_eq!(
        events(&mut term, b"\x1b]7;file://host/a;b;c\x07"),
        [directory("host", b"/a;b;c")]
    );
}

// Exercises the queue of events with titles and directories: a new
// directory replaces one that waits, and leaves a title alone.
// Simulates a shell that sets the title and reports its directory after
// each command, faster than the binary takes the events.
#[test]
fn only_the_newest_directory_waits() {
    let mut term = Terminal::new(10, 3);
    // Two directories around a title, then a third directory, all before
    // a take.
    term.advance(b"\x1b]7;file://h/a\x07\x1b]2;t\x07\x1b]7;file://h/b\x07");
    assert_eq!(
        events(&mut term, b"\x1b]7;file://h/c\x07"),
        [title("t"), directory("h", b"/c")]
    );
}

// Exercises the URIs that OSC 7 drops: another scheme, no path, escapes
// that are cut or hold something other than two hex digits, a host that is
// not UTF-8, and a NUL, which no path or host name holds.
// Simulates a broken shell integration or hostile output.
#[test]
fn osc_7_drops_what_is_not_a_file_uri() {
    let mut term = Terminal::new(10, 3);
    for uri in [
        // Another scheme, a scheme without the authority, no path.
        "http://host/tmp",
        "file:/tmp",
        "file://host",
        // A cut escape, and escapes that are not two hex digits.
        "file://host/a%2",
        "file://host/a%zz",
        "file://host/a%+f",
        // A host that is not UTF-8, and NUL in the path and in the host.
        "file://h%FF/tmp",
        "file://host/a%00b",
        "file://h%00/tmp",
    ] {
        // Send the URI as OSC 7: no event comes out.
        let input = format!("\x1b]7;{uri}\x07");
        assert_eq!(events(&mut term, input.as_bytes()), [], "{uri}");
    }
}

// Exercises the cap on OSC strings: a string that fills the 64 KiB buffer
// of the parser, or its 16 parameters, is dropped, since parts of it may
// be lost; a shorter one is kept.
// Simulates a program that sends a huge title, or one split by many
// semicolons.
#[test]
fn strings_that_fill_the_buffer_are_dropped() {
    let mut term = Terminal::new(10, 3);
    // Fill the buffer exactly: "2" and the title make 64 KiB.
    let mut input = b"\x1b]2;".to_vec();
    input.extend(std::iter::repeat_n(b'a', (64 << 10) - 1));
    input.push(0x07);
    assert_eq!(events(&mut term, &input), []);
    // One byte less fits.
    input.drain(4..5);
    let kept = events(&mut term, &input);
    assert!(matches!(&kept[..], [Event::Title(text)] if text.len() == (64 << 10) - 2));
    // Fifteen semicolons fill the parameters; fourteen do not.
    assert_eq!(
        events(&mut term, b"\x1b]2;a;b;c;d;e;f;g;h;i;j;k;l;m;n;o\x07"),
        []
    );
    assert_eq!(
        events(&mut term, b"\x1b]2;a;b;c;d;e;f;g;h;i;j;k;l;m;n\x07"),
        [title("a;b;c;d;e;f;g;h;i;j;k;l;m;n")]
    );
}
