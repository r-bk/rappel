use rappel_vt::{Attrs, CellWidth, Color, Snapshot, SnapshotRow, Style, Terminal};

#[derive(Debug, PartialEq, Eq)]
enum Shown {
    Narrow(String),
    Wide(String),
    Tail,
    Pad,
}

use Shown::{Pad, Tail};

const LINK: &str = "\x1b]8;;http://example.com\x1b\\";
const FAMILY: &str = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";

fn narrow(text: &str) -> Shown {
    Shown::Narrow(text.to_owned())
}

fn wide(text: &str) -> Shown {
    Shown::Wide(text.to_owned())
}

fn term(cols: u16, rows: u16, input: &str) -> Terminal {
    let mut term = Terminal::new(cols, rows);
    term.advance(input.as_bytes());
    term
}

fn snapshot(term: &mut Terminal) -> Snapshot {
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    snap
}

fn row(term: &mut Terminal, r: usize) -> Vec<Shown> {
    let snap = snapshot(term);
    let row = &snap.rows()[r];
    row.cells()
        .iter()
        .enumerate()
        .map(|(c, cell)| {
            let mut text = String::new();
            row.push_text(c, &mut text);
            match cell.width() {
                CellWidth::Narrow => Shown::Narrow(text),
                CellWidth::Wide => Shown::Wide(text),
                CellWidth::WideTail => Tail,
                CellWidth::WrapPad => Pad,
            }
        })
        .collect()
}

fn wrapped(term: &mut Terminal, r: usize) -> bool {
    snapshot(term).rows()[r].wrapped()
}

fn style(term: &mut Terminal, r: usize, c: usize) -> Style {
    *snapshot(term).rows()[r].cells()[c].style()
}

fn cursor(term: &mut Terminal) -> (u16, u16) {
    let cursor = snapshot(term).cursor();
    (cursor.row, cursor.col)
}

fn text(term: &mut Terminal) -> String {
    let snap = snapshot(term);
    let rows: Vec<String> = snap
        .rows()
        .iter()
        .map(|row| {
            let mut text = String::new();
            (0..row.cells().len()).for_each(|c| row.push_text(c, &mut text));
            text.trim_end().to_owned()
        })
        .collect();
    rows.join("\n").trim_end().to_owned()
}

fn linked(term: &mut Terminal, r: u16, c: u16) -> bool {
    term.link_at(r, c).is_some_and(|link| link.declared)
}

fn damaged(term: &mut Terminal, snap: &mut Snapshot) -> Vec<bool> {
    term.snapshot(snap);
    snap.rows().iter().map(SnapshotRow::damaged).collect()
}

// Exercises a zero width joiner with nothing before it: it is dropped, the
// cursor stays and the row is not damaged.
// Simulates a stray U+200D at the start of the screen, as Ghostty's test
// "zero-width character at start" does.
#[test]
fn a_zero_width_joiner_at_the_start_prints_nothing() {
    // A snapshot takes the blank screen.
    let mut term = Terminal::new(80, 80);
    let mut snap = Snapshot::default();
    damaged(&mut term, &mut snap);
    // The joiner changes nothing.
    term.advance("\u{200d}".as_bytes());
    assert!(!damaged(&mut term, &mut snap)[0]);
    assert_eq!(cursor(&mut term), (0, 0));
    assert_eq!(row(&mut term, 0)[..1], [narrow(" ")]);
}

// Exercises a mark printed while the cursor waits to wrap: it joins the
// letter in the last column, with mode 2027 reset.
// Simulates a combining low line after a row that ends in a letter, as
// Ghostty's test "zero-width character attaches to pending wrap cell" does.
#[test]
fn a_mark_in_the_pending_wrap_joins_the_last_letter() {
    let mut term = term(2, 2, "\x1b[?2027lx\u{e5}\u{332}");
    assert_eq!(row(&mut term, 0), [narrow("x"), narrow("\u{e5}\u{332}")]);
    assert_eq!(cursor(&mut term), (0, 1));
}

// Exercises the cap on the characters of a cell with mode 2027 reset: the
// marks past it are dropped. Ghostty keeps the first code point and 64 more,
// rappel 32 in all.
// Simulates a letter followed by a flood of accents, as Ghostty's test "caps
// zero-width codepoints attached to one cell" does.
#[test]
fn zero_width_characters_stop_at_the_cap_of_a_cell() {
    // A letter and 256 accents arrive.
    let input = format!("\x1b[?2027lA{}", "\u{301}".repeat(256));
    let mut term = term(2, 2, &input);
    // The cell keeps the letter and 31 accents.
    let kept = format!("A{}", "\u{301}".repeat(31));
    assert_eq!(row(&mut term, 0), [narrow(&kept), narrow(" ")]);
}

// Exercises a wide character: it takes its cell and the tail after it, and
// the cursor moves two columns.
// Simulates an emoji at the start of a row, as Ghostty's test "print wide
// char" does.
#[test]
fn a_wide_character_takes_two_cells() {
    let mut term = term(80, 80, "\u{1f600}");
    assert_eq!(cursor(&mut term), (0, 2));
    assert_eq!(
        row(&mut term, 0)[..3],
        [wide("\u{1f600}"), Tail, narrow(" ")]
    );
}

// Exercises a wide character in the last column: the column becomes a pad
// and the character moves to the next row, which damages both rows.
// Simulates an emoji at the right margin, as Ghostty's test "print wide char
// at edge creates spacer head" does.
#[test]
fn a_wide_character_in_the_last_column_wraps_after_a_pad() {
    // A snapshot takes the blank screen.
    let mut term = Terminal::new(10, 10);
    let mut snap = Snapshot::default();
    damaged(&mut term, &mut snap);
    // The emoji goes to the last column of the first row.
    term.advance("\x1b[1;10H\u{1f600}".as_bytes());
    assert_eq!(damaged(&mut term, &mut snap)[..3], [true, true, false]);
    assert_eq!(row(&mut term, 0)[9], Pad);
    assert!(wrapped(&mut term, 0));
    assert_eq!(row(&mut term, 1)[..2], [wide("\u{1f600}"), Tail]);
    assert_eq!(cursor(&mut term), (1, 2));
}

