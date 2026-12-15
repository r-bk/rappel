use rappel_vt::{
    CellWidth, ColorScheme, Colors, CopyMove, Event, Key, KeyAction, KeyEvent, KeypadKey, MediaKey,
    ModifierKey, Mods, MouseAction, MouseButton, MouseEvent, Progress, Query, SearchOptions,
    SelectionKind, Snapshot, Terminal,
};

const MOVES: [CopyMove; 14] = [
    CopyMove::Left,
    CopyMove::Right,
    CopyMove::Up,
    CopyMove::Down,
    CopyMove::WordBack,
    CopyMove::WordForward,
    CopyMove::LineStart,
    CopyMove::LineEnd,
    CopyMove::PageUp,
    CopyMove::PageDown,
    CopyMove::Top,
    CopyMove::Bottom,
    CopyMove::PreviousPrompt,
    CopyMove::NextPrompt,
];

const SEARCHES: &[&str] = &[
    "", "a", "x+", "(", "\\b", "$", ".", "e.*", "1;", "\u{301}", "\u{65e5}", "[^ ]*",
];

const FRAGMENTS: &[&str] = &[
    "\x1b[",
    "\x1b",
    "[",
    "?",
    ">",
    "!",
    " ",
    "#",
    "(",
    ")",
    ";",
    ":",
    "0",
    "1",
    "2",
    "5",
    "7",
    "9",
    "47",
    "65535",
    "1049",
    "2027",
    "h",
    "l",
    "m",
    "H",
    "J",
    "K",
    "L",
    "M",
    "P",
    "@",
    "X",
    "b",
    "r",
    "s",
    "u",
    "q",
    "p",
    "c",
    "D",
    "E",
    "M",
    "7",
    "8",
    "\r",
    "\n",
    "\t",
    "\x08",
    "\x0e",
    "\x0f",
    "\x1b]0;t\x07",
    "\x1b]7;file://h/p%41\x07",
    "%00",
    "\x1b]52;c;aGk=\x07",
    "\x1b]133;A\x07",
    "\x1b]133;C\x07",
    "\x1b]133;D;1;err=x\x07",
    "\x1b]7501;state=blocked:kind=permission:app=a:msg=aGk\x07",
    "\x1b]7501;id=a/b:state=working:progress=50\x1b\\",
    "\x1b]7501;?\x07",
    "\x1b]7501;state=clear\x07",
    "\x1b]7577;pid=1:time=1:argv=bnZpbQ==:mac=00\x07",
    "\x1b]7577;?\x1b\\",
    "\x1b]10;?\x07",
    "\x1b]4;1;?;300;?\x07",
    "\x1b]22;>wait,hand2,text\x07",
    "\x1b]22;?__current__,pointer\x07",
    "\x1b]22;<\x07",
    "$",
    "=",
    "n",
    "x",
    "996",
    "1004",
    "2004",
    "2026",
    "2031",
    "\x05",
    "\x1bP1$q\x1b\\",
    "\x1bP+q",
    "616D",
    "544E",
    "\x1b\\",
    "\x1b[>q",
    "a",
    "Z",
    "\u{4e2d}",
    "\u{301}",
    "\u{200d}",
    "\u{fe0f}",
    "\u{fe0e}",
    "\u{1f1fa}",
    "\u{1f468}",
    "\u{2764}",
    "\u{17d8}",
    "1",
    "66",
    "1000",
    "1002",
    "1003",
    "1006",
    "\x1b=",
    "\x1b>",
    "\x1b[?1h",
    "\x1b[?1000h",
    "\x1b[?1003h",
    "\x1b[?1006h",
    "\x1b[?2004h",
    "\x1b[?1003l",
    "\x1b[?2004l",
    "\x1b[?1035l",
    "\x1b[?1007l",
    "\x1b[=0u",
    "\x1b[>4;2m",
    "\x1b[?4m",
    "\x1b[=11u",
    "\x1b[>1u",
    "\x1b[<u",
    "\x1b[?u",
    "\x1b]8;;https://gnome.org\x07",
    "\x1b]8;id=a;file:///tmp\x1b\\",
    "\x1b]8;;\x07",
    "https://",
    "www.",
];

const SPACED: &[u8] = &[
    0x00, 0x03, 0x04, 0x05, 0x08, 0x0f, 0x11, 0x12, 0x13, 0x15, 0x16, 0x17, 0x1a, 0x1b, 0x1c, 0x7f,
];

const MODS: [Mods; 8] = [
    Mods::SHIFT,
    Mods::ALT,
    Mods::CTRL,
    Mods::SUPER,
    Mods::HYPER,
    Mods::META,
    Mods::CAPS_LOCK,
    Mods::NUM_LOCK,
];

