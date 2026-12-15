use crate::{
    cell::{Cell, CellWidth},
    selection::{Lines, Pos, is_blank},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyMove {
    Left,
    Right,
    Up,
    Down,
    WordBack,
    WordForward,
    LineStart,
    LineEnd,
    PageUp,
    PageDown,
    Top,
    Bottom,
    PreviousPrompt,
    NextPrompt,
}

#[derive(Clone, Copy)]
pub(crate) struct CopyMode {
    pub(crate) at: Pos,
    pub(crate) bottom: bool,
}

pub(crate) fn moved(lines: &Lines<'_>, at: Pos, motion: CopyMove, page: u64) -> Pos {
    let (first, last) = (lines.first, lines.last());
    let to = match motion {
        CopyMove::Left => Pos {
            col: at.col.saturating_sub(1),
            ..at
        },
        CopyMove::Right => {
            let step = match lines.cell(at).map(Cell::width) {
                Some(CellWidth::Wide) => 2,
                _ => 1,
            };
            Pos {
                col: (at.col + step).min(lines.cols - 1),
                ..at
            }
        }
        CopyMove::Up => Pos {
            line: at.line.saturating_sub(1).max(first),
            ..at
        },
        CopyMove::Down => Pos {
            line: (at.line + 1).min(last),
            ..at
        },
        CopyMove::PageUp => Pos {
            line: at.line.saturating_sub(page).max(first),
            ..at
        },
        CopyMove::PageDown => Pos {
            line: at.line.saturating_add(page).min(last),
            ..at
        },
        CopyMove::Top => Pos {
            line: first,
            col: 0,
        },
        CopyMove::Bottom => Pos { line: last, col: 0 },
        CopyMove::LineStart => lines.line_start(at),
        CopyMove::LineEnd => line_end(lines, at),
        CopyMove::WordForward => word_forward(lines, at).unwrap_or(at),
        CopyMove::WordBack => word_back(lines, at).unwrap_or(at),
        CopyMove::PreviousPrompt => prompt(lines, (first..at.line).rev()).unwrap_or(at),
        CopyMove::NextPrompt => prompt(lines, at.line + 1..=last).unwrap_or(at),
    };
    lines.head(to)
}

pub(crate) fn backward(lines: &Lines<'_>, pos: Pos) -> Option<Pos> {
    lines.prev(pos).or_else(|| {
        let line = pos
            .line
            .checked_sub(1)
            .filter(|&line| line >= lines.first)?;
        Some(Pos {
            line,
            col: lines.cols - 1,
        })
    })
}

pub(crate) fn blank(lines: &Lines<'_>, pos: Pos) -> bool {
    lines.cell(pos).is_none_or(is_blank)
}

fn forward(lines: &Lines<'_>, pos: Pos) -> Option<Pos> {
    lines.next(pos).or_else(|| {
        (pos.line < lines.last()).then_some(Pos {
            line: pos.line + 1,
            col: 0,
        })
    })
}

fn line_end(lines: &Lines<'_>, at: Pos) -> Pos {
    let start = lines.line_start(at);
    let mut pos = lines.line_end(at);
    while pos > start
        && blank(lines, pos)
        && let Some(prev) = lines.prev(pos)
    {
        pos = prev;
    }
    pos
}

fn word_forward(lines: &Lines<'_>, at: Pos) -> Option<Pos> {
    let mut pos = at;
    while lines.is_word(pos)
        && let Some(next) = lines.next(pos)
        && lines.is_word(next)
    {
        pos = next;
    }
    loop {
        pos = forward(lines, pos)?;
        if lines.is_word(pos) {
            return Some(pos);
        }
    }
}

fn word_back(lines: &Lines<'_>, at: Pos) -> Option<Pos> {
    let mut pos = at;
    loop {
        pos = backward(lines, pos)?;
        if lines.is_word(pos) {
            break;
        }
    }
    while let Some(prev) = lines.prev(pos)
        && lines.is_word(prev)
    {
        pos = prev;
    }
    Some(pos)
}

fn prompt(lines: &Lines<'_>, mut range: impl Iterator<Item = u64>) -> Option<Pos> {
    range.find_map(|line| {
        let col = lines.row(line)?.marks.prompt?;
        Some(Pos {
            line,
            col: usize::from(col),
        })
    })
}
