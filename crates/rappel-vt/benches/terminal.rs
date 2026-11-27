use divan::{
    Bencher, black_box,
    counter::{BytesCount, CharsCount},
};
use rappel_vt::{Actions, Parser, Snapshot, Terminal};

const COLS: u16 = 80;
const ROWS: u16 = 24;
const INPUT_BYTES: usize = 64 * 1024;
const TEXTS: &[&str] = &[
    "ascii",
    "accents",
    "latin",
    "cyrillic",
    "combining",
    "cjk",
    "emoji",
];
const OUTPUTS: &[&str] = &[
    "sgr",
    "truecolor",
    "redraw",
    "region",
    "reverse",
    "motion",
    "dense",
    "links",
    "clipboard",
    "images",
];
const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn main() {
    divan::main();
}

fn nth(first: u32, count: usize, n: usize) -> char {
    char::from_u32(first + (n % count) as u32).unwrap_or(' ')
}

fn line(name: &str, n: usize) -> String {
    let ascii = |i: usize| nth(0x21, 94, n + i);
    match name {
        "ascii" => (0..79).map(ascii).chain("\r\n".chars()).collect(),
        "accents" => (0..79)
            .map(|i| match (i % 6, i / 6 % 3) {
                (5, _) => ' ',
                (2, 0) => nth(0xe0, 32, n + i),
                _ => nth(0x61, 26, n + i),
            })
            .chain("\r\n".chars())
            .collect(),
        "latin" => (0..79)
            .map(|i| nth(0xc0, 64, n + i))
            .chain("\r\n".chars())
            .collect(),
        "cjk" => (0..39)
            .map(|i| nth(0x4e00, 0x5000, n + i))
            .chain("\r\n".chars())
            .collect(),
        "cyrillic" => (0..79)
            .map(|i| nth(0x410, 64, n + i))
            .chain("\r\n".chars())
            .collect(),
        "combining" => (0..79)
            .flat_map(|i| [nth(0x61, 26, n + i), '\u{301}'])
            .chain("\r\n".chars())
            .collect(),
        "emoji" => (0..39)
            .map(|i| match i % 2 {
                0 => nth(0x1f600, 80, n + i).to_string(),
                _ => "\u{2764}\u{fe0f}".to_string(),
            })
            .chain(["\r\n".to_string()])
            .collect(),
        "sgr" => (0..10)
            .map(|i| format!("\x1b[38;5;{}mword{i:02}\x1b[0m ", (n + i) % 256))
            .chain(["\r\n".to_string()])
            .collect(),
        "truecolor" => (0..79)
            .map(|i| format!("\x1b[38;2;{};{};{}m{}", i * 3, n % 256, 255 - i, ascii(i)))
            .chain(["\x1b[0m\r\n".to_string()])
            .collect(),
        "redraw" => format!(
            "\x1b[{};1H{}\x1b[K",
            n % usize::from(ROWS) + 1,
            (0..70).map(ascii).collect::<String>()
        ),
        "region" => format!(
            "\x1b[2;{}r\x1b[{};1H{}\n",
            ROWS - 1,
            ROWS - 1,
            (0..79).map(ascii).collect::<String>()
        ),
        "reverse" => format!("\x1b[H\x1bM{}", (0..79).map(ascii).collect::<String>()),
        "motion" => motion(nth(0x41, 26, n)),
        "dense" => dense(n),
        "links" => format!(
            "{}\r\n",
            (0..6)
                .map(|i| link(n * 6 + i))
                .collect::<Vec<_>>()
                .join("  ")
        ),
        "clipboard" => format!("\x1b]52;c;{}\x07", "SGVsbG8g".repeat(512)),
        "images" => format!(
            "\x1b_Gm=1;{}\x1b\\",
            (0..4096)
                .map(|i| char::from(BASE64[(n + i) % 64]))
                .collect::<String>()
        ),
        _ => String::new(),
    }
}

fn motion(letter: char) -> String {
    let mut cells = Vec::new();
    let (mut left, mut top, mut right, mut bottom) = (1, 1, COLS, ROWS);
    while left <= right && top <= bottom {
        let (mut col, mut row) = (left, top);
        while col < right {
            cells.push((row, col));
            col += 1;
        }
        while row < bottom {
            cells.push((row, col));
            row += 1;
        }
        while col > left {
            cells.push((row, col));
            col -= 1;
        }
        while row > top {
            cells.push((row, col));
            row -= 1;
        }
        (left, top, right, bottom) = (left + 1, top + 1, right - 1, bottom - 1);
    }
    cells
        .iter()
        .map(|(row, col)| format!("\x1b[{row};{col}H{letter}"))
        .collect()
}

