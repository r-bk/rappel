use crate::{
    bidi::{self, Bidi, Joins, Key, Scratch},
    cell::{Attrs, Cell, CellWidth, Style, Underline},
    cluster::{Clusters, MAX_CLUSTER_CHARS, cluster_width},
    graphics::SnapshotImage,
    grid::Row,
    search::Found,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Bar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorBlink {
    #[default]
    Default,
    On,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SnapshotCursor {
    pub row: u16,
    pub col: u16,
    pub visible: bool,
    pub shape: CursorShape,
    pub blink: CursorBlink,
    pub line: u64,
    pub shown: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SnapshotRow {
    pub(crate) id: u64,
    pub(crate) damaged: bool,
    pub(crate) wrapped: bool,
    pub(crate) failed: bool,
    pub(crate) bidi: Bidi,
    pub(crate) cells: Vec<Cell>,
    pub(crate) joined: String,
    spans: Vec<Range<usize>>,
    selected: Option<Range<u16>>,
    found: Vec<Found>,
    hovered: Vec<Range<u16>>,
    laid_over: bool,
    pub(crate) order: Vec<u16>,
    pub(crate) rtl: Vec<bool>,
    pub(crate) joins: Vec<Joins>,
    pub(crate) ordered: bool,
    pub(crate) paragraph: Option<Key>,
}

#[derive(Default)]
pub(crate) struct Marks<'a> {
    pub(crate) selected: Option<Range<u16>>,
    pub(crate) found: &'a [Found],
    pub(crate) hovered: &'a [Range<u16>],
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

    pub fn failed(&self) -> bool {
        self.failed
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

    pub fn order(&self) -> &[u16] {
        &self.order
    }

    pub fn right_to_left(&self, col: usize) -> bool {
        self.rtl.get(col).copied().unwrap_or(false)
    }

    pub fn joins(&self, col: usize) -> Joins {
        self.joins.get(col).copied().unwrap_or_default()
    }

    pub fn screen_col(&self, col: usize) -> usize {
        self.order
            .iter()
            .position(|&at| usize::from(at) == col)
            .unwrap_or(col)
    }

    pub fn text_col(&self, col: usize) -> usize {
        self.order.get(col).map_or(col, |&at| usize::from(at))
    }

    fn take_cells(&mut self) -> SnapshotRow {
        SnapshotRow {
            cells: std::mem::take(&mut self.cells),
            joined: std::mem::take(&mut self.joined),
            spans: std::mem::take(&mut self.spans),
            found: std::mem::take(&mut self.found),
            hovered: std::mem::take(&mut self.hovered),
            order: std::mem::take(&mut self.order),
            rtl: std::mem::take(&mut self.rtl),
            joins: std::mem::take(&mut self.joins),
            ordered: self.ordered,
            paragraph: self.paragraph,
            ..SnapshotRow::default()
        }
    }

    fn copy(&mut self, row: &Row, clusters: &Clusters, cols: usize) {
        self.ordered = false;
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

    pub fn found(&self) -> &[Found] {
        &self.found
    }

    pub fn hovered(&self) -> &[Range<u16>] {
        &self.hovered
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    rows: Vec<SnapshotRow>,
    shown: Range<usize>,
    next: Vec<SnapshotRow>,
    spare: Vec<SnapshotRow>,
    scratch: Scratch,
    long: [bool; 2],
    cursor: SnapshotCursor,
    cursor_in_view: bool,
    copy_mode: bool,
    reverse_video: bool,
    fraction: f32,
    images: Vec<SnapshotImage>,
}

impl Snapshot {
    pub fn rows(&self) -> &[SnapshotRow] {
        &self.rows[self.shown.clone()]
    }

    pub fn cursor(&self) -> SnapshotCursor {
        self.cursor
    }

    pub fn reverse_video(&self) -> bool {
        self.reverse_video
    }

    pub fn in_copy_mode(&self) -> bool {
        self.copy_mode
    }

    pub fn fraction(&self) -> f32 {
        self.fraction
    }

    pub fn images(&self) -> &[SnapshotImage] {
        &self.images
    }

    pub(crate) fn images_mut(&mut self) -> &mut Vec<SnapshotImage> {
        &mut self.images
    }

    pub(crate) fn update<'a, 'b>(
        &mut self,
        grid: impl Iterator<Item = (&'a mut Row, Option<Marks<'b>>)>,
        clusters: &Clusters,
        cols: usize,
        cursor: SnapshotCursor,
        reverse_video: bool,
        fraction: f32,
    ) {
        let mut old = std::mem::replace(&mut self.rows, std::mem::take(&mut self.next));
        old.sort_unstable_by_key(|row| row.id);
        self.rows.reserve(grid.size_hint().0);
        let mut shown: Option<Range<usize>> = None;
        for (row, marks) in grid {
            if marks.is_some() {
                let at = self.rows.len();
                shown = Some(shown.map_or(at, |shown| shown.start)..at + 1);
            }
            let marks = marks.unwrap_or_default();
            let at = old.binary_search_by_key(&row.id, |old| old.id).ok();
            let damaged = row.damaged
                || at.is_none_or(|i| {
                    old[i].laid_over
                        || old[i].selected != marks.selected
                        || old[i].found != marks.found
                        || old[i].hovered != marks.hovered
                });
            let mut kept = match at {
                Some(i) => old[i].take_cells(),
                None => self.spare.pop().unwrap_or_default(),
            };
            if damaged {
                kept.copy(row, clusters, cols);
            }
            kept.found.clear();
            kept.found.extend_from_slice(marks.found);
            kept.hovered.clear();
            kept.hovered.extend_from_slice(marks.hovered);
            row.damaged = false;
            self.rows.push(SnapshotRow {
                id: row.id,
                damaged,
                wrapped: row.wrapped,
                failed: row.marks.failed,
                bidi: row.bidi,
                selected: marks.selected,
                laid_over: false,
                ..kept
            });
        }
        let left = old.drain(..).filter(|row| row.cells.capacity() > 0);
        self.spare.extend(left);
        self.spare.truncate(self.rows.len());
        self.next = old;
        self.shown = shown.unwrap_or_default();
        self.cursor = cursor;
        self.reverse_video = reverse_video;
        self.fraction = fraction;
    }

    pub(crate) fn set_long(&mut self, long: [bool; 2]) {
        self.long = long;
    }

    pub(crate) fn set_cursor_in_view(&mut self, in_view: bool) {
        self.cursor_in_view = in_view;
    }

    pub(crate) fn set_copy_mode(&mut self, copy_mode: bool) {
        self.copy_mode = copy_mode;
    }

    pub fn reorder(&mut self) {
        let shown = self.shown.clone();
        bidi::reorder(&mut self.rows, shown, self.long, &mut self.scratch);
    }

    pub fn show_preedit(&mut self, text: &str, caret: Option<Range<usize>>) {
        let Some(row) = self
            .rows
            .get_mut(self.shown.start + usize::from(self.cursor.row))
            .filter(|_| self.cursor_in_view)
        else {
            return;
        };
        let cols = row.cells.len();
        let mut scratch = String::new();
        let clusters: Vec<(usize, &str, usize)> = text
            .grapheme_indices(true)
            .filter(|(_, cluster)| {
                !cluster
                    .chars()
                    .any(|c| c.is_control() || bidi::directional(c))
            })
            .map(|(at, cluster)| (at, cluster, cluster_width(cluster, &mut scratch)))
            .collect();
        if clusters.is_empty() || cols == 0 {
            return;
        }
        let column = |byte: usize| -> usize {
            clusters
                .iter()
                .take_while(|(at, _, _)| *at < byte)
                .map(|(_, _, width)| width)
                .sum()
        };
        let total = column(text.len());
        let caret = caret
            .filter(|caret| {
                caret.start <= caret.end
                    && text.is_char_boundary(caret.start)
                    && text.is_char_boundary(caret.end)
            })
            .map(|caret| column(caret.start)..column(caret.end));
        let after = caret.as_ref().is_some_and(|caret| caret.start == total);
        let needed = total + usize::from(after);
        let used = needed.min(cols);
        let mut skip = needed - used;
        if let Some(caret) = &caret {
            skip = skip.min(caret.start);
        }
        let mut at = 0;
        for (_, _, width) in &clusters {
            if at < skip && skip < at + width {
                skip = at + width;
            }
            at += width;
        }
        let mut start = usize::from(self.cursor.col).min(cols - used);
        while start > 0 && row.cells[start].width() == CellWidth::WideTail {
            start -= 1;
        }
        let plain = Style {
            underline: Underline::Single,
            ..Style::default()
        };
        let (mut col, mut at) = (start, 0);
        for (_, cluster, width) in &clusters {
            let here = at;
            at += width;
            if here < skip {
                continue;
            }
            if col + width > cols {
                break;
            }
            let mut style = plain;
            if caret.as_ref().is_some_and(|caret| caret.contains(&here)) {
                style.attrs.insert(Attrs::INVERSE);
            }
            let mut chars = cluster.chars();
            let base = chars.next().unwrap_or(' ');
            let rest = chars.as_str();
            let rest = rest
                .char_indices()
                .nth(MAX_CLUSTER_CHARS - 1)
                .map_or(rest, |(end, _)| &rest[..end]);
            let kind = match width {
                2 => CellWidth::Wide,
                _ => CellWidth::Narrow,
            };
            let mut cell = Cell::new(base, style, kind);
            if !rest.is_empty() {
                let begin = row.joined.len();
                row.joined.push_str(rest);
                row.spans.push(begin..row.joined.len());
                cell.set_cluster(u32::try_from(row.spans.len()).unwrap_or(0));
            }
            row.cells[col] = cell;
            if kind == CellWidth::Wide {
                row.cells[col + 1] = Cell::new(' ', style, CellWidth::WideTail);
            }
            col += width;
        }
        if let Some(cell) = row
            .cells
            .get_mut(col)
            .filter(|cell| cell.width() == CellWidth::WideTail)
        {
            *cell = Cell::default();
        }
        let place = |column: usize| (start + column.saturating_sub(skip)).min(cols - 1);
        match caret {
            Some(caret) => {
                self.cursor.col = to_col(place(caret.start));
                self.cursor.visible = caret.is_empty();
                self.cursor.shape = CursorShape::Bar;
            }
            None => {
                self.cursor.col = to_col(start);
                self.cursor.visible = false;
            }
        }
        row.damaged = true;
        row.laid_over = true;
        row.ordered = false;
    }
}

fn to_col(col: usize) -> u16 {
    u16::try_from(col).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::{CursorShape, Snapshot, SnapshotRow};
    use crate::{
        cell::{Attrs, Cell, CellWidth, Underline},
        terminal::Terminal,
    };

    fn text(row: &SnapshotRow) -> String {
        let mut out = String::new();
        for col in 0..row.cells.len() {
            row.push_text(col, &mut out);
        }
        out
    }

    fn underlined(row: &SnapshotRow) -> Vec<usize> {
        let cells = row.cells.iter().enumerate();
        cells
            .filter(|(_, cell)| cell.style().underline == Underline::Single)
            .map(|(col, _)| col)
            .collect()
    }

    fn memory(rows: &[SnapshotRow]) -> Vec<*const Cell> {
        let mut cells: Vec<*const Cell> = rows.iter().map(|row| row.cells.as_ptr()).collect();
        cells.sort();
        cells
    }

    // Exercises the memory of rows that leave the snapshot: the snapshot
    // keeps it aside, and rows that come in at a later snapshot take it
    // over and hold only their own cells, without the clusters of the rows
    // that left.
    // Simulates a screen of accented letters that output scrolls off, twice.
    #[test]
    fn rows_that_come_in_take_over_the_rows_that_left() {
        let mut term = Terminal::new(4, 2);
        let mut snap = Snapshot::default();
        // Take a snapshot of two rows that hold a cluster each.
        term.advance("e\u{301}\r\ne\u{301}".as_bytes());
        term.snapshot(&mut snap);
        assert!(snap.rows.iter().all(|row| row.rest(0) == "\u{301}"));
        let first = memory(&snap.rows);
        // Scroll both rows off: the snapshot keeps their memory aside.
        term.advance(b"\r\n\r\n");
        term.snapshot(&mut snap);
        assert_eq!(memory(&snap.spare), first);
        // Scroll in two rows with text: they take over that memory and show
        // their own text.
        term.advance(b"\r\nab\r\nc");
        term.snapshot(&mut snap);
        assert_eq!(memory(&snap.rows), first);
        let bases: Vec<char> = snap.rows.iter().map(|row| row.cells[0].base()).collect();
        assert_eq!(bases, ['a', 'c']);
        assert!(
            snap.rows
                .iter()
                .all(|row| row.joined.is_empty() && row.spans.is_empty())
        );
    }

    // Exercises a preedit laid over the snapshot at the cursor: its cells
    // replace those of the row, underlined, the caret becomes a bar after
    // them, and the next snapshot brings the row of the terminal back.
    // Simulates an input method that composes two letters after a prompt.
    #[test]
    fn lays_a_preedit_over_the_row_of_the_cursor() {
        let mut term = Terminal::new(10, 2);
        let mut snap = Snapshot::default();
        // Print a prompt and take a snapshot with the cursor after it.
        term.advance(b"$ ");
        term.snapshot(&mut snap);
        // Lay the preedit over it, with the caret at its end.
        snap.show_preedit("ab", Some(2..2));
        let row = &snap.rows[0];
        assert_eq!(text(row), "$ ab      ");
        assert_eq!(underlined(row), [2, 3]);
        assert!(row.damaged);
        let cursor = snap.cursor();
        assert_eq!((cursor.col, cursor.visible), (4, true));
        assert_eq!(cursor.shape, CursorShape::Bar);
        // Take the next snapshot: the row shows the terminal again.
        term.snapshot(&mut snap);
        let row = &snap.rows[0];
        assert_eq!(text(row), "$         ");
        assert!(row.damaged && underlined(row).is_empty());
        assert_eq!(snap.cursor().col, 2);
    }

    // Exercises the room of a preedit: one that would pass the end of the
    // row moves left, and one longer than the row shows the part around
    // its caret.
    // Simulates composing at the right edge, and in a narrow terminal.
    #[test]
    fn keeps_the_preedit_and_its_caret_inside_the_row() {
        let mut term = Terminal::new(6, 1);
        let mut snap = Snapshot::default();
        // Put the cursor on the fifth column.
        term.advance(b"1234");
        term.snapshot(&mut snap);
        // Three letters and the bar after them need four columns: the
        // preedit starts on the third.
        snap.show_preedit("abc", Some(3..3));
        assert_eq!(text(&snap.rows[0]), "12abc ");
        assert_eq!(snap.cursor().col, 5);
        // Eight letters do not fit: the caret after the second shows on
        // the first column, before the third letter.
        term.snapshot(&mut snap);
        snap.show_preedit("abcdefgh", Some(2..2));
        assert_eq!(text(&snap.rows[0]), "cdefgh");
        assert_eq!(snap.cursor().col, 0);
        // With the caret hidden, the end of the preedit shows.
        term.snapshot(&mut snap);
        snap.show_preedit("abcdefgh", None);
        assert_eq!(text(&snap.rows[0]), "cdefgh");
        assert!(!snap.cursor().visible);
    }

    // Exercises wide characters, clusters and a caret over a range: wide
    // characters take two cells, a mark stays in the cell of its letter,
    // the range shows reversed, and the cursor hides.
    // Simulates a Japanese input method converting a segment.
    #[test]
    fn draws_wide_characters_clusters_and_a_selected_range() {
        let mut term = Terminal::new(8, 1);
        let mut snap = Snapshot::default();
        term.snapshot(&mut snap);
        // Lay "e" with an acute accent and two wide characters, the
        // second one selected.
        let preedit = "e\u{301}\u{65e5}\u{672c}";
        snap.show_preedit(preedit, Some(6..9));
        let row = &snap.rows[0];
        assert_eq!(text(row), "e\u{301}\u{65e5}\u{672c}   ");
        let widths: Vec<CellWidth> = row.cells[..5].iter().map(|cell| cell.width()).collect();
        assert_eq!(
            widths,
            [
                CellWidth::Narrow,
                CellWidth::Wide,
                CellWidth::WideTail,
                CellWidth::Wide,
                CellWidth::WideTail,
            ]
        );
        let reversed: Vec<bool> = row.cells[..5]
            .iter()
            .map(|cell| cell.style().attrs.contains(Attrs::INVERSE))
            .collect();
        assert_eq!(reversed, [false, false, false, true, true]);
        let cursor = snap.cursor();
        assert_eq!((cursor.col, cursor.visible), (3, false));
    }

    // Exercises a cluster that grows in a preedit as in the grid: a letter
    // with a spacing vowel sign takes two cells, and the caret after it
    // moves past both.
    // Simulates a Hindi input method composing a letter with its vowel
    // sign.
    #[test]
    fn grows_a_cluster_of_the_preedit_as_the_grid_does() {
        let mut term = Terminal::new(6, 1);
        let mut snap = Snapshot::default();
        term.snapshot(&mut snap);
        // Lay the Devanagari letter KA with the vowel sign AA, then a
        // letter, with the caret at the end.
        let preedit = "\u{915}\u{93e}a";
        snap.show_preedit(preedit, Some(preedit.len()..preedit.len()));
        let row = &snap.rows[0];
        let widths: Vec<CellWidth> = row.cells[..3].iter().map(|cell| cell.width()).collect();
        assert_eq!(
            widths,
            [CellWidth::Wide, CellWidth::WideTail, CellWidth::Narrow]
        );
        assert_eq!(snap.cursor().col, 3);
    }

    // Exercises the rows that a snapshot copies around the view: those of
    // a paragraph that starts above the view, up to 499, and none of a
    // paragraph of more than 500 rows, which shows as with BDSM reset.
    // Simulates a long line printed in a narrow terminal.
    #[test]
    fn copies_the_rows_above_the_view_of_a_paragraph_it_shows() {
        let mut term = Terminal::new(4, 1);
        let mut snap = Snapshot::default();
        // Print a line of 500 rows: the snapshot holds all of them, and
        // shows the last one.
        term.advance("x".repeat(4 * 499 + 1).as_bytes());
        term.snapshot(&mut snap);
        assert_eq!((snap.rows.len(), snap.rows().len()), (500, 1));
        // Make the line 501 rows long: the snapshot holds the row it shows
        // alone.
        term.advance(b"xxxx");
        term.snapshot(&mut snap);
        assert_eq!((snap.rows.len(), snap.rows().len()), (1, 1));
    }

    // Exercises a preedit with directional formatting characters: they
    // never reach a cell, as in the grid, and take no column.
    // Simulates an input method that composes text with a right-to-left
    // override.
    #[test]
    fn drops_directional_formatting_characters_from_the_preedit() {
        let mut term = Terminal::new(6, 1);
        let mut snap = Snapshot::default();
        term.snapshot(&mut snap);
        // Lay two letters around an override, with the caret at the end.
        let preedit = "a\u{202e}b";
        snap.show_preedit(preedit, Some(preedit.len()..preedit.len()));
        assert_eq!(text(&snap.rows[0]), "ab    ");
        assert_eq!(snap.cursor().col, 2);
    }

    // Exercises a preedit that does not start on the second half of a wide
    // character, and clears a half that it leaves behind.
    // Simulates the cursor moved onto a wide character by the program.
    #[test]
    fn keeps_whole_wide_characters_around_the_preedit() {
        let mut term = Terminal::new(6, 1);
        let mut snap = Snapshot::default();
        // Print two wide characters and put the cursor on the second half
        // of the first one.
        term.advance("\u{65e5}\u{672c}\x1b[2G".as_bytes());
        term.snapshot(&mut snap);
        // Lay one letter: it starts on the first column and leaves the
        // second half of its wide character blank.
        snap.show_preedit("a", None);
        let row = &snap.rows[0];
        assert_eq!(text(row), "a \u{672c}  ");
        assert_eq!(row.cells[1], Cell::default());
    }

    // Exercises a row that held a preedit and left the view: the row that
    // takes over its memory is damaged once, when it comes in, and not again
    // in the snapshots after it.
    // Simulates composing on a row that a program then scrolls away.
    #[test]
    fn forgets_the_preedit_of_a_row_that_left() {
        let mut term = Terminal::new(4, 2);
        let mut snap = Snapshot::default();
        // Lay a preedit over the row of the cursor.
        term.snapshot(&mut snap);
        snap.show_preedit("x", Some(1..1));
        // Scroll both rows off, then scroll in two rows that take over
        // their memory.
        term.advance(b"\r\n\r\n");
        term.snapshot(&mut snap);
        term.advance(b"\r\na\r\nb");
        term.snapshot(&mut snap);
        assert!(snap.rows.iter().all(|row| row.damaged));
        // The next snapshot, with nothing changed, damages no row.
        term.snapshot(&mut snap);
        assert!(snap.rows.iter().all(|row| !row.damaged));
    }

    // Exercises a cursor outside the view: the preedit is not laid over a
    // row of the scrollback.
    // Simulates composing while the view is scrolled back.
    #[test]
    fn lays_no_preedit_while_the_cursor_is_out_of_view() {
        let mut term = Terminal::new(4, 2);
        let mut snap = Snapshot::default();
        // Fill the scrollback and scroll the view back.
        term.advance(b"a\r\nb\r\nc\r\nd");
        term.scroll_view_up(2);
        term.snapshot(&mut snap);
        // The preedit changes no row.
        snap.show_preedit("x", Some(1..1));
        assert!(snap.rows.iter().all(|row| underlined(row).is_empty()));
    }
}
