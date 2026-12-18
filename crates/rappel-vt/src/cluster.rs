use crate::{cell::Cell, grid::Row};
use std::ops::Range;
use unicode_segmentation::GraphemeCursor;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(crate) const MAX_CLUSTER_CHARS: usize = 32;
const FIRST_LIMIT: usize = 64 << 10;
const BMP_CHARS: usize = 0x1_0000;
const HANGUL_SYLLABLE: &str = "\u{ac00}";
const INDIC_CONSONANT: &str = "\u{915}";

const VS16: char = '\u{fe0f}';

const ONE_CELL: [char; 80] = [
    '\u{ad}',
    '\u{605}',
    '\u{70f}',
    '\u{890}',
    '\u{891}',
    '\u{8e2}',
    '\u{9be}',
    '\u{9d7}',
    '\u{b3e}',
    '\u{b57}',
    '\u{bbe}',
    '\u{bd7}',
    '\u{cc0}',
    '\u{cc2}',
    '\u{cc7}',
    '\u{cc8}',
    '\u{cca}',
    '\u{ccb}',
    '\u{cd5}',
    '\u{cd6}',
    '\u{d3e}',
    '\u{d4e}',
    '\u{d57}',
    '\u{dcf}',
    '\u{ddf}',
    '\u{1715}',
    '\u{1734}',
    '\u{17a4}',
    '\u{17d8}',
    '\u{1b35}',
    '\u{1b3b}',
    '\u{1b3d}',
    '\u{1b43}',
    '\u{1b44}',
    '\u{1baa}',
    '\u{1bf2}',
    '\u{1bf3}',
    '\u{a8fa}',
    '\u{a953}',
    '\u{a9c0}',
    '\u{111c0}',
    '\u{111c2}',
    '\u{111c3}',
    '\u{11235}',
    '\u{1133e}',
    '\u{1134d}',
    '\u{11357}',
    '\u{113b8}',
    '\u{113c2}',
    '\u{113c5}',
    '\u{113c7}',
    '\u{113c8}',
    '\u{113c9}',
    '\u{113cf}',
    '\u{113d1}',
    '\u{114b0}',
    '\u{114bd}',
    '\u{115af}',
    '\u{116b6}',
    '\u{11930}',
    '\u{1193d}',
    '\u{1193f}',
    '\u{11941}',
    '\u{11a84}',
    '\u{11a85}',
    '\u{11a86}',
    '\u{11a87}',
    '\u{11a88}',
    '\u{11a89}',
    '\u{11d46}',
    '\u{11f02}',
    '\u{11f41}',
    '\u{1d165}',
    '\u{1d166}',
    '\u{1d16d}',
    '\u{1d16e}',
    '\u{1d16f}',
    '\u{1d170}',
    '\u{1d171}',
    '\u{1d172}',
];

pub(crate) struct Clusters {
    text: String,
    spans: Vec<Range<usize>>,
    limit: usize,
}

impl Clusters {
    pub(crate) fn new() -> Clusters {
        Clusters {
            text: String::new(),
            spans: Vec::new(),
            limit: FIRST_LIMIT,
        }
    }

    pub(crate) fn rest(&self, cell: &Cell) -> &str {
        self.span(cell)
            .and_then(|span| self.text.get(span))
            .unwrap_or("")
    }

    pub(crate) fn join(&mut self, cell: &mut Cell, c: char) {
        let start = self.text.len();
        if let Some(span) = self.span(cell) {
            self.text.extend_from_within(span);
        }
        self.text.push(c);
        if let Some(cluster) = self.add(start) {
            cell.set_cluster(cluster);
        }
    }

    pub(crate) fn keep_first(&mut self, cell: &mut Cell) {
        let Some(span) = self.span(cell) else {
            return;
        };
        let start = self.text.len();
        let mut at = span.start;
        while let Some(c) = self.text.get(at..span.end).and_then(|t| t.chars().next())
            && width(c) == Some(0)
        {
            if c != VS16 {
                self.text.extend_from_within(at..at + c.len_utf8());
            }
            at += c.len_utf8();
        }
        let cluster = if self.text.len() > start {
            self.add(start).unwrap_or(0)
        } else {
            0
        };
        cell.set_cluster(cluster);
    }