// Exercises a wide character in a terminal asked for one column: rappel
// gives it two columns, so the emoji fills the row and the cursor waits to
// wrap. Ghostty keeps one column, prints a blank in place of the emoji and
// waits to wrap.
// Simulates an emoji in the narrowest window, as Ghostty's tests "print wide
// char with 1-column width" and "print wide char in single-width terminal"
// do.
#[test]
fn a_terminal_asked_for_one_column_fits_a_wide_character() {
    // The terminal takes two columns, and the emoji fills them.
    let mut term = term(1, 80, "\u{1f600}");
    assert_eq!(term.cols(), 2);
    assert_eq!(row(&mut term, 0), [wide("\u{1f600}"), Tail]);
    assert_eq!(cursor(&mut term), (0, 1));
    // The cursor waits to wrap: a letter goes to the next row.
    term.advance(b"z");
    assert_eq!(row(&mut term, 1)[0], narrow("z"));
}

// Exercises a letter written over a wide character: the tail becomes a
// blank, and only that row is damaged.
// Simulates a program that overwrites an emoji, as Ghostty's test "print
// over wide char at 0,0" does.
#[test]
fn writing_over_a_wide_character_blanks_its_tail() {
    // The emoji takes the first two cells.
    let mut term = term(80, 80, "\u{1f600}");
    let mut snap = Snapshot::default();
    damaged(&mut term, &mut snap);
    // The letter goes over it.
    term.advance(b"\x1b[1;1HA");
    assert_eq!(damaged(&mut term, &mut snap)[..2], [true, false]);
    assert_eq!(row(&mut term, 0)[..2], [narrow("A"), narrow(" ")]);
    assert_eq!(cursor(&mut term), (0, 1));
}

// Exercises a letter written over a wide character in the first column of
// the second row: the wide character that ends the row above keeps its
// tail.
// Simulates two rows of CJK text and a correction at the start of the
// second, as Ghostty's test "print over wide char at col 0 corrupts previous
// row" does.
#[test]
fn writing_over_a_wide_character_in_the_first_column_keeps_the_row_above() {
    // Ten CJK characters fill both rows.
    let mut term = term(10, 3, &"\u{4e2d}".repeat(10));
    // The letter replaces the first one of the second row.
    term.advance(b"\x1b[2;1HA");
    assert_eq!(row(&mut term, 1)[..2], [narrow("A"), narrow(" ")]);
    assert_eq!(row(&mut term, 0)[8..], [wide("\u{4e2d}"), Tail]);
}

// Exercises a letter written over the tail of a wide character: the wide
// character becomes a blank.
// Simulates a program that writes over the right half of a CJK character,
// as Ghostty's test "print over wide spacer tail" does.
#[test]
fn writing_over_a_wide_tail_blanks_its_character() {
    let mut term = term(5, 5, "\u{6a4b}\x1b[1;2HX");
    assert_eq!(row(&mut term, 0)[..2], [narrow(" "), narrow("X")]);
    assert_eq!(text(&mut term), " X");
}

// Exercises a plain letter written over a bold wide character: neither of
// its cells keeps the bold style.
// Simulates a status line redrawn without styles, as Ghostty's test "print
// over wide char with bold" does.
#[test]
fn writing_over_a_bold_wide_character_drops_its_style() {
    let mut term = term(80, 80, "\x1b[1m\u{1f600}\x1b[1;1H\x1b[0mA");
    assert_eq!(style(&mut term, 0, 0), Style::default());
    assert_eq!(style(&mut term, 0, 1), Style::default());
}

// Exercises a plain letter written over a wide character with a background
// color: the letter takes the plain style, and the blank that replaces the
// tail keeps the background color and nothing else. VTE keeps the whole
// style of that cell, and Ghostty drops the color from both cells.
// Simulates a highlighted emoji redrawn without styles, as Ghostty's test
// "print over wide char with bg color" does.
#[test]
fn writing_over_a_colored_wide_character_keeps_the_color_of_its_tail() {
    let mut term = term(80, 80, "\x1b[48;2;255;0;0m\u{1f600}\x1b[1;1H\x1b[0mA");
    assert_eq!(style(&mut term, 0, 0), Style::default());
    let tail = style(&mut term, 0, 1);
    assert_eq!(tail.bg, Color::Rgb(255, 0, 0));
    assert_eq!((tail.fg, tail.attrs), (Color::Default, Attrs::default()));
}

// Exercises an emoji sequence with mode 2027 reset: each emoji takes two
// cells, and the joiner after it joins its cell.
// Simulates a family emoji printed for a program that turned grapheme
// clusters off, as Ghostty's test "print multicodepoint grapheme, disabled
// mode 2027" does.
#[test]
fn mode_2027_off_gives_each_emoji_of_a_sequence_its_cells() {
    let mut term = term(80, 80, &format!("\x1b[?2027l{FAMILY}"));
    assert_eq!(
        row(&mut term, 0)[..6],
        [
            wide("\u{1f468}\u{200d}"),
            Tail,
            wide("\u{1f469}\u{200d}"),
            Tail,
            wide("\u{1f467}"),
            Tail,
        ]
    );
    assert_eq!(cursor(&mut term), (0, 6));
}

// Exercises a mark printed with mode 2027 set after a zero width space that
// joined a letter while the mode was reset: the mark comes after an escape
// sequence, which ends the cluster in rappel, so it joins nothing and is
// dropped. Ghostty keeps it.
// Simulates a program that turns grapheme clusters on in the middle of a
// word, as Ghostty's test "enabling grapheme mode handles stored breaks"
// does.
#[test]
fn a_mark_after_a_zero_width_space_is_dropped() {
    // The zero width space joins the letter while the mode is reset.
    let mut term = term(5, 1, "\x1b[?2027la\u{200b}");
    // The mark comes after the mode is set again.
    term.advance("\x1b[?2027h\u{301}".as_bytes());
    assert_eq!(row(&mut term, 0)[..2], [narrow("a\u{200b}"), narrow(" ")]);
    assert_eq!(cursor(&mut term), (0, 1));
}

