use rappel_vt::{CellWidth, ColorScheme, Colors, Event, SelectionKind, Snapshot, Terminal};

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
    "\x1b]10;?\x07",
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

fn check(term: &mut Terminal, snap: &mut Snapshot) {
    term.snapshot(snap);
    let (cols, rows) = (usize::from(term.cols()), usize::from(term.rows()));
    assert_eq!(snap.rows().len(), rows);
    let cursor = snap.cursor();
    assert!(usize::from(cursor.row) < rows && usize::from(cursor.col) < cols);
    for row in snap.rows() {
        let cells = row.cells();
        assert_eq!(cells.len(), cols);
        if let Some(range) = row.selected() {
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
            assert!(cell.rest().chars().count() < 32);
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

// Exercises the largest parameters vte passes: counts and positions are
// clamped to the screen and nothing overflows.
// Simulates a program that sends 65535 as every parameter.
#[test]
fn huge_parameters_are_clamped() {
    let mut snap = Snapshot::default();
    for sequence in [
        "@", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "P", "S", "T", "X",
        "Z", "`", "a", "b", "d", "e", "f", "g", "r", " q", "c", "n", "x", "$p",
    ] {
        let mut term = Terminal::new(5, 3);
        // Print a character so that REP has one to repeat, then send the
        // sequence with the largest parameters at the middle of the screen.
        term.advance(b"x\x1b[2;3H");
        term.advance(format!("\x1b[65535;65535{sequence}").as_bytes());
        term.advance(format!("\x1b[65535{sequence}").as_bytes());
        check(&mut term, &mut snap);
    }
}

// Exercises resizes, the view, the selection, the focus, the colors and the
// jumps between prompts between reads of random input: nothing panics,
// every snapshot keeps its invariants, the snapshot kept across the calls
// matches one taken from scratch, replies are ASCII, titles hold no
// controls, and working directories are absolute and hold no NUL.
// Simulates a window resized, scrolled back, selected in, focused and
// switched between dark and light while hostile output arrives, under a
// scrollback limit small enough to drop rows all the time.
#[test]
fn random_calls_keep_the_invariants() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut kept = Snapshot::default();
    let mut term = Terminal::new(10, 4);
    term.set_scrollback_limit(4096);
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
        // Resize, move the view or select now and then.
        let pick = rng.next();
        let (a, b) = ((pick >> 8) as u16, (pick >> 24) as u16);
        let kind = [
            SelectionKind::Cells,
            SelectionKind::Words,
            SelectionKind::Lines,
        ];
        match pick % 12 {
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
                scheme: [ColorScheme::Dark, ColorScheme::Light][usize::from(b % 2)],
            }),
            8 => term.scroll_view_to_previous_prompt(),
            9 => term.scroll_view_to_next_prompt(),
            _ => {}
        }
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
                Event::Copy { .. } => {}
            }
        }
        // Check the kept snapshot, and compare it with a fresh one.
        check(&mut term, &mut kept);
        let mut fresh = Snapshot::default();
        term.snapshot(&mut fresh);
        assert_eq!(kept.cursor(), fresh.cursor());
        for (row, other) in kept.rows().iter().zip(fresh.rows()) {
            assert_eq!(row.id(), other.id());
            assert_eq!(row.cells(), other.cells());
            assert_eq!(row.selected(), other.selected());
        }
    }
}
