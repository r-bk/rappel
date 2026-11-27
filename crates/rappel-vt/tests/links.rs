use rappel_vt::{Link, Snapshot, Terminal};

const GNOME: &str = "https://gnome.org";

fn term(cols: u16, rows: u16, input: &str) -> Terminal {
    let mut term = Terminal::new(cols, rows);
    term.advance(input.as_bytes());
    term
}

fn declared(uri: &str) -> Option<Link> {
    Some(Link {
        uri: uri.to_owned(),
        declared: true,
    })
}

fn found(uri: &str) -> Option<Link> {
    Some(Link {
        uri: uri.to_owned(),
        declared: false,
    })
}

fn hovered(term: &mut Terminal) -> Vec<String> {
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    snap.rows()
        .iter()
        .enumerate()
        .flat_map(|(row, cells)| {
            cells
                .hovered()
                .iter()
                .map(move |cols| format!("{row}:{}-{}", cols.start, cols.end - 1))
        })
        .collect()
}

// Exercises OSC 8: the cells printed between a link and its end hold it,
// SGR 0 keeps it, as in VTE, and the cells after the end and erased cells
// hold none.
// Simulates a program that prints a link in bold, resets its colors in
// the middle, ends the link, then erases part of it.
#[test]
fn keeps_the_link_of_each_cell() {
    let link = format!("\x1b]8;;{GNOME}\x1b\\\x1b[1mgno\x1b[0mme\x1b]8;;\x1b\\ x");
    let mut term = term(20, 2, &link);
    assert_eq!(term.link_at(0, 0), declared(GNOME));
    assert_eq!(term.link_at(0, 4), declared(GNOME));
    assert_eq!(term.link_at(0, 6), None);
    // Erasing a cell drops its link.
    term.advance(b"\x1b[1;1H\x1b[X");
    assert_eq!(term.link_at(0, 0), None);
    assert_eq!(term.link_at(0, 1), declared(GNOME));
}

// Exercises a URI that holds many semicolons: the link keeps all of them.
// Simulates a link to a page whose query separates its fields with
// semicolons.
#[test]
fn keeps_the_semicolons_of_a_uri() {
    // Print a letter under a link whose URI holds twenty semicolons, and
    // read the link of its cell.
    let uri = format!("{GNOME}/?{}", "a=1;".repeat(20));
    let mut term = term(20, 2, &format!("\x1b]8;;{uri}\x1b\\x\x1b]8;;\x1b\\"));
    assert_eq!(term.link_at(0, 0), declared(&uri));
}

// Exercises the parts of a link with an id: hovering one part marks every
// part on the screen, and a link without an id marks only its own cells.
// Simulates a link printed in two parts with the same id on two rows, and
// another one without an id after the first part.
#[test]
fn marks_every_part_of_a_hovered_link() {
    let part = |text: &str| format!("\x1b]8;id=a;{GNOME}\x1b\\{text}\x1b]8;;\x1b\\");
    let other = format!("\x1b]8;;{GNOME}\x1b\\zz\x1b]8;;\x1b\\");
    let input = format!("{} {other}\r\n{}", part("one"), part("two"));
    let mut term = term(20, 3, &input);
    // Hover the first part: both parts are marked, the other link is not.
    assert_eq!(term.hover_link(Some((0, 1))), declared(GNOME));
    assert_eq!(hovered(&mut term), ["0:0-2", "1:0-2"]);
    // Hover the link without an id: only its cells are marked.
    assert_eq!(term.hover_link(Some((0, 4))), declared(GNOME));
    assert_eq!(hovered(&mut term), ["0:4-5"]);
    // Away from the links nothing is marked, and the end of the hover
    // clears the marks.
    assert_eq!(term.hover_link(Some((2, 0))), None);
    assert_eq!(hovered(&mut term), Vec::<String>::new());
    term.hover_link(Some((0, 0)));
    term.hover_link(None);
    assert_eq!(hovered(&mut term), Vec::<String>::new());
}