// Exercises the column after each cluster: the cursor moves by the cells the
// cluster takes.
// Simulates the clusters of Ghostty's test "graphemeWidth parity" and of the
// tests "grapheme width: variation selectors", "grapheme width: emoji
// sequences" and "grapheme width: segmentation" of its grapheme.zig, each
// printed alone at the start of a row.
#[test]
fn clusters_move_the_cursor_by_their_cells() {
    let cases = [
        ("\u{2764}\u{fe0f}", 2),
        ("#\u{fe0f}", 2),
        ("x\u{fe0f}", 1),
        ("x\u{fe0f}\u{fe0f}", 1),
        ("#\u{fe0e}", 1),
        // Ghostty narrows the watch on VS15, rappel keeps it wide (Decisions
        // of the Unicode plan).
        ("\u{231a}\u{fe0e}", 2),
        ("\u{231a}\u{fe0e}\u{fe0f}", 2),
        ("\u{1f3f4}\u{200d}\u{2620}\u{fe0f}", 2),
        (FAMILY, 2),
        ("#\u{fe0f}\u{20e3}", 2),
        ("1\u{20e3}", 1),
        ("\u{1f44b}\u{1f3ff}", 2),
        // Ghostty gives the lone regional indicator after the flag two cells,
        // rappel one (Decisions of the Unicode plan).
        ("\u{1f1e6}\u{1f1e7}\u{1f1e8}", 3),
        // Ghostty gives a lone regional indicator two cells, rappel one.
        ("\u{1f1e8}", 1),
        ("a", 1),
        ("ab", 2),
        ("\u{301}\u{302}", 0),
    ];
    for (input, cols) in cases {
        let mut term = term(80, 5, input);
        assert_eq!(cursor(&mut term), (0, cols), "{input:?}");
    }
}

// Exercises VS16 with mode 2027 reset: it joins the heart, which stays
// narrow.
// Simulates a heart with the emoji selector for a program that turned
// grapheme clusters off, as Ghostty's test "VS16 doesn't make character with
// 2027 disabled" does.
#[test]
fn vs16_with_mode_2027_off_joins_without_widening() {
    let mut term = term(5, 5, "\x1b[?2027l\u{2764}\u{fe0f}");
    assert_eq!(row(&mut term, 0)[0], narrow("\u{2764}\u{fe0f}"));
    assert_eq!(cursor(&mut term), (0, 1));
}

// Exercises the damage of the row when VS16 joins a heart with mode 2027
// reset: the text of its cell changes, so the row is damaged.
// Simulates the redraw after the selector, as Ghostty's test "ignored VS16
// doesn't mark dirty" does. Ghostty keeps the selector too, but does not
// mark the row dirty.
#[test]
fn vs16_with_mode_2027_off_damages_the_row() {
    // The heart damages the row.
    let mut term = term(5, 5, "\x1b[?2027l\u{2764}");
    let mut snap = Snapshot::default();
    assert!(damaged(&mut term, &mut snap)[0]);
    // The selector joins the heart, which damages the row again.
    term.advance("\u{fe0f}".as_bytes());
    assert!(damaged(&mut term, &mut snap)[0]);
}

// Exercises VS16 after a letter without an emoji look, with mode 2027 reset:
// it joins the letter, which stays narrow. Ghostty drops the selector.
// Simulates a stray selector, as Ghostty's test "print invalid VS16
// non-grapheme" does.
#[test]
fn invalid_vs16_with_mode_2027_off_joins_its_letter() {
    let mut term = term(80, 80, "\x1b[?2027lx\u{fe0f}");
    assert_eq!(row(&mut term, 0)[..2], [narrow("x\u{fe0f}"), narrow(" ")]);
    assert_eq!(cursor(&mut term), (0, 1));
}

// Exercises the damage of the row when VS16 joins a letter without an emoji
// look, with mode 2027 reset: the text of its cell changes, so the row is
// damaged.
// Simulates the redraw after a stray selector, as Ghostty's test "invalid
// VS16 doesn't mark dirty" does. Ghostty drops the selector and does not mark
// the row dirty.
#[test]
fn invalid_vs16_with_mode_2027_off_damages_the_row() {
    // The letter damages the row.
    let mut term = term(5, 5, "\x1b[?2027lx");
    let mut snap = Snapshot::default();
    assert!(damaged(&mut term, &mut snap)[0]);
    // The selector joins the letter, which damages the row again.
    term.advance("\u{fe0f}".as_bytes());
    assert!(damaged(&mut term, &mut snap)[0]);
}

// Exercises VS16 after the last character of an emoji sequence: it stays in
// the cluster, which takes two cells.
// Simulates the pirate flag, as Ghostty's test "variation selectors apply to
// preceding codepoint" does.
#[test]
fn a_selector_at_the_end_of_an_emoji_sequence_stays_in_its_cluster() {
    let mut term = term(5, 5, "\u{1f3f4}\u{200d}\u{2620}\u{fe0f}");
    assert_eq!(
        row(&mut term, 0)[..2],
        [wide("\u{1f3f4}\u{200d}\u{2620}\u{fe0f}"), Tail]
    );
}

// Exercises an emoji sequence with mode 2027 set: it takes one wide cell.
// Simulates a family emoji, as Ghostty's test "print multicodepoint
// grapheme, mode 2027" does.
#[test]
fn an_emoji_sequence_takes_one_wide_cell() {
    let mut term = term(80, 80, FAMILY);
    assert_eq!(row(&mut term, 0)[..3], [wide(FAMILY), Tail, narrow(" ")]);
    assert_eq!(cursor(&mut term), (0, 2));
}

// Exercises VS15 after the number sign: it joins the sign, which stays
// narrow.
// Simulates the text form of a keycap base, as Ghostty's test "keypad
// sequence VS15" does.
#[test]
fn vs15_after_a_number_sign_joins_it() {
    let mut term = term(80, 80, "#\u{fe0e}");
    assert_eq!(row(&mut term, 0)[..2], [narrow("#\u{fe0e}"), narrow(" ")]);
    assert_eq!(cursor(&mut term), (0, 1));
}

