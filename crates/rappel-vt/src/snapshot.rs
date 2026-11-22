use crate::{
    cell::{Cell, CellWidth},
    cluster::Clusters,
    grid::Row,
    search::Found,
};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Bar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorBlink {
    #[default]
    Default,
    On,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SnapshotCursor {
    pub row: u16,
    pub col: u16,
    pub visible: bool,
    pub shape: CursorShape,
    pub blink: CursorBlink,
    pub line: u64,
    pub shown: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SnapshotRow {
    id: u64,
    damaged: bool,
    wrapped: bool,
    cells: Vec<Cell>,
    joined: String,
    spans: Vec<Range<usize>>,
    selected: Option<Range<u16>>,
    found: Vec<Found>,
    hovered: Vec<Range<u16>>,
}

pub(crate) struct Marks<'a> {
    pub(crate) selected: Option<Range<u16>>,
    pub(crate) found: &'a [Found],
    pub(crate) hovered: &'a [Range<u16>],
}

impl SnapshotRow {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn damaged(&self) -> bool {
        self.damaged
    }

    pub fn wrapped(&self) -> bool {
        self.wrapped
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub fn rest(&self, col: usize) -> &str {
        let span = self
            .cells
            .get(col)
            .and_then(|cell| usize::try_from(cell.cluster()).ok()?.checked_sub(1))
            .and_then(|index| self.spans.get(index));
        span.and_then(|span| self.joined.get(span.clone()))
            .unwrap_or("")
    }

    pub fn push_text(&self, col: usize, out: &mut String) {
        let Some(cell) = self.cells.get(col) else {
            return;
        };
        if matches!(cell.width(), CellWidth::Narrow | CellWidth::Wide) {
            out.push(cell.base());
            out.push_str(self.rest(col));
        }
    }

    fn take_cells(&mut self) -> SnapshotRow {
        SnapshotRow {
            cells: std::mem::take(&mut self.cells),
            joined: std::mem::take(&mut self.joined),
            spans: std::mem::take(&mut self.spans),
            found: std::mem::take(&mut self.found),
            hovered: std::mem::take(&mut self.hovered),
            ..SnapshotRow::default()
        }
    }

    fn copy(&mut self, row: &Row, clusters: &Clusters, cols: usize) {
        self.cells.clone_from(&row.cells);
        self.cells.resize(cols, Cell::default());
        self.joined.clear();
        self.spans.clear();
        for cell in self.cells.iter_mut().filter(|cell| cell.joined()) {
            let start = self.joined.len();
            self.joined.push_str(clusters.rest(cell));
            self.spans.push(start..self.joined.len());
            cell.set_cluster(u32::try_from(self.spans.len()).unwrap_or(0));
        }
    }

    pub fn selected(&self) -> Option<Range<u16>> {
        self.selected.clone()
    }

    pub fn found(&self) -> &[Found] {
        &self.found
    }

    pub fn hovered(&self) -> &[Range<u16>] {
        &self.hovered
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    rows: Vec<SnapshotRow>,
    next: Vec<SnapshotRow>,
    spare: Vec<SnapshotRow>,
    cursor: SnapshotCursor,
    reverse_video: bool,
    fraction: f32,
}

impl Snapshot {
    pub fn rows(&self) -> &[SnapshotRow] {
        &self.rows
    }

    pub fn cursor(&self) -> SnapshotCursor {
        self.cursor
    }

    pub fn reverse_video(&self) -> bool {
        self.reverse_video
    }

    pub fn fraction(&self) -> f32 {
        self.fraction
    }

    pub(crate) fn update<'a, 'b>(
        &mut self,
        grid: impl Iterator<Item = (&'a mut Row, Marks<'b>)>,
        clusters: &Clusters,
        cols: usize,
        cursor: SnapshotCursor,
        reverse_video: bool,
        fraction: f32,
    ) {
        let mut old = std::mem::replace(&mut self.rows, std::mem::take(&mut self.next));
        old.sort_unstable_by_key(|row| row.id);
        self.rows.reserve(grid.size_hint().0);
        for (row, marks) in grid {
            let at = old.binary_search_by_key(&row.id, |old| old.id).ok();
            let damaged = row.damaged
                || at.is_none_or(|i| {
                    old[i].selected != marks.selected
                        || old[i].found != marks.found
                        || old[i].hovered != marks.hovered
                });
            let mut kept = match at {
                Some(i) => old[i].take_cells(),
                None => self.spare.pop().unwrap_or_default(),
            };
            if damaged {
                kept.copy(row, clusters, cols);
            }
            kept.found.clear();
            kept.found.extend_from_slice(marks.found);
            kept.hovered.clear();
            kept.hovered.extend_from_slice(marks.hovered);
            row.damaged = false;
            self.rows.push(SnapshotRow {
                id: row.id,
                damaged,
                wrapped: row.wrapped,
                selected: marks.selected,
                ..kept
            });
        }
        let left = old.drain(..).filter(|row| row.cells.capacity() > 0);
        self.spare.extend(left);
        self.spare.truncate(self.rows.len());
        self.next = old;
        self.cursor = cursor;
        self.reverse_video = reverse_video;
        self.fraction = fraction;
    }
}

#[cfg(test)]
mod tests {
    use super::{Snapshot, SnapshotRow};
    use crate::{cell::Cell, terminal::Terminal};

    fn memory(rows: &[SnapshotRow]) -> Vec<*const Cell> {
        let mut cells: Vec<*const Cell> = rows.iter().map(|row| row.cells.as_ptr()).collect();
        cells.sort();
        cells
    }

    // Exercises the memory of rows that leave the snapshot: the snapshot
    // keeps it aside, and rows that come in at a later snapshot take it
    // over and hold only their own cells, without the clusters of the rows
    // that left.
    // Simulates a screen of accented letters that output scrolls off, twice.
    #[test]
    fn rows_that_come_in_take_over_the_rows_that_left() {
        let mut term = Terminal::new(4, 2);
        let mut snap = Snapshot::default();
        // Take a snapshot of two rows that hold a cluster each.
        term.advance("e\u{301}\r\ne\u{301}".as_bytes());
        term.snapshot(&mut snap);
        assert!(snap.rows.iter().all(|row| row.rest(0) == "\u{301}"));
        let first = memory(&snap.rows);
        // Scroll both rows off: the snapshot keeps their memory aside.
        term.advance(b"\r\n\r\n");
        term.snapshot(&mut snap);
        assert_eq!(memory(&snap.spare), first);
        // Scroll in two rows with text: they take over that memory and show
        // their own text.
        term.advance(b"\r\nab\r\nc");
        term.snapshot(&mut snap);
        assert_eq!(memory(&snap.rows), first);
        let bases: Vec<char> = snap.rows.iter().map(|row| row.cells[0].base()).collect();
        assert_eq!(bases, ['a', 'c']);
        assert!(
            snap.rows
                .iter()
                .all(|row| row.joined.is_empty() && row.spans.is_empty())
        );
    }
}