    pub(crate) fn full(&self) -> bool {
        self.size() > self.limit
    }

    pub(crate) fn size(&self) -> usize {
        self.text.len() + self.spans.len() * size_of::<Range<usize>>()
    }

    pub(crate) fn collect<'a>(&mut self, rows: impl Iterator<Item = &'a mut Row>) {
        let old = Clusters {
            text: std::mem::take(&mut self.text),
            spans: std::mem::take(&mut self.spans),
            limit: self.limit,
        };
        let mut cells = 0;
        for row in rows {
            cells += row.cells.len();
            for cell in row.cells.iter_mut().filter(|cell| cell.joined()) {
                let start = self.text.len();
                self.text.push_str(old.rest(cell));
                cell.set_cluster(self.add(start).unwrap_or(0));
            }
        }
        self.limit = FIRST_LIMIT.max(2 * self.size()).max(cells);
    }

    fn span(&self, cell: &Cell) -> Option<Range<usize>> {
        let index = usize::try_from(cell.cluster()).ok()?.checked_sub(1)?;
        self.spans.get(index).cloned()
    }

    fn add(&mut self, start: usize) -> Option<u32> {
        let Ok(cluster) = u32::try_from(self.spans.len() + 1) else {
            self.text.truncate(start);
            return None;
        };
        self.spans.push(start..self.text.len());
        Some(cluster)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    Simple,
    Joining,
    Other,
}

pub(crate) struct Chars {
    bits: Vec<u64>,
}

impl Chars {
    pub(crate) fn new() -> Chars {
        Chars { bits: Vec::new() }
    }

    #[inline]
    pub(crate) fn class(&mut self, c: char, scratch: &mut String) -> Class {
        if (' '..='~').contains(&c) {
            return Class::Simple;
        }
        if c as usize >= BMP_CHARS {
            return Class::Other;
        }
        class_of(self.entry(c, scratch))
    }

    #[inline]
    pub(crate) fn width_and_simple(
        &mut self,
        c: char,
        scratch: &mut String,
    ) -> (Option<usize>, bool) {
        if (' '..='~').contains(&c) {
            return (Some(1), true);
        }
        if c as usize >= BMP_CHARS {
            return (width(c), false);
        }
        let entry = self.entry(c, scratch);
        let width = (entry >> 2).checked_sub(1).map(|width| width as usize);
        (width, class_of(entry) == Class::Simple)
    }

    #[inline]
    fn entry(&mut self, c: char, scratch: &mut String) -> u64 {
        let index = c as usize;
        match self
            .bits
            .get(index / 16)
            .map(|bits| bits >> (index % 16 * 4) & 0b1111)
        {
            Some(entry) if entry & 0b11 != 0 => entry,
            _ => self.fill(c, scratch),
        }
    }

    #[cold]
    fn fill(&mut self, c: char, scratch: &mut String) -> u64 {
        let index = c as usize;
        let class = if !boundary("A", c, "", scratch) {
            Class::Joining
        } else if boundary(HANGUL_SYLLABLE, c, "", scratch)
            && boundary("", c, HANGUL_SYLLABLE, scratch)
            && boundary("", c, "A", scratch)
            && boundary("", c, INDIC_CONSONANT, scratch)
            && !boundary("", c, "\u{301}", scratch)
        {
            Class::Simple
        } else {
            Class::Other
        };
        if self.bits.is_empty() {
            self.bits = vec![0; BMP_CHARS / 16];
        }
        let class: u64 = match class {
            Class::Simple => 0b01,
            Class::Joining => 0b10,
            Class::Other => 0b11,
        };
        let width = width(c).map_or(0, |width| width as u64 + 1);
        let entry = width << 2 | class;
        self.bits[index / 16] |= entry << (index % 16 * 4);
        entry
    }
}

#[inline]
fn class_of(entry: u64) -> Class {
    match entry & 0b11 {
        0b01 => Class::Simple,
        0b10 => Class::Joining,
        _ => Class::Other,
    }
}

