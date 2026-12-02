use rappel_vt::{BlockKind, Event, ProgramState, ProgramStatus, Terminal};

const ANSWER: &str =
    "\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth";

fn events(term: &mut Terminal, input: &[u8]) -> Vec<Event> {
    term.advance(input);
    let mut out = Vec::new();
    term.take_events(&mut out);
    out
}

fn replies(term: &mut Terminal, input: &[u8]) -> String {
    term.advance(input);
    let mut out = Vec::new();
    term.take_replies(&mut out);
    String::from_utf8(out).unwrap()
}

fn report(pairs: &str) -> Vec<u8> {
    format!("\x1b]7501;{pairs}\x1b\\").into_bytes()
}

fn status(state: ProgramState) -> ProgramStatus {
    ProgramStatus {
        state,
        kind: None,
        progress: None,
        app: None,
        title: None,
        message: None,
    }
}

fn of(state: ProgramState, app: &str) -> ProgramStatus {
    ProgramStatus {
        app: Some(app.to_owned()),
        ..status(state)
    }
}

fn shown(status: ProgramStatus) -> Vec<Event> {
    vec![Event::Status(Some(status))]
}

fn started(status: ProgramStatus) -> Vec<Event> {
    let app = status.app.clone();
    vec![Event::Status(Some(status)), Event::Program(app)]
}

// Exercises the query of the Program Status Protocol: rappel answers with
// every state and kind, ended as the query was, before the answer to the
// DA1 that follows it, and a query with more after the `?` is no query.
// Simulates Claude Code, which asks at start and sends DA1 right after, and
// takes a DA1 answer that comes first as no support.
#[test]
fn answers_the_query_before_the_device_attributes() {
    let mut term = Terminal::new(10, 3);
    // The query ended by ST, then DA1.
    assert_eq!(
        replies(&mut term, b"\x1b]7501;?\x1b\\\x1b[c"),
        format!("{ANSWER}\x1b\\\x1b[?62;22;52c")
    );
    // The query ended by BEL.
    assert_eq!(
        replies(&mut term, b"\x1b]7501;?\x07"),
        format!("{ANSWER}\x07")
    );
    // A `?` with more after it is neither a query nor a report.
    assert_eq!(replies(&mut term, b"\x1b]7501;?:x\x07"), "");
    assert_eq!(events(&mut term, b"\x1b]7501;?:x\x07"), []);
}

// Exercises the reports of one program: each report that changes the
// status gives it, one that repeats it gives nothing, the first one names
// the program, and `clear` removes both.
// Simulates Claude Code through a prompt: idle at start, working once the
// prompt is sent, done with the answer, and cleared on /exit, which sends
// the clear twice.
#[test]
fn reports_the_states_of_a_session() {
    let mut term = Terminal::new(10, 3);
    // Idle at start, and the same report again.
    assert_eq!(
        events(&mut term, &report("state=idle:app=claude-code")),
        started(of(ProgramState::Idle, "claude-code"))
    );
    assert_eq!(events(&mut term, &report("state=idle:app=claude-code")), []);
    // Working, then done.
    assert_eq!(
        events(&mut term, &report("state=working:app=claude-code")),
        shown(of(ProgramState::Working, "claude-code"))
    );
    assert_eq!(
        events(&mut term, b"\x1b]7501;state=done:app=claude-code\x07"),
        shown(of(ProgramState::Done, "claude-code"))
    );
    // Cleared twice.
    assert_eq!(
        events(
            &mut term,
            &[report("state=clear"), report("state=clear")].concat()
        ),
        [Event::Status(None), Event::Program(None)]
    );
}

