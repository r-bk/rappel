use std::ops::Range;

use rappel_text::{CellMetrics, Error};
use rappel_vt::{Attrs, Cell, CellWidth, CursorShape, Snapshot, Style};

use crate::{FontStyle, Fonts, Glyph, Palette, Placed, Rect, Rgba, Scene};

const FAINT_ALPHA: u8 = 128;

pub struct TerminalView {
    palette: Palette,
    focused: bool,
    layout: Layout,
    text: String,
    placed: Vec<Placed>,
    colors: Vec<Rgba>,
}

#[derive(Default)]
struct Layout {
    background: Rgba,
    backgrounds: Vec<Rect>,
    texts: Vec<Text>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Text {
    row: usize,
    col: usize,
    x: i32,
    baseline: i32,
    style: FontStyle,
    color: Rgba,
}

#[derive(Clone, Copy)]
struct Defaults {
    foreground: Rgba,
    background: Rgba,
}

impl TerminalView {
    pub fn new(palette: Palette) -> Self {
        TerminalView {
            palette,
            focused: true,
            layout: Layout::default(),
            text: String::new(),
            placed: Vec::new(),
            colors: Vec::new(),
        }
    }

    pub fn set_focus(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn scene(
        &mut self,
        snapshot: &Snapshot,
        fonts: &mut Fonts,
        scale: f64,
        (width, height): (u32, u32),
    ) -> Result<Scene<'_>, Error> {
        let cell = fonts.cell(scale)?;
        self.layout
            .build(snapshot, cell, &self.palette, self.focused);
        self.placed.clear();
        self.colors.clear();
        for text in &self.layout.texts {
            let Some(content) = snapshot
                .rows()
                .get(text.row)
                .and_then(|row| row.cells().get(text.col))
            else {
                continue;
            };
            self.text.clear();
            content.push_text(&mut self.text);
            let before = self.placed.len();
            let at = (text.x, text.baseline);
            if fonts
                .place(scale, &self.text, text.style, at, &mut self.placed)
                .is_err()
            {
                self.placed.truncate(before);
            }
            self.colors.resize(self.placed.len(), text.color);
        }
        Ok(Scene {
            width,
            height,
            background: self.layout.background,
            backgrounds: self.layout.backgrounds.clone(),
            glyphs: self
                .placed
                .iter()
                .zip(&self.colors)
                .map(|(placed, &color)| Glyph {
                    x: placed.x,
                    y: placed.y,
                    bitmap: &placed.bitmap,
                    color,
                })
                .collect(),
        })
    }
}

impl Layout {
    fn build(&mut self, snapshot: &Snapshot, cell: CellMetrics, palette: &Palette, focused: bool) {
        self.backgrounds.clear();
        self.texts.clear();
        let defaults = if snapshot.reverse_video() {
            Defaults {
                foreground: palette.background,
                background: palette.foreground,
            }
        } else {
            Defaults {
                foreground: palette.foreground,
                background: palette.background,
            }
        };
        self.background = defaults.background;
        let cursor = snapshot.cursor();
        let block =
            cursor_cells(snapshot).filter(|_| focused && cursor.shape == CursorShape::Block);
        let (width, height) = (cell.width as i32, cell.height as i32);
        for (r, row) in snapshot.rows().iter().enumerate() {
            let top = r as i32 * height;
            let selected = row.selected();
            let mut run: Option<Rect> = None;
            for (c, content) in row.cells().iter().enumerate() {
                let x = c as i32 * width;
                let in_selection = selected
                    .as_ref()
                    .is_some_and(|range| range.contains(&(c as u16)));
                let in_cursor = block
                    .as_ref()
                    .is_some_and(|(line, cols)| *line == r && cols.contains(&c));
                let style = content.style();
                let (color, fill) = colors(style, palette, defaults, in_selection, in_cursor);
                match (&mut run, fill) {
                    (Some(rect), Some(fill)) if rect.color == fill => rect.width += cell.width,
                    (run, fill) => {
                        self.backgrounds.extend(run.take());
                        *run = fill.map(|color| Rect {
                            x,
                            y: top,
                            width: cell.width,
                            height: cell.height,
                            color,
                        });
                    }
                }
                if drawn(content) {
                    self.texts.push(Text {
                        row: r,
                        col: c,
                        x,
                        baseline: top + cell.ascent as i32,
                        style: font_style(style.attrs),
                        color,
                    });
                }
            }
            self.backgrounds.extend(run);
        }
    }
}

fn colors(
    style: &Style,
    palette: &Palette,
    defaults: Defaults,
    selected: bool,
    cursor: bool,
) -> (Rgba, Option<Rgba>) {
    if cursor {
        return (defaults.background, Some(defaults.foreground));
    }
    let foreground = palette.color(style.fg).unwrap_or(defaults.foreground);
    let background = palette.color(style.bg);
    let (mut color, fill) = if selected {
        (defaults.background, Some(defaults.foreground))
    } else if style.attrs.contains(Attrs::INVERSE) {
        (background.unwrap_or(defaults.background), Some(foreground))
    } else {
        (foreground, background)
    };
    if style.attrs.contains(Attrs::FAINT) {
        color.a = FAINT_ALPHA;
    }
    (color, fill)
}

fn cursor_cells(snapshot: &Snapshot) -> Option<(usize, Range<usize>)> {
    let cursor = snapshot.cursor();
    if !cursor.visible {
        return None;
    }
    let row = usize::from(cursor.row);
    let cells = snapshot.rows().get(row)?.cells();
    let col = usize::from(cursor.col);
    let start = match cells.get(col)?.width() {
        CellWidth::WideTail => col.saturating_sub(1),
        _ => col,
    };
    let end = match cells.get(start)?.width() {
        CellWidth::Wide => start + 2,
        _ => start + 1,
    };
    Some((row, start..end.min(cells.len())))
}

fn drawn(cell: &Cell) -> bool {
    matches!(cell.width(), CellWidth::Narrow | CellWidth::Wide)
        && !cell.style().attrs.contains(Attrs::HIDDEN)
        && !(cell.base() == ' ' && cell.rest().is_empty())
}

fn font_style(attrs: Attrs) -> FontStyle {
    match (attrs.contains(Attrs::BOLD), attrs.contains(Attrs::ITALIC)) {
        (false, false) => FontStyle::Regular,
        (true, false) => FontStyle::Bold,
        (false, true) => FontStyle::Italic,
        (true, true) => FontStyle::BoldItalic,
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use rappel_text::{Antialias, Discovery};
    use rappel_vt::{SelectionKind, Terminal};

    use super::*;

    const CELL: CellMetrics = CellMetrics {
        width: 10,
        height: 20,
        ascent: 15,
    };
    const HIDE_CURSOR: &str = "\x1b[?25l";

    fn terminal(cols: u16, rows: u16, input: &str) -> Terminal {
        let mut term = Terminal::new(cols, rows);
        term.advance(input.as_bytes());
        term
    }

    fn snapshot(term: &mut Terminal) -> Snapshot {
        let mut snap = Snapshot::default();
        term.snapshot(&mut snap);
        snap
    }

    fn lay_out(term: &mut Terminal, focused: bool) -> (Snapshot, Layout) {
        let snap = snapshot(term);
        let mut layout = Layout::default();
        layout.build(&snap, CELL, &Palette::default(), focused);
        (snap, layout)
    }

    fn hex(color: Rgba) -> String {
        let mut out = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        if color.a != u8::MAX {
            write!(out, "/{:02x}", color.a).unwrap();
        }
        out
    }

    fn dump(term: &mut Terminal, focused: bool) -> String {
        let (snap, layout) = lay_out(term, focused);
        let mut out = format!("background {}\n", hex(layout.background));
        for rect in &layout.backgrounds {
            writeln!(
                out,
                "fill {},{} {}x{} {}",
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                hex(rect.color)
            )
            .unwrap();
        }
        for text in &layout.texts {
            let mut content = String::new();
            snap.rows()[text.row].cells()[text.col].push_text(&mut content);
            writeln!(
                out,
                "text {}:{} at {},{} \"{}\" {:?} {}",
                text.row,
                text.col,
                text.x,
                text.baseline,
                content.escape_default(),
                text.style,
                hex(text.color)
            )
            .unwrap();
        }
        out
    }

    // Exercises text in the colors of the palette.
    // Simulates a shell that prints two words on two rows with the cursor
    // hidden.
    #[test]
    fn draws_text_in_the_default_colors() {
        let mut term = terminal(8, 2, &format!("{HIDE_CURSOR}ab c\r\nd"));
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #282c34
        text 0:0 at 0,15 "a" Regular #ffffff
        text 0:1 at 10,15 "b" Regular #ffffff
        text 0:3 at 30,15 "c" Regular #ffffff
        text 1:0 at 0,35 "d" Regular #ffffff
        "#);
    }

    // Exercises cells with background colors of their own.
    // Simulates SGR 41 and 42 on adjacent cells, a default background
    // between them, and a true-color background that equals the default
    // one.
    #[test]
    fn fills_the_backgrounds_that_cells_set() {
        let mut term = terminal(
            8,
            1,
            &format!("{HIDE_CURSOR}\x1b[41mab\x1b[42mc\x1b[m d\x1b[48;2;40;44;52me"),
        );
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #282c34
        fill 0,0 20x20 #cc6666
        fill 20,0 10x20 #b5bd68
        fill 50,0 10x20 #282c34
        text 0:0 at 0,15 "a" Regular #ffffff
        text 0:1 at 10,15 "b" Regular #ffffff
        text 0:2 at 20,15 "c" Regular #ffffff
        text 0:4 at 40,15 "d" Regular #ffffff
        text 0:5 at 50,15 "e" Regular #ffffff
        "#);
    }

    // Exercises SGR 7.
    // Simulates an inverse cell in the default colors and one with a red
    // foreground on a green background.
    #[test]
    fn swaps_the_colors_of_inverse_cells() {
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\x1b[7mA\x1b[31;42mB"));
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #282c34
        fill 0,0 10x20 #ffffff
        fill 10,0 10x20 #cc6666
        text 0:0 at 0,15 "A" Regular #282c34
        text 0:1 at 10,15 "B" Regular #b5bd68
        "#);
    }

    // Exercises the selection.
    // Simulates a drag over the first four cells of a row whose first
    // three cells are red and whose second one is inverse.
    #[test]
    fn draws_the_selection_in_the_inverted_default_colors() {
        let mut term = terminal(
            8,
            1,
            &format!("{HIDE_CURSOR}\x1b[31mh\x1b[7me\x1b[27ml\x1b[mlo"),
        );
        term.select(0, 0, SelectionKind::Cells);
        term.extend_selection(0, 3);
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #282c34
        fill 0,0 40x20 #ffffff
        text 0:0 at 0,15 "h" Regular #282c34
        text 0:1 at 10,15 "e" Regular #282c34
        text 0:2 at 20,15 "l" Regular #282c34
        text 0:3 at 30,15 "l" Regular #282c34
        text 0:4 at 40,15 "o" Regular #ffffff
        "#);
    }

    // Exercises the block cursor of a focused terminal.
    // Simulates the cursor moved back onto a faint, selected letter, and
    // the cursor on an empty cell after the text.
    #[test]
    fn applies_the_block_cursor_as_cell_colors() {
        let mut term = terminal(4, 1, "\x1b[2;41mab\x1b[1G");
        term.select(0, 0, SelectionKind::Cells);
        // The cursor cell takes the default foreground as its background
        // and the default background as its text color, over the
        // selection and without the fading of SGR 2.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #282c34
        fill 0,0 10x20 #ffffff
        fill 10,0 10x20 #cc6666
        text 0:0 at 0,15 "a" Regular #282c34
        text 0:1 at 10,15 "b" Regular #ffffff/80
        "#);
        // On an empty cell the cursor is a filled cell.
        term.clear_selection();
        term.advance(b"\x1b[3G");
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #282c34
        fill 0,0 20x20 #cc6666
        fill 20,0 10x20 #ffffff
        text 0:0 at 0,15 "a" Regular #ffffff/80
        text 0:1 at 10,15 "b" Regular #ffffff/80
        "#);
    }

    // Exercises the block cursor on a wide character.
    // Simulates the cursor on the first cell of a CJK character, then on
    // its second cell.
    #[test]
    fn covers_a_wide_character_with_the_cursor() {
        let mut term = terminal(4, 1, "\u{4e2d}\r");
        let first = dump(&mut term, true);
        insta::assert_snapshot!(first, @r#"
        background #282c34
        fill 0,0 20x20 #ffffff
        text 0:0 at 0,15 "\u{4e2d}" Regular #282c34
        "#);
        // On the second cell the cursor still covers both.
        term.advance(b"\x1b[2G");
        assert_eq!(dump(&mut term, true), first);
    }

    // Exercises the cases that draw no block cursor.
    // Simulates a terminal without the focus, a cursor hidden by DECTCEM,
    // a bar cursor set by DECSCUSR and a view scrolled back.
    #[test]
    fn draws_no_block_without_focus_or_a_visible_block() {
        let filled =
            |term: &mut Terminal, focused| !lay_out(term, focused).1.backgrounds.is_empty();
        // A focused terminal fills the cursor cell.
        let mut term = terminal(4, 2, "a");
        assert!(filled(&mut term, true));
        // Without the focus it does not.
        assert!(!filled(&mut term, false));
        // Nor with the cursor hidden, or a bar cursor.
        assert!(!filled(&mut terminal(4, 2, HIDE_CURSOR), true));
        assert!(!filled(&mut terminal(4, 2, "\x1b[6 q"), true));
        // Nor with the cursor's row scrolled out of the view.
        let mut term = terminal(4, 2, "1\r\n2\r\n3\r\n4");
        term.scroll_view_up(2);
        assert!(!filled(&mut term, true));
    }

    // Exercises DECSCNM.
    // Simulates reverse video over text in the default colors and in red.
    #[test]
    fn swaps_the_default_colors_in_reverse_video() {
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\x1b[?5ha\x1b[31mb"));
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #ffffff
        text 0:0 at 0,15 "a" Regular #282c34
        text 0:1 at 10,15 "b" Regular #cc6666
        "#);
    }

    // Exercises the attributes that change how text is drawn.
    // Simulates faint, hidden, bold, italic and bold italic letters.
    #[test]
    fn draws_the_attributes_of_text() {
        let mut term = terminal(
            8,
            1,
            &format!("{HIDE_CURSOR}\x1b[2ma\x1b[22;8mb\x1b[28;1mc\x1b[22;3md\x1b[1me"),
        );
        // The hidden letter draws no glyph.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #282c34
        text 0:0 at 0,15 "a" Regular #ffffff/80
        text 0:2 at 20,15 "c" Bold #ffffff
        text 0:3 at 30,15 "d" Italic #ffffff
        text 0:4 at 40,15 "e" BoldItalic #ffffff
        "#);
    }

    // Exercises wide characters and grapheme clusters.
    // Simulates a CJK character followed by a letter with a combining
    // accent.
    #[test]
    fn draws_a_wide_character_and_a_cluster_once() {
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\u{4e2d}e\u{301}"));
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #282c34
        text 0:0 at 0,15 "\u{4e2d}" Regular #ffffff
        text 0:2 at 20,15 "e\u{301}" Regular #ffffff
        "#);
    }

    // Exercises the scene with real glyphs.
    // Simulates two red letters and a space at 13 pt in the machine's
    // monospace font, at scale 1; skipped when fontconfig is missing.
    #[test]
    fn places_the_glyphs_of_the_text() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut fonts = Fonts::new("monospace", 13.0, Antialias::Gray).unwrap();
        let cell = fonts.cell(1.0).unwrap();
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\x1b[31ma b"));
        let snap = snapshot(&mut term);
        let mut view = TerminalView::new(Palette::default());
        let scene = view.scene(&snap, &mut fonts, 1.0, (400, 300)).unwrap();
        // The scene has the given size and the palette's background.
        assert_eq!((scene.width, scene.height), (400, 300));
        assert_eq!(scene.background, Palette::default().background);
        // One glyph per letter, in red, each near its own cell; the space
        // draws none.
        let red = Palette::default().colors[1];
        assert_eq!(scene.glyphs.len(), 2);
        for (glyph, col) in scene.glyphs.iter().zip([0, 2]) {
            assert_eq!(glyph.color, red);
            let left = col * cell.width as i32;
            assert!((left - 1..left + cell.width as i32).contains(&glyph.x));
            assert!((0..cell.height as i32).contains(&glyph.y));
        }
    }
}
