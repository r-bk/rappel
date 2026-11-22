use rappel_vt::{Query, SearchOptions, SearchState, Snapshot, Terminal};

const PLAIN: SearchOptions = SearchOptions {
    match_case: false,
    whole_words: false,
    regex: false,
};

fn term(cols: u16, rows: u16, input: &str) -> Terminal {
    let mut term = Terminal::new(cols, rows);
    term.advance(input.as_bytes());
    term
}

fn finish(term: &mut Terminal) -> SearchState {
    loop {
        let state = term.continue_search();
        if state != SearchState::Searching {
            return state;
        }
    }
}

fn find(term: &mut Terminal, text: &str, options: SearchOptions) -> SearchState {
    let query = Query::new(text, options).expect("the query compiles");
    match term.search(query) {
        SearchState::Searching => finish(term),
        state => state,
    }
}

fn shown(term: &mut Terminal) -> String {
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    let mut out = String::new();
    for row in snap.rows() {
        let mut text = String::new();
        for col in 0..row.cells().len() {
            row.push_text(col, &mut text);
        }
        let marks: Vec<String> = row
            .found()
            .iter()
            .map(|mark| {
                let current = if mark.current { "*" } else { "" };
                format!("{}-{}{current}", mark.cols.start, mark.cols.end - 1)
            })
            .collect();
        out.push_str(&format!("{}|{}\n", text.trim_end(), marks.join(" ")));
    }
    out
}

// Exercises the steps from match to match: Enter goes to the older match,
// Shift+Enter to the newer one, and both wrap around at the ends.
// Simulates three lines with "foo" in a terminal of three rows, two of
// them in the scrollback.
#[test]
fn steps_to_older_and_newer_matches_and_wraps_around() {
    let mut term = term(10, 3, "a foo\r\nb\r\nc foo\r\nd\r\ne foo\r\nf");
    // Typing finds the newest match at or above the bottom of the view,
    // and marks it as the current one.
    assert_eq!(find(&mut term, "foo", PLAIN), SearchState::Found);
    assert_eq!(shown(&mut term), "d|\ne foo|2-4*\nf|\n");
    // The older match lies in the scrollback: the view scrolls to show it
    // in the middle, with the row below the view too.
    term.search_older();
    assert_eq!(finish(&mut term), SearchState::Found);
    assert_eq!(term.view_offset(), 2);
    assert_eq!(shown(&mut term), "b|\nc foo|2-4*\nd|\ne foo|2-4\n");
    // The oldest match is the first line.
    term.search_older();
    assert_eq!(finish(&mut term), SearchState::Found);
    assert_eq!(shown(&mut term), "a foo|2-4*\nb|\nc foo|2-4\nd|\n");
    // Past the oldest match the search wraps around to the newest one,
    // and the view scrolls back down.
    term.search_older();
    assert_eq!(finish(&mut term), SearchState::Found);
    assert_eq!(term.view_offset(), 0);
    assert_eq!(shown(&mut term), "d|\ne foo|2-4*\nf|\n");
    // Past the newest match the search wraps around to the oldest one.
    term.search_newer();
    assert_eq!(finish(&mut term), SearchState::Found);
    assert_eq!(shown(&mut term), "a foo|2-4*\nb|\nc foo|2-4\nd|\n");
    // Newer from there is the match in the middle, which shows already,
    // so the view stays.
    term.search_newer();
    assert_eq!(finish(&mut term), SearchState::Found);
    assert_eq!(shown(&mut term), "a foo|2-4\nb|\nc foo|2-4*\nd|\n");
}

// Exercises a single match: stepping keeps it, since the search wraps
// around to it, and a text found nowhere marks nothing.
// Simulates one line with "foo", then a word that is not on the screen.
#[test]
fn keeps_a_single_match_and_reports_none() {
    let mut term = term(10, 2, "x foo");
    assert_eq!(find(&mut term, "foo", PLAIN), SearchState::Found);
    // Older and newer come back to the same match.
    term.search_older();
    assert_eq!(finish(&mut term), SearchState::Found);
    term.search_newer();
    assert_eq!(finish(&mut term), SearchState::Found);
    assert_eq!(shown(&mut term), "x foo|2-4*\n|\n");
    // A word that is not there is not found and marks nothing.
    assert_eq!(find(&mut term, "bar", PLAIN), SearchState::NotFound);
    assert_eq!(shown(&mut term), "x foo|\n|\n");
    // Without a search, stepping searches nothing.
    term.end_search();
    assert_eq!(term.search_older(), SearchState::Idle);
    assert_eq!(term.continue_search(), SearchState::Idle);
}

