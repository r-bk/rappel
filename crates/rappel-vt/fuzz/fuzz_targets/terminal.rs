#![no_main]

use libfuzzer_sys::fuzz_target;
use rappel_vt::{
    Cell, CellWidth, ColorScheme, Colors, Event, Key, KeyAction, KeyEvent, KeypadKey, MediaKey,
    ModifierKey, Mods, MouseAction, MouseButton, MouseEvent, ProgramState, ProgramStatus, Progress,
    Query, SearchOptions, SelectionKind, Snapshot, Terminal,
};

const SPACED: &[u8] = &[
    0x00, 0x03, 0x04, 0x05, 0x08, 0x0f, 0x11, 0x12, 0x13, 0x15, 0x16, 0x17, 0x1a, 0x1b, 0x1c, 0x7f,
];

const SEARCHES: &[&str] = &[
    "", "a", "x+", "(", "\\b", "$", ".", "e.*", "1;", "\u{301}", "\u{65e5}", "[^ ]*",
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
    Key::Right,
    Key::Up,
    Key::Down,
    Key::PageUp,
    Key::PageDown,
    Key::Home,
    Key::End,
    Key::CapsLock,
    Key::ScrollLock,
    Key::NumLock,
    Key::PrintScreen,
    Key::Pause,
    Key::Menu,
    Key::Keypad(KeypadKey::Zero),
    Key::Keypad(KeypadKey::Nine),
    Key::Keypad(KeypadKey::Decimal),
    Key::Keypad(KeypadKey::Enter),
    Key::Keypad(KeypadKey::Equal),
    Key::Keypad(KeypadKey::Separator),
    Key::Keypad(KeypadKey::Left),
    Key::Keypad(KeypadKey::Begin),
    Key::Keypad(KeypadKey::Delete),
    Key::Media(MediaKey::Play),
    Key::Media(MediaKey::MuteVolume),
    Key::Modifier(ModifierKey::LeftShift),
    Key::Modifier(ModifierKey::IsoLevel5Shift),
];

const BUTTONS: [Option<MouseButton>; 10] = [
    None,
    Some(MouseButton::Left),
    Some(MouseButton::Middle),
    Some(MouseButton::Right),
    Some(MouseButton::WheelUp),
    Some(MouseButton::WheelDown),
    Some(MouseButton::WheelLeft),
    Some(MouseButton::WheelRight),
    Some(MouseButton::Back),
    Some(MouseButton::Forward),
];

fn check(term: &Terminal, kept: &Snapshot, fresh: &Snapshot) {
    let scrolled = term.view_offset() > 0;
    let cols = usize::from(term.cols());
    let rows = usize::from(term.rows()) + usize::from(scrolled);
    assert_eq!(kept.cursor(), fresh.cursor());
    assert_eq!(kept.reverse_video(), fresh.reverse_video());
    assert_eq!(kept.fraction(), fresh.fraction());
    assert!((0.0..1.0).contains(&kept.fraction()));
    assert!(scrolled || kept.fraction() == 0.0);
    assert_eq!(kept.rows().len(), rows);
    assert_eq!(fresh.rows().len(), rows);
    let cursor = kept.cursor();
    assert!(usize::from(cursor.row) < rows && usize::from(cursor.col) < cols);
    assert_eq!(kept.images().len(), fresh.images().len());
    assert!(kept.images().windows(2).all(|pair| pair[0].z <= pair[1].z));
    for (image, other) in kept.images().iter().zip(fresh.images()) {
        assert_eq!(image.pixels.id(), other.pixels.id());
        assert_eq!(image.source, other.source);
        assert_eq!(image.cells, other.cells);
        assert_eq!(image.z, other.z);
        let (source, cells) = (image.source, image.cells);
        assert!(cells.width > 0.0 && cells.height > 0.0);
        assert!(source.width > 0.0 && source.height > 0.0);
        assert!(source.x >= 0.0 && source.y >= 0.0);
        assert!(source.x + source.width <= image.pixels.width() as f32 + 0.01);
        assert!(source.y + source.height <= image.pixels.height() as f32 + 0.01);
    }
    for (row, other) in kept.rows().iter().zip(fresh.rows()) {
        assert_eq!(row.id(), other.id());
        assert_eq!(row.wrapped(), other.wrapped());
        assert_eq!(row.cells(), other.cells());
        assert_eq!(row.selected(), other.selected());
        assert_eq!(row.found(), other.found());
        assert_eq!(row.hovered(), other.hovered());
        assert_eq!(row.order(), other.order());
        let cells = row.cells();
        assert_eq!(cells.len(), cols);
        check_order(row.order(), cells);
        for col in 0..cols {
            assert_eq!(row.right_to_left(col), other.right_to_left(col));
            assert_eq!(row.joins(col), other.joins(col));
        }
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
            assert_eq!(row.rest(i), other.rest(i));
            assert_eq!(cell.joined(), !row.rest(i).is_empty());
        }
    }
}

