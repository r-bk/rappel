use rappel_vt::{Snapshot, SnapshotRow, Terminal};

fn hebrew(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'a'..='z' => char::from_u32(0x5d0 + u32::from(c) - u32::from('a')).unwrap_or(c),
            _ => c,
        })
        .collect()
}

fn shown(row: &SnapshotRow) -> String {
    let mut out = String::new();
    for at in 0..row.cells().len() {
        let col = row.order().get(at).map_or(at, |&col| usize::from(col));
        row.push_text(col, &mut out);
    }
    out
}

fn screen(term: &mut Terminal, snap: &mut Snapshot) -> Vec<String> {
    term.snapshot(snap);
    snap.reorder();
    snap.rows().iter().map(shown).collect()
}

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    let mut out = Vec::new();
    term.take_replies(&mut out);
    String::from_utf8(out).unwrap()
}

// The tests write Hebrew letters as lowercase ASCII letters, which
// `hebrew` turns into the letters from U+05D0 on, and Latin text in
// uppercase.

// Exercises a left-to-right paragraph with Hebrew words, digits and Latin
// words: the Hebrew run shows from right to left with the digits inside it
// in their order, and the Latin words stay at both ends.
// Simulates `printf` of a mixed sentence in a shell.
#[test]
fn shows_hebrew_from_right_to_left_among_latin_words() {
    let mut term = Terminal::new(20, 1);
    let mut snap = Snapshot::default();
    // Print Latin, two Hebrew words around a number, and Latin again.
    term.advance(hebrew("ABC abc 123 def GH").as_bytes());
    let expected = format!("{:<20}", hebrew("ABC fed 123 cba GH"));
    assert_eq!(screen(&mut term, &mut snap), [expected]);
    // The letters of the run and the space inside it are right to left,
    // the digits and the Latin letters are not.
    let row = &snap.rows()[0];
    let rtl: Vec<usize> = (0..20).filter(|&col| row.right_to_left(col)).collect();
    assert_eq!(rtl, [4, 5, 6, 7, 11, 12, 13, 14]);
}

// Exercises the column of the screen where a cell of the text shows, which
// the terminal view and the binary use to place the cursor.
// Simulates a Latin word and three Hebrew letters, then a row of ASCII,
// whose cells keep their columns.
#[test]
fn gives_the_column_of_the_screen_of_each_cell() {
    let mut term = Terminal::new(8, 2);
    let mut snap = Snapshot::default();
    // Print the word and the letters, then the ASCII row.
    term.advance(hebrew("AB abc\r\nAB").as_bytes());
    screen(&mut term, &mut snap);
    // The letters show from right to left after the word and the space,
    // and the blanks after them keep their columns.
    let row = &snap.rows()[0];
    let cols: Vec<usize> = (0..8).map(|col| row.screen_col(col)).collect();
    assert_eq!(cols, [0, 1, 2, 5, 4, 3, 6, 7]);
    // A row without right-to-left text keeps every column, as does a
    // column past the end of a row.
    let row = &snap.rows()[1];
    assert!((0..8).all(|col| row.screen_col(col) == col));
    assert_eq!(snap.rows()[0].screen_col(9), 9);
}

// Exercises Arabic letters before digits: Arabic-Indic digits, and
// European digits that follow an Arabic letter, keep their order after the
// word, which shows from right to left.
// Simulates a price printed after an Arabic word.
#[test]
fn shows_arabic_words_before_their_digits() {
    let mut term = Terminal::new(8, 2);
    let mut snap = Snapshot::default();
    // Print alef and beh before Arabic-Indic one and two, then before
    // European ones.
    term.advance("\u{627}\u{628} \u{661}\u{662}\r\n\u{627}\u{628} 12".as_bytes());
    assert_eq!(
        screen(&mut term, &mut snap),
        ["\u{661}\u{662} \u{628}\u{627}   ", "12 \u{628}\u{627}   "]
    );
}

// Exercises a paragraph over two rows: the algorithm runs over the whole
// paragraph, so digits at the start of the second row follow the Hebrew
// letter that ends the first, and each row is reordered alone.
// Simulates a line that wraps in the middle of a Hebrew phrase.
#[test]
fn runs_the_algorithm_over_the_rows_of_a_paragraph() {
    let mut term = Terminal::new(10, 2);
    let mut snap = Snapshot::default();
    // Fill the first row with Latin letters and a Hebrew one, and wrap
    // digits and a Hebrew letter onto the second.
    term.advance(hebrew("ABCDEFGH a12 b").as_bytes());
    assert_eq!(
        screen(&mut term, &mut snap),
        [hebrew("ABCDEFGH a"), format!("{:<10}", hebrew("b 12"))]
    );
}

