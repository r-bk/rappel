mod common;

use common::{dump, screen};
use insta::assert_snapshot;
use rappel_vt::{Snapshot, Terminal};

fn run(cols: u16, rows: u16, input: &str) -> String {
    screen(cols, rows, input.as_bytes())
}

fn texts(term: &mut Terminal) -> Vec<String> {
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    snap.rows()
        .iter()
        .map(|row| {
            let mut text = String::new();
            (0..row.cells().len()).for_each(|col| row.push_text(col, &mut text));
            text.trim_end().to_owned()
        })
        .collect()
}

// Exercises autowrap: text longer than a row continues on the next one, and
// the row it left is marked wrapped.
// Simulates a shell printing a line wider than the terminal.
#[test]
fn text_wraps_at_the_right_margin() {
    assert_snapshot!(run(10, 3, "hello world, wrap"));
}

// Exercises the pending wrap: after the last column the cursor stays there,
// and a carriage return and line feed start the next row without an empty
// row in between.
// Simulates a program that prints exactly one row and then CR LF.
#[test]
fn pending_wrap_is_cancelled_by_cr_lf() {
    assert_snapshot!(run(5, 3, "abcde\r\nfg"));
}

// Exercises backspace from the pending wrap position: the cursor moves left
// from the last column, as in xterm.
// Simulates a line editor that fills the row and then erases a character.
#[test]
fn backspace_from_the_last_column() {
    assert_snapshot!(run(5, 2, "abcde\x08X"));
}

// Exercises DECAWM off: characters past the last column overwrite it.
// Simulates a program that disables autowrap to draw a status line.
#[test]
fn autowrap_off_overwrites_the_last_column() {
    assert_snapshot!(run(5, 2, "\x1b[?7labcdefg"));
}

// Exercises wide characters: each takes a cell and the tail next to it.
// Simulates CJK text between ASCII.
#[test]
fn wide_characters_take_two_cells() {
    assert_snapshot!(run(10, 2, "a\u{4e2d}b\u{6587}c"));
}

// Exercises a wide character that does not fit in the last column: the
// column is padded and the character wraps to the next row.
// Simulates CJK text reaching the right margin.
#[test]
fn wide_character_at_the_margin_wraps_with_a_pad() {
    assert_snapshot!(run(5, 2, "abcd\u{4e2d}x"));
}

// Exercises a wide character in the last column with autowrap off: it has no
// room and is dropped.
// Simulates CJK text in a status line drawn without autowrap.
#[test]
fn wide_character_without_room_is_dropped() {
    assert_snapshot!(run(5, 2, "\x1b[?7labcd\u{4e2d}"));
}

// Exercises writing over half of a wide character: the other half becomes a
// blank, so no cell holds half a character.
// Simulates a program that redraws text at an odd column.
#[test]
fn overwriting_half_of_a_wide_character_blanks_the_other_half() {
    // Write two wide characters, then a letter over the tail of the first and
    // one over the head of the second.
    assert_snapshot!(run(6, 1, "\u{4e2d}\u{6587}\x1b[1;2Hx\x1b[1;3Hy"));
}

// Exercises a run of letters that starts on the tail of a wide character and
// ends on the head of another: both lose their other half, and the wide
// characters between are overwritten whole.
// Simulates a program that redraws a word over CJK text at an odd column.
#[test]
fn a_run_of_letters_blanks_the_wide_characters_at_its_ends() {
    // Fill the row with four wide characters, then write four letters from the
    // tail of the first to the head of the third.
    assert_snapshot!(run(8, 1, "\u{4e2d}\u{6587}\u{5b57}\u{4e2d}\x1b[1;2Habcd"));
}

// Exercises a run of letters longer than the screen: it wraps at each margin
// and scrolls the rows above it off.
// Simulates a long line printed at the bottom of the screen.
#[test]
fn a_run_of_letters_wraps_and_scrolls() {
    assert_snapshot!(run(5, 2, "abcdefghijklm"));
}

