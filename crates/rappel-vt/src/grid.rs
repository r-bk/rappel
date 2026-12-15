use crate::{
    bidi::Bidi,
    cell::{Cell, CellWidth, Style},
    cluster::{self, Clusters},
    command::RowMarks,
    reflow::Line,
    scrollback::Scrollback,
};

pub(crate) struct Row {
    pub(crate) id: u64,
    pub(crate) cells: Vec<Cell>,
    pub(crate) wrapped: bool,
    pub(crate) marks: RowMarks,
    pub(crate) bidi: Bidi,
    pub(crate) damaged: bool,
    pub(crate) changed: u64,
    pub(crate) written: u16,
}

impl Row {
    pub(crate) fn written(&self) -> usize {
        usize::from(self.written).min(self.cells.len())
    }
}

pub(crate) struct Grid {
    pub(crate) rows: Vec<Row>,
    pub(crate) bidi: Bidi,
    cols: usize,
    blanks: Vec<Cell>,
    next_id: u64,
    changes: u64,
}

impl Grid {
    pub(crate) fn new(cols: usize, rows: usize, first_id: u64) -> Grid {
        let mut grid = Grid {
            rows: Vec::with_capacity(rows),
            bidi: Bidi::default(),
            cols,
            blanks: vec![Cell::default(); cols],
            next_id: first_id,
            changes: 0,
        };
        for _ in 0..rows {
            let row = grid.new_row(Style::default());
            grid.rows.push(row);
        }
        grid
    }

    pub(crate) fn changes(&self) -> u64 {
        self.changes
    }

    fn touch(&mut self) -> u64 {
        self.changes += 1;
        self.changes
    }

    fn touch_rows(&mut self, start: usize, end: usize) {
        for row in start..end.min(self.rows.len()) {
            self.rows[row].changed = self.touch();
        }
    }

    fn new_row(&mut self, style: Style) -> Row {
        self.blank_row(Vec::new(), 0, style)
    }

    fn blank_row(&mut self, mut cells: Vec<Cell>, written: usize, style: Style) -> Row {
        let plain = style == Style::default();
        if plain && cells.len() == self.cols {
            debug_assert!(cells[written..].iter().all(|cell| *cell == Cell::default()));
            cells[..written].copy_from_slice(&self.blanks[..written]);
        } else {
            cells.clear();
            cells.resize(self.cols, Cell::blank(style));
        }
        let mut row = self.make_row(Line {
            cells,
            wrapped: false,
            marks: RowMarks::default(),
            bidi: self.bidi,
        });
        if plain {
            row.written = 0;
        }
        row
    }

    pub(crate) fn make_row(&mut self, line: Line) -> Row {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        Row {
            id,
            cells: line.cells,
            wrapped: line.wrapped,
            marks: line.marks,
            bidi: line.bidi,
            damaged: true,
            changed: self.touch(),
            written: u16::MAX,
        }
    }

    pub(crate) fn rebuild(&mut self, cols: usize, rows: usize, lines: Vec<Line>) {
        self.cols = cols;
        self.blanks.resize(cols, Cell::default());
        self.rows.clear();
        for mut line in lines {
            line.cells.resize(cols, Cell::default());
            let row = self.make_row(line);
            self.rows.push(row);
        }
        while self.rows.len() < rows {
            let row = self.new_row(Style::default());
            self.rows.push(row);
        }
    }

    pub(crate) fn resize(
        &mut self,
        cols: usize,
        rows: usize,
        keep: usize,
        clusters: &mut Clusters,
    ) -> usize {
        let removed = (keep + 1).saturating_sub(rows).min(self.rows.len());
        self.rows.drain(..removed);
        self.rows.truncate(rows);
        if cols != self.cols {
            for row in 0..self.rows.len() {
                let cells = &mut self.row_mut(row).cells;
                if cols < cells.len() {
                    split_wide(cells, cols, cols, clusters);
                }
                cells.resize(cols, Cell::default());
            }
            self.cols = cols;
            self.blanks.resize(cols, Cell::default());
        }
        while self.rows.len() < rows {
            let row = self.new_row(Style::default());
            self.rows.push(row);
        }
        removed
    }

    pub(crate) fn reset(&mut self) {
        for i in 0..self.rows.len() {
            self.rows[i] = self.new_row(Style::default());
        }
    }

    #[inline]
    pub(crate) fn row_mut(&mut self, row: usize) -> &mut Row {
        self.row_mut_until(row, usize::MAX)
    }

    #[inline]
    pub(crate) fn row_mut_until(&mut self, row: usize, end: usize) -> &mut Row {
        let changed = self.touch();
        let row = &mut self.rows[row];
        row.damaged = true;
        row.changed = changed;
        row.written = row.written.max(u16::try_from(end).unwrap_or(u16::MAX));
        row
    }

    pub(crate) fn set_wrapped(&mut self, row: usize, wrapped: bool) {
        if self.rows[row].wrapped != wrapped {
            self.rows[row].wrapped = wrapped;
            self.rows[row].changed = self.touch();
        }
    }