fn decode_images(term: &mut Terminal) {
    let mut pending = Vec::new();
    term.take_pending_images(&mut pending);
    for image in pending {
        term.put_decoded_image(image.decode());
    }
}

fn check_split(cols: u16, rows: u16, cell: (u16, u16), input: &[u8], cut: usize) {
    let mut whole = Terminal::new(cols, rows);
    let mut split = Terminal::new(cols, rows);
    whole.set_cell_size(cell.0, cell.1);
    split.set_cell_size(cell.0, cell.1);
    whole.advance(input);
    let (first, second) = input.split_at(cut);
    split.advance(first);
    split.advance(second);
    let (mut kept, mut fresh) = (Snapshot::default(), Snapshot::default());
    whole.snapshot(&mut kept);
    split.snapshot(&mut fresh);
    assert_eq!(kept.cursor(), fresh.cursor());
    assert_eq!(kept.rows().len(), fresh.rows().len());
    for (row, other) in kept.rows().iter().zip(fresh.rows()) {
        assert_eq!(row.id(), other.id());
        assert_eq!(row.wrapped(), other.wrapped());
        assert_eq!(row.cells(), other.cells());
        for col in 0..row.cells().len() {
            assert_eq!(row.rest(col), other.rest(col));
        }
    }
    let (mut replies, mut other) = (Vec::new(), Vec::new());
    whole.take_replies(&mut replies);
    split.take_replies(&mut other);
    assert_eq!(replies, other);
    let (mut events, mut other) = (Vec::new(), Vec::new());
    whole.take_events(&mut events);
    split.take_events(&mut other);
    assert_eq!(events, other);
}

fn check_order(order: &[u16], cells: &[Cell]) {
    if order.is_empty() {
        return;
    }
    assert_eq!(order.len(), cells.len());
    let mut seen = vec![false; cells.len()];
    for (at, &col) in order.iter().enumerate() {
        let col = usize::from(col);
        assert!(col < cells.len() && !seen[col]);
        seen[col] = true;
        if cells[col].width() == CellWidth::Wide {
            assert_eq!(
                order.get(at + 1).map(|&next| usize::from(next)),
                Some(col + 1)
            );
        }
    }
}

fn check_status(status: &ProgramStatus) {
    let running = matches!(status.state, ProgramState::Working | ProgramState::Blocked);
    assert!(status.kind.is_none() || status.state == ProgramState::Blocked);
    assert!(status.progress.is_none_or(|share| running && share <= 100));
    assert!(status.app.as_deref().is_none_or(is_app));
    assert!(status.title.as_ref().is_none_or(|title| title.len() <= 192));
    assert!(
        status
            .message
            .as_ref()
            .is_none_or(|message| message.len() <= 2048)
    );
    for text in [&status.title, &status.message].into_iter().flatten() {
        assert!(!text.chars().any(char::is_control));
    }
}

fn is_app(app: &str) -> bool {
    (1..=32).contains(&app.len())
        && app
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.+-".contains(&byte))
}

