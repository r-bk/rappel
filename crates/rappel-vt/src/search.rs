use std::ops::Range;

use regex::{Regex, RegexBuilder};

use crate::{
    cell::CellWidth,
    selection::{Lines, Pos},
};

const PIECE_ROWS: u64 = 256;
const BATCH_CELLS: usize = 1 << 18;
const SIZE_LIMIT: usize = 1 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub match_case: bool,
    pub whole_words: bool,
    pub regex: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchState {
    Idle,
    Invalid,
    Searching,
    Found,
    NotFound,
}

#[derive(Clone, Debug)]
pub struct Query {
    regex: Regex,
}

impl Query {
    pub fn new(text: &str, options: SearchOptions) -> Option<Query> {
        let build = |pattern: &str| {
            RegexBuilder::new(pattern)
                .case_insensitive(!options.match_case)
                .size_limit(SIZE_LIMIT)
                .dfa_size_limit(SIZE_LIMIT)
                .build()
                .ok()
        };
        let pattern = if options.regex {
            build(text)?;
            text.to_owned()
        } else {
            regex::escape(text)
        };
        let regex = match options.whole_words {
            true => build(&format!(r"\b(?:{pattern})\b"))?,
            false => build(&pattern)?,
        };
        Some(Query { regex })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub cols: Range<u16>,
    pub current: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Match {
    pub(crate) start: Pos,
    pub(crate) end: Pos,
}

#[derive(Clone, Copy)]
struct Task {
    older: bool,
    origin: Pos,
    inclusive: bool,
    next: u64,
    wrapped: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) top: u64,
    pub(crate) bottom: u64,
    pub(crate) changes: u64,
    pub(crate) first: u64,
    pub(crate) last: u64,
}

pub(crate) struct Search {
    regex: Regex,
    current: Option<Match>,
    task: Option<Task>,
    state: SearchState,
    seen: Option<(u64, Seen)>,
    generation: u64,
    lines: Vec<u64>,
    found: Vec<Found>,
    text: Text,
}

#[derive(Default)]
pub(crate) struct Text {
    pub(crate) text: String,
    map: Vec<(usize, Pos)>,
}

impl Search {
    pub(crate) fn new(query: Query) -> Search {
        Search {
            regex: query.regex,
            current: None,
            task: None,
            state: SearchState::Idle,
            seen: None,
            generation: 0,
            lines: Vec::new(),
            found: Vec::new(),
            text: Text::default(),
        }
    }

    pub(crate) fn state(&self) -> SearchState {
        self.state
    }

    pub(crate) fn current(&self) -> Option<Match> {
        self.current
    }

    pub(crate) fn keep_current(&mut self, current: Option<Match>) {
        self.current = current;
        self.generation += 1;
    }

    pub(crate) fn start(&mut self, older: bool, origin: Pos, inclusive: bool) {
        self.task = Some(Task {
            older,
            origin,
            inclusive,
            next: origin.line,
            wrapped: false,
        });
        self.state = SearchState::Searching;
    }

    pub(crate) fn forget(&mut self) {
        self.current = None;
        self.task = None;
        self.state = SearchState::Idle;
        self.generation += 1;
    }

    pub(crate) fn step(&mut self, lines: &Lines<'_>) -> Option<Match> {
        let mut task = self.task?;
        let (first, last) = (lines.first, lines.last());
        let mut budget = BATCH_CELLS;
        let found = loop {
            if (task.older && task.next < first) || (!task.older && task.next > last) {
                if task.wrapped {
                    break Some(None);
                }
                task.wrapped = true;
                task.next = if task.older { last } else { first };
            }
            task.next = task.next.clamp(first, last);
            if task.wrapped
                && ((task.older && task.next < task.origin.line)
                    || (!task.older && task.next > task.origin.line))
            {
                break Some(None);
            }
            let (start, end) = piece(lines, task.next);
            budget = budget.saturating_sub(self.text.read(lines, start, end));
            let holds_origin = (start..=end).contains(&task.origin.line);
            let origin = task.origin;
            let wanted = |at: Pos| match (holds_origin, task.wrapped, task.older, task.inclusive) {
                (false, ..) => true,
                (true, false, true, false) | (true, true, false, true) => at < origin,
                (true, false, true, true) | (true, true, false, false) => at <= origin,
                (true, false, false, false) | (true, true, true, true) => at > origin,
                (true, false, false, true) | (true, true, true, false) => at >= origin,
            };
            let text = &self.text;
            let mut matches = self
                .regex
                .find_iter(&text.text)
                .filter(|found| !found.is_empty())
                .map(|found| text.place(lines, found.range()))
                .filter(|found| wanted(found.start));
            let picked = if task.older {
                matches.last()
            } else {
                matches.next()
            };
            if picked.is_some() {
                break Some(picked);
            }
            if task.wrapped && holds_origin {
                break Some(None);
            }
            let at_end = if task.older {
                start <= first
            } else {
                end >= last
            };
            if at_end {
                if task.wrapped {
                    break Some(None);
                }
                task.wrapped = true;
                task.next = if task.older { last } else { first };
            } else if task.older {
                task.next = start - 1;
            } else {
                task.next = end + 1;
            }
            if budget == 0 {
                break None;
            }
        };
        let Some(found) = found else {
            self.task = Some(task);
            return None;
        };
        self.task = None;
        self.state = match found {
            Some(_) => SearchState::Found,
            None => SearchState::NotFound,
        };
        self.keep_current(found);
        found
    }

