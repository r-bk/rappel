use crate::{
    cell::{Cell, CellWidth},
    cluster::Clusters,
    grid::Row,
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
    joined: String,
    spans: Vec<Range<usize>>,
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
        clusters: &Clusters,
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
            let mut kept = found.map(|i| old[i].take_cells()).unwrap_or_default();
            if damaged {
                kept.copy(row, clusters, cols);
            }
            row.damaged = false;
            rows.push(SnapshotRow {
                id: row.id,
                damaged,
                wrapped: row.wrapped,
                selected,
                ..kept
            });
        }
        self.rows = rows;
        self.cursor = cursor;
        self.reverse_video = reverse_video;
        self.fraction = fraction;
    }
}