    pub(crate) fn erase(
        &mut self,
        row: usize,
        start: usize,
        end: usize,
        style: Style,
        clusters: &mut Clusters,
    ) {
        let cells = &mut self.row_mut(row).cells;
        let end = end.min(cells.len());
        if start >= end {
            return;
        }
        split_wide(cells, start, end, clusters);
        cells[start..end].fill(Cell::blank(style));
    }

    pub(crate) fn erase_rows(
        &mut self,
        start: usize,
        end: usize,
        style: Style,
        clusters: &mut Clusters,
    ) {
        for row in start..end.min(self.rows.len()) {
            self.erase(row, 0, self.cols, style, clusters);
            self.set_wrapped(row, false);
            self.rows[row].marks = RowMarks::default();
            self.rows[row].bidi = self.bidi;
        }
    }

    pub(crate) fn insert_cells(
        &mut self,
        row: usize,
        col: usize,
        n: usize,
        style: Style,
        clusters: &mut Clusters,
    ) {
        let cells = &mut self.row_mut(row).cells;
        let len = cells.len();
        if col >= len {
            return;
        }
        let n = n.min(len - col);
        split_wide(cells, col, col, clusters);
        cells[col..].rotate_right(n);
        cells[col..col + n].fill(Cell::blank(style));
        if cells[len - 1].width() == CellWidth::Wide {
            lose_tail(&mut cells[len - 1], clusters);
        }
    }

    pub(crate) fn delete_cells(
        &mut self,
        row: usize,
        col: usize,
        n: usize,
        style: Style,
        clusters: &mut Clusters,
    ) {
        let cells = &mut self.row_mut(row).cells;
        let len = cells.len();
        if col >= len {
            return;
        }
        let n = n.min(len - col);
        split_wide(cells, col, col + n, clusters);
        cells[col..].rotate_left(n);
        cells[len - n..].fill(Cell::blank(style));
    }

    pub(crate) fn scroll_up(
        &mut self,
        top: usize,
        bottom: usize,
        n: usize,
        style: Style,
        mut history: Option<(&mut Scrollback, &Clusters)>,
    ) {
        let n = n.min(bottom + 1 - top);
        self.rows[top..=bottom].rotate_left(n);
        for row in bottom + 1 - n..=bottom {
            if let Some((history, clusters)) = history.as_mut() {
                history.push(&mut self.rows[row], clusters);
            }
            self.clear_row(row, style);
        }
        if history.is_some() {
            self.touch_rows(bottom + 1, self.rows.len());
        } else {
            self.touch_rows(top, bottom + 1);
        }
    }

    pub(crate) fn scroll_down(&mut self, top: usize, bottom: usize, n: usize, style: Style) {
        let n = n.min(bottom + 1 - top);
        self.rows[top..=bottom].rotate_right(n);
        for row in top..top + n {
            self.clear_row(row, style);
        }
        self.touch_rows(top + n, bottom + 1);
    }

    fn clear_row(&mut self, row: usize, style: Style) {
        let written = self.rows[row].written();
        let cells = std::mem::take(&mut self.rows[row].cells);
        self.rows[row] = self.blank_row(cells, written, style);
    }
}

#[inline]
pub(crate) fn split_wide(cells: &mut [Cell], start: usize, end: usize, clusters: &mut Clusters) {
    if start > 0 && cells.get(start).map(Cell::width) == Some(CellWidth::WideTail) {
        lose_tail(&mut cells[start - 1], clusters);
    }
    if cells.get(end).map(Cell::width) == Some(CellWidth::WideTail) {
        let style = cells[end].style().erased();
        cells[end] = Cell::blank(style);
    }
}

#[cold]
fn lose_tail(cell: &mut Cell, clusters: &mut Clusters) {
    if cluster::width(cell.base()) == Some(1) {
        clusters.keep_first(cell);
        cell.set_width(CellWidth::Narrow);
    } else {
        *cell = Cell::blank(cell.style().erased());
    }
}

#[cfg(test)]
mod tests {
    use super::Grid;
    use crate::cell::{Cell, CellWidth, Style};

    // A scroll down blanks the rows it brings in at the top in the memory
    // of the rows it pushes out at the bottom, as a scroll up does.
    // Simulates a pager scrolling back with RI over a written screen.
    #[test]
    fn scroll_down_reuses_the_rows_it_drops() {
        let mut grid = Grid::new(4, 3, 0);
        // Write the two rows at the bottom, which the scroll pushes out.
        for row in 1..3 {
            grid.row_mut(row).cells[0] = Cell::new('x', Style::default(), CellWidth::Narrow);
        }
        let dropped: Vec<*const Cell> = grid.rows[1..].iter().map(|r| r.cells.as_ptr()).collect();
        // Scroll the whole screen down by two rows.
        grid.scroll_down(0, 2, 2, Style::default());
        // The two rows at the top hold the memory of the dropped rows, blank.
        let reused: Vec<*const Cell> = grid.rows[..2].iter().map(|r| r.cells.as_ptr()).collect();
        assert_eq!(reused, dropped);
        assert!(
            grid.rows[..2]
                .iter()
                .all(|row| row.cells.iter().all(|cell| *cell == Cell::default()))
        );
    }
}