// Exercises a mark that arrives in a read of its own: it joins the last
// letter of the read before.
// Simulates a decomposed accent that the PTY delivers apart from its letter.
#[test]
fn a_mark_in_the_next_read_joins_the_last_letter() {
    let mut term = Terminal::new(5, 1);
    // Print a word, then the mark in a read of its own.
    term.advance(b"cafe");
    term.advance("\u{301}".as_bytes());
    assert_snapshot!(dump(&mut term));
}

// Exercises letters after a cell that joins them: the first digit joins the
// Arabic number sign before it (UAX #29, GB9b), and the second one, which
// follows that cluster, takes a cell of its own.
// Simulates a number written after an Arabic number sign.
#[test]
fn a_digit_joins_an_arabic_number_sign() {
    assert_snapshot!(run(5, 1, "\u{600}12"));
}

// Exercises runs of letters cut by reads: text cut into two reads at any
// byte, or read one byte at a time, leaves the screen as one read does.
// Simulates the PTY handing over output in pieces of any size: a mark,
// bold letters, a digit that joins an Arabic number sign, wraps, scrolls,
// and a run that starts on the tail of a wide character and ends on the
// head of another.
#[test]
fn text_cut_into_reads_prints_as_one_read() {
    let input = concat!(
        "e\u{301}fghijklm\x1b[1mnop\x1b[0m\u{600}12\r\n",
        "qrstuvwxyzab\r\n",
        "\u{4e2d}\u{6587}\u{5b57}\u{4e2d}\x1b[3;2Hxyzw",
    )
    .as_bytes();
    // Print the whole input in one read.
    let whole = screen(8, 3, input);
    // Print it in two reads, cut at every byte.
    for cut in 0..=input.len() {
        let mut term = Terminal::new(8, 3);
        term.advance(&input[..cut]);
        term.advance(&input[cut..]);
        assert_eq!(dump(&mut term), whole, "cut at byte {cut}");
    }
    // Print it one byte at a time.
    let mut term = Terminal::new(8, 3);
    for byte in input {
        term.advance(std::slice::from_ref(byte));
    }
    assert_eq!(dump(&mut term), whole);
}

// Exercises a C1 character in UTF-8 that a read cuts: the terminal ignores
// it as it does when one read holds it, so a single shift before it still
// applies to the character after it.
// Simulates the PTY handing over U+0085 in two reads after SS2.
#[test]
fn a_c1_character_cut_by_a_read_keeps_a_single_shift() {
    // Put line drawing in G2, then take `q` through SS2 past U+0085.
    let input = "\x1b*0\x1bN\u{85}q".as_bytes();
    // Print the whole input in one read: the shift turns `q` into a line.
    let whole = screen(4, 1, input);
    let mut term = Terminal::new(4, 1);
    term.advance(input);
    assert_eq!(texts(&mut term)[0], "\u{2500}");
    // Print it in two reads, cut at every byte.
    for cut in 0..=input.len() {
        let mut term = Terminal::new(4, 1);
        term.advance(&input[..cut]);
        term.advance(&input[cut..]);
        assert_eq!(dump(&mut term), whole, "cut at byte {cut}");
    }
}

// Exercises grapheme clustering: combining marks join the cell of their base.
// Simulates decomposed accented letters.
#[test]
fn combining_marks_join_their_base() {
    assert_snapshot!(run(6, 1, "e\u{301}a\u{308}!"));
}

// Exercises emoji sequences that UAX #29 keeps together: a ZWJ family, a
// skin tone modifier and a flag each take one wide cell.
// Simulates emoji in chat logs.
#[test]
fn emoji_sequences_stay_in_one_cell() {
    assert_snapshot!(run(
        10,
        1,
        "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{1f44d}\u{1f3fd}\u{1f1fa}\u{1f1f8}x"
    ));
}

// Exercises variation selectors: VS16 makes a narrow emoji two cells wide,
// VS15 changes no width, and a keycap sequence widens at its VS16.
// Simulates text that asks for emoji and for text presentation.
#[test]
fn vs16_widens_and_vs15_does_not() {
    assert_snapshot!(run(
        12,
        1,
        "\u{2764}\u{fe0f}|\u{2764}\u{fe0e}|1\u{fe0f}\u{20e3}|"
    ));
}

