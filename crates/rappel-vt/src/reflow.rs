use crate::{
    bidi::Bidi,
    cell::{Cell, CellWidth, Style},
    grid::Row,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Point {
    pub(crate) row: usize,
    pub(crate) col: usize,
}

pub(crate) struct Line {
    pub(crate) cells: Vec<Cell>,
    pub(crate) wrapped: bool,
    pub(crate) prompt: bool,
    pub(crate) bidi: Bidi,
}

impl Line {
    pub(crate) fn is_blank(&self) -> bool {
        let blank = Cell::default();
        !self.wrapped && self.cells.iter().all(|cell| *cell == blank)
    }
}

pub(crate) fn reflow(mut rows: Vec<Row>, cols: usize, points: &mut [Point]) -> Vec<Line> {
    let mut out = Vec::with_capacity(rows.len());
    let old = points.to_vec();
    let mut order: Vec<usize> = (0..old.len()).collect();
    order.sort_by_key(|&p| old[p].row);
    let mut next = order.iter().peekable();
    let mut marks = Vec::new();
    let mut first = 0;
    while first < rows.len() {
        let mut last = first;
        while last + 1 < rows.len() && rows[last].wrapped {
            last += 1;
        }
        let mut cells = Vec::new();
        let mut prompt = false;
        let bidi = rows[first].bidi;
        marks.clear();
        for (r, row) in rows.iter_mut().enumerate().take(last + 1).skip(first) {
            prompt |= row.prompt;
            while let Some(&&p) = next.peek()
                && old[p].row == r
            {
                marks.push((p, cells.len() + old[p].col));
                next.next();
            }
            let mut row_cells = std::mem::take(&mut row.cells);
            if r < last && row_cells.last().map(Cell::width) == Some(CellWidth::WrapPad) {
                row_cells.pop();
            }
            cells.append(&mut row_cells);
        }
        let keep = marks.iter().map(|&(_, at)| at + 1).max().unwrap_or(0);
        let blank = Cell::default();
        while cells.len() > keep && cells.last() == Some(&blank) {
            cells.pop();
        }
        if cells.len() < keep {
            cells.resize(keep, blank);
        }
        let start = out.len();
        split(cells, cols, &marks, points, &mut out);
        out[start].prompt = prompt;
        for line in &mut out[start..] {
            line.bidi = bidi;
        }
        first = last + 1;
    }
    out
}

fn split(
    cells: Vec<Cell>,
    cols: usize,
    marks: &[(usize, usize)],
    points: &mut [Point],
    out: &mut Vec<Line>,
) {
    let len = cells.len();
    let mut row = Vec::with_capacity(cols.min(len));
    for (at, cell) in cells.into_iter().enumerate() {
        let wide = cell.width() == CellWidth::Wide;
        if row.len() == cols || (wide && row.len() + 1 == cols) {
            if row.len() < cols {
                row.push(Cell::new(' ', Style::default(), CellWidth::WrapPad));
            }
            out.push(Line {
                cells: std::mem::replace(&mut row, Vec::with_capacity(cols.min(len - at))),
                wrapped: true,
                prompt: false,
                bidi: Bidi::default(),
            });
        }
        for &(p, mark) in marks {
            if mark == at {
                points[p] = Point {
                    row: out.len(),
                    col: row.len(),
                };
            }
        }
        row.push(cell);
    }
    out.push(Line {
        cells: row,
        wrapped: false,
        prompt: false,
        bidi: Bidi::default(),
    });
}

#[cfg(test)]
mod tests {
    use super::{Line, reflow};
    use crate::{
        cell::{Cell, CellWidth, Style},
        grid::{Grid, Row},
    };

    fn rows(texts: &[&str]) -> Vec<Row> {
        let mut grid = Grid::new(4, texts.len(), 0);
        for (i, text) in texts.iter().enumerate() {
            for (col, c) in text.chars().enumerate() {
                grid.row_mut(i).cells[col] = Cell::new(c, Style::default(), CellWidth::Narrow);
            }
        }
        std::mem::take(&mut grid.rows)
    }

    fn sizes(lines: &[Line]) -> Vec<(usize, usize)> {
        lines
            .iter()
            .map(|line| (line.cells.len(), line.cells.capacity()))
            .collect()
    }

    // Exercises the memory of the rows a reflow builds: each holds only the
    // cells it takes, so a resize of a scrollback full of short lines needs
    // no more memory than the scrollback.
    // Simulates an empty, a short and a full line reflowed to a wide screen
    // and to a narrow one.
    #[test]
    fn rows_hold_only_their_cells() {
        let wide = reflow(rows(&["", "ab", "abcd"]), 200, &mut []);
        assert_eq!(sizes(&wide), [(0, 0), (2, 2), (4, 4)]);
        let narrow = reflow(rows(&["", "ab", "abcd"]), 3, &mut []);
        assert_eq!(sizes(&narrow), [(0, 0), (2, 2), (3, 3), (1, 1)]);
    }
}