fn boundary(before: &str, c: char, after: &str, scratch: &mut String) -> bool {
    scratch.clear();
    scratch.push_str(before);
    scratch.push(c);
    let at = if after.is_empty() {
        before.len()
    } else {
        scratch.len()
    };
    scratch.push_str(after);
    let mut cursor = GraphemeCursor::new(at, scratch.len(), true);
    matches!(cursor.is_boundary(scratch, 0), Ok(true))
}

pub(crate) fn width(c: char) -> Option<usize> {
    if (' '..='~').contains(&c) || ONE_CELL.binary_search(&c).is_ok() {
        return Some(1);
    }
    c.width().map(|w| w.min(2))
}

pub(crate) fn joins(
    base: char,
    rest: &str,
    c: char,
    class: Class,
    scratch: &mut String,
    chars: &mut Chars,
) -> bool {
    match class {
        Class::Joining => {
            let last = rest.chars().next_back().unwrap_or(base);
            if chars.class(last, scratch) != Class::Other {
                return true;
            }
        }
        Class::Simple => {
            let last = rest.chars().next_back().unwrap_or(base);
            if chars.class(last, scratch) == Class::Simple {
                return false;
            }
        }
        Class::Other => {}
    }
    scratch.clear();
    scratch.push(base);
    scratch.push_str(rest);
    let at = scratch.len();
    scratch.push(c);
    let mut cursor = GraphemeCursor::new(at, scratch.len(), true);
    matches!(cursor.is_boundary(scratch, 0), Ok(false))
}

pub(crate) fn cluster_width(cluster: &str, scratch: &mut String) -> usize {
    let mut chars = cluster.chars();
    let Some(base) = chars.next() else {
        return 0;
    };
    if chars.next() == Some(VS16) && emoji_look(base, scratch) {
        return 2;
    }
    cluster.chars().filter_map(width).sum::<usize>().clamp(1, 2)
}

pub(crate) fn widens(base: char, rest: &str, c: char, width: usize, scratch: &mut String) -> bool {
    width > 0 || (c == VS16 && rest.is_empty() && emoji_look(base, scratch))
}

fn emoji_look(base: char, scratch: &mut String) -> bool {
    scratch.clear();
    scratch.push(base);
    scratch.push(VS16);
    scratch.width() == 2
}

#[cfg(test)]
mod tests {
    use super::{Chars, Class, Clusters, ONE_CELL, cluster_width, joins, widens, width};
    use crate::{
        bidi::Bidi,
        cell::{Cell, CellWidth, Style},
        command::RowMarks,
        grid::Row,
    };
    use std::ops::Range;
    use unicode_segmentation::GraphemeCursor;
    use unicode_width::UnicodeWidthChar;

    fn split(text: &str) -> (char, &str) {
        let mut chars = text.chars();
        let base = chars.next().unwrap_or(' ');
        (base, chars.as_str())
    }

    fn joins_text(text: &str, c: char) -> bool {
        let (base, rest) = split(text);
        let (mut scratch, mut chars) = (String::new(), Chars::new());
        let class = chars.class(c, &mut scratch);
        joins(base, rest, c, class, &mut scratch, &mut chars)
    }

    fn joins_by_uax29(text: &str, c: char) -> bool {
        let mut joined = text.to_owned();
        joined.push(c);
        let mut cursor = GraphemeCursor::new(text.len(), joined.len(), true);
        matches!(cursor.is_boundary(&joined, 0), Ok(false))
    }

    fn widens_text(text: &str, c: char) -> bool {
        let (base, rest) = split(text);
        widens(base, rest, c, width(c).unwrap_or(0), &mut String::new())
    }

    fn row(cells: Vec<Cell>) -> Row {
        Row {
            id: 0,
            cells,
            wrapped: false,
            marks: RowMarks::default(),
            bidi: Bidi::default(),
            damaged: false,
            changed: 0,
            written: u16::MAX,
        }
    }