// Exercises VS16 on a character in the last column: the widened cluster
// moves to the next row and leaves a pad behind.
// Simulates an emoji that reaches the right margin.
#[test]
fn vs16_at_the_margin_wraps_the_cluster() {
    assert_snapshot!(run(5, 2, "abcd\u{2764}\u{fe0f}"));
}

// Exercises VS16 next to old text: the widened cell covers the cell after
// it.
// Simulates a prompt redrawn over an older one.
#[test]
fn vs16_widening_covers_the_next_cell() {
    assert_snapshot!(run(5, 1, "abc\r\u{2764}\u{fe0f}"));
}

// Exercises VS16 in insert mode: the widened cell pushes the rest of the
// row right instead of covering the next cell.
// Simulates a line editor inserting an emoji before old text.
#[test]
fn vs16_in_insert_mode_pushes_the_row() {
    assert_snapshot!(run(6, 1, "abc\r\x1b[4h\u{2764}\u{fe0f}"));
}

// Exercises VS16 on a character in the last column with autowrap off: the
// cluster has no room to widen and stays narrow.
// Simulates an emoji at the end of a status line drawn without autowrap.
#[test]
fn vs16_without_room_stays_narrow() {
    assert_snapshot!(run(5, 1, "\x1b[?7labcd\u{2764}\u{fe0f}"));
}

// Exercises the sum of the widths of a cluster: a Devanagari letter with a
// spacing vowel sign, a conjunct of two letters joined by a virama, and a
// Hangul syllable made of its three jamo each take two cells.
// Simulates Hindi and Korean text as the shell counts its columns.
#[test]
fn a_cluster_takes_the_sum_of_its_widths() {
    assert_snapshot!(run(
        10,
        1,
        "\u{915}\u{93e}|\u{915}\u{94d}\u{937}|\u{1100}\u{1161}\u{11a8}|"
    ));
}

// Exercises clusters that grow to two cells in the last column: each moves
// to the next row and leaves a pad behind, as with VS16.
// Simulates Hindi text that reaches the right margin: a letter with its
// vowel sign, and a conjunct.
#[test]
fn a_cluster_that_grows_at_the_margin_wraps() {
    assert_snapshot!(run(5, 4, "abcd\u{915}\u{93e}\r\nabcd\u{915}\u{94d}\u{937}"));
}

// Exercises narrow characters that a character with a width joins: each
// cluster grows to two cells, as the widths of its characters add up.
// Simulates a pointing finger with a skin tone, two symbols joined by
// U+200D without VS16, Thai SARA AM after a consonant, and an Arabic number
// sign before a digit.
#[test]
fn narrow_clusters_grow_when_a_character_with_a_width_joins() {
    assert_snapshot!(run(
        14,
        1,
        "\u{261d}\u{1f3fd}|\u{a9}\u{200d}\u{ae}|\u{e01}\u{e33}|\u{600}1|"
    ));
}

// Exercises the end of a cluster at a cursor move: a combining mark after a
// move does not join the cell it lands next to, and is dropped.
// Simulates a program that moves the cursor between writes.
#[test]
fn a_cursor_move_ends_the_cluster() {
    assert_snapshot!(run(5, 1, "e\x1b[C\x1b[D\u{301}"));
}

// Exercises the collection of joined text: once the text that cells joined
// and then lost outgrows its limit, the terminal drops it, and every cell on
// the screen, in the scrollback and on the alternate screen keeps its own.
// Simulates a program that redraws a cell with twenty combining marks
// hundreds of times, next to accented letters on both screens and in the
// scrollback.
#[test]
fn joined_text_outlives_a_collection() {
    let mut term = Terminal::new(10, 3);
    // An e with an acute accent scrolls off into the scrollback, and an o
    // with a diaeresis stays on the screen.
    term.advance("e\u{301}\r\n\r\n\r\no\u{308}".as_bytes());
    // A u with a ring above goes on the alternate screen.
    term.advance("\x1b[?1049h\x1b[Hu\u{30a}".as_bytes());
    // Redraw a cell of the second row 400 times, which drops 168 KB of
    // joined text, past the first limit of 64 KiB.
    let marks = "\u{301}".repeat(20);
    for _ in 0..400 {
        term.advance(format!("\x1b[2;1Hx{marks}").as_bytes());
    }
    assert_eq!(
        texts(&mut term)[..2],
        ["u\u{30a}", format!("x{marks}").as_str()]
    );
    // Back on the primary screen, the screen and the scrollback keep theirs.
    term.advance(b"\x1b[?1049l");
    assert_eq!(texts(&mut term)[2], "o\u{308}");
    term.scroll_view_up(1);
    assert_eq!(texts(&mut term)[0], "e\u{301}");
}

