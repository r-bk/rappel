use rappel_vt::{PickKind, PickText, Terminal};

fn picked(term: &mut Terminal) -> Vec<(PickKind, String, u16, u16)> {
    let texts = term.pick_texts();
    texts
        .into_iter()
        .map(
            |PickText {
                 kind,
                 text,
                 row,
                 col,
                 ..
             }| (kind, text, row, col),
        )
        .collect()
}

// Exercises the kinds of texts that quick pick offers: URLs, paths with
// and without a line and a column, and hashes, each at its first cell.
// Simulates the output of a compiler, of git log and of a page of links.
#[test]
fn finds_urls_paths_and_hashes() {
    let mut term = Terminal::new(60, 6);
    let input = [
        "error: src/main.rs:12:5: expected one",
        "see https://gnome.org/a_(b)). and www.x.org,",
        "commit 1a2b3c4d5e6f7 and 1234567 or deadbeef",
        "/etc/hosts ~/.bashrc ./run ../up Cargo.toml.",
        "and/or 0.17.2 / ./ e.g. a/b(1) 'quoted/x' $HOME/y",
    ];
    term.advance(input.join("\r\n").as_bytes());
    let path = |text: &str, row, col| (PickKind::Path, text.to_owned(), row, col);
    let hash = |text: &str, row, col| (PickKind::Hash, text.to_owned(), row, col);
    let url = |text: &str, row, col| (PickKind::Url, text.to_owned(), row, col);
    assert_eq!(
        picked(&mut term),
        [
            // A path with its line and column, without the colon after.
            path("src/main.rs:12:5", 0, 7),
            // URLs without the punctuation after them.
            url("https://gnome.org/a_(b)", 1, 4),
            url("www.x.org", 1, 34),
            // Hashes with a letter, and not digits alone.
            hash("1a2b3c4d5e6f7", 2, 7),
            hash("deadbeef", 2, 36),
            // Paths from the root, the home, the working directory and
            // the one above, and a name with an extension.
            path("/etc/hosts", 3, 0),
            path("~/.bashrc", 3, 11),
            path("./run", 3, 21),
            path("../up", 3, 27),
            path("Cargo.toml", 3, 33),
            // Words with a slash: quick pick keeps only those that exist.
            // A version, a lone slash and dots are no paths, a path
            // stops at a bracket and a quote, and a variable is none.
            path("and/or", 4, 0),
            path("e.g", 4, 19),
            path("a/b", 4, 24),
            path("quoted/x", 4, 32),
        ]
    );
}

// Exercises the texts of links: a link of OSC 8 is offered with the text
// that shows and its target, and takes the URLs, paths and hashes inside
// it; a URL takes the paths inside it.
// Simulates a link of OSC 8 whose text is a path, and a URL with a path.
#[test]
fn links_take_the_texts_inside_them() {
    let mut term = Terminal::new(40, 2);
    let link = "\x1b]8;;https://gnome.org/x\x1b\\src/lib.rs 1a2b3c4\x1b]8;;\x1b\\";
    term.advance(format!("{link} https://a.org/b/c.rs").as_bytes());
    let texts = term.pick_texts();
    let link = PickText {
        kind: PickKind::Link,
        text: "src/lib.rs 1a2b3c4".to_owned(),
        target: Some("https://gnome.org/x".to_owned()),
        row: 0,
        col: 0,
    };
    let url = PickText {
        kind: PickKind::Url,
        text: "https://a.org/b/c.rs".to_owned(),
        target: Some("https://a.org/b/c.rs".to_owned()),
        row: 0,
        col: 19,
    };
    assert_eq!(texts, [link, url]);
}

// Exercises texts across wrapped rows: a URL and a link of OSC 8 that
// wrap are each one text, and www. opens as a web link.
// Simulates a narrow terminal that wraps a URL and a link.
#[test]
fn joins_wrapped_rows() {
    let mut term = Terminal::new(10, 4);
    term.advance(b"www.gnome.org/abc\r\n");
    term.advance(b"\x1b]8;;file:///x\x1b\\0123456789ab\x1b]8;;\x1b\\");
    let texts = term.pick_texts();
    let shown: Vec<_> = texts
        .iter()
        .map(|text| {
            (
                text.kind,
                text.text.as_str(),
                text.target.as_deref(),
                text.row,
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            (
                PickKind::Url,
                "www.gnome.org/abc",
                Some("http://www.gnome.org/abc"),
                0
            ),
            (PickKind::Link, "0123456789ab", Some("file:///x"), 2),
        ]
    );
}

// Exercises the rows that quick pick reads: only those that show, with
// the view scrolled back.
// Simulates paths printed on more rows than the screen holds, and the
// view scrolled back by two rows.
#[test]
fn reads_only_the_shown_rows() {
    let mut term = Terminal::new(10, 2);
    // Five rows of paths, of which the last two show.
    term.advance(b"/a\r\n/b\r\n/c\r\n/d\r\n/e");
    let texts: Vec<String> = term
        .pick_texts()
        .into_iter()
        .map(|text| text.text)
        .collect();
    assert_eq!(texts, ["/d", "/e"]);
    // Scrolled back by two rows, the view shows /b and /c.
    term.scroll_view_up(2);
    let texts: Vec<_> = term
        .pick_texts()
        .into_iter()
        .map(|text| (text.text, text.row))
        .collect();
    assert_eq!(texts, [("/b".to_owned(), 0), ("/c".to_owned(), 1)]);
}
