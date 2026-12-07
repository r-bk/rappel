#![allow(dead_code)]

use rappel_vt::{Attrs, CellWidth, Color, Snapshot, Style, Terminal, Underline};

const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let mut bytes = [0; 3];
        bytes[..chunk.len()].copy_from_slice(chunk);
        let value = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(value >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    png_of(png::ColorType::Rgba, width, height, rgba)
}

pub fn png_of(color: png::ColorType, width: u32, height: u32, data: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(data).unwrap();
    writer.finish().unwrap();
    bytes
}

pub fn screen(cols: u16, rows: u16, input: &[u8]) -> String {
    let mut term = Terminal::new(cols, rows);
    term.advance(input);
    dump(&mut term)
}

pub fn dump(term: &mut Terminal) -> String {
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    let cursor = snap.cursor();
    let mut out = format!(
        "size {}x{}\ncursor {},{} {} {:?}\n",
        term.cols(),
        term.rows(),
        cursor.row,
        cursor.col,
        if cursor.visible { "visible" } else { "hidden" },
        cursor.shape,
    );
    if snap.reverse_video() {
        out.push_str("reverse video\n");
    }
    if term.view_offset() > 0 {
        out.push_str(&format!("view {}", term.view_offset()));
        if snap.fraction() > 0.0 {
            out.push_str(&format!(" moved up by {} of a row", snap.fraction()));
        }
        out.push('\n');
    }
    let mut cells = String::new();
    let mut styles = String::new();
    let mut selected = String::new();
    let mut found = String::new();
    for (r, row) in snap.rows().iter().enumerate() {
        let mut text = String::new();
        let mut run: Option<(usize, Style)> = None;
        for (c, cell) in row.cells().iter().enumerate() {
            match cell.width() {
                CellWidth::Narrow => row.push_text(c, &mut text),
                CellWidth::Wide => {
                    row.push_text(c, &mut text);
                    cells.push_str(&format!("{r:2}:{c} wide {:?}\n", cluster(row, c)));
                }
                CellWidth::WideTail => {}
                CellWidth::WrapPad => {
                    text.push(' ');
                    cells.push_str(&format!("{r:2}:{c} pad\n"));
                }
            }
            if cell.width() == CellWidth::Narrow && cell.joined() {
                cells.push_str(&format!("{r:2}:{c} cluster {:?}\n", cluster(row, c)));
            }
            if let Some((start, style)) = run
                && style != *cell.style()
            {
                styles.push_str(&describe_run(r, start, c - 1, &style));
                run = None;
            }
            if run.is_none() && *cell.style() != Style::default() {
                run = Some((c, *cell.style()));
            }
        }
        if let Some((start, style)) = run {
            styles.push_str(&describe_run(r, start, row.cells().len() - 1, &style));
        }
        if let Some(range) = row.selected() {
            selected.push_str(&format!("{r:2}:{}-{}\n", range.start, range.end - 1));
        }
        for mark in row.found() {
            let current = if mark.current { " current" } else { "" };
            let (start, end) = (mark.cols.start, mark.cols.end - 1);
            found.push_str(&format!("{r:2}:{start}-{end}{current}\n"));
        }
        let wrapped = if row.wrapped() { " wrapped" } else { "" };
        out.push_str(&format!("{r:2}|{text}|{wrapped}\n"));
    }
    if !cells.is_empty() {
        out.push_str("cells\n");
        out.push_str(&cells);
    }
    if !styles.is_empty() {
        out.push_str("styles\n");
        out.push_str(&styles);
    }
    if !selected.is_empty() {
        out.push_str("selected\n");
        out.push_str(&selected);
    }
    if !found.is_empty() {
        out.push_str("found\n");
        out.push_str(&found);
    }
    out
}

fn cluster(row: &rappel_vt::SnapshotRow, col: usize) -> String {
    let mut text = String::new();
    row.push_text(col, &mut text);
    text
}

fn describe_run(row: usize, start: usize, end: usize, style: &Style) -> String {
    let mut parts = Vec::new();
    if style.fg != Color::Default {
        parts.push(format!("fg={}", color(style.fg)));
    }
    if style.bg != Color::Default {
        parts.push(format!("bg={}", color(style.bg)));
    }
    if style.underline != Underline::None {
        parts.push(format!("underline={:?}", style.underline));
    }
    if style.underline_color != Color::Default {
        parts.push(format!("underline-color={}", color(style.underline_color)));
    }
    for (attr, name) in [
        (Attrs::BOLD, "bold"),
        (Attrs::FAINT, "faint"),
        (Attrs::ITALIC, "italic"),
        (Attrs::BLINK, "blink"),
        (Attrs::INVERSE, "inverse"),
        (Attrs::HIDDEN, "hidden"),
        (Attrs::STRIKE, "strike"),
        (Attrs::OVERLINE, "overline"),
    ] {
        if style.attrs.contains(attr) {
            parts.push(name.to_owned());
        }
    }
    format!("{row:2}:{start}-{end} {}\n", parts.join(" "))
}

fn color(color: Color) -> String {
    match color {
        Color::Default => "default".to_owned(),
        Color::Indexed(i) => i.to_string(),
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
    }
}
