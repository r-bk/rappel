use std::ops::Range;

use crate::{
    cell::{Cell, CellWidth},
    cluster::Clusters,
    grid::Row,
    scrollback::Scrollback,
};

const WORD_PUNCTUATION: &str = "-#%&+,./=?@\\_~\u{b7}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionKind {
    Cells,
    Words,
    Lines,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Pos {
    pub(crate) line: u64,
    pub(crate) col: usize,
}

pub(crate) struct Selection {
    pub(crate) kind: SelectionKind,
    pub(crate) anchor: Pos,
    pub(crate) start: Pos,
    pub(crate) end: Pos,
    pub(crate) since: u64,
    kept_first: u64,
    kept: Vec<Kept>,
}

#[derive(PartialEq)]
struct Kept {
    wrapped: bool,
    cells: Vec<Cell>,
    joined: Vec<Box<str>>,
}

impl Selection {
    pub(crate) fn columns(&self, line: u64, cols: usize) -> Option<Range<usize>> {
        if line < self.start.line || line > self.end.line {
            return None;
        }
        let from = if line == self.start.line {
            self.start.col
        } else {
            0
        };
        let to = if line == self.end.line {
            self.end.col + 1
        } else {
            cols
        };
        Some(from..to.min(cols))
    }
}

pub(crate) struct Lines<'a> {
    pub(crate) history: Option<&'a Scrollback>,
    pub(crate) clusters: &'a Clusters,
    pub(crate) screen: &'a [Row],
    pub(crate) first: u64,
    pub(crate) cols: usize,
}