// Exercises a paragraph set right to left: each of its rows ends at the
// right edge, Latin text inside it keeps its order, digits after a Latin
// word stay after it, and the cells it does not use are on the left.
// Simulates a program that selects right to left with SCP and prints
// Latin text that wraps.
#[test]
fn ends_the_rows_of_a_right_to_left_paragraph_at_the_right_edge() {
    let mut term = Terminal::new(10, 3);
    let mut snap = Snapshot::default();
    // Select right to left at the start of the first row, print a word
    // and a number, then a line that wraps.
    term.advance(b"\x1b[2 kABC 12\r\nDEFGHIJKLMN");
    assert_eq!(
        screen(&mut term, &mut snap),
        ["    ABC 12", "DEFGHIJKLM", "         N"]
    );
}

// Exercises SCP: it sets the direction of the paragraphs that start after
// it, and also of the paragraph at the cursor when the cursor is at its
// start, while `CSI 0 SP k` brings back left to right.
// Simulates a program that switches direction between lines.
#[test]
fn scp_sets_the_direction_of_the_paragraphs_after_it() {
    let mut term = Terminal::new(6, 3);
    let mut snap = Snapshot::default();
    // Select right to left in the middle of a row: that row stays left to
    // right, and the next one, which LF starts, is right to left.
    term.advance(hebrew("abc").as_bytes());
    term.advance(b"\x1b[2 k\r\n");
    term.advance(hebrew("def").as_bytes());
    // Bring back left to right in the middle of the second row, then start
    // a third one.
    term.advance(b"\x1b[0 k\r\n");
    term.advance(hebrew("gh").as_bytes());
    assert_eq!(
        screen(&mut term, &mut snap),
        [hebrew("cba   "), hebrew("   fed"), hebrew("hg    ")]
    );
    // Select right to left at the start of the third row: it takes it.
    term.advance(b"\r\x1b[2 k");
    assert_eq!(screen(&mut term, &mut snap)[2], hebrew("    hg"));
}

// Exercises the line feeds that start a paragraph: `LF`, `VT`, `FF`,
// `IND` and `NEL` give the row they move to the current direction when the
// cursor lands on its first column, and `LF` away from it does not.
// Simulates output that moves down with each kind of line feed after
// selecting right to left.
#[test]
fn line_feeds_give_a_new_paragraph_the_current_direction() {
    let mut term = Terminal::new(4, 7);
    let mut snap = Snapshot::default();
    // Select right to left on the first row, away from its start.
    term.advance(b"x\x1b[2 k");
    // Move down with each line feed, from the first column, and print.
    for feed in ["\r\n", "\r\x0b", "\r\x0c", "\r\x1bD", "\x1bE"] {
        term.advance(feed.as_bytes());
        term.advance(hebrew("ab").as_bytes());
    }
    // Move down with `LF` from the third column, and print there.
    term.advance(b"\n");
    term.advance(hebrew("c").as_bytes());
    let rows = screen(&mut term, &mut snap);
    assert_eq!(rows[1..6], vec![hebrew("  ba"); 5]);
    assert_eq!(rows[6], hebrew("  c "));
}

// Exercises BDSM: reset, a paragraph keeps the order its text arrived in,
// or shows each row reversed whole when it is right to left, and set
// again, it is reordered.
// Simulates a program that reorders its text itself and turns the
// reordering off with `CSI 8 l`.
#[test]
fn bdsm_reset_shows_rows_in_the_order_of_their_text() {
    let mut term = Terminal::new(8, 3);
    let mut snap = Snapshot::default();
    // Reset BDSM at the start of the first row and print on it.
    term.advance(b"\x1b[8l");
    term.advance(hebrew("abc 12").as_bytes());
    // Start a second row and select right to left at its start.
    term.advance(b"\r\n\x1b[2 k");
    term.advance(hebrew("abc 12").as_bytes());
    // Start a third row and set BDSM again at its start.
    term.advance(b"\r\n\x1b[8h");
    term.advance(hebrew("abc 12").as_bytes());
    assert_eq!(
        screen(&mut term, &mut snap),
        [hebrew("abc 12  "), hebrew("  21 cba"), hebrew("  12 cba")]
    );
    // Every cell of the reversed row is right to left.
    assert!((0..8).all(|col| snap.rows()[1].right_to_left(col)));
}

