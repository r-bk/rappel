use crate::cell::Cell;
use unicode_segmentation::GraphemeCursor;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(crate) const MAX_CLUSTER_CHARS: usize = 32;

const VS16: char = '\u{fe0f}';
const REGIONAL_INDICATORS: core::ops::RangeInclusive<char> = '\u{1f1e6}'..='\u{1f1ff}';

pub(crate) fn width(c: char) -> Option<usize> {
    if (' '..='~').contains(&c) {
        return Some(1);
    }
    c.width().map(|w| w.min(2))
}

pub(crate) fn joins(cell: &Cell, c: char, scratch: &mut String) -> bool {
    if c < '\u{300}' && cell.base() < '\u{300}' && cell.rest().is_empty() {
        return false;
    }
    scratch.clear();
    scratch.push(cell.base());
    scratch.push_str(cell.rest());
    let at = scratch.len();
    scratch.push(c);
    let mut cursor = GraphemeCursor::new(at, scratch.len(), true);
    matches!(cursor.is_boundary(scratch, 0), Ok(false))
}

pub(crate) fn widens(cell: &Cell, c: char, scratch: &mut String) -> bool {
    if !cell.rest().is_empty() {
        return false;
    }
    if c == VS16 {
        scratch.clear();
        scratch.push(cell.base());
        scratch.push(VS16);
        return scratch.width() == 2;
    }
    REGIONAL_INDICATORS.contains(&cell.base()) && REGIONAL_INDICATORS.contains(&c)
}

#[cfg(test)]
mod tests {
    use super::{joins, widens, width};
    use crate::cell::{Cell, CellWidth, Style};

    fn cell(text: &str) -> Cell {
        let mut chars = text.chars();
        let mut cell = Cell::new(
            chars.next().unwrap_or(' '),
            Style::default(),
            CellWidth::Narrow,
        );
        for c in chars {
            cell.push_char(c);
        }
        cell
    }

    // Widths come from unicode-width per character, capped at two cells, and
    // controls have none.
    #[test]
    fn width_caps_at_two_cells() {
        // ASCII and a CJK ideograph.
        assert_eq!(width('a'), Some(1));
        assert_eq!(width('\u{4e00}'), Some(2));
        // A combining acute accent takes no cell of its own.
        assert_eq!(width('\u{301}'), Some(0));
        // KHMER SIGN BEYYAL is three cells wide in unicode-width.
        assert_eq!(width('\u{17d8}'), Some(2));
        // DEL and other controls have no width.
        assert_eq!(width('\u{7f}'), None);
    }

    // A character joins the cell before it when UAX #29 puts no boundary
    // between them.
    #[test]
    fn joins_follows_grapheme_boundaries() {
        let mut scratch = String::new();
        // Two ASCII letters never join.
        assert!(!joins(&cell("a"), 'b', &mut scratch));
        // A combining mark joins its base.
        assert!(joins(&cell("e"), '\u{301}', &mut scratch));
        // A zero width joiner and the emoji after it join an emoji.
        assert!(joins(&cell("\u{1f468}"), '\u{200d}', &mut scratch));
        assert!(joins(&cell("\u{1f468}\u{200d}"), '\u{1f469}', &mut scratch));
        // Two regional indicators make one flag, and a third starts a new one.
        assert!(joins(&cell("\u{1f1fa}"), '\u{1f1f8}', &mut scratch));
        assert!(!joins(
            &cell("\u{1f1fa}\u{1f1f8}"),
            '\u{1f1e9}',
            &mut scratch
        ));
    }

    // VS16 right after a base with an emoji presentation, and a second
    // regional indicator, make a narrow cell wide.
    #[test]
    fn widens_on_vs16_and_flags() {
        let mut scratch = String::new();
        // HEAVY BLACK HEART is narrow alone and wide with VS16.
        assert!(widens(&cell("\u{2764}"), '\u{fe0f}', &mut scratch));
        // A letter has no emoji presentation, so VS16 leaves it narrow.
        assert!(!widens(&cell("a"), '\u{fe0f}', &mut scratch));
        // VS15 never widens.
        assert!(!widens(&cell("\u{2764}"), '\u{fe0e}', &mut scratch));
        // The second regional indicator of a flag widens it.
        assert!(widens(&cell("\u{1f1fa}"), '\u{1f1f8}', &mut scratch));
        // VS16 after a combining mark is not right after the base.
        assert!(!widens(&cell("\u{2764}\u{301}"), '\u{fe0f}', &mut scratch));
    }
}
