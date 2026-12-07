mod common;

use common::screen;
use rappel_vt::{CopyTarget, Event, Progress, Terminal};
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

// Exercises CAN and SUB inside an OSC string: they cancel the string, so it
// sets nothing, and a string after them still does.
// Simulates a program that starts two titles and cancels them.
#[test]
fn can_and_sub_cancel_an_osc_string() {
    let mut term = Terminal::new(10, 3);
    // A title cancelled by CAN, then one cancelled by SUB.
    assert_eq!(events(&mut term, b"\x1b]2;a\x18"), []);
    assert_eq!(events(&mut term, b"\x1b]2;b\x1a"), []);
    // A title ended by BEL.
    assert_eq!(events(&mut term, b"\x1b]2;c\x07"), [title("c")]);
}

// Exercises an OSC string past 64 KiB, which reaches the terminal in
// pieces: such a title sets nothing, ended or cancelled, and a mark after it
// joins no letter, as after a short string.
// Simulates a program that sends a title of more than 64 KiB.
#[test]
fn a_title_past_64_kib_sets_nothing() {
    let mut term = Terminal::new(10, 3);
    let long = [b"\x1b]2;".as_slice(), &[b'a'; 65536]].concat();
    // A long title ended by BEL, then one cancelled by CAN.
    assert_eq!(events(&mut term, &[long.as_slice(), b"\x07"].concat()), []);
    assert_eq!(events(&mut term, &[long.as_slice(), b"\x18"].concat()), []);
    // A title ended by BEL.
    assert_eq!(events(&mut term, b"\x1b]2;c\x07"), [title("c")]);
    // A mark after a long title and after a short one.
    let mark = "\u{301}".as_bytes();
    let after_long = [b"e".as_slice(), &long, b"\x07", mark].concat();
    let after_short = [b"e\x1b]2;a\x07".as_slice(), mark].concat();
    assert_eq!(screen(10, 1, &after_long), screen(10, 1, &after_short));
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

// Exercises the check for waiting events: it holds from the event until
// the take, and a sequence that queues nothing leaves it false.
// Simulates the IO thread of the binary, which wakes the main loop when an
// event waits.
#[test]
fn tells_whether_events_wait() {
    let mut term = Terminal::new(10, 3);
    // Printing text queues no event.
    term.advance(b"text");
    assert!(!term.has_events());
    // A title waits until it is taken.
    term.advance(b"\x1b]2;t\x07");
    assert!(term.has_events());
    term.take_events(&mut Vec::new());
    assert!(!term.has_events());
}

// Exercises the size of a Terminal: a debug build creates one on a stack
// of 512 KiB, a quarter of what std gives a new thread.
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
    // A semicolon, which separates the parts of an OSC string.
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

fn copy(target: CopyTarget, text: &str) -> Event {
    Event::Copy {
        target,
        text: text.to_owned(),
    }
}

// Exercises OSC 52 writes: the data is base64, `c` names the clipboard,
// `p` and `s` the primary selection, no target the clipboard, and empty
// data clears its targets.
// Simulates neovim copying through OSC 52 over SSH, and a program that
// clears the clipboard.
#[test]
fn osc_52_writes_the_clipboard_and_the_primary_selection() {
    use CopyTarget::{Clipboard, Primary};
    let mut term = Terminal::new(10, 3);
    // The clipboard by name, then by no name.
    assert_eq!(
        events(&mut term, b"\x1b]52;c;aGVsbG8=\x07"),
        [copy(Clipboard, "hello")]
    );
    assert_eq!(
        events(&mut term, b"\x1b]52;;aGk=\x1b\\"),
        [copy(Clipboard, "hi")]
    );
    // Two names of the primary selection give one write.
    assert_eq!(
        events(&mut term, b"\x1b]52;ps;aGk=\x07"),
        [copy(Primary, "hi")]
    );
    // Both targets in one string.
    assert_eq!(
        events(&mut term, b"\x1b]52;sc;aGk=\x07"),
        [copy(Clipboard, "hi"), copy(Primary, "hi")]
    );
    // Empty data clears the clipboard.
    assert_eq!(events(&mut term, b"\x1b]52;c;\x07"), [copy(Clipboard, "")]);
    // Bytes that are not UTF-8 become U+FFFD.
    assert_eq!(
        events(&mut term, b"\x1b]52;c;aP8=\x07"),
        [copy(Clipboard, "h\u{fffd}")]
    );
}

// Exercises the queue of events with clipboard writes: a new write replaces
// one that waits for the same target, and leaves the other target alone.
// Simulates a program that copies several times between two takes.
#[test]
fn only_the_newest_write_to_each_target_waits() {
    use CopyTarget::{Clipboard, Primary};
    let mut term = Terminal::new(10, 3);
    // Write both targets, then the clipboard again, before a take.
    term.advance(b"\x1b]52;cp;aGk=\x07");
    assert_eq!(
        events(&mut term, b"\x1b]52;c;aGVsbG8=\x07"),
        [copy(Primary, "hi"), copy(Clipboard, "hello")]
    );
}

// Exercises the OSC 52 strings that are dropped: reads of the clipboard
// (vision 18), data that is not base64, and targets other than the
// clipboard and the primary selection.
// Simulates a program that tries to read the clipboard, and broken or
// hostile output.
#[test]
fn osc_52_drops_reads_and_broken_data() {
    let mut term = Terminal::new(10, 3);
    for input in [
        // A read of the clipboard.
        "\x1b]52;c;?\x07",
        // Data cut short, padding inside a quad or before the last one, three
        // padding bytes, and a byte outside the alphabet.
        "\x1b]52;c;aGk\x07",
        "\x1b]52;c;a=Gk\x07",
        "\x1b]52;c;aGk=aGk=\x07",
        "\x1b]52;c;a===\x07",
        "\x1b]52;c;aG k\x07",
        // A cut buffer of xterm, and no data at all.
        "\x1b]52;0;aGk=\x07",
        "\x1b]52;c\x07",
    ] {
        assert_eq!(events(&mut term, input.as_bytes()), [], "{input:?}");
    }
    // The read gets no reply either.
    let mut replies = Vec::new();
    term.take_replies(&mut replies);
    assert!(replies.is_empty());
}

// Exercises the cap on OSC strings: a string longer than 64 KiB, its
// semicolons included, is dropped, since part of it is lost, even when its
// bytes besides the semicolons fit; a string of 64 KiB is kept, with any
// number of parameters.
// Simulates a program that sends a huge title with semicolons in it, and
// one split by many semicolons.
#[test]
fn strings_over_the_cap_are_dropped() {
    let mut term = Terminal::new(10, 3);
    let text = |len: usize| format!("{};;", "a".repeat(len - 4));
    // A title that makes 64 KiB with "2" and the semicolons.
    let kept = text(64 << 10);
    let input = format!("\x1b]2;{kept}\x07");
    assert_eq!(events(&mut term, input.as_bytes()), [title(&kept)]);
    // One byte more.
    let input = format!("\x1b]2;{}\x07", text((64 << 10) + 1));
    assert_eq!(events(&mut term, input.as_bytes()), []);
    // Twenty semicolons.
    let many = "a;".repeat(20);
    let input = format!("\x1b]2;{many}\x07");
    assert_eq!(events(&mut term, input.as_bytes()), [title(&many)]);
}

fn notify(title: &str, body: &str) -> Event {
    Event::Notify {
        title: title.to_owned(),
        body: body.to_owned(),
    }
}

// Exercises BEL: alone it rings the bell, once per take however often it
// came, and as the end of an OSC string it does not.
// Simulates a shell that rings the bell on a failed completion, three
// times, and a title ended by BEL.
#[test]
fn bel_rings_the_bell() {
    let mut term = Terminal::new(10, 3);
    // Three bells between two takes make one event.
    assert_eq!(events(&mut term, b"a\x07\x07b\x07"), [Event::Bell]);
    // A BEL that ends a title is no bell.
    assert_eq!(events(&mut term, b"\x1b]2;t\x07"), [title("t")]);
}

// Exercises OSC 9 and OSC 777: both post a notification, OSC 9 with its
// text as the body, semicolons kept, and OSC 777 with the title before the
// first semicolon and the body after it; controls are dropped, a text
// left empty posts nothing, and OSC 9 that a number and a semicolon, or a
// semicolon alone, open is a command of ConEmu, not a notification, as is
// any OSC 777 command other than notify.
// Simulates programs that announce the end of a build in both ways, and
// ones that send other commands of ConEmu.
#[test]
fn osc_9_and_777_post_notifications() {
    let mut term = Terminal::new(10, 3);
    // OSC 9 ended by BEL, its semicolons kept.
    assert_eq!(
        events(&mut term, b"\x1b]9;build done; 0 errors\x07"),
        [notify("", "build done; 0 errors")]
    );
    // OSC 777 ended by ST, the body keeping its semicolons.
    assert_eq!(
        events(&mut term, b"\x1b]777;notify;make;done; all green\x1b\\"),
        [notify("make", "done; all green")]
    );
    // A title alone, and controls dropped from both parts.
    assert_eq!(
        events(&mut term, b"\x1b]777;notify;t\x7fi\x07"),
        [notify("ti", "")]
    );
    assert_eq!(
        events(&mut term, b"\x1b]9;a\xc2\x85b\x07"),
        [notify("", "ab")]
    );
    // Commands of ConEmu, empty texts and other commands of OSC 777 post
    // nothing.
    for input in [
        &b"\x1b]9;1;x\x07"[..],
        b"\x1b]9;3;title\x07",
        b"\x1b]9;;text\x07",
        b"\x1b]9\x07",
        b"\x1b]9;\x07",
        b"\x1b]9;\x7f\x07",
        b"\x1b]777;other;t;b\x07",
        b"\x1b]777;notify\x07",
        b"\x1b]777;notify;;\x07",
    ] {
        assert_eq!(events(&mut term, input), [], "{input:?}");
    }
    // A text that a word opens is a notification, though a number follows,
    // and so is a number without a semicolon after it.
    assert_eq!(
        events(&mut term, b"\x1b]9;step;4\x07"),
        [notify("", "step;4")]
    );
    assert_eq!(events(&mut term, b"\x1b]9;12\x07"), [notify("", "12")]);
}

// Exercises OSC 9 ; 4: each state of ConEmu gives its progress, the value
// capped at 100 and optional where ConEmu makes it so, state 0 or an empty
// one removes the progress, and unknown states or broken numbers give
// nothing; OSC 9 ; 4 without a state stays a notification.
// Simulates a build that reports its progress, fails, pauses and ends, and
// programs that send states that ConEmu does not know.
#[test]
fn osc_9_4_reports_progress() {
    let mut term = Terminal::new(10, 3);
    let progress = |progress| [Event::Progress(progress)];
    // A running state with its value, ended by ST and by BEL.
    assert_eq!(
        events(&mut term, b"\x1b]9;4;1;50\x1b\\"),
        progress(Some(Progress::Normal(50)))
    );
    assert_eq!(
        events(&mut term, b"\x1b]9;4;1;7\x07"),
        progress(Some(Progress::Normal(7)))
    );
    // A running state without a value is at 0, and a value past 100 is
    // 100.
    assert_eq!(
        events(&mut term, b"\x1b]9;4;1\x07"),
        progress(Some(Progress::Normal(0)))
    );
    assert_eq!(
        events(&mut term, b"\x1b]9;4;1;99999999999999999999999\x07"),
        progress(Some(Progress::Normal(100)))
    );
    // Error and paused keep a value only when one comes.
    assert_eq!(
        events(&mut term, b"\x1b]9;4;2;80\x07"),
        progress(Some(Progress::Error(Some(80))))
    );
    assert_eq!(
        events(&mut term, b"\x1b]9;4;2\x07"),
        progress(Some(Progress::Error(None)))
    );
    assert_eq!(
        events(&mut term, b"\x1b]9;4;4;x\x07"),
        progress(Some(Progress::Paused(None)))
    );
    assert_eq!(
        events(&mut term, b"\x1b]9;4;3;40\x07"),
        progress(Some(Progress::Indeterminate))
    );
    // State 0 and an empty state remove the progress.
    assert_eq!(events(&mut term, b"\x1b]9;4;0\x07"), progress(None));
    assert_eq!(events(&mut term, b"\x1b]9;4;\x07"), progress(None));
    // Of two reports between takes, the newer stays.
    assert_eq!(
        events(&mut term, b"\x1b]9;4;1;10\x07\x1b]9;4;1;20\x07"),
        progress(Some(Progress::Normal(20)))
    );
    // Unknown states and broken states give nothing.
    for input in [
        &b"\x1b]9;4;5\x07"[..],
        b"\x1b]9;4;6\x07",
        b"\x1b]9;4;1x;5\x07",
    ] {
        assert_eq!(events(&mut term, input), [], "{input:?}");
    }
    // Without a state, the 4 is the text of a notification.
    assert_eq!(events(&mut term, b"\x1b]9;4\x07"), [notify("", "4")]);
}

// Exercises OSC 7577: reports go nowhere until the binary asks for them,
// then the body of each goes up as it arrived, ended by BEL or ST, the
// query form `?` goes nowhere, reports between takes all stay, up to 16,
// past which the oldest drop, and turning reports off drops those queued.
// Simulates a program that reports how to resume it, then clears it, a
// flood of reports that the binary does not take in time, and a reload
// that turns program resume off.
#[test]
fn osc_7577_passes_the_reports_up() {
    const REPORT: &[u8] = b"pid=74877:time=1795543200:argv=bnZpbQ==:mac=9dbb";
    let mut term = Terminal::new(10, 3);
    let resume = |body: &[u8]| Event::Resume(body.to_vec());
    // Until the binary asks for reports, they go nowhere.
    assert_eq!(events(&mut term, b"\x1b]7577;a\x07"), []);
    term.set_resume_reports(true);
    // A report ended by ST, then one ended by BEL.
    let mut input = b"\x1b]7577;".to_vec();
    input.extend_from_slice(REPORT);
    input.extend_from_slice(b"\x1b\\");
    assert_eq!(events(&mut term, &input), [resume(REPORT)]);
    assert_eq!(
        events(&mut term, b"\x1b]7577;pid=1:clear=1\x07"),
        [resume(b"pid=1:clear=1")]
    );
    // The reserved body asks nothing, and an empty body is a report.
    assert_eq!(events(&mut term, b"\x1b]7577;?\x07"), []);
    assert_eq!(events(&mut term, b"\x1b]7577;\x07"), [resume(b"")]);
    // A report and a clear between takes both stay, in order.
    assert_eq!(
        events(&mut term, b"\x1b]7577;a\x07\x1b]7577;b\x07"),
        [resume(b"a"), resume(b"b")]
    );
    // Past 16 reports the oldest drop.
    let flood: Vec<u8> = (0..20)
        .flat_map(|n| format!("\x1b]7577;{n}\x07").into_bytes())
        .collect();
    let kept: Vec<Event> = (4..20).map(|n| resume(n.to_string().as_bytes())).collect();
    assert_eq!(events(&mut term, &flood), kept);
    // Turning reports off drops those not taken yet and those that follow.
    term.advance(b"\x1b]7577;a\x07");
    term.set_resume_reports(false);
    assert_eq!(events(&mut term, b"\x1b]7577;b\x07"), []);
}