// Exercises VS16 after the number sign: the sign has an emoji look, so the
// cluster takes two cells.
// Simulates the emoji form of a keycap base, as Ghostty's test "keypad
// sequence VS16" does.
#[test]
fn vs16_after_a_number_sign_widens_it() {
    let mut term = term(80, 80, "#\u{fe0f}");
    assert_eq!(row(&mut term, 0)[..2], [wide("#\u{fe0f}"), Tail]);
    assert_eq!(cursor(&mut term), (0, 2));
}

// Exercises a skin tone after an emoji: it joins the emoji, in one wide
// cell.
// Simulates a waving hand with a dark skin tone, as Ghostty's test
// "Fitzpatrick skin tone next valid base" does.
#[test]
fn a_skin_tone_joins_a_waving_hand() {
    let mut term = term(80, 80, "\u{1f44b}\u{1f3ff}");
    assert_eq!(row(&mut term, 0)[..2], [wide("\u{1f44b}\u{1f3ff}"), Tail]);
    assert_eq!(cursor(&mut term), (0, 2));
}

// Exercises a skin tone after a quote: it joins the quote, as UAX #29 joins
// any character with a skin tone after it, and the cluster takes the two
// cells that the widths add up to. Ghostty breaks the cluster there and gives
// the skin tone two cells of its own, four cells in all.
// Simulates a skin tone between quotes, as Ghostty's test "Fitzpatrick skin
// tone next to non-base" does.
#[test]
fn a_skin_tone_joins_a_quote() {
    let mut term = term(80, 80, "\"\u{1f3ff}\"");
    assert_eq!(
        row(&mut term, 0)[..3],
        [wide("\"\u{1f3ff}"), Tail, narrow("\"")]
    );
    assert_eq!(cursor(&mut term), (0, 3));
}

// Exercises the damage of the row while an emoji sequence arrives: each code
// point changes the cell, so each damages the row.
// Simulates a family emoji that arrives one code point at a time, as
// Ghostty's test "multicodepoint grapheme marks dirty on every codepoint"
// does.
#[test]
fn each_code_point_of_an_emoji_sequence_damages_the_row() {
    // A snapshot takes the blank screen.
    let mut term = Terminal::new(80, 80);
    let mut snap = Snapshot::default();
    damaged(&mut term, &mut snap);
    // Each code point damages the row.
    for c in FAMILY.chars() {
        term.advance(c.to_string().as_bytes());
        assert!(damaged(&mut term, &mut snap)[0], "{c:?}");
    }
    assert_eq!(cursor(&mut term), (0, 2));
}

// Exercises VS15 after a wide emoji: it joins the emoji, which stays wide.
// Ghostty narrows it to one cell and moves the cursor back; rappel keeps the
// width, as glibc's wcwidth and VTE do (Decisions of the Unicode plan).
// Simulates an umbrella with the text selector, as Ghostty's test "VS15 to
// make narrow character" does.
#[test]
fn vs15_keeps_an_umbrella_wide() {
    // The umbrella takes two cells.
    let mut term = term(5, 5, "\u{2614}");
    assert_eq!(cursor(&mut term), (0, 2));
    // The selector joins it, and the cursor stays.
    term.advance("\u{fe0e}".as_bytes());
    assert_eq!(row(&mut term, 0)[..2], [wide("\u{2614}\u{fe0e}"), Tail]);
    assert_eq!(cursor(&mut term), (0, 2));
}

// Exercises VS15 after a narrow emoji: it joins the emoji, which stays
// narrow.
// Simulates a thunder cloud with the text selector, as Ghostty's test "VS15
// on already narrow emoji" does.
#[test]
fn vs15_on_a_narrow_emoji_joins_it() {
    let mut term = term(5, 5, "\u{26c8}\u{fe0e}");
    assert_eq!(row(&mut term, 0)[0], narrow("\u{26c8}\u{fe0e}"));
    assert_eq!(text(&mut term), "\u{26c8}\u{fe0e}");
    assert_eq!(cursor(&mut term), (0, 1));
}

// Exercises VS15 after an emoji that has no text form: it joins the emoji,
// which stays wide. Ghostty drops the selector.
// Simulates a brain with a stray text selector, as Ghostty's test "print
// invalid VS15 following emoji is wide" does.
#[test]
fn vs15_after_an_emoji_without_a_text_form_joins_it() {
    let mut term = term(80, 80, "\u{1f9e0}\u{fe0e}");
    assert_eq!(row(&mut term, 0)[..2], [wide("\u{1f9e0}\u{fe0e}"), Tail]);
    assert_eq!(cursor(&mut term), (0, 2));
}

// Exercises VS15 inside an emoji sequence: it stays in the cluster, which
// takes two cells. Ghostty drops the selector.
// Simulates a woman with a stray text selector joined to a boy, as Ghostty's
// test "print invalid VS15 in emoji ZWJ sequence" does.
#[test]
fn vs15_inside_an_emoji_sequence_stays_in_its_cluster() {
    let mut term = term(80, 80, "\u{1f469}\u{fe0e}\u{200d}\u{1f466}");
    assert_eq!(
        row(&mut term, 0)[..2],
        [wide("\u{1f469}\u{fe0e}\u{200d}\u{1f466}"), Tail]
    );
    assert_eq!(cursor(&mut term), (0, 2));
}

// Exercises VS15 after a wide emoji that filled the row: the emoji stays
// wide and the cursor keeps waiting to wrap. Ghostty narrows the emoji and
// ends the wait, so its next character would print in the last column.
// Simulates a lemon and an umbrella with the text selector in a row four
// columns wide, as Ghostty's test "VS15 to make narrow character with
// pending wrap" does.
#[test]
fn vs15_in_the_last_column_keeps_the_pending_wrap() {
    // The lemon and the umbrella fill the row.
    let mut term = term(4, 5, "\u{1f34b}\u{2614}");
    assert_eq!(cursor(&mut term), (0, 3));
    // The selector joins the umbrella.
    term.advance("\u{fe0e}".as_bytes());
    assert_eq!(
        row(&mut term, 0),
        [wide("\u{1f34b}"), Tail, wide("\u{2614}\u{fe0e}"), Tail]
    );
    // A letter goes to the next row.
    term.advance(b"z");
    assert_eq!(row(&mut term, 1)[0], narrow("z"));
}

