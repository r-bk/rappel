use std::{
    cell::RefCell,
    collections::{BTreeSet, HashSet},
    fmt, fs,
    io::{self, ErrorKind},
    path::Path,
};

use kdl::KdlDocument;

use crate::{Error, errors::kind::*, reader::Group};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub line: usize,
    pub column: usize,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Problem {
    pub place: Place,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.place, self.message)
    }
}

#[derive(Default)]
pub struct Config {
    text: String,
    lines: Vec<usize>,
    document: KdlDocument,
    failed: bool,
    problems: RefCell<BTreeSet<Problem>>,
    asked: RefCell<Asked>,
}

#[derive(Default)]
struct Asked {
    groups: HashSet<usize>,
    settings: HashSet<usize>,
}

impl Config {
    pub fn load(path: &Path) -> Result<Option<Self>, Error> {
        Self::read(path).or_else(|error| {
            tracing::warn!(path = %path.display(), %error, "cannot read the config file");
            READ_FAILED.into()
        })
    }

    pub fn read(path: &Path) -> io::Result<Option<Self>> {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(Self::parse(&bytes))),
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    pub fn parse(bytes: &[u8]) -> Self {
        let text = match str::from_utf8(bytes) {
            Ok(text) => text,
            Err(error) => {
                let valid = str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default();
                let config = Self::unparsed(valid);
                config.report(valid.len(), "the file is not UTF-8 text");
                return config;
            }
        };
        match KdlDocument::parse_v2(text) {
            Ok(document) => Self {
                text: text.to_owned(),
                lines: line_starts(text),
                document,
                ..Self::default()
            },
            Err(error) => {
                let config = Self::unparsed(text);
                for diagnostic in &error.diagnostics {
                    let message = match &diagnostic.help {
                        Some(help) => format!("{diagnostic}. {help}"),
                        None => diagnostic.to_string(),
                    };
                    config.report(diagnostic.span.offset(), message);
                }
                config
            }
        }
    }

    pub fn parsed(&self) -> bool {
        !self.failed
    }

    pub fn root(&self) -> Group<'_> {
        Group::root(self)
    }

    pub fn problems(&self) -> Vec<Problem> {
        self.report_unknown(&self.document, None);
        self.problems.borrow().iter().cloned().collect()
    }

    pub(crate) fn document(&self) -> &KdlDocument {
        &self.document
    }

    pub(crate) fn place(&self, offset: usize) -> Place {
        place(&self.text, &self.lines, offset)
    }

    pub(crate) fn ask_group(&self, offset: usize) {
        self.asked.borrow_mut().groups.insert(offset);
    }

    pub(crate) fn ask_setting(&self, offset: usize) {
        self.asked.borrow_mut().settings.insert(offset);
    }

    pub(crate) fn report(&self, offset: usize, message: impl Into<String>) {
        let problem = Problem {
            place: self.place(offset),
            message: message.into(),
        };
        self.problems.borrow_mut().insert(problem);
    }

    fn report_unknown(&self, document: &KdlDocument, group: Option<&str>) {
        let asked = self.asked.borrow();
        for node in document.nodes() {
            let offset = node.span().offset();
            let name = node.name().value();
            if asked.settings.contains(&offset) {
                continue;
            }
            if !asked.groups.contains(&offset) {
                self.report(offset, unknown(name, group));
                continue;
            }
            for entry in node.entries() {
                let offset = entry.span().offset();
                if let Some(key) = entry.name()
                    && !asked.settings.contains(&offset)
                {
                    self.report(offset, unknown(key.value(), Some(name)));
                }
            }
            if let Some(children) = node.children() {
                self.report_unknown(children, Some(name));
            }
        }
    }

    fn unparsed(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            lines: line_starts(text),
            failed: true,
            ..Self::default()
        }
    }
}

pub(crate) fn unknown(name: &str, group: Option<&str>) -> String {
    match group {
        Some(group) => format!("{name} is not a setting of {group}"),
        None => format!("{name} is not a setting"),
    }
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '\r' if chars.peek().is_some_and(|&(_, next)| next == '\n') => {}
            '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                starts.push(at + c.len_utf8());
            }
            _ => {}
        }
    }
    starts
}