    // Widths come from unicode-width per character, except where glibc's
    // wcwidth gives one cell and unicode-width another, and controls have
    // none.
    #[test]
    fn width_follows_unicode_width_and_glibc() {
        // ASCII and a CJK ideograph.
        assert_eq!(width('a'), Some(1));
        assert_eq!(width('\u{4e00}'), Some(2));
        // A combining acute accent takes no cell of its own.
        assert_eq!(width('\u{301}'), Some(0));
        // The Bengali vowel sign AA and the soft hyphen, which unicode-width
        // gives no width, and KHMER SIGN BEYYAL, which it gives three cells,
        // take the one cell that glibc gives them.
        assert_eq!(width('\u{9be}'), Some(1));
        assert_eq!(width('\u{ad}'), Some(1));
        assert_eq!(width('\u{17d8}'), Some(1));
        // DEL and other controls have no width.
        assert_eq!(width('\u{7f}'), None);
    }

    // The table of glibc's widths is sorted, so that a binary search finds
    // each of its characters, and holds only characters to which
    // unicode-width gives other than one cell.
    #[test]
    fn one_cell_holds_only_where_unicode_width_differs() {
        assert!(ONE_CELL.is_sorted_by(|a, b| a < b));
        for c in ONE_CELL {
            assert_ne!(c.width(), Some(1), "{c:?}");
        }
    }

    // A character joins the cell before it when UAX #29 puts no boundary
    // between them.
    #[test]
    fn joins_follows_grapheme_boundaries() {
        // Two ASCII letters never join.
        assert!(!joins_text("a", 'b'));
        // A combining mark joins its base.
        assert!(joins_text("e", '\u{301}'));
        // A zero width joiner and the emoji after it join an emoji.
        assert!(joins_text("\u{1f468}", '\u{200d}'));
        assert!(joins_text("\u{1f468}\u{200d}", '\u{1f469}'));
        // Two regional indicators make one flag, and a third starts a new one.
        assert!(joins_text("\u{1f1fa}", '\u{1f1f8}'));
        assert!(!joins_text("\u{1f1fa}\u{1f1f8}", '\u{1f1e9}'));
    }

    // The shortcuts of joins agree with UAX #29 for every character of the
    // Basic Multilingual Plane after a cluster of each grapheme category,
    // and for characters of each category after every character of the
    // plane.
    // Simulates any such character printed after letters, ideographs,
    // controls, prefixes, Hangul jamo and syllables, flags, emoji
    // sequences, a lone joiner, combining and spacing marks, and Indic
    // conjuncts, and such characters printed after any one.
    #[test]
    fn joins_agrees_with_uax29_on_the_bmp() {
        const CLUSTERS: [&str; 21] = [
            "a",
            "\u{ad}",
            "\u{200b}",
            "\u{a9}\u{200d}",
            "\u{4e00}",
            "\u{600}",
            "\u{1100}",
            "\u{1160}",
            "\u{11a8}",
            "\u{ac00}",
            "\u{ac01}",
            "\u{1f1e6}",
            "\u{1f1e6}\u{1f1e7}",
            "\u{1f600}",
            "\u{1f600}\u{200d}",
            "\u{200d}",
            "e\u{301}",
            "\u{915}\u{903}",
            "\u{915}",
            "\u{915}\u{94d}",
            "\u{915}\u{94d}\u{300}",
        ];
        const NEXT: [char; 15] = [
            'a', '\u{301}', '\u{200d}', '\u{903}', '\u{915}', '\u{4e00}', '\u{1100}', '\u{1160}',
            '\u{11a8}', '\u{ac00}', '\u{ac01}', '\u{a9}', '\u{2764}', '\u{ad}', '\u{600}',
        ];
        let (mut scratch, mut chars) = (String::new(), Chars::new());
        let printable = || ('\u{20}'..='\u{ffff}').filter(|c| width(*c).is_some());
        for c in printable() {
            // Print every character after each cluster, and compare joins,
            // with its shortcuts, to the cursor alone.
            for cluster in CLUSTERS {
                let (base, rest) = split(cluster);
                let class = chars.class(c, &mut scratch);
                let joined = joins(base, rest, c, class, &mut scratch, &mut chars);
                assert_eq!(joined, joins_by_uax29(cluster, c), "{cluster:?} {c:?}");
            }
            // End a cluster with every character, alone and after an Indic
            // conjunct, and print each sample character after it.
            for cluster in [c.to_string(), format!("\u{915}\u{94d}{c}")] {
                let (base, rest) = split(&cluster);
                for next in NEXT {
                    let class = chars.class(next, &mut scratch);
                    let joined = joins(base, rest, next, class, &mut scratch, &mut chars);
                    assert_eq!(
                        joined,
                        joins_by_uax29(&cluster, next),
                        "{cluster:?} {next:?}"
                    );
                }
            }
        }
    }