const KEYS: &[Key] = &[
    Key::Escape,
    Key::Enter,
    Key::Tab,
    Key::Backspace,
    Key::Insert,
    Key::Delete,
    Key::Left,
    Key::Up,
    Key::PageDown,
    Key::Home,
    Key::End,
    Key::CapsLock,
    Key::ScrollLock,
    Key::Menu,
    Key::Keypad(KeypadKey::Zero),
    Key::Keypad(KeypadKey::Enter),
    Key::Keypad(KeypadKey::Equal),
    Key::Keypad(KeypadKey::Begin),
    Key::Keypad(KeypadKey::End),
    Key::Media(MediaKey::Play),
    Key::Modifier(ModifierKey::LeftShift),
];

const BUTTONS: [Option<MouseButton>; 6] = [
    None,
    Some(MouseButton::Left),
    Some(MouseButton::Right),
    Some(MouseButton::WheelUp),
    Some(MouseButton::WheelRight),
    Some(MouseButton::Forward),
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn mods(bits: u64) -> Mods {
    MODS.iter()
        .enumerate()
        .filter(|(i, _)| bits & (1 << i) != 0)
        .fold(Mods::default(), |mods, (_, &m)| mods | m)
}

fn key(pick: u64) -> KeyEvent {
    let c = |shift: u64| char::from_u32((pick >> shift) as u32 % 0x300).unwrap_or('x');
    let key = match pick % 4 {
        0 => KEYS[(pick >> 8) as usize % KEYS.len()],
        1 => Key::F((pick >> 8) as u8 % 40),
        _ => Key::Char(c(8)),
    };
    let actions = [KeyAction::Press, KeyAction::Repeat, KeyAction::Release];
    KeyEvent {
        key,
        action: actions[(pick >> 20) as usize % 3],
        mods: mods(pick >> 24),
        consumed: mods(pick >> 32),
        text: [c(40), c(48)][..(pick >> 56) as usize % 3].iter().collect(),
        base: (pick & (1 << 61) != 0).then(|| c(52)),
    }
}

fn mouse(pick: u64) -> MouseEvent {
    let actions = [
        MouseAction::Press,
        MouseAction::Release,
        MouseAction::Motion,
    ];
    MouseEvent {
        action: actions[pick as usize % 3],
        button: BUTTONS[(pick >> 8) as usize % BUTTONS.len()],
        row: (pick >> 16) as u16 % 300,
        col: (pick >> 32) as u16 % 300,
        mods: mods(pick >> 48),
    }
}

fn check_input(term: &mut Terminal, pick: u64, text: &str) {
    // A key is valid UTF-8, since it holds only characters it was given.
    let mut out = Vec::new();
    term.encode_key(&key(pick), &mut out);
    assert!(std::str::from_utf8(&out).is_ok(), "{out:?}");
    // A mouse report is nothing, a default report of 6 bytes, or an SGR
    // report in ASCII.
    out.clear();
    term.encode_mouse(&mouse(pick.rotate_left(17)), &mut out);
    let sgr = out.starts_with(b"\x1b[<")
        && out.is_ascii()
        && (out.ends_with(b"M") || out.ends_with(b"m"));
    assert!(out.is_empty() || sgr || (out.starts_with(b"\x1b[M") && out.len() == 6));
    // A paste holds no ESC and no control that the TTY acts on, between
    // the markers when they are there.
    out.clear();
    term.encode_paste(text, &mut out);
    let inner = out
        .strip_prefix(b"\x1b[200~")
        .and_then(|rest| rest.strip_suffix(b"\x1b[201~"))
        .unwrap_or(&out);
    let allowed = |b: &u8| !SPACED.contains(b);
    assert!(inner.iter().all(allowed), "{out:?}");
}

fn check(term: &mut Terminal, snap: &mut Snapshot) {
    term.snapshot(snap);
    let scrolled = term.view_offset() > 0;
    let cols = usize::from(term.cols());
    let rows = usize::from(term.rows()) + usize::from(scrolled);
    assert_eq!(snap.rows().len(), rows);
    assert!((0.0..1.0).contains(&snap.fraction()));
    assert!(scrolled || snap.fraction() == 0.0);
    let cursor = snap.cursor();
    assert!(usize::from(cursor.row) < rows && usize::from(cursor.col) < cols);
    for row in snap.rows() {
        let cells = row.cells();
        assert_eq!(cells.len(), cols);
        if let Some(range) = row.selected() {
            assert!(range.start < range.end && usize::from(range.end) <= cols);
        }
        for mark in row.found() {
            assert!(mark.cols.start < mark.cols.end && usize::from(mark.cols.end) <= cols);
        }
        for range in row.hovered() {
            assert!(range.start < range.end && usize::from(range.end) <= cols);
        }
        for (i, cell) in cells.iter().enumerate() {
            match cell.width() {
                CellWidth::Wide => {
                    assert_eq!(
                        cells.get(i + 1).map(|c| c.width()),
                        Some(CellWidth::WideTail)
                    );
                }
                CellWidth::WideTail => {
                    assert!(i > 0 && cells[i - 1].width() == CellWidth::Wide);
                }
                _ => {}
            }
            assert!(row.rest(i).chars().count() < 32);
            assert_eq!(cell.joined(), !row.rest(i).is_empty());
        }
    }
}

// Exercises the dispatch and the state with random input: nothing panics,
// and every snapshot keeps its invariants: whole rows, wide cells followed by
// their tails, the cursor on the screen and clusters under their cap.
// Simulates hostile or broken output on screens of several sizes, from the
// smallest one rappel allows.
#[test]
fn random_input_keeps_the_invariants() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut snap = Snapshot::default();
    for (cols, rows) in [(0, 0), (2, 1), (3, 2), (7, 5), (80, 24)] {
        let mut term = Terminal::new(cols, rows);
        for _ in 0..300 {
            // Build a chunk from known fragments and random bytes, and feed
            // it in two parts so that sequences break across reads.
            let mut chunk = Vec::new();
            for _ in 0..64 {
                let pick = rng.next();
                if pick.is_multiple_of(5) {
                    chunk.push((pick >> 8) as u8);
                } else {
                    let fragment = FRAGMENTS[(pick >> 8) as usize % FRAGMENTS.len()];
                    chunk.extend_from_slice(fragment.as_bytes());
                }
            }
            let split = rng.next() as usize % chunk.len();
            term.advance(&chunk[..split]);
            term.advance(&chunk[split..]);
            check(&mut term, &mut snap);
        }
    }
}

