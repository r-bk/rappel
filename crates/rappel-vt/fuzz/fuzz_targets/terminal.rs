#![no_main]

use libfuzzer_sys::fuzz_target;
use rappel_vt::{CellWidth, Snapshot, Terminal};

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
        let cells = row.cells();
        assert_eq!(cells.len(), cols);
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

// Exercises the dispatch and the state with any bytes: nothing panics, the
// snapshot kept across reads matches one taken from scratch, and every
// snapshot keeps its invariants: whole rows, wide cells followed by their
// tails, the cursor on the screen and clusters under their cap.
// Simulates a program that writes anything, read from the PTY in chunks of
// 1 to 256 bytes, one length per input, on screens from the smallest rappel
// allows up to 127 by 63 cells.
fuzz_target!(|data: &[u8]| {
    // The first three bytes pick the screen size and the length of a read.
    let [cols, rows, read, input @ ..] = data else {
        return;
    };
    let mut term = Terminal::new(u16::from(cols % 128), u16::from(rows % 64));
    let mut kept = Snapshot::default();
    for chunk in input.chunks(usize::from(*read) + 1) {
        // Feed one read, update the kept snapshot as the renderer would,
        // and take a second one from scratch to compare with it.
        term.advance(chunk);
        term.snapshot(&mut kept);
        let mut fresh = Snapshot::default();
        term.snapshot(&mut fresh);
        check(&term, &kept, &fresh);
    }
});