// Exercises the keys of a report: the kind of a block, a share, the title
// and the message in base64, with or without padding, and a report that
// replaces the record whole; a kind outside a block, a share outside work
// and a block, a share past 100, an unknown kind and an app with a byte
// outside its grammar count as absent, and bidi and invisible formatting
// leave the texts.
// Simulates programs that wait for a permission and report their share.
#[test]
fn reads_the_kind_the_share_and_the_texts() {
    let mut term = Terminal::new(10, 3);
    // A block on a permission with a share, a title and a message.
    let blocked = "state=blocked:kind=permission:progress=40:app=claude-code:title=YnVpbGQ=:msg=QWxsb3cgQmFzaD8=";
    assert_eq!(
        events(&mut term, &report(blocked)),
        started(ProgramStatus {
            kind: Some(BlockKind::Permission),
            progress: Some(40),
            title: Some("build".to_owned()),
            message: Some("Allow Bash?".to_owned()),
            ..of(ProgramState::Blocked, "claude-code")
        })
    );
    // The next report keeps nothing of it.
    assert_eq!(
        events(&mut term, &report("state=blocked:kind=question")),
        shown(ProgramStatus {
            kind: Some(BlockKind::Question),
            ..status(ProgramState::Blocked)
        })
    );
    assert_eq!(
        events(&mut term, &report("state=blocked:kind=auth:progress=100")),
        shown(ProgramStatus {
            kind: Some(BlockKind::Auth),
            progress: Some(100),
            ..status(ProgramState::Blocked)
        })
    );
    // A message without padding, and messages with a bidi override and a
    // zero-width space.
    assert_eq!(
        events(&mut term, &report("state=error:msg=aGk")),
        shown(ProgramStatus {
            message: Some("hi".to_owned()),
            ..status(ProgramState::Error)
        })
    );
    for message in ["YeKArmI=", "YeKAi2I="] {
        assert_eq!(
            events(&mut term, &report(&format!("state=done:msg={message}"))),
            shown(ProgramStatus {
                message: Some("ab".to_owned()),
                ..status(ProgramState::Done)
            })
        );
        term.advance(&report("state=clear"));
        term.take_events(&mut Vec::new());
    }
    // Values that count as absent.
    for pairs in [
        "state=working:kind=permission",
        "state=done:progress=50",
        "state=working:progress=101",
        "state=working:progress=-1",
        "state=blocked:kind=other",
        "state=working:app=a,b",
        "state=working:app=",
    ] {
        let state = if pairs.contains("blocked") {
            ProgramState::Blocked
        } else if pairs.contains("done") {
            ProgramState::Done
        } else {
            ProgramState::Working
        };
        term.advance(&report("state=clear"));
        term.take_events(&mut Vec::new());
        assert_eq!(events(&mut term, &report(pairs)), shown(status(state)));
    }
}

// Exercises the grammar of the pairs: a pair without `=`, with a key that
// is not lowercase letters or with a byte outside the values is skipped
// while the rest applies, an unknown key is ignored, a repeated key takes
// its last value, and blanks around keys and values are dropped.
// Simulates programs of a later revision that send keys rappel does not
// know, and hand-written reports.
#[test]
fn skips_broken_pairs_and_keeps_the_rest() {
    let mut term = Terminal::new(10, 3);
    // Broken pairs around good ones.
    assert_eq!(
        events(
            &mut term,
            &report("state=working:junk:Key=x:app=a b:future=1:app=claude")
        ),
        started(of(ProgramState::Working, "claude"))
    );
    // A repeated state, and blanks.
    assert_eq!(
        events(&mut term, &report(" state = idle : state = done ")),
        shown(status(ProgramState::Done))
    );
}

// Exercises the reports that rappel ignores whole: none or an unknown
// state, a bad id, one with a byte outside the values too, a key past 16
// bytes, an app past 32 bytes, a text that
// is not base64, not UTF-8, holds a control or passes its cap, and a
// sequence past 4096 bytes; the status before stays.
// Simulates broken and hostile programs.
#[test]
fn ignores_broken_reports_whole() {
    let mut term = Terminal::new(10, 3);
    // A status to keep.
    assert_eq!(
        events(&mut term, &report("state=working")),
        shown(status(ProgramState::Working))
    );
    let long_id = ["a"; 9].join("/");
    let long_segment = "a".repeat(33);
    let long_key = format!("{}=1:state=done", "k".repeat(17));
    let long_app = format!("state=done:app={}", "a".repeat(33));
    let long_message = format!("state=done:msg={}", "YWFh".repeat(683));
    let long_sequence = format!("state=done:x={}", "a".repeat(4100));
    for pairs in [
        "app=a",
        "state=sleeping",
        "state=done:id=a//b",
        "state=done:id=/a",
        &format!("state=done:id={long_id}"),
        &format!("state=done:id={long_segment}"),
        &format!("state=clear:id={long_segment}"),
        "state=done:id=my task",
        "state=clear:id=my task",
        "state=clear:id=caf\u{e9}",
        &long_key,
        &long_app,
        "state=done:msg=a",
        "state=done:msg=YQpi",
        "state=done:msg=/w==",
        &long_message,
        &long_sequence,
    ] {
        assert_eq!(events(&mut term, &report(pairs)), [], "{pairs}");
    }
    // A message at its cap of 2048 bytes passes.
    let message = format!("state=done:msg={}YWE=", "YWFh".repeat(682));
    let [Event::Status(Some(status))] = &events(&mut term, &report(&message))[..] else {
        panic!("no status");
    };
    assert_eq!(status.message.as_deref().map(str::len), Some(2048));
}

