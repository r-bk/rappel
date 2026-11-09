use std::rc::Rc;

use rappel_text::{Antialias, Bitmap, CellMetrics, Format};
use rappel_ui::{FontStyle, Fonts, Glyph, Placed, Rgba, Row, Scene};

use crate::Error;

const SAMPLE: &str = include_str!("../../rappel-textlab/fixtures/sample.txt");
const FAMILY: &str = "Ubuntu Mono";
const POINTS: f64 = 13.0;
const FULL_BLOCK: char = '\u{2588}';
const FOREGROUND: Rgba = Rgba::opaque(0xff, 0xff, 0xff);

pub struct Grid {
    rows: Vec<Vec<(char, FontStyle)>>,
    fonts: Fonts,
    background: Rgba,
    layout: Option<Layout>,
    lines: Vec<Vec<Glyph>>,
    damaged: Vec<bool>,
    color: Option<Rgba>,
    typed: Option<char>,
    placed: Vec<Placed>,
}

#[derive(Clone, Copy)]
struct Layout {
    scale: f64,
    cell: CellMetrics,
}

impl Grid {
    pub fn new(alpha: u8, subpixel: bool) -> Result<Grid, Error> {
        let antialias = if subpixel {
            Antialias::Subpixel
        } else {
            Antialias::Gray
        };
        let rows = parse(SAMPLE);
        let lines = vec![Vec::new(); rows.len() + 1];
        let damaged = vec![true; lines.len()];
        Ok(Grid {
            rows,
            fonts: Fonts::new(FAMILY, POINTS, antialias)?,
            background: Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: alpha,
            },
            layout: None,
            lines,
            damaged,
            color: None,
            typed: None,
            placed: Vec::new(),
        })
    }

    pub fn type_text(&mut self, text: &str) -> bool {
        let Some(ch) = text.chars().next().filter(|ch| !ch.is_control()) else {
            return false;
        };
        self.typed = Some(ch);
        if let Some(layout) = self.layout {
            self.place_typed(layout);
        }
        true
    }

    pub fn scene(
        &mut self,
        width: u32,
        height: u32,
        scale: f64,
        level: f64,
    ) -> Result<Scene<'_>, Error> {
        let layout = match self.layout {
            Some(layout) if layout.scale == scale => layout,
            _ => self.lay_out(scale)?,
        };
        let color = faded(FOREGROUND, level);
        if self.color.replace(color) != Some(color) {
            self.damaged.fill(true);
        }
        let Grid {
            background,
            lines,
            damaged,
            ..
        } = self;
        let top = layout.cell.height as i32;
        Ok(Scene {
            width: device(width, scale),
            height: device(height, scale),
            background: faded(*background, level),
            opacity: 1.0,
            rows: lines
                .iter_mut()
                .zip(damaged.iter_mut())
                .enumerate()
                .map(|(row, (glyphs, damaged))| {
                    if *damaged {
                        glyphs.iter_mut().for_each(|glyph| glyph.color = color);
                    }
                    Row {
                        id: row as u64,
                        y: row as i32 * top,
                        damaged: std::mem::take(damaged),
                        backgrounds: &[],
                        glyphs,
                        decorations: &[],
                    }
                })
                .collect(),
            cursor: &[],
        })
    }

    fn lay_out(&mut self, scale: f64) -> Result<Layout, Error> {
        let layout = Layout {
            scale,
            cell: self.fonts.cell(scale)?,
        };
        for (row, chars) in self.rows.iter().enumerate() {
            self.placed.clear();
            for (column, &cell) in chars.iter().enumerate() {
                place(&mut self.fonts, layout, column, cell, &mut self.placed)?;
            }
            self.lines[row] = glyphs(&mut self.placed);
        }
        self.damaged.fill(true);
        self.layout = Some(layout);
        self.place_typed(layout);
        Ok(layout)
    }

    fn place_typed(&mut self, layout: Layout) {
        self.placed.clear();
        if let Some(ch) = self.typed
            && let Err(error) = place(
                &mut self.fonts,
                layout,
                0,
                (ch, FontStyle::Regular),
                &mut self.placed,
            )
        {
            tracing::warn!(%error, "rappel cannot draw the typed character and leaves it out");
            self.typed = None;
            self.placed.clear();
        }
        let typed = self.rows.len();
        self.lines[typed] = glyphs(&mut self.placed);
        self.damaged[typed] = true;
    }
}