// Exercises a snapshot kept across a collection of joined text: a row that
// did not change is not copied again and keeps its text.
// Simulates the band showing an accented word while a program redraws a
// cell with twenty combining marks on another row.
#[test]
fn a_kept_snapshot_outlives_a_collection() {
    let mut term = Terminal::new(10, 3);
    let mut snap = Snapshot::default();
    // Take a snapshot of an accented word.
    term.advance("cafe\u{301}".as_bytes());
    term.snapshot(&mut snap);
    // Redraw a cell of the last row 400 times, past the first limit.
    let marks = "\u{301}".repeat(20);
    for _ in 0..400 {
        term.advance(format!("\x1b[3;1Hx{marks}").as_bytes());
    }
    // The first row was not copied again and still reads the same.
    term.snapshot(&mut snap);
    let row = &snap.rows()[0];
    assert!(!row.damaged());
    let mut text = String::new();
    (0..row.cells().len()).for_each(|col| row.push_text(col, &mut text));
    assert_eq!(text.trim_end(), "cafe\u{301}");
}

// Exercises an emoji sequence whose first and last characters are below
// U+0300: the copyright sign, a zero width joiner and the registered sign
// make one cluster (UAX #29, GB11), so the registered sign joins a cell
// that already joined a character.
// Simulates the shortcut for simple characters after such a cell.
#[test]
fn a_cell_that_joined_a_character_takes_the_next_one() {
    let mut term = Terminal::new(5, 1);
    let mut snap = Snapshot::default();
    // Print the three characters and take a snapshot.
    term.advance("\u{a9}\u{200d}\u{ae}".as_bytes());
    term.snapshot(&mut snap);
    // They share the first cell, which the registered sign widens, and the
    // cursor is after it.
    let mut text = String::new();
    snap.rows()[0].push_text(0, &mut text);
    assert_eq!(text, "\u{a9}\u{200d}\u{ae}");
    assert_eq!(snap.cursor().col, 2);
}

// Exercises a zero width character with nothing to join: it is dropped.
// Simulates a stray combining mark at the start of a row.
#[test]
fn a_lone_zero_width_character_is_dropped() {
    assert_snapshot!(run(5, 1, "\u{301}a"));
}

// Exercises mode 2027 off: zero width characters still join the cell before
// them, but VS16 widens nothing and each regional indicator takes its own
// cell.
// Simulates a program that turns grapheme clustering off.
#[test]
fn mode_2027_off_joins_only_zero_width_characters() {
    assert_snapshot!(run(
        8,
        1,
        "\x1b[?2027le\u{301}\u{2764}\u{fe0f}\u{1f1fa}\u{1f1f8}"
    ));
}

// Exercises the directional formatting characters: they never reach a
// cell, with mode 2027 set or reset, so they join no cell and take none.
// Simulates text that carries a right-to-left override, a right-to-left
// mark and an isolate.
#[test]
fn directional_formatting_characters_are_dropped() {
    let mut term = Terminal::new(6, 2);
    // Print an override inside a word, then reset mode 2027 and print an
    // override, a mark and an isolate after a letter.
    term.advance("AB\u{202e}CD\r\n\x1b[?2027lE\u{202e}\u{200f}\u{2067}F".as_bytes());
    assert_eq!(texts(&mut term), ["ABCD", "EF"]);
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    let rows = snap.rows();
    assert!(
        rows.iter()
            .all(|row| row.cells().iter().all(|cell| !cell.joined()))
    );
}