    // Two precomposed Hangul syllables never join, so the syllables are
    // simple, while each jamo, which joins a syllable on one side, is of the
    // other class.
    // Simulates Korean text, and the jamo that compose a syllable.
    #[test]
    fn hangul_syllables_are_simple_and_jamo_other() {
        let (mut scratch, mut chars) = (String::new(), Chars::new());
        // A syllable of a consonant and a vowel, and one with a final
        // consonant too.
        for c in ['\u{ac00}', '\u{ac01}'] {
            assert_eq!(chars.class(c, &mut scratch), Class::Simple, "{c:?}");
        }
        // A leading consonant, a vowel and a trailing consonant.
        for c in ['\u{1100}', '\u{1161}', '\u{11a8}'] {
            assert_eq!(chars.class(c, &mut scratch), Class::Other, "{c:?}");
        }
    }

    // The table gives each character the width of unicode-width and the
    // same class, whichever call learns the character first: the one for
    // its width and whether it is simple, or the one for its class.
    // Simulates every character printed for the first time, and again.
    #[test]
    fn chars_keep_the_width_and_the_class() {
        let mut scratch = String::new();
        let (mut by_width, mut by_class) = (Chars::new(), Chars::new());
        for c in '\u{0}'..=char::MAX {
            // Ask one table for the width and whether the character is
            // simple first, and the other for the class.
            let (first, simple) = by_width.width_and_simple(c, &mut scratch);
            assert_eq!(first, width(c), "{c:?}");
            let class = by_class.class(c, &mut scratch);
            assert_eq!(simple, class == Class::Simple, "{c:?}");
            // Ask each table for what the other learned first, then the
            // first table for the width and whether it is simple again.
            let both = (width(c), simple);
            assert_eq!(by_class.width_and_simple(c, &mut scratch), both, "{c:?}");
            assert_eq!(by_width.class(c, &mut scratch), class, "{c:?}");
            assert_eq!(by_width.width_and_simple(c, &mut scratch), both, "{c:?}");
        }
    }

    // A character with a width that joins a narrow cell makes it wide, and
    // so does VS16 right after a base with an emoji presentation.
    #[test]
    fn widens_on_a_width_and_on_vs16() {
        // HEAVY BLACK HEART is narrow alone and wide with VS16.
        assert!(widens_text("\u{2764}", '\u{fe0f}'));
        // A letter has no emoji presentation, so VS16 leaves it narrow.
        assert!(!widens_text("a", '\u{fe0f}'));
        // VS15 never widens.
        assert!(!widens_text("\u{2764}", '\u{fe0e}'));
        // The second regional indicator of a flag widens it.
        assert!(widens_text("\u{1f1fa}", '\u{1f1f8}'));
        // VS16 after a combining mark is not right after the base.
        assert!(!widens_text("\u{2764}\u{301}", '\u{fe0f}'));
        // A spacing vowel sign widens the Devanagari letter KA, and a
        // virama, which has no width, does not.
        assert!(widens_text("\u{915}", '\u{93e}'));
        assert!(!widens_text("\u{915}", '\u{94d}'));
        // The letter after the virama widens the conjunct.
        assert!(widens_text("\u{915}\u{94d}", '\u{937}'));
    }

