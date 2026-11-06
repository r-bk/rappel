#![no_main]

use libfuzzer_sys::fuzz_target;
use rappel_vt::{CellWidth, ColorScheme, Colors, Event, SelectionKind, Snapshot, Terminal};

fn check(term: &Terminal, kept: &Snapshot, fresh: &Snapshot) {
    let (cols, rows) = (usize::from(term.cols()), usize::from(term.rows()));
    assert_eq!(kept.cursor(), fresh.cursor());
    assert_eq!(kept.reverse_video(), fresh.reverse_video());
    assert_eq!(kept.rows().len(), rows);
    assert_eq!(fresh.rows().len(), rows);
    let cursor = kept.cursor();
    assert!(usize::from(cursor.row) < rows && usize::from(cursor.col) < cols);
    for (row, other) in kept.rows().iter().zip(fresh.rows()) {
        assert_eq!(row.id(), other.id());
        assert_eq!(row.wrapped(), other.wrapped());
        assert_eq!(row.cells(), other.cells());
        assert_eq!(row.selected(), other.selected());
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
            Event::Copy { .. } => {}
        }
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
    match arg(0) % 16 {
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
            scheme: if arg(1) % 2 == 0 {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            },
        }),
        8 => term.scroll_view_to_previous_prompt(),
        9 => term.scroll_view_to_next_prompt(),
        10 => _ = term.synchronized_output(),
        _ => {}
    }
}

// Exercises the dispatch, the state, resizes, the view, the selection, the
// replies and the events with any bytes: nothing panics, the snapshot kept
// across reads matches one taken from scratch, every snapshot keeps its
// invariants: whole rows, wide cells followed by their tails, the cursor
// on the screen, clusters under their cap and selections inside the rows,
// replies are ASCII, titles hold no controls, and working directories are
// absolute and hold no NUL.
// Simulates a program that writes anything, read from the PTY in chunks of
// 1 to 256 bytes, one length per input, on screens from the smallest rappel
// allows up to 127 by 63 cells, under a scrollback limit of up to 255 KiB,
// while the user resizes the window, scrolls back, jumps between prompts,
// selects, moves the focus and switches between dark and light.
fuzz_target!(|data: &[u8]| {
    // The first four bytes pick the screen size, the length of a read and
    // the scrollback limit.
    let [cols, rows, read, limit, input @ ..] = data else {
        return;
    };
    let mut term = Terminal::new(u16::from(cols % 128), u16::from(rows % 64));
    term.set_scrollback_limit(usize::from(*limit) << 10);
    let mut kept = Snapshot::default();
    for chunk in input.chunks(usize::from(*read) + 1) {
        // Feed one read, take its replies and events, make the call its
        // first bytes pick, update the kept snapshot as the renderer would,
        // and take a second one from scratch to compare with it.
        term.advance(chunk);
        check_output(&mut term);
        call(&mut term, chunk);
        check_output(&mut term);
        term.snapshot(&mut kept);
        let mut fresh = Snapshot::default();
        term.snapshot(&mut fresh);
        check(&term, &kept, &fresh);
    }
});