fn check_output(term: &mut Terminal) {
    let mut replies = Vec::new();
    term.take_replies(&mut replies);
    assert!(replies.is_ascii());
    let mut events = Vec::new();
    term.take_events(&mut events);
    for event in events {
        match event {
            Event::Title(title) => assert!(!title.chars().any(char::is_control)),
            Event::WorkingDirectory { path, .. } => {
                assert!(path.is_absolute() && !path.as_os_str().as_encoded_bytes().contains(&0));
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
            Event::Status(status) => {
                if let Some(status) = status {
                    check_status(&status);
                }
            }
            Event::Program(program) => assert!(program.as_deref().is_none_or(is_app)),
            Event::Resume(body) => assert_ne!(body, b"?"),
            Event::Copy { .. } | Event::Bell => {}
        }
    }
}

fn mods(bits: u8) -> Mods {
    MODS.iter()
        .enumerate()
        .filter(|(i, _)| bits & (1 << i) != 0)
        .fold(Mods::default(), |mods, (_, &m)| mods | m)
}

fn key(chunk: &[u8]) -> KeyEvent {
    let arg = |i: usize| chunk.get(i).copied().unwrap_or(0);
    let c = |i: usize| char::from_u32(u32::from(arg(i)) | u32::from(arg(i + 1) % 4) << 8);
    let key = match arg(1) % 4 {
        0 => KEYS[usize::from(arg(2)) % KEYS.len()],
        1 => Key::F(arg(2)),
        _ => Key::Char(c(2).unwrap_or('x')),
    };
    let actions = [KeyAction::Press, KeyAction::Repeat, KeyAction::Release];
    KeyEvent {
        key,
        action: actions[usize::from(arg(4) % 3)],
        mods: mods(arg(5)),
        consumed: mods(arg(6)),
        text: String::from_utf8_lossy(chunk.get(10..14).unwrap_or_default()).into_owned(),
        base: c(8).filter(|_| arg(9) & 2 != 0),
    }
}

fn mouse(chunk: &[u8]) -> MouseEvent {
    let arg = |i: usize| chunk.get(i).copied().unwrap_or(0);
    let actions = [
        MouseAction::Press,
        MouseAction::Release,
        MouseAction::Motion,
    ];
    MouseEvent {
        action: actions[usize::from(arg(1) % 3)],
        button: BUTTONS[usize::from(arg(2)) % BUTTONS.len()],
        row: u16::from_le_bytes([arg(3), arg(4)]),
        col: u16::from_le_bytes([arg(5), arg(6)]),
        mods: mods(arg(7)),
    }
}

fn call(term: &mut Terminal, chunk: &[u8]) {
    let arg = |i: usize| chunk.get(i).copied().unwrap_or(0);
    let kinds = [
        SelectionKind::Cells,
        SelectionKind::Words,
        SelectionKind::Lines,
    ];
    let kind = kinds[usize::from(arg(3) % 3)];
    match arg(0) % 21 {
        0 => term.resize(u16::from(arg(1) % 128), u16::from(arg(2) % 64)),
        1 => term.scroll_view_up(usize::from(arg(1))),
        2 => term.scroll_view_down(usize::from(arg(1))),
        3 => term.select(u16::from(arg(1)), u16::from(arg(2)), kind),
        4 => term.extend_selection(u16::from(arg(1)), u16::from(arg(2))),
        5 => _ = term.selection_text(),
        6 => term.set_focus(arg(1) % 2 == 0),
        7 => term.set_colors(Colors {
            foreground: [arg(1), arg(2), arg(3)],
            background: [arg(3), arg(2), arg(1)],
            palette: [[arg(2), arg(3), arg(1)]; 16],
            scheme: if arg(1) % 2 == 0 {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            },
        }),
        8 => term.scroll_view_to_previous_prompt(),
        9 => term.scroll_view_to_next_prompt(),
        10 => _ = term.synchronized_output(),
        11 => {
            let mut out = Vec::new();
            term.encode_key(&key(chunk), &mut out);
            assert!(std::str::from_utf8(&out).is_ok());
        }
        12 => {
            let mut out = Vec::new();
            term.encode_mouse(&mouse(chunk), &mut out);
            let sgr = out.starts_with(b"\x1b[<")
                && out.is_ascii()
                && (out.ends_with(b"M") || out.ends_with(b"m"));
            assert!(out.is_empty() || sgr || (out.starts_with(b"\x1b[M") && out.len() == 6));
        }
        13 => {
            let mut out = Vec::new();
            term.encode_paste(&String::from_utf8_lossy(chunk), &mut out);
            let inner = out
                .strip_prefix(b"\x1b[200~")
                .and_then(|rest| rest.strip_suffix(b"\x1b[201~"))
                .unwrap_or(&out);
            let allowed = |b: &u8| !SPACED.contains(b);
            assert!(inner.iter().all(allowed));
        }
        14 => _ = term.mouse_tracking(),
        15 => term.scroll_view_by(f64::from(i16::from_le_bytes([arg(1), arg(2)])) / 64.0),
        16 => {
            let options = SearchOptions {
                match_case: arg(2) & 1 != 0,
                whole_words: arg(2) & 2 != 0,
                regex: arg(2) & 4 != 0,
            };
            let text = SEARCHES[usize::from(arg(1)) % SEARCHES.len()];
            if let Some(query) = Query::new(text, options) {
                _ = term.search(query);
            }
        }
        17 if arg(1) % 2 == 0 => _ = term.search_older(),
        17 => _ = term.search_newer(),
        18 => _ = term.continue_search(),
        19 => _ = term.hover_link(Some((u16::from(arg(1)), u16::from(arg(2))))),
        20 if arg(3) % 2 == 0 => _ = term.hover_link(None),
        20 => _ = term.link_at(u16::from(arg(1)), u16::from(arg(2))),
        _ => {}
    }
}

// Exercises the dispatch, the state, resizes, the view, the selection, the
// replies, the events and the encoding of keys, mouse events and pastes with
// any bytes: nothing panics, the snapshot kept across reads matches one
// taken from scratch, row orders and joins too, every snapshot keeps its
// invariants: whole rows, one more row and a fraction below one row while
// the view is scrolled back and no fraction at the bottom, wide cells
// followed by their tails, an order that shows each cell once and a wide
// cell before its tail, the cursor on the screen, clusters under their cap,
// selections inside the rows, and images in the order of their z-index,
// each with a part of its pixels that is not empty,
// replies are ASCII, titles hold no controls, working directories are
// absolute and hold no NUL, keys are UTF-8, mouse reports have one of their
// forms, and pastes hold no ESC nor a control that the TTY acts on. The
// input read in two pieces shows the same screen, and gives the same
// replies and events, as the input read whole.
// Simulates a program that writes anything, read from the PTY in chunks of 1
// to 256 bytes, one length per input, on screens from the smallest rappel
// allows up to 127 by 63 cells of 1 by 1 to 16 by 32 pixels, under a
// scrollback limit of up to 255 KiB,
// while the user resizes the window, scrolls back by rows and by fractions
// of a row, jumps between prompts, selects, moves the focus, switches
// between dark and light, types, uses the mouse and pastes. The same
// program writes again on a terminal of its own, read once whole and once
// cut anywhere in two.
fuzz_target!(|data: &[u8]| {
    // The first four bytes pick the screen size, the length of a read and
    // the scrollback limit.
    let [cols, rows, read, limit, input @ ..] = data else {
        return;
    };
    let (cols, rows) = (u16::from(cols % 128), u16::from(rows % 64));
    // The length of a read and the scrollback limit pick where to cut the
    // input in two, and the size of a cell.
    let cut = usize::from(u16::from_le_bytes([*read, *limit])) % (input.len() + 1);
    let cell = (u16::from(*read % 16) + 1, u16::from(*limit % 32) + 1);
    check_split(cols, rows, cell, input, cut);
    let mut term = Terminal::new(cols, rows);
    term.set_cell_size(cell.0, cell.1);
    term.set_scrollback_limit(usize::from(*limit) << 10);
    term.set_resume_reports(true);
    let mut kept = Snapshot::default();
    for chunk in input.chunks(usize::from(*read) + 1) {
        // Feed one read, decode the images it completed as the IO thread
        // would, take its replies and events, make the call its first
        // bytes pick, update the kept snapshot as the renderer would, and
        // take a second one from scratch to compare with it.
        term.advance(chunk);
        decode_images(&mut term);
        check_output(&mut term);
        call(&mut term, chunk);
        check_output(&mut term);
        term.snapshot(&mut kept);
        kept.reorder();
        let mut fresh = Snapshot::default();
        term.snapshot(&mut fresh);
        fresh.reorder();
        check(&term, &kept, &fresh);
    }
});