// Exercises the largest parameters that the parser passes: counts and
// positions are clamped to the screen and nothing overflows.
// Simulates a program that sends 65535 as every parameter.
#[test]
fn huge_parameters_are_clamped() {
    let mut snap = Snapshot::default();
    for sequence in [
        "@", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "P", "S", "T", "X",
        "Z", "`", "a", "b", "d", "e", "f", "g", "r", " q", "c", "n", "x", "$p", "u",
    ] {
        let mut term = Terminal::new(5, 3);
        // Print a character so that REP has one to repeat, then send the
        // sequence with the largest parameters at the middle of the screen.
        term.advance(b"x\x1b[2;3H");
        term.advance(format!("\x1b[65535;65535{sequence}").as_bytes());
        term.advance(format!("\x1b[65535{sequence}").as_bytes());
        check(&mut term, &mut snap);
    }
    for (prefix, last) in [
        ('>', 'u'),
        ('<', 'u'),
        ('=', 'u'),
        ('?', 'u'),
        ('>', 'm'),
        ('>', 'n'),
        ('?', 'm'),
    ] {
        // Send the sequences with a prefix the same way, then encode a key
        // under the flags and modes they left.
        let mut term = Terminal::new(5, 3);
        term.advance(format!("\x1b[{prefix}65535;65535{last}").as_bytes());
        term.advance(format!("\x1b[{prefix}65535{last}").as_bytes());
        check_input(&mut term, 0x1234_5678_9abc_def0, "x");
        check(&mut term, &mut snap);
    }
}