// Exercises the defaults that DECSTR and RIS bring back: left to right,
// BDSM set and mode 1243 set, which DECRQM reports, while a row printed
// before DECSTR keeps what it had.
// Simulates `reset` and `tput init` after a program that changed the
// modes.
#[test]
fn decstr_and_ris_bring_back_the_defaults() {
    let mut term = Terminal::new(6, 2);
    let mut snap = Snapshot::default();
    // BDSM and the swap of the arrow keys start set.
    assert_eq!(
        replies(&mut term, "\x1b[8$p\x1b[?1243$p"),
        "\x1b[8;1$y\x1b[?1243;1$y"
    );
    // Reset both and select right to left at the start of the first row,
    // then print on it.
    let reset = "\x1b[8l\x1b[?1243l\x1b[2 k\x1b[8$p\x1b[?1243$p";
    assert_eq!(replies(&mut term, reset), "\x1b[8;2$y\x1b[?1243;2$y");
    term.advance(hebrew("ab").as_bytes());
    // DECSTR sets both modes again, and the next row is left to right,
    // while the first row stays reversed whole.
    let decstr = "\x1b[!p\x1b[8$p\x1b[?1243$p";
    assert_eq!(replies(&mut term, decstr), "\x1b[8;1$y\x1b[?1243;1$y");
    term.advance(b"\r\n");
    term.advance(hebrew("ab").as_bytes());
    assert_eq!(
        screen(&mut term, &mut snap),
        [hebrew("    ba"), hebrew("ba    ")]
    );
    // RIS does the same, and clears the screen.
    let ris = "\x1b[8l\x1b[?1243l\x1b[2 k\x1bc\x1b[8$p\x1b[?1243$p";
    assert_eq!(replies(&mut term, ris), "\x1b[8;1$y\x1b[?1243;1$y");
    term.advance(hebrew("ab").as_bytes());
    assert_eq!(
        screen(&mut term, &mut snap),
        [hebrew("ba    "), "      ".to_string()]
    );
}

// Exercises ED: the rows that it erases whole take the current direction,
// so a program that clears the screen after SCP draws right to left.
// Simulates a full-screen program that selects right to left and clears
// the screen at start.
#[test]
fn ed_gives_the_rows_it_erases_the_current_direction() {
    let mut term = Terminal::new(6, 3);
    let mut snap = Snapshot::default();
    // Select right to left away from the start of a paragraph, clear the
    // screen, and print on the last row.
    term.advance(b"x\x1b[2 k\x1b[2J\x1b[3;1H");
    term.advance(hebrew("ab").as_bytes());
    assert_eq!(screen(&mut term, &mut snap)[2], hebrew("    ba"));
}

// Exercises ED 1 and ED 2 on a paragraph that runs from the scrollback
// onto the screen: they end it at the last row of the scrollback, so the
// rows of the screen start paragraphs of their own, also when ED 1 erases
// no row above the cursor.
// Simulates a full-screen program that clears the screen under a long
// line of the shell.
#[test]
fn ed_ends_a_paragraph_at_the_scrollback() {
    let mut term = Terminal::new(4, 1);
    let mut snap = Snapshot::default();
    // Wrap a line onto the only row of the screen, select right to left
    // away from the start of a paragraph, clear the screen, and print from
    // the first column: the row is right to left.
    term.advance(b"ABCDEF\x1b[2 k\x1b[2J\x1b[1;1H");
    term.advance(hebrew("ab").as_bytes());
    assert_eq!(screen(&mut term, &mut snap), [hebrew("  ba")]);
    // Print a line, then a paragraph whose `!` between two Hebrew letters
    // on two rows is right to left, the second row on the screen.
    let mut term = Terminal::new(10, 1);
    term.advance(hebrew("ABCDEFGHIJ\r\nABCDEFG b!c").as_bytes());
    // Erase from the start of the screen to the cursor, and print the
    // Hebrew letter again: the `!` ends its paragraph and turns left to
    // right.
    term.advance(b"\x1b[1J\r");
    term.advance(hebrew("c").as_bytes());
    term.scroll_view_up(2);
    let rows = screen(&mut term, &mut snap);
    assert_eq!(rows, ["ABCDEFGHIJ".to_string(), hebrew("ABCDEFG b!")]);
}

// Exercises the directional formatting characters in a paragraph: since
// they never reach a cell, they never reach the algorithm either, so an
// override cannot show Hebrew letters from left to right.
// Simulates text that hides its order behind U+202D, the left-to-right
// override.
#[test]
fn directional_formatting_characters_change_no_order() {
    let mut term = Terminal::new(6, 1);
    let mut snap = Snapshot::default();
    term.advance(hebrew("\u{202d}abc\u{202c}").as_bytes());
    assert_eq!(screen(&mut term, &mut snap), [hebrew("cba   ")]);
}