// Exercises text that wraps: a match may run from one row into the next.
// Simulates a line longer than the terminal is wide.
#[test]
fn finds_text_across_wrapped_rows() {
    let mut term = term(6, 3, "say hello world");
    assert_eq!(find(&mut term, "hello w", PLAIN), SearchState::Found);
    assert_eq!(shown(&mut term), "say he|4-5*\nllo wo|0-4*\nrld|\n");
}

// Exercises the options: case is ignored unless matching case, whole words
// leave out matches inside longer words, and a regular expression is taken
// as written, while plain text is taken literally.
// Simulates "Foo foo food" searched with each option, then a bad
// expression.
#[test]
fn takes_the_options() {
    let mut term = term(20, 1, "Foo foo food f(o");
    // Without options every "foo" matches, and typing picks the last one.
    assert_eq!(find(&mut term, "FOO", PLAIN), SearchState::Found);
    assert_eq!(shown(&mut term), "Foo foo food f(o|0-2 4-6 8-10*\n");
    // Matching case leaves out "Foo".
    let case = SearchOptions {
        match_case: true,
        ..PLAIN
    };
    assert_eq!(find(&mut term, "foo", case), SearchState::Found);
    assert_eq!(shown(&mut term), "Foo foo food f(o|4-6 8-10*\n");
    // Whole words leave out the "foo" of "food".
    let words = SearchOptions {
        whole_words: true,
        ..PLAIN
    };
    assert_eq!(find(&mut term, "foo", words), SearchState::Found);
    assert_eq!(shown(&mut term), "Foo foo food f(o|0-2 4-6*\n");
    // A regular expression matches by its pattern, and its alternatives
    // stay inside the word boundaries.
    let regex = SearchOptions {
        regex: true,
        ..PLAIN
    };
    assert_eq!(find(&mut term, "fo+d", regex), SearchState::Found);
    assert_eq!(shown(&mut term), "Foo foo food f(o|8-11*\n");
    let both = SearchOptions {
        whole_words: true,
        regex: true,
        ..PLAIN
    };
    assert_eq!(find(&mut term, "Foo|food", both), SearchState::Found);
    assert_eq!(shown(&mut term), "Foo foo food f(o|0-2 4-6 8-11*\n");
    // A pattern that also matches nothing, such as o*, marks only what it
    // matches, and the search starts from the place of the current match.
    assert_eq!(find(&mut term, "o*", regex), SearchState::Found);
    assert_eq!(shown(&mut term), "Foo foo food f(o|1-2 5-6* 9-10 15-15\n");
    // Plain text takes ( literally, and a regular expression refuses it.
    assert_eq!(find(&mut term, "f(", PLAIN), SearchState::Found);
    assert!(Query::new("f(", regex).is_none());
    // An expression that does not compile alone does not compile inside
    // the word boundaries either, though the boundaries would close it.
    assert!(Query::new("a)(b", regex).is_none());
    assert!(Query::new("a)(b", both).is_none());
}

// Exercises typing on: a longer text that still matches the current match
// keeps it, rather than jumping to another match.
// Simulates "fo" typed, Enter pressed to go to the older match, then "o"
// added.
#[test]
fn typing_keeps_the_current_match_when_it_still_matches() {
    let mut term = term(20, 2, "foo x\r\nfoo y fo");
    assert_eq!(find(&mut term, "fo", PLAIN), SearchState::Found);
    assert_eq!(shown(&mut term), "foo x|0-1\nfoo y fo|0-1 6-7*\n");
    term.search_older();
    assert_eq!(finish(&mut term), SearchState::Found);
    assert_eq!(shown(&mut term), "foo x|0-1\nfoo y fo|0-1* 6-7\n");
    // The current match grows with the text.
    assert_eq!(find(&mut term, "foo", PLAIN), SearchState::Found);
    assert_eq!(shown(&mut term), "foo x|0-2\nfoo y fo|0-2*\n");
}