// Exercises resizes, the view, the selection, the focus, the colors, the jumps
// between prompts, the search, the links, the output of the last command, the
// texts of quick pick, copy mode and the encoding of keys, mouse events and
// pastes between reads of random input: nothing panics, every snapshot keeps
// its invariants, the snapshot kept across the calls matches one taken from
// scratch, replies are ASCII, titles hold no controls, working directories are
// absolute and hold no NUL, keys are UTF-8, mouse reports have one of their
// forms, and pastes hold no ESC nor a control that the TTY acts on.
// Simulates a window resized, scrolled back by rows and by fractions of a row,
// selected in, focused, switched between dark and light, searched, hovered
// with Ctrl held, typed in, clicked, pasted into and gone through in copy mode
// while hostile output arrives, under a scrollback limit small enough to drop
// rows all the time.
#[test]
fn random_calls_keep_the_invariants() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut kept = Snapshot::default();
    let mut term = Terminal::new(10, 4);
    term.set_scrollback_limit(4096);
    term.set_resume_reports(true);
    for _ in 0..2000 {
        // Feed a short chunk of fragments and random bytes.
        let mut chunk = Vec::new();
        for _ in 0..8 {
            let pick = rng.next();
            if pick.is_multiple_of(5) {
                chunk.push((pick >> 8) as u8);
            } else {
                let fragment = FRAGMENTS[(pick >> 8) as usize % FRAGMENTS.len()];
                chunk.extend_from_slice(fragment.as_bytes());
            }
        }
        term.advance(&chunk);
        // Encode a key, a mouse event and the chunk as a paste, under the
        // modes the input left.
        check_input(&mut term, rng.next(), &String::from_utf8_lossy(&chunk));
        // Resize, move the view or select now and then.
        let pick = rng.next();
        let (a, b) = ((pick >> 8) as u16, (pick >> 24) as u16);
        let kind = [
            SelectionKind::Cells,
            SelectionKind::Words,
            SelectionKind::Lines,
        ];
        match pick % 16 {
            0 => term.resize(a % 24, b % 8),
            1 => term.scroll_view_up(usize::from(a % 6)),
            2 => term.scroll_view_down(usize::from(a % 6)),
            3 => term.select(a % 9, b % 26, kind[usize::from(a % 3)]),
            4 => term.extend_selection(a % 9, b % 26),
            5 => _ = term.selection_text(),
            6 => term.set_focus(a % 2 == 0),
            7 => term.set_colors(Colors {
                foreground: [a as u8, b as u8, 0],
                background: [b as u8, a as u8, 0],
                palette: [[a as u8, 0, b as u8]; 16],
                scheme: [ColorScheme::Dark, ColorScheme::Light][usize::from(b % 2)],
            }),
            8 => term.scroll_view_to_previous_prompt(),
            9 => term.scroll_view_to_next_prompt(),
            10 => term.scroll_view_by((f64::from(a % 512) - 256.0) / 64.0),
            11 => {
                let options = SearchOptions {
                    match_case: b % 2 == 0,
                    whole_words: b % 3 == 0,
                    regex: b % 5 != 0,
                };
                let text = SEARCHES[usize::from(a) % SEARCHES.len()];
                if let Some(query) = Query::new(text, options) {
                    _ = term.search(query);
                }
            }
            12 if a % 2 == 0 => _ = term.search_older(),
            12 => _ = term.search_newer(),
            13 => _ = term.hover_link(Some((a % 9, b % 26))),
            14 if a % 2 == 0 => _ = term.hover_link(None),
            14 => _ = term.link_at(a % 9, b % 26),
            _ => {}
        }
        // Read the output of the last command or the texts of quick pick,
        // or go through copy mode, now and then.
        match (pick >> 40) % 8 {
            0 => _ = term.last_output(),
            1 => _ = term.pick_texts(),
            2 => term.start_copy_mode(),
            3 => term.move_copy_cursor(MOVES[usize::from(a) % MOVES.len()]),
            4 => term.toggle_copy_selection(kind[usize::from(b % 3)]),
            5 => _ = term.select_command_output(),
            6 => term.end_copy_mode(),
            _ => {}
        }
        // Run a batch of the search, if one runs.
        _ = term.continue_search();
        // Take the replies and the events, and check them.
        let mut replies = Vec::new();
        term.take_replies(&mut replies);
        assert!(replies.is_ascii());
        let mut events = Vec::new();
        term.take_events(&mut events);
        for event in events {
            match event {
                Event::Title(title) => assert!(!title.chars().any(char::is_control)),
                Event::WorkingDirectory { path, .. } => {
                    assert!(
                        path.is_absolute() && !path.as_os_str().as_encoded_bytes().contains(&0)
                    );
                }
                Event::Notify { title, body } => {
                    assert!(!title.chars().chain(body.chars()).any(char::is_control));
                }
                Event::Progress(progress) => {
                    assert!(
                        progress
                            .and_then(Progress::value)
                            .is_none_or(|value| value <= 100)
                    );
                }
                Event::Status(Some(status)) => {
                    let texts = status.title.iter().chain(&status.message);
                    assert!(!texts.flat_map(|text| text.chars()).any(char::is_control));
                    assert!(status.progress.is_none_or(|value| value <= 100));
                }
                Event::Status(None) => {}
                Event::Program(program) => {
                    assert!(program.is_none_or(|app| !app.is_empty() && app.len() <= 32));
                }
                Event::Resume(body) => assert_ne!(body, b"?"),
                Event::Copy { .. } | Event::Bell => {}
            }
        }
        // Check the kept snapshot, and compare it with a fresh one.
        check(&mut term, &mut kept);
        let mut fresh = Snapshot::default();
        term.snapshot(&mut fresh);
        assert_eq!(kept.cursor(), fresh.cursor());
        assert_eq!(kept.fraction(), fresh.fraction());
        for (row, other) in kept.rows().iter().zip(fresh.rows()) {
            assert_eq!(row.id(), other.id());
            assert_eq!(row.cells(), other.cells());
            assert_eq!(row.selected(), other.selected());
            assert_eq!(row.found(), other.found());
            assert_eq!(row.hovered(), other.hovered());
        }
    }
}