// Exercises the rows that keep their order: rows of ASCII, digits and
// brackets are not reordered, and none of their cells is right to left.
// Simulates the output of most programs.
#[test]
fn keeps_rows_of_ascii_in_their_order() {
    let mut term = Terminal::new(10, 2);
    let mut snap = Snapshot::default();
    term.advance(b"hello, 123\r\n(world) 4");
    assert_eq!(screen(&mut term, &mut snap), ["hello, 123", "(world) 4 "]);
    for row in snap.rows() {
        assert!(row.order().is_empty());
        assert!((0..10).all(|col| !row.right_to_left(col)));
    }
}

// Exercises a paragraph that starts above the view: the snapshot copies
// the rows of the scrollback that it starts on, so the row in view is
// reordered as part of the whole paragraph.
// Simulates a long line whose start scrolled into the scrollback.
#[test]
fn reorders_a_paragraph_that_starts_above_the_view() {
    let mut term = Terminal::new(10, 1);
    let mut snap = Snapshot::default();
    // Wrap a Hebrew letter, digits and another Hebrew letter onto the only
    // row of the screen: the digits follow the letter in the scrollback.
    term.advance(hebrew("ABCDEFGH a12 b").as_bytes());
    assert_eq!(
        screen(&mut term, &mut snap),
        [format!("{:<10}", hebrew("b 12"))]
    );
}

// Exercises a paragraph that goes on below the view: the snapshot copies
// the rows below it, so the last row in view is reordered with the text
// that follows it.
// Simulates a view scrolled back over the start of a long line.
#[test]
fn reorders_a_paragraph_that_goes_on_below_the_view() {
    let mut term = Terminal::new(10, 1);
    let mut snap = Snapshot::default();
    // Print a line, then a paragraph whose first row ends in a Hebrew
    // letter and `!`, and whose second row starts with a Hebrew letter:
    // the `!` between the two letters is right to left.
    term.advance(hebrew("ABCDEFGHIJ\r\nABCDEFG b!c").as_bytes());
    // Scroll back so that the second row of the paragraph is below the
    // view.
    term.scroll_view_up(2);
    assert_eq!(
        screen(&mut term, &mut snap),
        ["ABCDEFGHIJ".to_string(), hebrew("ABCDEFG !b")]
    );
}

// Exercises the limit on the rows of a paragraph: one of 500 rows is
// reordered, and one of 501 rows shows in the order of its text, as with
// BDSM reset.
// Simulates a very long line of Hebrew without a newline.
#[test]
fn keeps_paragraphs_of_more_than_500_rows_in_their_order() {
    let mut term = Terminal::new(4, 1);
    let mut snap = Snapshot::default();
    // Fill 499 rows and half of the 500th, the only one in view.
    let mut text = "abcd".repeat(499);
    text.push_str("ab");
    term.advance(hebrew(&text).as_bytes());
    assert_eq!(screen(&mut term, &mut snap), [hebrew("ba  ")]);
    // Fill the 500th row and half of a 501st.
    term.advance(hebrew("cdab").as_bytes());
    assert_eq!(screen(&mut term, &mut snap), [hebrew("ab  ")]);
}

// Exercises a wide character in a right-to-left run: it moves with the
// run and keeps both its cells, the first one on the left.
// Simulates a fullwidth bracket between Hebrew letters, the example in
// VTE's bidi.cc.
#[test]
fn keeps_both_cells_of_a_wide_character_in_a_right_to_left_run() {
    let mut term = Terminal::new(10, 1);
    let mut snap = Snapshot::default();
    // Print a Latin letter, four Hebrew ones, two digits, a fullwidth
    // less-than sign and a Hebrew letter.
    term.advance(hebrew("Aabcd12\u{ff1c}e").as_bytes());
    screen(&mut term, &mut snap);
    let row = &snap.rows()[0];
    assert_eq!(row.order(), [0, 9, 7, 8, 5, 6, 4, 3, 2, 1]);
    assert!(row.right_to_left(7) && row.right_to_left(8));
    assert!(!row.right_to_left(5) && !row.right_to_left(0));
}

// Exercises the order kept between snapshots: a paragraph keeps its order
// until one of its rows changes, and then a row whose order changes is
// damaged, though its cells did not change.
// Simulates a program that rewrites the end of a wrapped line.
#[test]
fn damages_a_row_whose_order_changes() {
    let mut term = Terminal::new(10, 2);
    let mut snap = Snapshot::default();
    // The `!` between two Hebrew letters on two rows is right to left.
    term.advance(hebrew("ABCDEFG b!c").as_bytes());
    assert_eq!(screen(&mut term, &mut snap)[0], hebrew("ABCDEFG !b"));
    // With nothing changed, no row is damaged.
    screen(&mut term, &mut snap);
    assert!(snap.rows().iter().all(|row| !row.damaged()));
    // Replace the Hebrew letter on the second row with a Latin one: the
    // `!` turns left to right, and the first row is damaged.
    term.advance(b"\x1b[2;1HX");
    assert_eq!(screen(&mut term, &mut snap)[0], hebrew("ABCDEFG b!"));
    assert!(snap.rows()[0].damaged());
}