// Exercises records with ids: without a root the most urgent record shows,
// the newest of equals, a record without an app takes the one of its
// nearest parent, the root shows once it comes unless a part is blocked
// and the root is not, a clear with an id removes the record and those
// below it, and only the root names the program.
// Simulates a program that reports its parts, as Claude Code lists its
// background commands, monitors and MCP tasks, one of which waits for a
// permission.
#[test]
fn shows_the_root_unless_a_part_waits() {
    let mut term = Terminal::new(10, 3);
    // Two parts: working, then failed.
    assert_eq!(
        events(&mut term, &report("id=a:state=working:app=tool")),
        shown(of(ProgramState::Working, "tool"))
    );
    assert_eq!(
        events(&mut term, &report("id=b:state=error:app=other")),
        shown(of(ProgramState::Error, "other"))
    );
    // A blocked part below the first takes its app.
    assert_eq!(
        events(&mut term, &report("id=a/b:state=blocked")),
        shown(of(ProgramState::Blocked, "tool"))
    );
    // A done part changes nothing.
    assert_eq!(events(&mut term, &report("id=c:state=done")), []);
    // The root does not hide the blocked part, and names the program.
    assert_eq!(
        events(&mut term, &report("state=idle:app=claude-code")),
        [Event::Program(Some("claude-code".to_owned()))]
    );
    // Removing that part and the one above it leaves the root, which
    // shows over the failed and the done parts.
    assert_eq!(
        events(&mut term, &report("state=clear:id=a")),
        shown(of(ProgramState::Idle, "claude-code"))
    );
    // A new blocked part shows with the app of the root.
    assert_eq!(
        events(&mut term, &report("id=d:state=blocked")),
        shown(of(ProgramState::Blocked, "claude-code"))
    );
    // A blocked root shows over it.
    let question = ProgramStatus {
        kind: Some(BlockKind::Question),
        ..of(ProgramState::Blocked, "claude-code")
    };
    assert_eq!(
        events(
            &mut term,
            &report("state=blocked:kind=question:app=claude-code")
        ),
        shown(question)
    );
    // A clear without an id removes everything.
    assert_eq!(
        events(&mut term, &report("state=clear")),
        [Event::Status(None), Event::Program(None)]
    );
    // Without the parts below it, the blocked one is gone: the error shows.
    term.advance(&report("id=b:state=error"));
    term.advance(&report("id=a/b:state=blocked"));
    term.advance(&report("state=clear:id=a"));
    assert_eq!(events(&mut term, b""), shown(status(ProgramState::Error)));
}

// Exercises the end of running records: a prompt start (OSC 133 A) and
// `end_running_status` drop the working and blocked records and keep the
// others, and `has_running_status` tells whether any is left.
// Simulates a shell that marks its prompts after a program ended, and the
// binary, which sees the shell back in the foreground.
#[test]
fn a_prompt_ends_the_running_records() {
    let mut term = Terminal::new(10, 3);
    assert!(!term.has_running_status());
    // Working, then a prompt.
    term.advance(&report("state=working"));
    term.take_events(&mut Vec::new());
    assert!(term.has_running_status());
    assert_eq!(events(&mut term, b"\x1b]133;A\x07"), [Event::Status(None)]);
    assert!(!term.has_running_status());
    // Done survives a prompt.
    term.advance(&report("state=done"));
    term.take_events(&mut Vec::new());
    assert!(!term.has_running_status());
    assert_eq!(events(&mut term, b"\x1b]133;A\x07"), []);
    // A blocked part and an idle one, ended by the binary.
    term.advance(&report("state=clear"));
    term.advance(&report("id=a:state=idle"));
    term.advance(&report("id=b:state=blocked"));
    term.take_events(&mut Vec::new());
    assert!(term.has_running_status());
    term.end_running_status();
    assert!(!term.has_running_status());
    assert_eq!(events(&mut term, b""), shown(status(ProgramState::Idle)));
}