// Exercises matches while the program goes on printing: they are places in
// the scrollback, so they move up with their text.
// Simulates a match found, then two more lines printed.
#[test]
fn matches_move_with_their_rows() {
    let mut term = term(10, 3, "a\r\nfoo\r\nb");
    assert_eq!(find(&mut term, "foo", PLAIN), SearchState::Found);
    assert_eq!(shown(&mut term), "a|\nfoo|0-2*\nb|\n");
    // A new line moves the match up with its row.
    term.advance(b"\r\nc");
    assert_eq!(shown(&mut term), "foo|0-2*\nb|\nc|\n");
    // Another pushes it into the scrollback, and scrolled back into view
    // it is still the current match.
    term.advance(b"\r\nd");
    assert_eq!(shown(&mut term), "b|\nc|\nd|\n");
    term.scroll_view_up(1);
    assert_eq!(shown(&mut term), "foo|0-2*\nb|\nc|\nd|\n");
    // A program that writes over a match leaves no match there.
    term.scroll_view_to_bottom();
    assert_eq!(find(&mut term, "c", PLAIN), SearchState::Found);
    assert_eq!(shown(&mut term), "b|\nc|0-0*\nd|\n");
    term.advance(b"\x1b[2;1Hx");
    assert_eq!(shown(&mut term), "b|\nx|\nd|\n");
}

// Exercises what drops the current match: a resize, which moves the text
// to other rows, and a switch to the other screen.
// Simulates a match found, the terminal made narrower, then a program
// that takes the alternate screen.
#[test]
fn forgets_the_current_match_when_the_rows_move() {
    let mut term = term(10, 3, "foo\r\nbar");
    assert_eq!(find(&mut term, "foo", PLAIN), SearchState::Found);
    // After a resize the matches still show, none of them current.
    term.resize(8, 3);
    assert_eq!(term.continue_search(), SearchState::Idle);
    assert_eq!(shown(&mut term), "foo|0-2\nbar|\n|\n");
    // Enter then searches from the bottom of the view.
    term.search_older();
    assert_eq!(finish(&mut term), SearchState::Found);
    assert_eq!(shown(&mut term), "foo|0-2*\nbar|\n|\n");
    // The alternate screen holds no match, and none is current back on
    // the primary screen.
    term.advance(b"\x1b[?1049h");
    assert_eq!(shown(&mut term), "|\n|\n|\n");
    term.advance(b"\x1b[?1049l");
    assert_eq!(shown(&mut term), "foo|0-2\nbar|\n|\n");
}

// Exercises the batches of a long search: each call reads a capped number
// of cells, so a long scrollback takes several calls.
// Simulates a word at the top of 5000 lines of a wide terminal.
#[test]
fn searches_a_long_scrollback_in_batches() {
    let mut term = Terminal::new(200, 24);
    term.advance(b"needle\r\n");
    for line in 0..5000 {
        term.advance(format!("line {line} {}\r\n", "x".repeat(150)).as_bytes());
    }
    let query = Query::new("needle", PLAIN).unwrap();
    assert_eq!(term.search(query), SearchState::Searching);
    let mut calls = 1;
    let state = loop {
        let state = term.continue_search();
        if state != SearchState::Searching {
            break state;
        }
        calls += 1;
    };
    assert_eq!(state, SearchState::Found);
    assert!(calls > 2, "the search took {calls} calls");
    // The view scrolls to the top, where the word is.
    let text = shown(&mut term);
    assert!(text.starts_with("needle|0-5*\n"), "{text}");
}

// Exercises a line that wraps over more than 256 rows: it is searched in
// pieces of 256 rows, cut at the same rows whatever row the search starts
// from, so a match across a cut is not found, and one inside a piece is.
// Simulates a line of 300 rows of 4 columns with two words in it.
#[test]
fn cuts_long_lines_into_pieces() {
    let mut line = "x".repeat(4 * 300);
    line.replace_range(4 * 255 - 1..4 * 255 + 1, "ab");
    line.replace_range(4 * 256 - 1..4 * 256 + 1, "cd");
    let mut term = term(4, 3, &line);
    // "ab" runs from row 254 into row 255, inside the first piece.
    assert_eq!(find(&mut term, "ab", PLAIN), SearchState::Found);
    // "cd" runs from row 255 into row 256, across the cut.
    assert_eq!(find(&mut term, "cd", PLAIN), SearchState::NotFound);
}

// Exercises wide characters: a match that ends on one covers both of its
// cells.
// Simulates two Japanese characters, the second one searched.
#[test]
fn covers_both_cells_of_a_wide_character() {
    let mut term = term(10, 1, "\u{65e5}\u{672c}x");
    assert_eq!(find(&mut term, "\u{672c}", PLAIN), SearchState::Found);
    assert_eq!(shown(&mut term), "\u{65e5}\u{672c}x|2-3*\n");
}