fn place(text: &str, lines: &[usize], offset: usize) -> Place {
    let offset = text.floor_char_boundary(offset);
    let line = lines.partition_point(|&start| start <= offset).max(1);
    let start = lines.get(line - 1).copied().unwrap_or(0);
    let before = &text[start..offset];
    if before.ends_with('\r') && text[offset..].starts_with('\n') {
        return Place {
            line: line + 1,
            column: 1,
        };
    }
    let before = match start {
        0 => before.strip_prefix('\u{feff}').unwrap_or(before),
        _ => before,
    };
    Place {
        line,
        column: before.chars().count() + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: usize, column: usize) -> Place {
        Place { line, column }
    }

    fn place_of(text: &str, offset: usize) -> Place {
        place(text, &line_starts(text), offset)
    }

    fn scan(text: &str, offset: usize) -> Place {
        let before = &text[..text.floor_char_boundary(offset)];
        let mut chars = before
            .strip_prefix('\u{feff}')
            .unwrap_or(before)
            .chars()
            .peekable();
        let (mut line, mut column) = (1, 1);
        while let Some(c) = chars.next() {
            match c {
                '\r' if chars.peek() == Some(&'\n') => {}
                '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                    line += 1;
                    column = 1;
                }
                _ => column += 1,
            }
        }
        Place { line, column }
    }

    // Exercises the line and column of an offset.
    // Simulates a problem in the middle of a file with plain LF lines.
    #[test]
    fn counts_lines_and_columns_from_one() {
        let text = "edge top\nwidth \"80%\"\n";
        // The first byte is at 1:1.
        assert_eq!(place_of(text, 0), at(1, 1));
        // The value of width is on the second line, after "width ".
        assert_eq!(place_of(text, text.find('"').unwrap()), at(2, 7));
    }

    // Exercises every newline of KDL 2.0, with CRLF counted once.
    // Simulates files written on other systems or with odd separators.
    #[test]
    fn counts_every_kdl_newline() {
        // Put one of each newline between short lines.
        let text = "a\r\nb\rc\nd\u{85}e\u{b}f\u{c}g\u{2028}h\u{2029}i";
        // The last letter is on the ninth line.
        assert_eq!(place_of(text, text.find('i').unwrap()), at(9, 1));
    }

    // Exercises columns in characters rather than bytes.
    // Simulates a value after a non-ASCII string, as editors count it.
    #[test]
    fn counts_columns_in_characters() {
        // Two characters of two bytes each come before the value.
        let text = "family \"\u{e9}\u{e9}\" 1";
        assert_eq!(place_of(text, text.find('1').unwrap()), at(1, 13));
    }

    // Exercises the byte order mark at the start of a file.
    // Simulates a file saved by an editor that writes one, which no editor
    // shows as a column.
    #[test]
    fn skips_the_byte_order_mark() {
        let text = "\u{feff}edge top";
        assert_eq!(place_of(text, text.find('t').unwrap()), at(1, 6));
    }

    // Exercises offsets that are not on a character or past the end.
    // Simulates a span that a parser reports at an odd place.
    #[test]
    fn clamps_offsets_into_the_text() {
        let text = "\u{e9}x";
        // An offset inside the first character counts it as not yet read.
        assert_eq!(place_of(text, 1), at(1, 1));
        // An offset past the end lands after the last character.
        assert_eq!(place_of(text, 100), at(1, 3));
    }

    // Exercises the lookup of a place through the starts of the lines.
    // Simulates every offset of texts with each newline of KDL, CRLF lines,
    // a byte order mark and characters of several bytes, and compares the
    // place with the one that a scan from the start of the text gives.
    #[test]
    fn finds_the_place_that_a_scan_finds() {
        let texts = [
            "",
            "edge top\nwidth \"80%\"\n",
            "a\r\nb\rc\nd\u{85}e\u{b}f\u{c}g\u{2028}h\u{2029}i",
            "\u{feff}edge top\r\n\r\nfamily \"\u{e9}\u{e9}\" 1\r",
            "\r\n\r\r\n\n",
        ];
        for text in texts {
            // Look up every offset, past the end too, both ways.
            for offset in 0..=text.len() + 1 {
                assert_eq!(
                    place_of(text, offset),
                    scan(text, offset),
                    "{text:?} at {offset}"
                );
            }
        }
    }
}
