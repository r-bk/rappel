use crate::{cell::Cell, grid::Row};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Bar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SnapshotCursor {
    pub row: u16,
    pub col: u16,
    pub visible: bool,
    pub shape: CursorShape,
}

#[derive(Clone, Debug, Default)]
pub struct SnapshotRow {
    id: u64,
    damaged: bool,
    wrapped: bool,
    cells: Vec<Cell>,
    selected: Option<Range<u16>>,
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

    pub fn selected(&self) -> Option<Range<u16>> {
        self.selected.clone()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    rows: Vec<SnapshotRow>,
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

    pub(crate) fn update<'a>(
        &mut self,
        grid: impl Iterator<Item = (&'a mut Row, Option<Range<u16>>)>,
        cols: usize,
        cursor: SnapshotCursor,
        reverse_video: bool,
        fraction: f32,
    ) {
        let mut old = std::mem::take(&mut self.rows);
        old.sort_unstable_by_key(|row| row.id);
        let mut rows = Vec::with_capacity(grid.size_hint().0);
        for (row, selected) in grid {
            let found = old.binary_search_by_key(&row.id, |old| old.id).ok();
            let damaged = row.damaged || found.is_none_or(|i| old[i].selected != selected);
            let mut cells = found
                .map(|i| std::mem::take(&mut old[i].cells))
                .unwrap_or_default();
            if damaged {
                cells.clone_from(&row.cells);
                cells.resize(cols, Cell::default());
            }
            row.damaged = false;
            rows.push(SnapshotRow {
                id: row.id,
                damaged,
                wrapped: row.wrapped,
                cells,
                selected,
            });
        }
        self.rows = rows;
        self.cursor = cursor;
        self.reverse_video = reverse_video;
        self.fraction = fraction;
    }
}
