use crate::{
    cell::{Cell, CellWidth},
    snapshot::SnapshotRow,
};
use std::ops::Range;
use unicode_bidi::{BidiClass, Level, ParagraphBidiInfo, bidi_class};
use unicode_joining_type::{JoiningType, get_joining_type};

pub(crate) const MAX_PARAGRAPH_ROWS: usize = 500;

const NO_TEXT: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bidi {
    pub(crate) rtl: bool,
    pub(crate) implicit: bool,
}

impl Default for Bidi {
    fn default() -> Self {
        Bidi {
            rtl: false,
            implicit: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Joins {
    pub before: bool,
    pub after: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    rows: usize,
    ids: u64,
    bidi: Bidi,
    long: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Scratch {
    text: Text,
    layout: Layout,
    joins: Vec<Joins>,
}

#[derive(Clone, Debug, Default)]
struct Text {
    text: String,
    starts: Vec<usize>,
    lines: Vec<Range<usize>>,
}

#[derive(Clone, Debug, Default)]
struct Layout {
    cols: Vec<usize>,
    levels: Vec<Level>,
    order: Vec<u16>,
    rtl: Vec<bool>,
    joins: Vec<Joins>,
}

pub(crate) fn directional(c: char) -> bool {
    matches!(
        c,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

fn right_to_left(c: char) -> bool {
    c >= '\u{590}' && matches!(bidi_class(c), BidiClass::R | BidiClass::AL | BidiClass::AN)
}

pub(crate) fn reorder(
    rows: &mut [SnapshotRow],
    shown: Range<usize>,
    long: [bool; 2],
    scratch: &mut Scratch,
) {
    let mut start = 0;
    while start < rows.len() {
        let mut end = start + 1;
        while end < rows.len() && rows[end - 1].wrapped {
            end += 1;
        }
        let view = start.max(shown.start)..end.min(shown.end);
        if !view.is_empty() {
            let view = view.start - start..view.end - start;
            let long = (start == 0 && long[0]) || (end == rows.len() && long[1]);
            paragraph(&mut rows[start..end], view, long, scratch);
        }
        start = end;
    }
}

fn paragraph(rows: &mut [SnapshotRow], shown: Range<usize>, long: bool, scratch: &mut Scratch) {
    let key = Key {
        rows: rows.len(),
        ids: rows.iter().fold(0, |ids, row| ids.rotate_left(7) ^ row.id),
        bidi: rows[0].bidi,
        long: long || rows.len() > MAX_PARAGRAPH_ROWS,
    };
    let fresh = rows.iter().all(|row| row.ordered)
        && rows[shown.clone()]
            .iter()
            .all(|row| row.paragraph == Some(key));
    if fresh {
        return;
    }
    let Scratch {
        text,
        layout,
        joins,
    } = scratch;
    let bidi = key.bidi;
    let explicit = !bidi.implicit || key.long;
    let implicit = !explicit && (bidi.rtl || rows.iter().any(has_rtl));
    let level = if bidi.rtl { Level::rtl() } else { Level::ltr() };
    if implicit {
        text.collect(rows);
    }
    let info = implicit.then(|| ParagraphBidiInfo::new(&text.text, Some(level)));
    let mut first: usize = rows[..shown.start].iter().map(|row| row.cells.len()).sum();
    let base = first;
    let end = base
        + rows[shown.clone()]
            .iter()
            .map(|row| row.cells.len())
            .sum::<usize>();
    joins.clear();
    if let Some(info) = &info {
        text.join(&info.levels, base..end, joins);
    }
    for r in shown.clone() {
        layout.cols.clear();
        layout.levels.clear();
        match &info {
            Some(info) => {
                let levels = info.reordered_levels(text.lines[r].clone());
                for col in units(&rows[r].cells) {
                    layout.cols.push(col);
                    layout.levels.push(match text.starts[first + col] {
                        NO_TEXT => level,
                        start => levels[start],
                    });
                }
            }
            None if explicit && bidi.rtl => {
                for col in units(&rows[r].cells) {
                    layout.cols.push(col);
                    layout.levels.push(level);
                }
            }
            None => {}
        }
        let cells = first..first + rows[r].cells.len();
        first = cells.end;
        layout.lay_out(&rows[r].cells);
        layout.join(
            joins
                .get(cells.start - base..cells.end - base)
                .unwrap_or_default(),
        );
        let row = &mut rows[r];
        if row.order != layout.order || row.rtl != layout.rtl || row.joins != layout.joins {
            std::mem::swap(&mut row.order, &mut layout.order);
            std::mem::swap(&mut row.rtl, &mut layout.rtl);
            std::mem::swap(&mut row.joins, &mut layout.joins);
            row.damaged = true;
        }
        row.paragraph = Some(key);
    }
    for (r, row) in rows.iter_mut().enumerate() {
        row.ordered = true;
        if !shown.contains(&r) {
            row.paragraph = None;
        }
    }
}

fn has_rtl(row: &SnapshotRow) -> bool {
    row.cells.iter().any(|cell| right_to_left(cell.base())) || row.joined.chars().any(right_to_left)
}

fn units(cells: &[Cell]) -> impl Iterator<Item = usize> + '_ {
    (0..cells.len()).filter(|&col| {
        !(col > 0
            && cells[col].width() == CellWidth::WideTail
            && cells[col - 1].width() == CellWidth::Wide)
    })
}

impl Text {
    fn collect(&mut self, rows: &[SnapshotRow]) {
        self.text.clear();
        self.starts.clear();
        self.lines.clear();
        let last = rows.len() - 1;
        for (r, row) in rows.iter().enumerate() {
            let begin = self.text.len();
            let used = match r == last {
                true => used(&row.cells),
                false => row.cells.len(),
            };
            for (col, cell) in row.cells.iter().enumerate() {
                if col < used && matches!(cell.width(), CellWidth::Narrow | CellWidth::Wide) {
                    self.starts.push(self.text.len());
                    row.push_text(col, &mut self.text);
                } else {
                    self.starts.push(NO_TEXT);
                }
            }
            self.lines.push(begin..self.text.len());
        }
    }

    fn join(&self, levels: &[Level], cells: Range<usize>, joins: &mut Vec<Joins>) {
        joins.resize(cells.len(), Joins::default());
        let start = (0..cells.start)
            .rev()
            .find(|&cell| self.kinds(cell).is_some())
            .unwrap_or(cells.start);
        let mut open: Option<(usize, Level)> = None;
        for cell in start..self.starts.len() {
            let Some((first, last)) = self.kinds(cell) else {
                continue;
            };
            let level = levels
                .get(self.starts[cell])
                .copied()
                .unwrap_or_else(Level::ltr);
            if let Some((before, at)) = open
                && at == level
                && joins_before(first)
            {
                let at = |cell: usize| cell.checked_sub(cells.start);
                if let Some(joins) = at(before).and_then(|at| joins.get_mut(at)) {
                    joins.after = true;
                }
                if let Some(joins) = at(cell).and_then(|at| joins.get_mut(at)) {
                    joins.before = true;
                }
            }
            if cell >= cells.end {
                break;
            }
            open = (level.is_rtl() && joins_after(last)).then_some((cell, level));
        }
    }

    fn kinds(&self, cell: usize) -> Option<(JoiningType, JoiningType)> {
        let start = *self.starts.get(cell).filter(|start| **start != NO_TEXT)?;
        let end = self
            .starts
            .get(cell + 1..)?
            .iter()
            .find(|start| **start != NO_TEXT);
        let mut kinds = (self
            .text
            .get(start..*end.unwrap_or(&self.text.len()))?
            .chars())
        .map(get_joining_type)
        .filter(|kind| *kind != JoiningType::Transparent);
        let first = kinds.next()?;
        Some((first, kinds.next_back().unwrap_or(first)))
    }
}

fn joins_before(kind: JoiningType) -> bool {
    matches!(
        kind,
        JoiningType::DualJoining | JoiningType::JoinCausing | JoiningType::RightJoining
    )
}

fn joins_after(kind: JoiningType) -> bool {
    matches!(
        kind,
        JoiningType::DualJoining | JoiningType::JoinCausing | JoiningType::LeftJoining
    )
}

fn used(cells: &[Cell]) -> usize {
    let blank =
        |cell: &Cell| cell.base() == ' ' && !cell.joined() && cell.width() == CellWidth::Narrow;
    cells
        .iter()
        .rposition(|cell| !blank(cell))
        .map_or(0, |col| col + 1)
}

impl Layout {
    fn lay_out(&mut self, cells: &[Cell]) {
        self.order.clear();
        self.rtl.clear();
        if self.cols.is_empty() {
            return;
        }
        self.rtl.resize(cells.len(), false);
        for unit in ParagraphBidiInfo::reorder_visual(&self.levels) {
            let (col, rtl) = (self.cols[unit], self.levels[unit].is_rtl());
            let tail = col + 1 < cells.len()
                && cells[col].width() == CellWidth::Wide
                && cells[col + 1].width() == CellWidth::WideTail;
            for col in col..=col + usize::from(tail) {
                self.order.push(u16::try_from(col).unwrap_or(u16::MAX));
                self.rtl[col] = rtl;
            }
        }
        let kept = self
            .order
            .iter()
            .enumerate()
            .all(|(at, &col)| usize::from(col) == at);
        if kept && !self.rtl.contains(&true) {
            self.order.clear();
            self.rtl.clear();
        }
    }

    fn join(&mut self, joins: &[Joins]) {
        self.joins.clear();
        if joins.iter().any(|joins| *joins != Joins::default()) {
            self.joins.extend_from_slice(joins);
        }
    }
}