// Exercises VS16 after a character in the last column: the cluster grows to
// two cells, so it moves to the next row and leaves a pad, which damages both
// rows.
// Simulates the emoji form of the number sign at the right margin, as
// Ghostty's test "VS16 to make wide character on next line" does.
#[test]
fn vs16_in_the_last_column_wraps_the_cluster() {
    // The sign fills the row.
    let mut term = term(3, 5, "\x1b[2C#");
    assert_eq!(cursor(&mut term), (0, 2));
    let mut snap = Snapshot::default();
    damaged(&mut term, &mut snap);
    // The selector moves the cluster to the next row.
    term.advance("\u{fe0f}".as_bytes());
    assert_eq!(damaged(&mut term, &mut snap)[..3], [true, true, false]);
    assert_eq!(row(&mut term, 0)[2], Pad);
    assert!(wrapped(&mut term, 0));
    assert_eq!(row(&mut term, 1)[..2], [wide("#\u{fe0f}"), Tail]);
    assert_eq!(cursor(&mut term), (1, 2));
    // The cursor does not wait to wrap: a letter takes the last column.
    term.advance(b"z");
    assert_eq!(row(&mut term, 1)[2], narrow("z"));
}

// Exercises the link of a cluster that VS16 moves to the next row: both of
// its cells keep it, and the pad it leaves has none, as a blank. Ghostty
// links the pad too.
// Simulates the emoji form of the number sign at the right margin inside an
// OSC 8 link, as Ghostty's test "VS16 to make wide character on next line
// with hyperlink" does.
#[test]
fn vs16_in_the_last_column_keeps_the_link() {
    // The sign fills the row inside the link.
    let mut term = term(3, 5, &format!("{LINK}\x1b[2C#"));
    // The selector moves the cluster to the next row.
    term.advance("\u{fe0f}".as_bytes());
    assert_eq!(row(&mut term, 0)[2], Pad);
    assert!(wrapped(&mut term, 0));
    assert_eq!(row(&mut term, 1)[..2], [wide("#\u{fe0f}"), Tail]);
    assert!(!linked(&mut term, 0, 2));
    assert!(linked(&mut term, 1, 0));
    assert!(linked(&mut term, 1, 1));
}

// Exercises the link of a character that VS16 widens: both of its cells
// keep it.
// Simulates the emoji form of the number sign inside an OSC 8 link, after
// other linked text, as Ghostty's test "VS16 widening when the spacer tail
// grows the page" does.
#[test]
fn vs16_widening_keeps_the_link_on_both_cells() {
    let mut term = term(20, 10, &format!("{LINK}xxxx#\u{fe0f}"));
    assert_eq!(row(&mut term, 0)[4..6], [wide("#\u{fe0f}"), Tail]);
    assert!(linked(&mut term, 0, 4));
    assert!(linked(&mut term, 0, 5));
}

// Exercises two narrow symbols joined by U+200D in the last column: the
// cluster grows to two cells, so it moves to the next row and leaves a pad.
// Simulates a smiling face joined to a heart at the right margin, as
// Ghostty's test "grapheme transfer when widening wraps to the next line"
// does.
#[test]
fn joined_narrow_symbols_in_the_last_column_wrap_when_they_grow() {
    let mut term = term(3, 5, "\x1b[2C\u{263a}\u{200d}\u{2764}");
    assert_eq!(row(&mut term, 0)[2], Pad);
    assert!(wrapped(&mut term, 0));
    assert_eq!(
        row(&mut term, 1)[..2],
        [wide("\u{263a}\u{200d}\u{2764}"), Tail]
    );
}

// Exercises a cluster that grows in the last column of the last row, below
// the scroll region: the row cannot scroll, so the cluster moves to the
// start of the same row, and the last column becomes a pad.
// Simulates a heart joined to a thumbs up in a status line below the scroll
// region, as Ghostty's test "grapheme transfer when widening wraps below the
// scroll region" does.
#[test]
fn a_cluster_that_grows_below_the_scroll_region_moves_to_the_start_of_its_row() {
    let mut term = term(3, 3, "\x1b[1;2r\x1b[3;3H\u{2764}\u{200d}\u{1f44d}");
    assert_eq!(
        row(&mut term, 2),
        [wide("\u{2764}\u{200d}\u{1f44d}"), Tail, Pad]
    );
}

// Exercises a cluster that grows in the last column of a screen one row
// high: the row scrolls into the scrollback, which keeps the row before it
// untouched, and the cluster moves to the new row.
// Simulates a heart joined to a thumbs up on a one-row screen, as Ghostty's
// test "grapheme transfer when widening scrolls a single row" does on its
// primary screen.
#[test]
fn a_cluster_that_grows_on_a_one_row_screen_scrolls_it() {
    // A letter with an accent goes to the scrollback.
    let mut term = term(5, 1, "\x1b[1;5Ha\u{301}\x1bD");
    // The cluster grows in the last column and scrolls the row.
    term.advance("\x1b[1;5H\u{2764}\u{200d}\u{1f44d}".as_bytes());
    assert_eq!(
        row(&mut term, 0),
        [
            wide("\u{2764}\u{200d}\u{1f44d}"),
            Tail,
            narrow(" "),
            narrow(" "),
            narrow(" ")
        ]
    );
    // The oldest row of the scrollback keeps the letter and its accent.
    term.scroll_view_up(2);
    assert_eq!(
        row(&mut term, 0),
        [
            narrow(" "),
            narrow(" "),
            narrow(" "),
            narrow(" "),
            narrow("a\u{301}")
        ]
    );
}