// Exercises a row that was only around the view when its paragraph
// changed: it takes the new order when it shows again, though no row
// changed after it went out of view.
// Simulates scrolling back over a wrapped line whose end a program
// rewrote while the view was at the bottom.
#[test]
fn reorders_a_row_that_was_around_the_view_when_its_paragraph_changed() {
    let mut term = Terminal::new(10, 1);
    let mut snap = Snapshot::default();
    // Print a line, then a paragraph whose `!` between two Hebrew letters
    // on two rows is right to left.
    term.advance(hebrew("ABCDEFGHIJ\r\nABCDEFG b!c").as_bytes());
    // Show the first row of the paragraph, with the second below the view,
    // then the second, with the first above the view.
    term.scroll_view_up(2);
    let rows = screen(&mut term, &mut snap);
    assert_eq!(rows, ["ABCDEFGHIJ".to_string(), hebrew("ABCDEFG !b")]);
    term.scroll_view_to_bottom();
    screen(&mut term, &mut snap);
    // Replace the Hebrew letter on the second row with a Latin one, while
    // the first row is above the view: the `!` turns left to right.
    term.advance(b"\x1b[1;1HX");
    screen(&mut term, &mut snap);
    // Show the first row again: it takes the new order.
    term.scroll_view_up(2);
    let rows = screen(&mut term, &mut snap);
    assert_eq!(rows, ["ABCDEFGHIJ".to_string(), hebrew("ABCDEFG b!")]);
}

// Exercises a resize of a right-to-left paragraph: every row that the
// new width makes takes the direction of the paragraph's first row, so a
// row that later starts a paragraph of its own keeps it.
// Simulates a window made narrower under a right-to-left line, whose
// middle a program then erases.
#[test]
fn gives_the_rows_of_a_resized_paragraph_its_direction() {
    let mut term = Terminal::new(8, 3);
    let mut snap = Snapshot::default();
    // Select right to left at the start of the first row, print a line
    // that wraps, and select left to right again.
    term.advance(b"\x1b[2 kABCDEFGHIJ\x1b[0 k");
    // Make the terminal four columns wide: the line takes three rows.
    term.resize(4, 3);
    // Erase the second row whole, so that the third starts a paragraph of
    // its own: it stays right to left.
    term.advance(b"\x1b[2;1H\x1b[2K");
    assert_eq!(screen(&mut term, &mut snap), ["ABCD", "    ", "  IJ"]);
}

// Exercises EL 2: the row that it erases takes the current direction, as
// the rows that ED erases do.
// Simulates a program that selects right to left and clears the line it
// is on before printing.
#[test]
fn el_gives_the_row_it_erases_the_current_direction() {
    let mut term = Terminal::new(6, 1);
    let mut snap = Snapshot::default();
    // Print on the row, select right to left away from its start, erase
    // the row and print again from its start.
    term.advance(hebrew("ab").as_bytes());
    term.advance(b"\x1b[2 k\x1b[2K\r");
    term.advance(hebrew("ab").as_bytes());
    assert_eq!(screen(&mut term, &mut snap), [hebrew("    ba")]);
}

// Exercises the order of a row with a preedit: it covers the text of the
// preedit, also when the row itself did not change since the snapshot
// before, and the next snapshot brings back the order of the row alone.
// Simulates a Hebrew input method composing after a Latin letter.
#[test]
fn reorders_a_row_with_a_preedit() {
    let mut term = Terminal::new(6, 1);
    let mut snap = Snapshot::default();
    // Print a Latin letter and order the row.
    term.advance(b"A");
    assert_eq!(screen(&mut term, &mut snap), ["A     "]);
    // Lay two Hebrew letters after it: they show from right to left.
    term.snapshot(&mut snap);
    snap.show_preedit(&hebrew("ab"), None);
    snap.reorder();
    assert_eq!(shown(&snap.rows()[0]), hebrew("Aba   "));
    assert!(snap.rows()[0].right_to_left(1) && snap.rows()[0].right_to_left(2));
    // Without the preedit the row has its own order again.
    assert_eq!(screen(&mut term, &mut snap), ["A     "]);
}