// Exercises the resets: RIS removes every record, DECSTR keeps them.
// Simulates `reset` and `tput init` in a tab whose program reported.
#[test]
fn a_full_reset_removes_the_records() {
    let mut term = Terminal::new(10, 3);
    // Done, then a soft reset.
    term.advance(&report("state=done"));
    term.take_events(&mut Vec::new());
    assert_eq!(events(&mut term, b"\x1b[!p"), []);
    // A full reset.
    assert_eq!(events(&mut term, b"\x1bc"), [Event::Status(None)]);
}

// Exercises the program of a terminal: the root record names it by its
// app, and it lasts while the program runs: through reports without an
// app, parts with other apps and a done that the user has yet to see, and
// until a clear, a prompt start, a full reset or the binary ends it.
// `has_running_status` holds while it lasts, so that the binary looks for
// the shell in the foreground.
// Simulates Claude Code, which names itself at start, through turns, a
// crash under a shell that marks its prompts, a `reset`, an exit, and a
// kill that the binary sees as the shell back in the foreground.
#[test]
fn names_the_program_until_it_ends() {
    let mut term = Terminal::new(10, 3);
    let claude = || Event::Program(Some("claude-code".to_owned()));
    // The root names the program; reports without an app and parts keep
    // it.
    assert_eq!(
        events(&mut term, &report("state=idle:app=claude-code")),
        started(of(ProgramState::Idle, "claude-code"))
    );
    term.advance(&report("state=working"));
    term.advance(&report("id=a:state=working:app=tool"));
    term.advance(&report("state=done"));
    let all = events(&mut term, b"");
    assert!(!all.iter().any(|event| matches!(event, Event::Program(_))));
    // A done root keeps the program running.
    term.advance(&report("state=clear:id=a"));
    term.take_events(&mut Vec::new());
    assert!(term.has_running_status());
    // A prompt ends it, and the done stays.
    assert_eq!(events(&mut term, b"\x1b]133;A\x07"), [Event::Program(None)]);
    assert!(!term.has_running_status());
    // A full reset ends it.
    assert_eq!(
        events(&mut term, &report("state=idle:app=claude-code")),
        [
            Event::Status(Some(of(ProgramState::Idle, "claude-code"))),
            claude()
        ]
    );
    assert_eq!(
        events(&mut term, b"\x1bc"),
        [Event::Status(None), Event::Program(None)]
    );
    // A clear of every record on exit ends it.
    term.advance(&report("state=idle:app=claude-code"));
    term.take_events(&mut Vec::new());
    assert_eq!(
        events(&mut term, &report("state=clear")),
        [Event::Status(None), Event::Program(None)]
    );
    // The binary ends it.
    term.advance(&report("state=idle:app=claude-code"));
    term.take_events(&mut Vec::new());
    assert!(term.has_running_status());
    term.end_running_status();
    assert_eq!(events(&mut term, b""), [Event::Program(None)]);
    assert!(!term.has_running_status());
}

// Exercises the cap on records: past 256, the record updated longest ago
// goes.
// Simulates a program that reports a part for each of many tasks.
#[test]
fn keeps_at_most_256_records() {
    let mut term = Terminal::new(10, 3);
    // A blocked part, then 255 idle ones: all fit.
    term.advance(&report("id=first:state=blocked"));
    for i in 1..256 {
        term.advance(&report(&format!("id=p{i}:state=idle")));
    }
    assert_eq!(events(&mut term, b""), shown(status(ProgramState::Blocked)));
    // One more drops the blocked part, the oldest.
    assert_eq!(
        events(&mut term, &report("id=last:state=idle")),
        shown(status(ProgramState::Idle))
    );
}