fn place(
    fonts: &mut Fonts,
    layout: Layout,
    column: usize,
    (ch, style): (char, FontStyle),
    placed: &mut Vec<Placed>,
) -> Result<(), Error> {
    let left = column as i32 * layout.cell.width as i32;
    if ch == FULL_BLOCK {
        placed.push(block(left, layout.cell));
        return Ok(());
    }
    if ch == ' ' {
        return Ok(());
    }
    let baseline = layout.cell.ascent as i32;
    Ok(fonts.place(
        layout.scale,
        &ch.to_string(),
        style,
        (left, baseline),
        placed,
    )?)
}

fn glyphs(placed: &mut Vec<Placed>) -> Vec<Glyph> {
    placed
        .drain(..)
        .map(|placed| Glyph {
            x: placed.x,
            y: placed.y,
            key: placed.key,
            bitmap: placed.bitmap,
            color: FOREGROUND,
        })
        .collect()
}

pub fn alpha(opacity: f64) -> u8 {
    (opacity * f64::from(u8::MAX)).round() as u8
}

fn faded(color: Rgba, level: f64) -> Rgba {
    Rgba {
        a: (f64::from(color.a) * level).round() as u8,
        ..color
    }
}

fn parse(text: &str) -> Vec<Vec<(char, FontStyle)>> {
    text.lines()
        .map(|line| {
            let (style, body) = if let Some(body) = line.strip_prefix("@b ") {
                (FontStyle::Bold, body)
            } else if let Some(body) = line.strip_prefix("@i ") {
                (FontStyle::Italic, body)
            } else {
                (FontStyle::Regular, line)
            };
            body.chars().map(|ch| (ch, style)).collect()
        })
        .collect()
}

fn block(left: i32, cell: CellMetrics) -> Placed {
    Placed {
        x: left,
        y: 0,
        key: None,
        bitmap: Rc::new(Bitmap {
            format: Format::Gray,
            width: cell.width,
            height: cell.height,
            left: 0,
            top: 0,
            data: vec![u8::MAX; (cell.width * cell.height) as usize],
        }),
    }
}

fn device(logical: u32, scale: f64) -> u32 {
    (f64::from(logical) * scale).round() as u32
}

#[cfg(test)]
mod tests {
    use rappel_text::Discovery;

    use super::*;

