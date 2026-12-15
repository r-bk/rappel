use crate::{cell::Cell, cluster::Clusters, grid::Row};
use std::collections::VecDeque;

pub(crate) const DEFAULT_LIMIT: usize = 32 << 20;

pub(crate) struct Scrollback {
    rows: VecDeque<(Row, usize)>,
    bytes: usize,
    limit: usize,
    evicted: u64,
    fresh: usize,
}

impl Scrollback {
    pub(crate) fn new() -> Scrollback {
        Scrollback {
            rows: VecDeque::new(),
            bytes: 0,
            limit: DEFAULT_LIMIT,
            evicted: 0,
            fresh: 0,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn evicted(&self) -> u64 {
        self.evicted
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Row> {
        self.rows.get(index).map(|(row, _)| row)
    }

    pub(crate) fn take_fresh(&mut self) -> usize {
        std::mem::take(&mut self.fresh).min(self.rows.len())
    }

    pub(crate) fn push(&mut self, row: &mut Row, clusters: &Clusters) {
        let mut len = row.cells.len();
        if !row.wrapped {
            len = row.written();
            let blank = Cell::default();
            while len > 0 && row.cells[len - 1] == blank {
                len -= 1;
            }
        }
        let cells = if len == row.cells.capacity() {
            std::mem::take(&mut row.cells)
        } else {
            row.cells[..len].to_vec()
        };
        let row = Row { cells, ..*row };
        let bytes = bytes(&row, clusters);
        self.bytes += bytes;
        self.rows.push_back((row, bytes));
        self.fresh += 1;
        self.trim();
    }

    pub(crate) fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
        self.trim();
    }

    pub(crate) fn take_back(&mut self, count: usize) -> Vec<Row> {
        let start = self.rows.len().saturating_sub(count);
        let mut rows = Vec::with_capacity(self.rows.len() - start);
        for (row, bytes) in self.rows.drain(start..) {
            self.bytes -= bytes;
            rows.push(row);
        }
        rows
    }

    pub(crate) fn clear(&mut self) {
        self.evicted += self.rows.len() as u64;
        self.rows.clear();
        self.bytes = 0;
        self.fresh = 0;
    }

    pub(crate) fn rows_mut(&mut self, start: usize, end: usize) -> impl Iterator<Item = &mut Row> {
        self.rows.range_mut(start..end).map(|(row, _)| row)
    }

    fn trim(&mut self) {
        while self.bytes > self.limit {
            let Some((_, bytes)) = self.rows.pop_front() else {
                break;
            };
            self.bytes -= bytes;
            self.evicted += 1;
        }
    }
}

fn bytes(row: &Row, clusters: &Clusters) -> usize {
    let joined: usize = row
        .cells
        .iter()
        .filter(|cell| cell.joined())
        .map(|cell| clusters.rest(cell).len())
        .sum();
    size_of::<(Row, usize)>() + row.cells.capacity() * size_of::<Cell>() + joined
}

#[cfg(test)]
mod tests {
    use super::{Scrollback, bytes};
    use crate::{
        bidi::Bidi,
        cell::{Cell, CellWidth, Color, Style},
        cluster::Clusters,
        command::RowMarks,
        grid::Row,
    };

    fn row(text: &str, cols: usize, wrapped: bool) -> Row {
        let mut cells: Vec<Cell> = text
            .chars()
            .map(|c| Cell::new(c, Style::default(), CellWidth::Narrow))
            .collect();
        cells.resize(cols, Cell::default());
        Row {
            id: 0,
            cells,
            wrapped,
            marks: RowMarks::default(),
            bidi: Bidi::default(),
            damaged: false,
            changed: 0,
            written: u16::MAX,
        }
    }

    // A row that enters the scrollback loses the blank cells at its end,
    // unless it wraps into the next row, whose text continues its own.
    // Simulates short lines and a long line scrolled off a wide screen.
    #[test]
    fn push_drops_trailing_blanks_of_unwrapped_rows() {
        let mut history = Scrollback::new();
        let clusters = Clusters::new();
        // A short line keeps only its text.
        history.push(&mut row("ab", 10, false), &clusters);
        assert_eq!(history.rows[0].0.cells.len(), 2);
        // A wrapped row keeps every cell, blanks included.
        history.push(&mut row("ab", 10, true), &clusters);
        assert_eq!(history.rows[1].0.cells.len(), 10);
        // A blank with a background color is text a program drew, so it stays.
        let mut colored = row("ab", 10, false);
        let bg = Style {
            bg: Color::Indexed(1),
            ..Style::default()
        };
        colored.cells[4] = Cell::blank(bg);
        history.push(&mut colored, &clusters);
        assert_eq!(history.rows[2].0.cells.len(), 5);
    }

    // The scrollback counts the bytes of its rows and drops the oldest ones
    // past its limit.
    // Simulates a long output under a small cap, then the cap lowered.
    #[test]
    fn the_limit_evicts_the_oldest_rows() {
        let clusters = Clusters::new();
        let one = {
            let mut row = row("abc", 3, false);
            row.cells.shrink_to_fit();
            bytes(&row, &clusters)
        };
        let mut history = Scrollback::new();
        history.set_limit(3 * one);
        // Push five rows: the first two leave and the byte count holds three.
        for c in ["a", "b", "c", "d", "e"] {
            history.push(&mut row(&c.repeat(3), 3, false), &clusters);
        }
        assert_eq!(history.len(), 3);
        assert_eq!(history.bytes, 3 * one);
        assert_eq!(history.rows[0].0.cells[0].base(), 'c');
        // Lower the limit: the oldest rows leave at once.
        history.set_limit(one);
        assert_eq!(history.len(), 1);
        assert_eq!(history.rows[0].0.cells[0].base(), 'e');
        // Clear it: nothing is left to count.
        history.clear();
        assert_eq!((history.len(), history.bytes), (0, 0));
    }

    // The text that cells join to their base counts as bytes of the row,
    // and leaves the count with the row.
    // Simulates a row with an accented letter scrolled off and back.
    #[test]
    fn joined_text_counts_as_bytes() {
        let mut clusters = Clusters::new();
        let mut accented = row("ab", 2, false);
        clusters.join(&mut accented.cells[0], '\u{301}');
        let plain = {
            let mut row = row("ab", 2, false);
            row.cells.shrink_to_fit();
            bytes(&row, &clusters)
        };
        let mut history = Scrollback::new();
        // Push the row: the accent adds its two bytes of UTF-8.
        history.push(&mut accented, &clusters);
        assert_eq!(history.bytes, plain + 2);
        // Take it back: nothing is left to count.
        let rows = history.take_back(1);
        assert_eq!(rows.len(), 1);
        assert_eq!(history.bytes, 0);
    }
}