fn dense(n: usize) -> String {
    let row = n % usize::from(ROWS) + 1;
    let screen = n / usize::from(ROWS);
    let letter = nth(0x41, 26, screen);
    let home = if row == 1 { "\x1b[H" } else { "" };
    let cells: String = (1..=usize::from(COLS))
        .map(|col| {
            let index = row + col + screen;
            let (fg, bg) = (index % 156 + 100, 255 - index % 156);
            format!("\x1b[38;5;{fg};48;5;{bg};1;3;4m{letter}")
        })
        .collect();
    format!("{home}{cells}")
}

fn link(n: usize) -> String {
    let name = format!("name{n:04}.rs");
    format!("\x1b]8;;file://host/home/user/src/{name}\x1b\\{name}\x1b]8;;\x1b\\")
}

fn input(name: &str) -> String {
    let mut text = String::new();
    let mut n = 0;
    while text.len() < INPUT_BYTES {
        text.push_str(&line(name, n));
        n += 1;
    }
    text
}

struct Discard;

impl Actions for Discard {
    fn print(&mut self, c: char) {
        black_box(c);
    }

    fn print_ascii(&mut self, text: &[u8]) {
        black_box(text);
    }

    fn execute(&mut self, byte: u8) {
        black_box(byte);
    }
}

#[divan::bench(args = TEXTS)]
fn decode(bencher: Bencher, name: &str) {
    let text = input(name);
    bencher.counter(CharsCount::of_str(&text)).bench_local(|| {
        if let Ok(text) = std::str::from_utf8(black_box(text.as_bytes())) {
            text.chars().for_each(|c| {
                black_box(c);
            });
        }
    });
}

#[divan::bench(args = TEXTS)]
fn parse(bencher: Bencher, name: &str) {
    let text = input(name);
    let mut parser = Parser::new();
    bencher
        .counter(CharsCount::of_str(&text))
        .bench_local(|| parser.advance(&mut Discard, black_box(text.as_bytes())));
}

#[divan::bench(args = OUTPUTS)]
fn parse_output(bencher: Bencher, name: &str) {
    let text = input(name);
    let mut parser = Parser::new();
    bencher
        .counter(BytesCount::of_str(&text))
        .bench_local(|| parser.advance(&mut Discard, black_box(text.as_bytes())));
}

#[divan::bench(args = TEXTS)]
fn print(bencher: Bencher, name: &str) {
    let text = input(name);
    let mut term = Terminal::new(COLS, ROWS);
    bencher
        .counter(CharsCount::of_str(&text))
        .bench_local(|| term.advance(black_box(text.as_bytes())));
}

#[divan::bench(args = OUTPUTS)]
fn output(bencher: Bencher, name: &str) {
    let text = input(name);
    let mut term = Terminal::new(COLS, ROWS);
    bencher
        .counter(BytesCount::of_str(&text))
        .bench_local(|| term.advance(black_box(text.as_bytes())));
}

#[divan::bench(args = ["long", "short", "rows"])]
fn resize(bencher: Bencher, name: &str) {
    let lines: String = match name {
        "short" => (0..150_000).map(|n| format!("{n}\r\n")).collect(),
        _ => (0..12_000).map(|n| line("ascii", n)).collect(),
    };
    let mut term = Terminal::new(COLS, ROWS);
    term.advance(lines.as_bytes());
    let mut small = false;
    bencher.bench_local(|| {
        small = !small;
        let (cols, rows) = match (small, name) {
            (false, _) => (COLS, ROWS),
            (true, "rows") => (COLS, ROWS * 3 / 4),
            (true, _) => (COLS * 3 / 4, ROWS),
        };
        term.resize(cols, rows);
    });
}

#[divan::bench(args = ["row", "scroll", "screen"])]
fn snapshot(bencher: Bencher, name: &str) {
    let change: &[u8] = match name {
        "row" => b"\x1b[12;1Hx",
        "scroll" => b"\x1b[24;1H\n",
        _ => b"\x1b[2J",
    };
    let mut term = Terminal::new(COLS, ROWS);
    term.advance(input("ascii").as_bytes());
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    bencher.bench_local(|| {
        term.advance(change);
        term.snapshot(&mut snap);
    });
}

#[divan::bench(args = ["ascii", "hebrew", "arabic"])]
fn reorder(bencher: Bencher, name: &str) {
    let words = match name {
        "hebrew" => "\u{5d0}\u{5d1}\u{5d2} 12 ABC ",
        "arabic" => "\u{633}\u{644}\u{627}\u{645} 12 ABC ",
        _ => "abc 12 ABC ",
    };
    let len = usize::from(COLS) * 498 + usize::from(COLS) / 2;
    let text: String = words.chars().cycle().take(len).collect();
    let mut term = Terminal::new(COLS, ROWS);
    term.advance(text.as_bytes());
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    snap.reorder();
    bencher.bench_local(|| {
        term.advance(b"\x1b[24;1Hx");
        term.snapshot(&mut snap);
        snap.reorder();
    });
}