impl Lines<'_> {
    pub(crate) fn row(&self, line: u64) -> Option<&Row> {
        let index = usize::try_from(line.checked_sub(self.first)?).ok()?;
        let history = self.history.map_or(0, Scrollback::len);
        match index.checked_sub(history) {
            None => self.history?.get(index),
            Some(index) => self.screen.get(index),
        }
    }

    pub(crate) fn select(
        &self,
        kind: SelectionKind,
        anchor: Pos,
        head: Pos,
        since: u64,
    ) -> Selection {
        let (start, end) = self.resolve(kind, anchor, head);
        let mut selection = Selection {
            kind,
            anchor,
            start,
            end,
            since,
            kept_first: start.line.max(self.screen_first()),
            kept: Vec::new(),
        };
        selection.kept = (selection.kept_first..=end.line)
            .map(|line| self.kept(&selection, line))
            .collect();
        selection
    }

    pub(crate) fn changed(&self, selection: &Selection, line: u64) -> bool {
        let Some(row) = self.row(line) else {
            return false;
        };
        if row.changed <= selection.since {
            return false;
        }
        let kept = line
            .checked_sub(selection.kept_first)
            .and_then(|index| selection.kept.get(usize::try_from(index).ok()?));
        kept != Some(&self.kept(selection, line))
    }

    fn screen_first(&self) -> u64 {
        self.first + self.history.map_or(0, Scrollback::len) as u64
    }

    pub(crate) fn last(&self) -> u64 {
        (self.screen_first() + self.screen.len() as u64).saturating_sub(1)
    }

    fn kept(&self, selection: &Selection, line: u64) -> Kept {
        let row = self.row(line);
        let columns = selection.columns(line, self.cols).unwrap_or_default();
        let mut joined = Vec::new();
        let cells = columns
            .map(|col| {
                let mut cell = row
                    .and_then(|row| row.cells.get(col))
                    .copied()
                    .unwrap_or_default();
                if cell.joined() {
                    joined.push(self.clusters.rest(&cell).into());
                    cell.set_cluster(1);
                }
                cell
            })
            .collect();
        Kept {
            wrapped: line != selection.end.line && row.is_some_and(|row| row.wrapped),
            cells,
            joined,
        }
    }

    fn resolve(&self, kind: SelectionKind, anchor: Pos, head: Pos) -> (Pos, Pos) {
        let (first, last) = if anchor <= head {
            (anchor, head)
        } else {
            (head, anchor)
        };
        match kind {
            SelectionKind::Cells => (self.head(first), self.tail(last)),
            SelectionKind::Words => (self.word_start(first), self.word_end(last)),
            SelectionKind::Lines => (self.line_start(first), self.line_end(last)),
        }
    }

    pub(crate) fn text(&self, selection: &Selection) -> String {
        let whole = selection.kind == SelectionKind::Lines;
        self.text_of(selection.start, selection.end, whole)
    }

    pub(crate) fn output(&self, start: Pos, end: Pos) -> Option<String> {
        let last = match end.col.checked_sub(1) {
            Some(col) => Pos { col, ..end },
            None => Pos {
                line: end.line.checked_sub(1)?,
                col: self.cols.checked_sub(1)?,
            },
        };
        if last < start {
            return None;
        }
        let text = self.text_of(start, last, false);
        let text = text.trim_end_matches('\n');
        (!text.trim().is_empty()).then(|| text.to_owned())
    }

    fn text_of(&self, start: Pos, end: Pos, whole: bool) -> String {
        let mut text = String::new();
        let mut line_start = 0;
        for line in start.line..=end.line {
            let Some(row) = self.row(line) else {
                continue;
            };
            let from = if line == start.line { start.col } else { 0 };
            let to = if line == end.line {
                end.col + 1
            } else {
                self.cols
            };
            let columns = from..to.min(self.cols);
            for cell in row.cells.iter().take(columns.end).skip(columns.start) {
                if matches!(cell.width(), CellWidth::Narrow | CellWidth::Wide) {
                    text.push(cell.base());
                    text.push_str(self.clusters.rest(cell));
                }
            }
            if row.wrapped && line != end.line {
                continue;
            }
            if row.cells.iter().skip(columns.end).all(is_blank) {
                let kept = text[line_start..].trim_end_matches(' ').len();
                text.truncate(line_start + kept);
            }
            if line != end.line || whole {
                text.push('\n');
            }
            line_start = text.len();
        }
        text
    }

    pub(crate) fn cell(&self, pos: Pos) -> Option<&Cell> {
        self.row(pos.line)?.cells.get(pos.col)
    }

    fn width(&self, pos: Pos) -> Option<CellWidth> {
        self.cell(pos).map(Cell::width)
    }

    pub(crate) fn wrapped(&self, line: u64) -> bool {
        self.row(line).is_some_and(|row| row.wrapped)
    }

    pub(crate) fn is_word(&self, pos: Pos) -> bool {
        let Some(cell) = self.cell(pos) else {
            return false;
        };
        match cell.width() {
            CellWidth::Narrow | CellWidth::Wide => is_word_char(cell.base()),
            CellWidth::WideTail => {
                pos.col > 0
                    && self.is_word(Pos {
                        col: pos.col - 1,
                        ..pos
                    })
            }
            CellWidth::WrapPad => false,
        }
    }

    pub(crate) fn prev(&self, pos: Pos) -> Option<Pos> {
        if pos.col > 0 {
            return Some(Pos {
                col: pos.col - 1,
                ..pos
            });
        }
        let line = pos.line.checked_sub(1)?;
        if !self.wrapped(line) {
            return None;
        }
        let mut prev = Pos {
            line,
            col: self.cols - 1,
        };
        if self.width(prev) == Some(CellWidth::WrapPad) {
            prev.col -= 1;
        }
        Some(prev)
    }

    pub(crate) fn next(&self, pos: Pos) -> Option<Pos> {
        let wrapped = self.wrapped(pos.line);
        let next = Pos {
            col: pos.col + 1,
            ..pos
        };
        let pad = wrapped && self.width(next) == Some(CellWidth::WrapPad);
        if next.col < self.cols && !pad {
            return Some(next);
        }
        if !wrapped {
            return None;
        }
        let line = pos.line + 1;
        self.row(line).map(|_| Pos { line, col: 0 })
    }

    pub(crate) fn head(&self, pos: Pos) -> Pos {
        if pos.col > 0 && self.width(pos) == Some(CellWidth::WideTail) {
            Pos {
                col: pos.col - 1,
                ..pos
            }
        } else {
            pos
        }
    }

    fn tail(&self, pos: Pos) -> Pos {
        if pos.col + 1 < self.cols && self.width(pos) == Some(CellWidth::Wide) {
            Pos {
                col: pos.col + 1,
                ..pos
            }
        } else {
            pos
        }
    }

    fn word_start(&self, mut pos: Pos) -> Pos {
        if self.is_word(pos) {
            while let Some(prev) = self.prev(pos)
                && self.is_word(prev)
            {
                pos = prev;
            }
        }
        self.head(pos)
    }

    fn word_end(&self, mut pos: Pos) -> Pos {
        if self.is_word(pos) {
            while let Some(next) = self.next(pos)
                && self.is_word(next)
            {
                pos = next;
            }
        }
        self.tail(pos)
    }

    pub(crate) fn line_start(&self, mut pos: Pos) -> Pos {
        while let Some(line) = pos.line.checked_sub(1)
            && self.wrapped(line)
        {
            pos.line = line;
        }
        Pos { col: 0, ..pos }
    }

    pub(crate) fn line_end(&self, mut pos: Pos) -> Pos {
        while self.wrapped(pos.line) && self.row(pos.line + 1).is_some() {
            pos.line += 1;
        }
        Pos {
            col: self.cols - 1,
            ..pos
        }
    }
}

pub(crate) fn is_blank(cell: &Cell) -> bool {
    cell.width() == CellWidth::WrapPad || (cell.base() == ' ' && !cell.joined())
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || WORD_PUNCTUATION.contains(c)
}