// Exercises the characters to which glibc's wcwidth gives one cell and
// unicode-width another: the Bengali vowel sign AA joins its letter, and
// the soft hyphen and KHMER SIGN BEYYAL take one cell each. With mode 2027
// reset, the vowel sign takes a cell of its own.
// Simulates Bengali and Khmer text and a hyphenation hint, printed with
// grapheme clustering on and off.
#[test]
fn characters_take_glibcs_one_cell_where_unicode_width_differs() {
    assert_snapshot!(run(
        12,
        2,
        concat!(
            // Mode 2027 set: the Bengali letter KA with the vowel sign AA,
            // the soft hyphen and KHMER SIGN BEYYAL.
            "\u{995}\u{9be}|\u{ad}|\u{17d8}|\r\n",
            // The same with mode 2027 reset.
            "\x1b[?2027l\u{995}\u{9be}|\u{ad}|\u{17d8}|",
        )
    ));
}

// Exercises the cap on the size of a cluster: a cell keeps at most 32 code
// points and drops the rest.
// Simulates text stacked with combining marks.
#[test]
fn a_cluster_keeps_32_code_points() {
    let input = format!("a{}b", "\u{301}".repeat(40));
    assert_snapshot!(run(3, 1, &input));
}

// Exercises DEC Special Graphics designated into G0: letters draw lines.
// Simulates a box drawn by a curses program.
#[test]
fn dec_special_graphics_draws_lines() {
    assert_snapshot!(run(8, 3, "\x1b(0lqqk\r\nx  x\r\nmqqj\x1b(B ok"));
}

// Exercises SO and SI: G1 holds DEC Special Graphics and SO switches to it
// until SI switches back to G0.
// Simulates a program that keeps line drawing in G1.
#[test]
fn shift_out_and_in_switch_between_g0_and_g1() {
    assert_snapshot!(run(5, 1, "\x1b)0q\x0eq\x0fq"));
}

// Exercises G2 and G3: `ESC *` and `ESC +` designate them, LS2 and LS3
// lock them into GL until SI, and SS2 and SS3 take them for the next
// character only.
// Simulates the VT220 locking and single shift tests of vttest.
#[test]
fn g2_and_g3_through_locking_and_single_shifts() {
    // Put the UK set in G2 and line drawing in G3, then print `#` and `q`
    // through SS2, SS3, LS2, LS3 and SI.
    assert_snapshot!(run(8, 1, "\x1b*A\x1b+0#\x1bN##\x1bOq\x1bn#\x1bo q\x0f#"));
}

// Exercises the shift state under DECSTR, DECSC and DECRC: DECSTR resets
// G2, G3, the set in GL and a pending single shift, and DECRC brings back
// the set in GL and a pending single shift that DECSC saved, as the VT510
// says.
// Simulates the soft reset of vttest after its character set tests, and a
// program that saves the cursor in the middle of line drawing.
#[test]
fn soft_reset_and_restore_cover_the_shifts() {
    let first = |input: &str| {
        let mut term = Terminal::new(4, 1);
        term.advance(input.as_bytes());
        texts(&mut term)[0].chars().next()
    };
    // After DECSTR, G2 and G3 hold ASCII again, and neither LS2 nor a
    // pending SS2 stays: `q` prints as itself.
    assert_eq!(first("\x1b*0\x1b[!p\x1bnq"), Some('q'));
    assert_eq!(first("\x1b+0\x1b[!p\x1boq"), Some('q'));
    assert_eq!(first("\x1bn\x1b[!p\x1b*0q"), Some('q'));
    assert_eq!(first("\x1bN\x1b[!p\x1b*0q"), Some('q'));
    // DECRC brings back LS2 after SI, and a pending SS2 that a character
    // used up, so the second `q` draws a line over the first.
    assert_eq!(first("\x1b*0\x1bn\x1b7\x0fq\x1b8q"), Some('\u{2500}'));
    assert_eq!(first("\x1b*0\x1bN\x1b7q\x1b8q"), Some('\u{2500}'));
}

// Exercises the UK set, which draws `#` as a pound sign.
// Simulates the character set test of vttest.
#[test]
fn uk_set_draws_a_pound_sign() {
    assert_snapshot!(run(5, 1, "\x1b(A#\x1b(B#"));
}

// Exercises REP: the last printed character is repeated, a wide one too.
// Simulates ncurses, which uses REP with TERM=xterm-256color.
#[test]
fn rep_repeats_the_last_character() {
    // Repeat a narrow character, then on the next row a wide one.
    assert_snapshot!(run(10, 2, "ab\x1b[3b\r\n\u{4e2d}\x1b[2b"));
}