// Exercises the links found in plain text: http, https, ftp, file and
// mailto links and bare www hosts, which open over http, without the
// punctuation that ends a sentence or a closing bracket that has no
// opening one.
// Simulates text with links in a sentence, in brackets and in a path.
#[test]
fn finds_links_in_plain_text() {
    let text = "see https://gnome.org/a_(b). and (ftp://x.org/f) or www.gnome.org, mailto:a@b.c";
    let mut sentence = term(100, 1, text);
    assert_eq!(sentence.link_at(0, 6), found("https://gnome.org/a_(b)"));
    assert_eq!(sentence.link_at(0, 34), found("ftp://x.org/f"));
    assert_eq!(sentence.link_at(0, 54), found("http://www.gnome.org"));
    assert_eq!(sentence.link_at(0, 70), found("mailto:a@b.c"));
    // Outside a link, on its punctuation and past the text, there is none.
    assert_eq!(sentence.link_at(0, 1), None);
    assert_eq!(sentence.link_at(0, 27), None);
    assert_eq!(sentence.link_at(0, 99), None);
    // A scheme alone and a scheme inside a word are no links.
    let mut words = term(40, 1, "https:// xhttp://a.org www.");
    assert_eq!(words.link_at(0, 2), None);
    assert_eq!(words.link_at(0, 12), None);
    assert_eq!(words.link_at(0, 24), None);
    // A local file link counts too.
    let mut file = term(40, 1, "file:///tmp/a.txt");
    assert_eq!(file.link_at(0, 3), found("file:///tmp/a.txt"));
}

// Exercises a link found in text that wraps: it runs from one row into
// the next, and hovering it marks both parts.
// Simulates a link longer than the terminal is wide.
#[test]
fn finds_a_link_across_wrapped_rows() {
    let mut term = term(10, 3, "go https://gnome.org now");
    assert_eq!(term.hover_link(Some((1, 2))), found(GNOME));
    assert_eq!(hovered(&mut term), ["0:3-9", "1:0-9"]);
}

// Exercises the links that the terminal ignores: an overlong URI, as in
// VTE, ends the link rather than starting one.
// Simulates a link of 2084 bytes.
#[test]
fn ignores_an_overlong_link() {
    let long = format!("https://{}", "a".repeat(2084 - 8));
    let mut term = term(20, 1, &format!("\x1b]8;;{long}\x1b\\x"));
    assert_eq!(term.link_at(0, 0), None);
}

// Exercises the table of links: once it outgrows its limit, it keeps only
// the links that cells hold, so the links that remain still resolve.
// Simulates thousands of links printed through a small scrollback.
#[test]
fn keeps_the_links_that_cells_hold() {
    let mut term = Terminal::new(40, 2);
    term.set_scrollback_limit(4096);
    for at in 0..5000 {
        let link = format!("\x1b]8;;https://gnome.org/{at}\x1b\\{at}\x1b]8;;\x1b\\\r\n");
        term.advance(link.as_bytes());
    }
    assert_eq!(term.link_at(0, 0), declared("https://gnome.org/4999"));
    term.scroll_view_up(1);
    assert_eq!(term.link_at(0, 0), declared("https://gnome.org/4998"));
}

// Exercises the resets that end a link: DECSTR and RIS reset the pen, and
// the link with it, as SGR 0 does not.
// Simulates a link ended by a soft reset after one cell, and one ended by
// a full reset.
#[test]
fn resets_end_the_link() {
    let link = format!("\x1b]8;;{GNOME}\x1b\\");
    let mut soft = term(20, 2, &format!("{link}a\x1b[!pb"));
    assert_eq!(soft.link_at(0, 0), declared(GNOME));
    assert_eq!(soft.link_at(0, 1), None);
    let mut full = term(20, 2, &format!("{link}a\x1bcd"));
    assert_eq!(full.link_at(0, 0), None);
}