// Exercises a cluster that grows in the last column of the alternate screen
// one row high: the row scrolls away, and the cluster moves to the new row.
// Simulates a heart joined to a thumbs up on a one-row alternate screen, as
// Ghostty's test "grapheme transfer when widening scrolls a single row" does
// on its alternate screen.
#[test]
fn a_cluster_that_grows_on_a_one_row_alternate_screen_scrolls_it() {
    // A letter with an accent scrolls away.
    let mut term = term(5, 1, "\x1b[?1049h\x1b[1;5Ha\u{301}\x1bD");
    // The cluster grows in the last column and scrolls the row.
    term.advance("\x1b[1;5H\u{2764}\u{200d}\u{1f44d}".as_bytes());
    assert_eq!(
        row(&mut term, 0),
        [
            wide("\u{2764}\u{200d}\u{1f44d}"),
            Tail,
            narrow(" "),
            narrow(" "),
            narrow(" ")
        ]
    );
}

// Exercises VS16 after a character in the column before the last: the
// cluster fills the row, and the cursor waits to wrap.
// Simulates the emoji form of the number sign that ends a row, as Ghostty's
// test "VS16 to make wide character with pending wrap" does.
#[test]
fn vs16_in_the_column_before_the_last_fills_the_row() {
    // The sign goes to the middle column.
    let mut term = term(3, 5, "\x1b[1C#");
    assert_eq!(cursor(&mut term), (0, 2));
    // The selector widens it over the last column.
    term.advance("\u{fe0f}".as_bytes());
    assert_eq!(row(&mut term, 0)[1..], [wide("#\u{fe0f}"), Tail]);
    assert_eq!(cursor(&mut term), (0, 2));
    // The cursor waits to wrap: a letter goes to the next row.
    term.advance(b"z");
    assert_eq!(row(&mut term, 1)[0], narrow("z"));
}

// Exercises VS16 after a heart: the heart has an emoji look, so the cluster
// takes two cells.
// Simulates a red heart, as Ghostty's test "VS16 to make wide character
// with mode 2027" does.
#[test]
fn vs16_widens_a_heart() {
    let mut term = term(5, 5, "\u{2764}\u{fe0f}");
    assert_eq!(row(&mut term, 0)[..2], [wide("\u{2764}\u{fe0f}"), Tail]);
    assert_eq!(text(&mut term), "\u{2764}\u{fe0f}");
}

// Exercises two hearts with VS16 in a row: each takes two cells.
// Simulates two red hearts, as Ghostty's test "VS16 repeated with mode 2027"
// does.
#[test]
fn vs16_widens_each_heart() {
    let mut term = term(5, 5, "\u{2764}\u{fe0f}\u{2764}\u{fe0f}");
    assert_eq!(
        row(&mut term, 0)[..4],
        [
            wide("\u{2764}\u{fe0f}"),
            Tail,
            wide("\u{2764}\u{fe0f}"),
            Tail
        ]
    );
    assert_eq!(text(&mut term), "\u{2764}\u{fe0f}\u{2764}\u{fe0f}");
}

// Exercises VS16 after a letter without an emoji look: it joins the letter,
// which stays narrow. Ghostty drops the selector.
// Simulates a stray selector, as Ghostty's test "print invalid VS16
// grapheme" does.
#[test]
fn invalid_vs16_joins_its_letter() {
    let mut term = term(80, 80, "x\u{fe0f}");
    assert_eq!(row(&mut term, 0)[..2], [narrow("x\u{fe0f}"), narrow(" ")]);
    assert_eq!(cursor(&mut term), (0, 1));
}

// Exercises a letter after an invalid VS16: it starts a cell of its own.
// Ghostty drops the selector.
// Simulates a stray selector inside a word, as Ghostty's test "print invalid
// VS16 with second char" does.
#[test]
fn a_letter_after_an_invalid_vs16_takes_its_own_cell() {
    let mut term = term(80, 80, "x\u{fe0f}y");
    assert_eq!(row(&mut term, 0)[..2], [narrow("x\u{fe0f}"), narrow("y")]);
    assert_eq!(cursor(&mut term), (0, 2));
}

// Exercises a letter with a combining accent: they take one cell.
// Simulates o with a grave accent, as Ghostty's test "print grapheme o (o
// with nonspacing mark) should be narrow" does.
#[test]
fn a_letter_with_a_combining_accent_takes_one_cell() {
    let mut term = term(5, 5, "o\u{300}");
    assert_eq!(row(&mut term, 0)[0], narrow("o\u{300}"));
    assert_eq!(cursor(&mut term), (0, 1));
}

// Exercises a Devanagari conjunct, two letters joined by a virama and
// U+200D: the widths of its letters add up to two cells.
// Simulates the Hindi conjunct ksha, as Ghostty's test "print Devanagari
// grapheme should be wide" does.
#[test]
fn a_devanagari_conjunct_takes_two_cells() {
    let mut term = term(5, 5, "\u{915}\u{94d}\u{200d}\u{937}");
    assert_eq!(
        row(&mut term, 0)[..2],
        [wide("\u{915}\u{94d}\u{200d}\u{937}"), Tail]
    );
    assert_eq!(cursor(&mut term), (0, 2));
}

// Exercises a Devanagari conjunct that starts in the last column: its second
// letter makes it two cells wide, so it moves to the next row and leaves a
// pad.
// Simulates the Hindi conjunct ksha at the right margin, as Ghostty's test
// "print Devanagari grapheme should be wide on next line" does.
#[test]
fn a_devanagari_conjunct_in_the_last_column_wraps_when_it_grows() {
    // The first letter, the virama and the joiner fill the row.
    let mut term = term(3, 5, "\x1b[2C\u{915}\u{94d}\u{200d}");
    assert_eq!(cursor(&mut term), (0, 2));
    // The second letter moves the cluster to the next row.
    term.advance("\u{937}".as_bytes());
    assert_eq!(row(&mut term, 0)[2], Pad);
    assert_eq!(
        row(&mut term, 1)[..2],
        [wide("\u{915}\u{94d}\u{200d}\u{937}"), Tail]
    );
    assert_eq!(cursor(&mut term), (1, 2));
}