// Exercises the cap on REP: it prints at most one screenful, so 65535
// repeats on a 3x2 screen print six.
// Simulates a program that sends a huge repeat count to keep the terminal
// busy.
#[test]
fn rep_prints_at_most_a_screenful() {
    assert_snapshot!(run(3, 2, "x\x1b[65535b"));
}

// Exercises REP, which writes the run of each row at once: the screen ends
// as if the character were printed again one by one, across rows and
// scrolls, in insert mode, without autowrap, with a pen, from a pending
// wrap, over wide characters, and for wide characters at even and odd
// widths. A character printed after the run shows that the cursor and a
// pending wrap at the end of a row are the same too.
// Simulates ncurses, which repeats a character with REP, and a program
// that repeats one over text that the screen already shows.
#[test]
fn rep_ends_as_printing_the_character_again() {
    let wide = "\u{4e2d}";
    let cases = [
        (7, 4, "ab", "x", 20),
        (7, 4, "0123456\r\n0123456\r\n0123\x1b[2;3H\x1b[4h", "x", 9),
        (7, 3, "\x1b[?7l\x1b[1;4H", "x", 10),
        (7, 3, "abcdefg\x1b[?7l\x1b[1;3H\x1b[4h", "x", 10),
        (7, 3, "\x1b[31;1m", "x", 9),
        (7, 3, "abcdef", "g", 5),
        (7, 3, "\u{4e2d}\u{4e2d}\u{4e2d}\x1b[1;2H", "x", 2),
        (6, 3, "", wide, 7),
        (7, 3, "a", wide, 6),
        (7, 2, "\x1b[?7la", wide, 5),
        (7, 3, "abcdefg\r\nhijklmn\x1b[1;2H\x1b[4h", wide, 4),
        (7, 3, "a", "x", 5),
        (7, 3, "\x1b[?7la", "x", 5),
        (7, 3, "abcdefg\x1b[1;2H\x1b[4h", "x", 5),
        (6, 3, "", wide, 2),
    ];
    for (cols, rows, setup, character, count) in cases {
        // Print the character once, repeat it with REP, then print y.
        let repeated = run(cols, rows, &format!("{setup}{character}\x1b[{count}by"));
        // Print it as many times one by one, then y.
        let printed = run(
            cols,
            rows,
            &format!("{setup}{}y", character.repeat(count + 1)),
        );
        assert_eq!(repeated, printed, "{setup:?} {character:?} {count}");
    }
}

// Exercises REP of a character that is not simple: the digit after the
// repeated Arabic number sign joins it (UAX #29, GB9b).
// Simulates the shortcut for simple characters after a cell that REP wrote.
#[test]
fn a_digit_joins_a_repeated_arabic_number_sign() {
    assert_snapshot!(run(5, 1, "\u{600}\x1b[1b1"));
}

// Exercises invalid UTF-8 and DEL: invalid bytes print U+FFFD and DEL prints
// nothing.
// Simulates a program writing Latin-1 text and a stray DEL.
#[test]
fn invalid_utf8_prints_a_replacement_character() {
    assert_snapshot!(screen(6, 1, b"a\xffb\x7fc\xc3d"));
}

// Exercises IRM: printed characters push the rest of the row right, and
// what passes the last column is lost.
// Simulates a line editor inserting text in the middle of a line.
#[test]
fn insert_mode_shifts_text_right() {
    assert_snapshot!(run(5, 1, "abcd\r\x1b[4hXY"));
}

// Exercises a DCS string whose payload holds the byte 0x9C, as the UTF-8 of
// U+00DC does: the string goes on to its terminator, and nothing of it
// prints.
// Simulates a program that sends a DCS string with a capital U with
// diaeresis in it.
#[test]
fn a_dcs_string_ends_only_at_its_terminator() {
    // A DCS string with U+00DC and a letter in its payload, then a letter
    // after ST, against the letter alone.
    let dcs = run(10, 1, "\x1bPq\u{dc}x\x1b\\y");
    assert_eq!(dcs, run(10, 1, "y"));
}
