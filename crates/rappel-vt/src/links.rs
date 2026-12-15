use std::{collections::HashMap, sync::LazyLock};

use regex::Regex;

use crate::{
    grid::Row,
    search::{Match, Text, piece},
    selection::{Lines, Pos},
};

pub(crate) const MAX_URI: usize = 2083;
pub(crate) const MAX_ID: usize = 250;
const FIRST_LIMIT: usize = 64 << 10;
const MAX_BYTES: usize = 4 << 20;
const MAX_LINKS: usize = u16::MAX as usize;
const RETRY: u64 = MAX_LINKS as u64 / 4;
const WEB: &str = "http://";
static URL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(?:(?:https?|ftp|file)://|mailto:|www\.)[^\s<>"`{}|\\^]+"#).ok()
});

pub(crate) struct Links {
    keys: Vec<Box<str>>,
    find: HashMap<Box<str>, u16>,
    bytes: usize,
    limit: usize,
    auto: u64,
    asked: u64,
    retry: u64,
}

impl Links {
    pub(crate) fn new() -> Links {
        Links {
            keys: Vec::new(),
            find: HashMap::new(),
            bytes: 0,
            limit: FIRST_LIMIT,
            auto: 0,
            asked: 0,
            retry: 0,
        }
    }

    pub(crate) fn uri(&self, link: u16) -> Option<&str> {
        let key = self.keys.get(usize::from(link).checked_sub(1)?)?;
        key.split_once(';').map(|(_, uri)| uri)
    }

    pub(crate) fn wants_collect(&self) -> bool {
        self.full() && self.asked >= self.retry
    }

    pub(crate) fn find(&self, id: Option<&str>, uri: &str) -> Option<u16> {
        let key = format!("{};{uri}", id?);
        self.find.get(key.as_str()).copied()
    }

    pub(crate) fn add(&mut self, id: Option<&str>, uri: &str) -> u16 {
        self.asked += 1;
        if let Some(link) = self.find(id, uri) {
            return link;
        }
        let key = match id {
            Some(id) => format!("{id};{uri}"),
            None => {
                self.auto = self.auto.wrapping_add(1);
                format!(":{};{uri}", self.auto)
            }
        };
        self.push(key.into_boxed_str(), id.is_some())
    }

    pub(crate) fn collect<'a>(
        &mut self,
        rows: impl Iterator<Item = &'a mut Row>,
        pens: &mut [&mut u16],
    ) {
        let old = std::mem::take(&mut self.keys);
        let ids = std::mem::take(&mut self.find);
        self.bytes = 0;
        let mut moved = vec![0u16; old.len() + 1];
        let mut keep = |link: u16, links: &mut Links| {
            let Some(key) = usize::from(link).checked_sub(1).and_then(|at| old.get(at)) else {
                return 0;
            };
            let to = &mut moved[usize::from(link)];
            if *to == 0 {
                *to = links.push(key.clone(), ids.contains_key(key));
            }
            *to
        };
        for pen in pens.iter_mut() {
            **pen = keep(**pen, self);
        }
        for row in rows {
            for cell in row.cells.iter_mut().filter(|cell| cell.link() != 0) {
                let link = keep(cell.link(), self);
                if link != cell.link() {
                    cell.set_link(link);
                    row.damaged = true;
                }
            }
        }
        self.limit = FIRST_LIMIT.max(2 * self.bytes);
        self.retry = self.asked + if self.full() { RETRY } else { 0 };
    }

    fn full(&self) -> bool {
        let largest = cost(MAX_ID + 1 + MAX_URI, true);
        self.keys.len() >= MAX_LINKS || self.bytes > self.limit || self.bytes + largest > MAX_BYTES
    }

    fn push(&mut self, key: Box<str>, findable: bool) -> u16 {
        let cost = cost(key.len(), findable);
        if self.keys.len() >= MAX_LINKS || self.bytes + cost > MAX_BYTES {
            return 0;
        }
        self.bytes += cost;
        if findable {
            self.find.insert(key.clone(), self.keys.len() as u16 + 1);
        }
        self.keys.push(key);
        self.keys.len() as u16
    }
}

fn cost(len: usize, findable: bool) -> usize {
    let copies = 1 + usize::from(findable);
    copies * (len + size_of::<Box<str>>()) + size_of::<u16>()
}