// Exercises a Devanagari conjunct that grows in the last column of the last
// row: the screen scrolls up, and the cluster moves to the new row.
// Simulates the Hindi conjunct ksha at the bottom right corner, as Ghostty's
// test "print Devanagari grapheme should be wide on next page" does at the
// end of one of its pages.
#[test]
fn a_devanagari_conjunct_in_the_last_cell_scrolls_when_it_grows() {
    let mut term = term(3, 3, "\x1b[3;3H\u{915}\u{94d}\u{200d}\u{937}");
    assert_eq!(row(&mut term, 1)[2], Pad);
    assert_eq!(
        row(&mut term, 2)[..2],
        [wide("\u{915}\u{94d}\u{200d}\u{937}"), Tail]
    );
    assert_eq!(cursor(&mut term), (2, 2));
}

// Exercises a combining mark after an invalid VS16: both join the letter,
// which stays narrow. Ghostty drops the selector.
// Simulates n with a stray selector and a tilde, as Ghostty's test "print
// invalid VS16 with second char (combining)" does.
#[test]
fn a_mark_after_an_invalid_vs16_joins_the_letter() {
    let mut term = term(80, 80, "n\u{fe0f}\u{303}");
    assert_eq!(
        row(&mut term, 0)[..2],
        [narrow("n\u{fe0f}\u{303}"), narrow(" ")]
    );
    assert_eq!(cursor(&mut term), (0, 1));
}

// Exercises a letter written over a cluster: the cell keeps only the letter.
// Simulates a correction over a thunder cloud with the text selector, as
// Ghostty's test "overwrite grapheme should clear grapheme data" does.
#[test]
fn writing_over_a_cluster_drops_its_characters() {
    let mut term = term(5, 5, "\u{26c8}\u{fe0e}\x1b[1;1HA");
    assert_eq!(row(&mut term, 0)[0], narrow("A"));
    assert_eq!(text(&mut term), "A");
}

// Exercises a letter written over the first cell of an emoji sequence: the
// cell keeps only the letter, and the tail becomes a blank.
// Simulates a correction over a family emoji, as Ghostty's test "overwrite
// multicodepoint grapheme clears grapheme data" does.
#[test]
fn writing_over_an_emoji_sequence_blanks_its_tail() {
    let mut term = term(10, 10, &format!("{FAMILY}\x1b[1;1HX"));
    assert_eq!(row(&mut term, 0)[..2], [narrow("X"), narrow(" ")]);
    assert_eq!(cursor(&mut term), (0, 1));
    assert_eq!(text(&mut term), "X");
}

// Exercises a letter written over the tail of an emoji sequence: the first
// cell becomes a blank, since the man is wide on his own.
// Simulates a correction over the right half of a family emoji, as Ghostty's
// test "overwrite multicodepoint grapheme tail clears grapheme data" does.
#[test]
fn writing_over_the_tail_of_an_emoji_sequence_blanks_it() {
    let mut term = term(10, 10, &format!("{FAMILY}\x1b[1;2HX"));
    assert_eq!(row(&mut term, 0)[..2], [narrow(" "), narrow("X")]);
    assert_eq!(cursor(&mut term), (0, 2));
    assert_eq!(text(&mut term), " X");
}

// Exercises an Arabic number sign, a prepended mark, before an ASCII digit
// after a letter: the digit joins the sign, as UAX #29 asks, and their widths
// add up to two cells. Ghostty breaks the cluster before any character up to
// U+00FF, for speed, and gives the sign and the digit a cell each, which
// puts the cursor in the same column.
// Simulates an Arabic number sign before a Latin digit, as Ghostty's test
// "print breaks valid grapheme cluster with Prepend + ASCII for speed" does.
#[test]
fn a_digit_joins_an_arabic_number_sign_after_a_letter() {
    let mut term = term(5, 5, "_\u{600}1");
    assert_eq!(
        row(&mut term, 0)[..3],
        [narrow("_"), wide("\u{600}1"), Tail]
    );
    assert_eq!(cursor(&mut term), (0, 3));
}

// Exercises a wide character with DEC Special Graphics in G0: the set has no
// such character, so it prints as it is, in two cells, and the letter after
// it is mapped again.
// Simulates an emoji inside line drawing, as Ghostty's test "print wide
// codepoint in a charset prints it unmapped" does.
#[test]
fn a_wide_character_in_dec_special_graphics_prints_as_it_is() {
    let mut term = term(10, 2, "\x1b(0`\u{1f600}a");
    assert_eq!(
        row(&mut term, 0)[..4],
        [
            narrow("\u{25c6}"),
            wide("\u{1f600}"),
            Tail,
            narrow("\u{2592}")
        ]
    );
    assert_eq!(cursor(&mut term), (0, 4));
}

// Exercises a single shift before a combining mark, with mode 2027 set and
// reset: the shift applies to the mark, so the number sign after it is not
// mapped to the pound sign. SS2 ends the cluster, as any escape sequence does
// in rappel, so the mark joins nothing and is dropped. Ghostty joins it to
// the first number sign.
// Simulates SS2 with the British set in G2 before an accent, as Ghostty's
// test "print single shift is used up by a combining character" does.
#[test]
fn a_single_shift_is_used_up_by_a_combining_mark() {
    for mode in ["h", "l"] {
        // The British set goes to G2, and a number sign takes the first cell.
        let mut term = term(10, 2, &format!("\x1b[?2027{mode}\x1b*A#"));
        // SS2 applies to the accent, and the next number sign is not mapped.
        term.advance("\x1bN\u{301}#".as_bytes());
        assert_eq!(row(&mut term, 0)[..2], [narrow("#"), narrow("#")], "{mode}");
        assert_eq!(cursor(&mut term), (0, 2), "{mode}");
    }
}

