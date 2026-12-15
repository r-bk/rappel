use crate::{
    bidi::Bidi,
    cell::{Cell, CellWidth, Style},
    command::RowMarks,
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
    pub(crate) marks: RowMarks,
    pub(crate) bidi: Bidi,
}

impl Line {
    pub(crate) fn is_blank(&self) -> bool {
        let blank = Cell::default();
        !self.wrapped && self.marks.is_empty() && self.cells.iter().all(|cell| *cell == blank)
    }
}

#[derive(Clone, Copy)]
enum RowMark {
    Prompt(bool),
    Output,
}

pub(crate) fn reflow(mut rows: Vec<Row>, cols: usize, points: &mut [Point]) -> Vec<Line> {
    let mut out = Vec::with_capacity(rows.len());
    let old = points.to_vec();
    let mut order: Vec<usize> = (0..old.len()).collect();
    order.sort_by_key(|&p| old[p].row);
    let mut next = order.iter().peekable();
    let mut marks = Vec::new();
    let mut kept = Vec::new();
    let mut placed = Vec::new();
    let mut first = 0;
    while first < rows.len() {
        let mut last = first;
        while last + 1 < rows.len() && rows[last].wrapped {
            last += 1;
        }
        let mut cells = Vec::new();
        let bidi = rows[first].bidi;
        marks.clear();
        kept.clear();
        for (r, row) in rows.iter_mut().enumerate().take(last + 1).skip(first) {
            let row_marks = [
                row.marks
                    .prompt
                    .map(|col| (RowMark::Prompt(row.marks.failed), col)),
                row.marks.output.map(|col| (RowMark::Output, col)),
            ];
            for (mark, col) in row_marks.into_iter().flatten() {
                marks.push((old.len() + kept.len(), cells.len() + usize::from(col)));
                kept.push(mark);
            }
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
        placed.clear();
        placed.resize(kept.len(), Point { row: start, col: 0 });
        marks.sort_unstable_by_key(|&(_, at)| at);
        let mut place = |key: usize, point: Point| match key.checked_sub(old.len()) {
            Some(i) => placed[i] = point,
            None => points[key] = point,
        };
        split(cells, cols, &marks, &mut place, &mut out);
        for (&mark, point) in kept.iter().zip(&placed) {
            let marks = &mut out[point.row].marks;
            let col = Some(u16::try_from(point.col).unwrap_or(u16::MAX));
            match mark {
                RowMark::Prompt(failed) => {
                    marks.prompt = col;
                    marks.failed = failed;
                }
                RowMark::Output => marks.output = col,
            }
        }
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
    place: &mut impl FnMut(usize, Point),
    out: &mut Vec<Line>,
) {
    let len = cells.len();
    let mut row = Vec::with_capacity(cols.min(len));
    let mut marks = marks.iter().peekable();
    for (at, cell) in cells.into_iter().enumerate() {
        let wide = cell.width() == CellWidth::Wide;
        if row.len() == cols || (wide && row.len() + 1 == cols) {
            if row.len() < cols {
                row.push(Cell::new(' ', Style::default(), CellWidth::WrapPad));
            }
            out.push(Line {
                cells: std::mem::replace(&mut row, Vec::with_capacity(cols.min(len - at))),
                wrapped: true,
                marks: RowMarks::default(),
                bidi: Bidi::default(),
            });
        }
        while let Some(&(key, _)) = marks.next_if(|&&(_, mark)| mark == at) {
            let point = Point {
                row: out.len(),
                col: row.len(),
            };
            place(key, point);
        }
        row.push(cell);
    }
    out.push(Line {
        cells: row,
        wrapped: false,
        marks: RowMarks::default(),
        bidi: Bidi::default(),
    });
}

#[cfg(test)]
mod tests {
    use super::{Line, Point, reflow};
    use crate::{
        cell::{Cell, CellWidth, Style},
        command::RowMarks,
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

    // Exercises the marks of the shell on a long wrapped line: each keeps
    // its cell through a reflow, as do the tracked points, however many
    // rows of the line hold marks.
    // Simulates a program that prints the marks of a prompt and of an
    // output on every row of a line of 2000 rows, and a resize to 3
    // columns.
    #[test]
    fn keeps_the_marks_of_every_row_of_a_long_line() {
        // A line of 2000 rows of 4 cells, each row marked at its columns
        // 1 and 3, and a tracked point on the last row.
        let count = 2000;
        let mut rows = rows(&vec!["abcd"; count]);
        for (r, row) in rows.iter_mut().enumerate() {
            row.wrapped = r + 1 < count;
            row.marks = RowMarks {
                prompt: Some(1),
                output: Some(3),
                failed: false,
            };
        }
        let mut points = [Point {
            row: count - 1,
            col: 2,
        }];
        // Reflow to 3 columns: the mark at cell 4r+1 of the line goes to
        // row (4r+1)/3 and column (4r+1)%3, and the same for 4r+3.
        let lines = reflow(rows, 3, &mut points);
        for r in 0..count {
            let (prompt, output) = (4 * r + 1, 4 * r + 3);
            assert_eq!(lines[prompt / 3].marks.prompt, Some((prompt % 3) as u16));
            assert_eq!(lines[output / 3].marks.output, Some((output % 3) as u16));
        }
        let point = 4 * (count - 1) + 2;
        assert_eq!(
            points[0],
            Point {
                row: point / 3,
                col: point % 3
            }
        );
    }
}