    pub(crate) fn mark(&mut self, lines: &Lines<'_>, seen: Seen) {
        if self.seen == Some((self.generation, seen)) {
            return;
        }
        self.seen = Some((self.generation, seen));
        self.lines.clear();
        self.found.clear();
        let cols = lines.cols;
        let mut line = seen.top.max(lines.first);
        while line <= seen.bottom.min(lines.last()) {
            let (start, end) = piece(lines, line);
            self.text.read(lines, start, end);
            for found in self.regex.find_iter(&self.text.text) {
                if found.is_empty() {
                    continue;
                }
                let found = self.text.place(lines, found.range());
                let current = Some(found) == self.current;
                let shown = found.start.line.max(seen.top)..=found.end.line.min(seen.bottom);
                for at in shown {
                    let from = if at == found.start.line {
                        found.start.col
                    } else {
                        0
                    };
                    let to = if at == found.end.line {
                        found.end.col + 1
                    } else {
                        cols
                    };
                    self.lines.push(at);
                    self.found.push(Found {
                        cols: to_u16(from)..to_u16(to.min(cols)),
                        current,
                    });
                }
            }
            line = end + 1;
        }
    }

    pub(crate) fn found(&self, line: u64) -> &[Found] {
        let start = self.lines.partition_point(|&at| at < line);
        let end = self.lines.partition_point(|&at| at <= line);
        &self.found[start..end]
    }
}

impl Text {
    pub(crate) fn read(&mut self, lines: &Lines<'_>, start: u64, end: u64) -> usize {
        self.text.clear();
        self.map.clear();
        let mut cells = 0;
        for line in start..=end {
            let Some(row) = lines.row(line) else {
                continue;
            };
            let mut len = row.cells.len();
            if line == end && !row.wrapped {
                while len > 0 && row.cells[len - 1].base() == ' ' && !row.cells[len - 1].joined() {
                    len -= 1;
                }
            }
            cells += row.cells.len();
            for (col, cell) in row.cells[..len].iter().enumerate() {
                if matches!(cell.width(), CellWidth::WideTail | CellWidth::WrapPad) {
                    continue;
                }
                self.map.push((self.text.len(), Pos { line, col }));
                self.text.push(cell.base());
                self.text.push_str(lines.clusters.rest(cell));
            }
        }
        cells.max(1)
    }

    pub(crate) fn place(&self, lines: &Lines<'_>, range: Range<usize>) -> Match {
        let at = |offset: usize| {
            let index = self.map.partition_point(|&(start, _)| start <= offset);
            self.map[index.saturating_sub(1)].1
        };
        let start = at(range.start);
        let mut end = at(range.end - 1);
        if lines.cell(end).map(|cell| cell.width()) == Some(CellWidth::Wide) {
            end.col += 1;
        }
        Match { start, end }
    }
}

pub(crate) fn piece(lines: &Lines<'_>, line: u64) -> (u64, u64) {
    let (first, last) = (lines.first, lines.last());
    let mut start = line;
    while start > first && !start.is_multiple_of(PIECE_ROWS) && lines.wrapped(start - 1) {
        start -= 1;
    }
    let mut end = line;
    while end < last && !(end + 1).is_multiple_of(PIECE_ROWS) && lines.wrapped(end) {
        end += 1;
    }
    (start, end)
}

fn to_u16(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}