    // A cluster takes the sum of the widths of its characters, at least one
    // cell and at most two, and two cells when VS16 asks for the emoji look
    // of its first character.
    #[test]
    fn cluster_width_adds_up_the_characters() {
        let mut scratch = String::new();
        let mut width_of = |cluster: &str| cluster_width(cluster, &mut scratch);
        // A letter with an accent, and one with VS16.
        assert_eq!(width_of("e\u{301}"), 1);
        assert_eq!(width_of("a\u{fe0f}"), 1);
        // A heart with VS16, and with VS15.
        assert_eq!(width_of("\u{2764}\u{fe0f}"), 2);
        assert_eq!(width_of("\u{2764}\u{fe0e}"), 1);
        // A Devanagari letter with a vowel sign, a conjunct, a flag, and a
        // family of three joined by U+200D.
        assert_eq!(width_of("\u{915}\u{93e}"), 2);
        assert_eq!(width_of("\u{915}\u{94d}\u{937}"), 2);
        assert_eq!(width_of("\u{1f1fa}\u{1f1f8}"), 2);
        assert_eq!(width_of("\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}"), 2);
        // A lone combining accent.
        assert_eq!(width_of("\u{301}"), 1);
    }

    // Each join gives a cell the text it had plus the new character, and a
    // cell that joined nothing has no text past its base.
    // Simulates an accent, then a second one, joined to a letter.
    #[test]
    fn join_appends_to_the_text_of_a_cell() {
        let mut clusters = Clusters::new();
        let mut cell = Cell::new('e', Style::default(), CellWidth::Narrow);
        // A cell with no joined characters.
        assert_eq!(clusters.rest(&cell), "");
        assert!(!cell.joined());
        // Join an acute accent, then a dot above.
        clusters.join(&mut cell, '\u{301}');
        assert_eq!(clusters.rest(&cell), "\u{301}");
        clusters.join(&mut cell, '\u{307}');
        assert_eq!(clusters.rest(&cell), "\u{301}\u{307}");
        assert!(cell.joined());
    }

    // Keeping the first cell of a cluster leaves the characters without a
    // width right after the first one, without VS16, and drops the rest
    // from the first character with a width on.
    // Simulates the first cells of a conjunct, a heart with VS16, a keycap
    // and a flag that lost their second cells.
    #[test]
    fn keep_first_keeps_what_fills_one_cell() {
        let mut clusters = Clusters::new();
        let mut kept = |text: &str| {
            // Join the characters after the first one, then keep the first
            // cell.
            let (base, rest) = split(text);
            let mut cell = Cell::new(base, Style::default(), CellWidth::Wide);
            rest.chars().for_each(|c| clusters.join(&mut cell, c));
            clusters.keep_first(&mut cell);
            format!("{base}{}", clusters.rest(&cell))
        };
        assert_eq!(kept("\u{915}\u{94d}\u{937}"), "\u{915}\u{94d}");
        assert_eq!(kept("\u{2764}\u{fe0f}"), "\u{2764}");
        assert_eq!(kept("#\u{fe0f}\u{20e3}"), "#\u{20e3}");
        assert_eq!(kept("\u{1f1fa}\u{1f1f8}"), "\u{1f1fa}");
    }

    // A collection keeps the text of every cell in the rows it walks, drops
    // the text that no cell holds, and raises the limit past what it kept,
    // text and spans, and past the cells walked.
    // Simulates a cell overwritten after it joined an accent.
    #[test]
    fn collect_keeps_the_text_of_the_cells() {
        let mut clusters = Clusters::new();
        let mut kept = Cell::new('a', Style::default(), CellWidth::Narrow);
        let mut dropped = Cell::new('o', Style::default(), CellWidth::Narrow);
        // Join accents to both cells, then overwrite the second one.
        clusters.join(&mut dropped, '\u{308}');
        clusters.join(&mut kept, '\u{301}');
        clusters.join(&mut kept, '\u{302}');
        dropped = Cell::new('x', Style::default(), CellWidth::Narrow);
        let mut rows = [row(vec![dropped, kept])];
        // Collect: only the text of the first cell is left.
        clusters.collect(rows.iter_mut());
        assert_eq!(clusters.rest(&rows[0].cells[1]), "\u{301}\u{302}");
        assert_eq!(clusters.rest(&rows[0].cells[0]), "");
        assert_eq!(clusters.text, "\u{301}\u{302}");
        assert_eq!(clusters.spans.len(), 1);
        assert_eq!(clusters.size(), 4 + size_of::<Range<usize>>());
        // A wide grid raises the limit to the number of its cells.
        let mut wide = [row(vec![Cell::default(); 100_000])];
        clusters.collect(wide.iter_mut());
        assert_eq!(clusters.limit, 100_000);
    }
}