pub(crate) fn url_at(lines: &Lines<'_>, text: &mut Text, pos: Pos) -> Option<(Match, String)> {
    let url = URL.as_ref()?;
    let (start, end) = piece(lines, pos.line);
    text.read(lines, start, end);
    url.find_iter(&text.text).find_map(|found| {
        let whole = text.place(lines, found.range());
        if pos < whole.start || whole.end < pos {
            return None;
        }
        let url = trim(found.as_str())?;
        let place = text.place(lines, found.start()..found.start() + url.len());
        (pos <= place.end).then(|| {
            let prefix = if starts(url, "www.") { WEB } else { "" };
            (place, format!("{prefix}{url}"))
        })
    })
}

fn starts(url: &str, head: &str) -> bool {
    url.get(..head.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(head))
}

fn trim(url: &str) -> Option<&str> {
    let head = if starts(url, "www.") {
        4
    } else if starts(url, "mailto:") {
        7
    } else {
        url.find("://")? + 3
    };
    let opens = [url.matches('(').count(), url.matches('[').count()];
    let mut closes = [url.matches(')').count(), url.matches(']').count()];
    let mut end = url.len();
    while let Some(last) = url[..end].chars().next_back() {
        let dropped = match last {
            '.' | ',' | ':' | ';' | '!' | '?' | '\'' => true,
            ')' => closes[0] > opens[0],
            ']' => closes[1] > opens[1],
            _ => false,
        };
        if !dropped {
            break;
        }
        match last {
            ')' => closes[0] -= 1,
            ']' => closes[1] -= 1,
            _ => {}
        }
        end -= last.len_utf8();
    }
    (end > head).then_some(&url[..end])
}