// Exercises VS16 after a number sign in the last column, with the British
// set selected between them: SCS ends the cluster, as any escape sequence
// does in rappel, so the selector joins nothing and is dropped, and the sign
// stays, not mapped again. Ghostty widens the sign, still not mapped, and
// moves it to the next row.
// Simulates the emoji form of the number sign at the right margin, as
// Ghostty's test "VS16 moving a character to the next line keeps it
// unmapped" does.
#[test]
fn vs16_after_a_character_set_is_selected_is_dropped() {
    // The sign fills the row with ASCII in G0.
    let mut term = term(3, 5, "\x1b[2C#");
    // The British set comes before the selector.
    term.advance("\x1b(A\u{fe0f}".as_bytes());
    assert_eq!(row(&mut term, 0)[2], narrow("#"));
    assert_eq!(row(&mut term, 1)[..2], [narrow(" "), narrow(" ")]);
}

// Exercises a wide character in the last column with autowrap off: it has no
// room, so it is dropped and the row is not damaged.
// Simulates an emoji at the end of a status line drawn without autowrap, as
// Ghostty's test "disabled wraparound with wide char and one space" does.
#[test]
fn a_wide_character_without_room_and_autowrap_off_is_dropped() {
    // Four letters leave the last column free.
    let mut term = term(5, 5, "\x1b[?7lAAAA");
    let mut snap = Snapshot::default();
    damaged(&mut term, &mut snap);
    // The emoji does not fit, so nothing changes.
    term.advance("\u{1f6a8}".as_bytes());
    assert!(!damaged(&mut term, &mut snap)[0]);
    assert_eq!(cursor(&mut term), (0, 4));
    assert_eq!(row(&mut term, 0)[4], narrow(" "));
    assert_eq!(text(&mut term), "AAAA");
}

// Exercises a wide character after a full row with autowrap off: it has no
// room, so it is dropped and the row is not damaged.
// Simulates an emoji after a full status line drawn without autowrap, as
// Ghostty's test "disabled wraparound with wide char and no space" does.
#[test]
fn a_wide_character_after_a_full_row_and_autowrap_off_is_dropped() {
    // Five letters fill the row.
    let mut term = term(5, 5, "\x1b[?7lAAAAA");
    let mut snap = Snapshot::default();
    damaged(&mut term, &mut snap);
    // The emoji does not fit, so nothing changes.
    term.advance("\u{1f6a8}".as_bytes());
    assert!(!damaged(&mut term, &mut snap)[0]);
    assert_eq!(cursor(&mut term), (0, 4));
    assert_eq!(row(&mut term, 0)[4], narrow("A"));
    assert_eq!(text(&mut term), "AAAAA");
}

// Exercises VS16 after a heart in the last column with autowrap off: the
// cluster cannot grow, so it stays narrow and keeps the selector, which
// damages the row. Ghostty drops the selector and does not mark the row
// dirty.
// Simulates a red heart at the end of a status line drawn without autowrap,
// as Ghostty's test "disabled wraparound with wide grapheme and half space"
// does.
#[test]
fn vs16_without_room_and_autowrap_off_stays_narrow() {
    // Four letters and the heart fill the row.
    let mut term = term(5, 5, "\x1b[?7lAAAA\u{2764}");
    let mut snap = Snapshot::default();
    damaged(&mut term, &mut snap);
    // The selector joins the heart.
    term.advance("\u{fe0f}".as_bytes());
    assert!(damaged(&mut term, &mut snap)[0]);
    assert_eq!(row(&mut term, 0)[4], narrow("\u{2764}\u{fe0f}"));
    assert_eq!(cursor(&mut term), (0, 4));
}

// Exercises the link of a wide character that moves to the next row from
// the last column: the character and its tail keep it, and the pad it leaves
// has none, as a blank. Ghostty links the pad too.
// Simulates a CJK character at the right margin inside an OSC 8 link, as
// Ghostty's test "print wide char at right edge with hyperlink" does.
#[test]
fn a_wide_character_in_the_last_column_keeps_the_link() {
    let mut term = term(10, 5, &format!("{LINK}\x1b[1;10H\u{4e2d}"));
    assert_eq!(cursor(&mut term), (1, 2));
    assert_eq!(row(&mut term, 0)[9], Pad);
    assert!(wrapped(&mut term, 0));
    assert_eq!(row(&mut term, 1)[..2], [wide("\u{4e2d}"), Tail]);
    assert!(!linked(&mut term, 0, 9));
    assert!(linked(&mut term, 1, 0));
    assert!(linked(&mut term, 1, 1));
}

// Exercises a skin tone after a narrow emoji: it joins the emoji, and their
// widths add up to two cells.
// Simulates a pointing finger with a dark skin tone, as the test "grapheme
// break: emoji modifier" of Ghostty's grapheme.zig does.
#[test]
fn a_skin_tone_joins_a_pointing_finger() {
    let mut term = term(5, 5, "\u{261d}\u{1f3ff}");
    assert_eq!(row(&mut term, 0)[..2], [wide("\u{261d}\u{1f3ff}"), Tail]);
}

// Exercises a long emoji sequence and a letter after it: the sequence takes
// one wide cell, and the letter starts a cell of its own.
// Simulates a family of four, as the test "long emoji zwj sequences" of
// Ghostty's grapheme.zig does.
#[test]
fn a_family_of_four_takes_one_cell_and_a_letter_after_it_its_own() {
    let family = "\u{1f469}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}";
    let mut term = term(5, 5, &format!("{family}_"));
    assert_eq!(row(&mut term, 0)[..3], [wide(family), Tail, narrow("_")]);
    assert_eq!(cursor(&mut term), (0, 3));
}

// Exercises a spacing mark after a letter: it joins the letter, and its
// width adds a cell, so the cluster takes two.
// Simulates a Latin letter with the Devanagari sign visarga, as the test
// "grapheme width: spacing marks can widen narrow clusters" of Ghostty's
// grapheme.zig does with the first spacing mark it finds.
#[test]
fn a_spacing_mark_widens_a_letter() {
    let mut term = term(5, 5, "a\u{903}");
    assert_eq!(row(&mut term, 0)[..2], [wide("a\u{903}"), Tail]);
    assert_eq!(cursor(&mut term), (0, 2));
}