    fn glyphs<'a>(scene: &'a Scene) -> Vec<(i32, i32, &'a Glyph)> {
        scene
            .rows
            .iter()
            .flat_map(|row| {
                row.glyphs
                    .iter()
                    .map(move |glyph| (glyph.x, row.y + glyph.y, glyph))
            })
            .collect()
    }

    // Exercises reading the textlab sample.
    // Simulates the bundled file, whose bold and italic lines start with
    // their markers.
    #[test]
    fn reads_the_sample_with_its_styles() {
        let rows = parse(SAMPLE);
        // Eleven rows, framed by full blocks in the first and the last one.
        assert_eq!(rows.len(), 11);
        assert_eq!(rows[0][0].0, FULL_BLOCK);
        assert_eq!(rows[10].last().unwrap().0, FULL_BLOCK);
        // The markers set the style of their row and are not drawn.
        assert!(rows[6].iter().all(|&(_, style)| style == FontStyle::Bold));
        assert!(rows[7].iter().all(|&(_, style)| style == FontStyle::Italic));
        assert_ne!(rows[6][0].0, '@');
    }

    // Exercises the alpha of the background.
    // Simulates the opacities a user gives, among them one so close to 1
    // that the band is drawn opaque.
    #[test]
    fn rounds_the_opacity_to_an_alpha() {
        // The bounds give an opaque and a clear background.
        assert_eq!(alpha(1.0), u8::MAX);
        assert_eq!(alpha(0.0), 0);
        // Others round to the nearest alpha, 255 included.
        assert_eq!(alpha(0.8), 204);
        assert_eq!(alpha(0.999), u8::MAX);
    }

    // Exercises the scene of the grid.
    // Simulates a band of 800x300 logical pixels at 80 percent opacity, at
    // scale 1 and then 2, with whatever monospace font the machine has.
    #[test]
    fn draws_the_sample_at_the_opacity_and_scale() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut grid = Grid::new(alpha(0.8), false).unwrap();
        // At scale 1 the scene has the band's size and a translucent black
        // background; the first glyph is the top-left full block.
        let scene = grid.scene(800, 300, 1.0, 1.0).unwrap();
        assert_eq!((scene.width, scene.height), (800, 300));
        assert_eq!(
            scene.background,
            Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 204
            }
        );
        let (x, y, first) = glyphs(&scene)[0];
        assert_eq!((x, y), (0, 0));
        assert_eq!(first.color, FOREGROUND);
        let cell = (first.bitmap.width, first.bitmap.height);
        // At scale 2 the scene takes twice the pixels, and the cells are
        // measured again at that size, where hinting rounds the font's
        // metrics anew.
        let scene = grid.scene(800, 300, 2.0, 1.0).unwrap();
        assert_eq!((scene.width, scene.height), (1600, 600));
        let (_, _, first) = glyphs(&scene)[0];
        assert!(first.bitmap.width > cell.0 && first.bitmap.height > cell.1);
    }

    // Exercises the character that the user typed last.
    // Simulates a key typed before the first scene, and another one after
    // it.
    #[test]
    fn draws_the_typed_character_below_the_sample() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut grid = Grid::new(u8::MAX, false).unwrap();
        // A key typed before the first scene shows in it, in the first
        // column of the row below the sample. The sample's top-left full
        // block gives the size of a cell.
        assert!(grid.type_text("a"));
        let scene = grid.scene(800, 300, 1.0, 1.0).unwrap();
        let placed = glyphs(&scene);
        let cell = &placed[0].2.bitmap;
        let (width, height) = (cell.width as i32, cell.height as i32);
        let &(x, y, typed) = placed.last().unwrap();
        assert!((11 * height..12 * height).contains(&y));
        assert!((0..width).contains(&x));
        let (count, first) = (placed.len(), typed.bitmap.data.clone());
        // A key typed later takes its place, and the sample stays.
        assert!(grid.type_text("b"));
        let scene = grid.scene(800, 300, 1.0, 1.0).unwrap();
        let placed = glyphs(&scene);
        assert_eq!(placed.len(), count);
        assert_ne!(placed.last().unwrap().2.bitmap.data, first);
    }

    // Exercises which text of a typed key the grid draws.
    // Simulates keys that give no text or a control character, such as
    // Enter, Tab, Backspace, Escape, Delete and Ctrl+C, and a key that
    // gives two characters, as a compose sequence may.
    #[test]
    fn draws_the_first_printable_character_of_a_key() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        fn drawn(grid: &mut Grid) -> (usize, Vec<u8>) {
            let scene = grid.scene(800, 300, 1.0, 1.0).unwrap();
            let placed = glyphs(&scene);
            let last = placed.last().unwrap().2.bitmap.data.clone();
            (placed.len(), last)
        }
        let mut grid = Grid::new(u8::MAX, false).unwrap();
        // Note what the grid draws for b, and then for a.
        assert!(grid.type_text("b"));
        let b = drawn(&mut grid);
        assert!(grid.type_text("a"));
        let a = drawn(&mut grid);
        assert_ne!(a, b);
        // Keys without a printable character leave the a in place.
        for text in ["", "\r", "\t", "\u{8}", "\u{1b}", "\u{7f}", "\u{3}"] {
            assert!(!grid.type_text(text));
        }
        assert_eq!(drawn(&mut grid), a);
        // Of two characters, only the first one shows.
        assert!(grid.type_text("ba"));
        assert_eq!(drawn(&mut grid), b);
    }

    // Exercises a typed character that the grid fails to draw.
    // Simulates U+1F4A9, which the default compose table offers, on a
    // machine whose only font for it has bitmaps and no outlines, as Noto
    // Color Emoji does: FreeType cannot size such a font to the band's.
    #[test]
    fn leaves_out_a_typed_character_it_fails_to_draw() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut grid = Grid::new(u8::MAX, false).unwrap();
        let count = glyphs(&grid.scene(800, 300, 1.0, 1.0).unwrap()).len();
        // Skip unless FreeType fails on the font that has the character.
        let drawn = grid.fonts.place(
            1.0,
            "\u{1f4a9}",
            FontStyle::Regular,
            (0, 0),
            &mut Vec::new(),
        );
        if drawn.is_ok() {
            eprintln!("skipped: FreeType draws U+1F4A9 on this machine");
            return;
        }
        // Typed after the first scene, the character draws nothing and
        // the sample stays.
        assert!(grid.type_text("\u{1f4a9}"));
        assert_eq!(
            glyphs(&grid.scene(800, 300, 1.0, 1.0).unwrap()).len(),
            count
        );
        // Typed before the first scene, it draws nothing either, and the
        // grid still lays out the sample.
        let mut grid = Grid::new(u8::MAX, false).unwrap();
        assert!(grid.type_text("\u{1f4a9}"));
        assert_eq!(
            glyphs(&grid.scene(800, 300, 1.0, 1.0).unwrap()).len(),
            count
        );
    }

    // Exercises which rows of the sample a scene marks damaged.
    // Simulates a first scene, a scene without changes, a typed key, a
    // step of a fade and a change of scale.
    #[test]
    fn marks_only_the_changed_rows_damaged() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        fn damaged(grid: &mut Grid, scale: f64, level: f64) -> Vec<u64> {
            let scene = grid.scene(800, 300, scale, level).unwrap();
            scene
                .rows
                .iter()
                .filter(|row| row.damaged)
                .map(|row| row.id)
                .collect()
        }
        let mut grid = Grid::new(u8::MAX, false).unwrap();
        // The first scene damages the eleven rows of the sample and the
        // row of the typed key.
        assert_eq!(damaged(&mut grid, 1.0, 1.0), (0..12).collect::<Vec<_>>());
        // A scene without changes damages none.
        assert!(damaged(&mut grid, 1.0, 1.0).is_empty());
        // A typed key damages its own row.
        assert!(grid.type_text("a"));
        assert_eq!(damaged(&mut grid, 1.0, 1.0), [11]);
        // A step of a fade changes every color, and a scale every glyph.
        assert_eq!(damaged(&mut grid, 1.0, 0.5).len(), 12);
        assert_eq!(damaged(&mut grid, 2.0, 0.5).len(), 12);
        assert!(damaged(&mut grid, 2.0, 0.5).is_empty());
    }

    // Exercises the scene of the grid during a fade.
    // Simulates a band at 80 percent opacity drawn at half its level, and
    // then fully faded out.
    #[test]
    fn fades_the_background_and_the_glyphs() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut grid = Grid::new(alpha(0.8), false).unwrap();
        // At half the level, the background and the glyphs keep their
        // colors at half their alpha.
        let scene = grid.scene(800, 300, 1.0, 0.5).unwrap();
        assert_eq!(
            scene.background,
            Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 102
            }
        );
        assert_eq!(
            glyphs(&scene)[0].2.color,
            Rgba {
                a: 128,
                ..FOREGROUND
            }
        );
        // At level 0, the whole band is transparent.
        let scene = grid.scene(800, 300, 1.0, 0.0).unwrap();
        assert_eq!(scene.background.a, 0);
        assert!(
            glyphs(&scene)
                .iter()
                .all(|(_, _, glyph)| glyph.color.a == 0)
        );
    }
}