pub(crate) fn parse(params: &[u8], uri: &[u8]) -> Option<(Option<String>, String)> {
    if uri.is_empty() || uri.len() > MAX_URI {
        return None;
    }
    let uri = std::str::from_utf8(uri).ok()?;
    if uri.chars().any(char::is_control) {
        return None;
    }
    let id = params
        .split(|&byte| byte == b':')
        .find_map(|param| param.strip_prefix(b"id="))
        .filter(|id| !id.is_empty() && id.len() <= MAX_ID)
        .and_then(|id| std::str::from_utf8(id).ok())
        .filter(|id| !id.chars().any(char::is_control))
        .map(str::to_owned);
    Some((id, uri.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::{Links, MAX_BYTES, MAX_ID, MAX_LINKS, MAX_URI, RETRY, parse, trim};
    use crate::{
        bidi::Bidi,
        cell::{Cell, CellWidth, Style},
        command::RowMarks,
        grid::Row,
    };

    fn row(links: &[u16]) -> Row {
        let cells = links
            .iter()
            .map(|&link| {
                let mut cell = Cell::new('x', Style::default(), CellWidth::Narrow);
                cell.set_link(link);
                cell
            })
            .collect();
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

    // Exercises the ids of links: a link with an id given again keeps its
    // number, so that its parts show as one link, and a link without one
    // gets a new number every time, as in VTE.
    // Simulates a program that prints one link in two parts, then two links
    // to the same place without an id.
    #[test]
    fn keeps_one_number_for_a_link_with_an_id() {
        let mut links = Links::new();
        let first = links.add(Some("a"), "https://gnome.org");
        assert_eq!(links.add(Some("a"), "https://gnome.org"), first);
        assert_ne!(links.add(Some("b"), "https://gnome.org"), first);
        let plain = links.add(None, "https://gnome.org");
        assert_ne!(links.add(None, "https://gnome.org"), plain);
        assert_eq!(links.uri(first), Some("https://gnome.org"));
        assert_eq!(links.uri(0), None);
        assert_eq!(links.uri(99), None);
    }

    // Exercises the collection of links that no cell holds any more: the
    // table keeps the links of the cells and of the pens, gives them new
    // numbers and drops the rest.
    // Simulates three links, of which a cell holds the third and the pen
    // the second, and a row without links.
    #[test]
    fn collects_the_links_that_no_cell_holds() {
        let mut links = Links::new();
        let [_, second, third] = ["a", "b", "c"].map(|id| links.add(Some(id), id));
        let mut rows = [row(&[0, third, third]), row(&[0])];
        let mut pen = second;
        links.collect(rows.iter_mut(), &mut [&mut pen]);
        // The row whose links got new numbers is damaged, so that a kept
        // snapshot copies it again; the other is not.
        assert!(rows[0].damaged);
        assert!(!rows[1].damaged);
        // The pen's link comes first, then the cells'.
        assert_eq!(links.uri(pen), Some("b"));
        let held = rows[0].cells[1].link();
        assert_eq!(rows[0].cells[2].link(), held);
        assert_eq!(links.uri(held), Some("c"));
        assert_eq!(rows[0].cells[0].link(), 0);
        assert_eq!(links.uri(3), None);
        // An id given again finds the link that was kept.
        assert_eq!(links.add(Some("c"), "c"), held);
    }

    // Exercises the parameters of OSC 8: the id among the parameters, a URI
    // up to 2083 bytes and an id up to 250, as in VTE, and no control
    // characters.
    // Simulates links with and without an id, overlong ones, and broken
    // ones.
    #[test]
    fn reads_the_parameters_of_osc_8() {
        let uri = "https://gnome.org";
        let id = |id: &str| Some((Some(id.to_owned()), uri.to_owned()));
        assert_eq!(parse(b"id=x", uri.as_bytes()), id("x"));
        assert_eq!(parse(b"a=1:id=x:b=2", uri.as_bytes()), id("x"));
        assert_eq!(parse(b"", uri.as_bytes()), Some((None, uri.to_owned())));
        // An empty or overlong id counts as none.
        assert_eq!(parse(b"id=", uri.as_bytes()), Some((None, uri.to_owned())));
        let long = format!("id={}", "i".repeat(MAX_ID + 1));
        assert_eq!(
            parse(long.as_bytes(), uri.as_bytes()),
            Some((None, uri.to_owned()))
        );
        // An empty, overlong or broken URI ends the link.
        assert_eq!(parse(b"", b""), None);
        assert_eq!(parse(b"", "u".repeat(MAX_URI + 1).as_bytes()), None);
        assert!(parse(b"", "u".repeat(MAX_URI).as_bytes()).is_some());
        assert_eq!(parse(b"", b"https://\xff"), None);
        assert_eq!(parse(b"", b"https://a\x07b"), None);
    }

    // Exercises a table that cells fill: at 65535 links it gives no more
    // numbers, and once a collection keeps them all, it collects again only
    // after a quarter of that many links were asked for, rather than at
    // every new link.
    // Simulates a program that prints one link per line, far more than the
    // table holds, all of them still in the scrollback.
    #[test]
    fn collects_a_full_table_rarely() {
        let mut links = Links::new();
        let held: Vec<u16> = (0..MAX_LINKS).map(|_| links.add(None, "u")).collect();
        assert_eq!(held.last().copied(), Some(MAX_LINKS as u16));
        assert_eq!(links.add(None, "u"), 0);
        assert!(links.wants_collect());
        // A collection that keeps every link leaves the table full, and
        // waits before it collects again.
        let mut rows = [row(&held)];
        links.collect(rows.iter_mut(), &mut []);
        assert!(!links.wants_collect());
        for _ in 1..RETRY {
            assert_eq!(links.add(None, "u"), 0);
        }
        assert!(!links.wants_collect());
        assert_eq!(links.add(None, "u"), 0);
        assert!(links.wants_collect());
    }

    // Exercises the cap on the bytes of the table: long links stop getting
    // numbers before the table holds 4 MiB, whatever their count.
    // Simulates a program that prints links of the longest URI.
    #[test]
    fn caps_the_bytes_of_the_table() {
        let mut links = Links::new();
        let uri = "u".repeat(MAX_URI);
        let given = (0..MAX_LINKS)
            .map(|_| links.add(None, &uri))
            .take_while(|&link| link != 0)
            .count();
        assert!(given > 1000 && given < MAX_BYTES / MAX_URI, "{given} links");
        assert!(links.bytes <= MAX_BYTES);
        assert!(links.wants_collect());
    }

    // Exercises the ends of a link found in text: the punctuation after it
    // and closing brackets without an opening one are dropped, and what
    // is left must hold more than the scheme.
    // Simulates links at the end of sentences, in brackets, and schemes
    // alone.
    #[test]
    fn trims_the_end_of_a_link() {
        assert_eq!(trim("https://x.org/a."), Some("https://x.org/a"));
        assert_eq!(trim("https://x.org/a_(b))."), Some("https://x.org/a_(b)"));
        assert_eq!(trim("https://x.org/a]]]"), Some("https://x.org/a"));
        assert_eq!(trim("www.x.org,"), Some("www.x.org"));
        assert_eq!(trim("mailto:a@b.c!"), Some("mailto:a@b.c"));
        assert_eq!(trim("mailto:."), None);
        assert_eq!(trim("https://."), None);
        assert_eq!(trim("www.)"), None);
    }

    // Exercises the size of a cell: the number of its link fits the padding
    // of a cell, which stays at 28 bytes.
    // Simulates nothing; it checks the layout of the types.
    #[test]
    fn keeps_the_cell_at_28_bytes() {
        assert_eq!(size_of::<crate::cell::Cell>(), 28);
    }
}
