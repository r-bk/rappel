use std::{
    collections::{HashMap, hash_map::Entry},
    path::PathBuf,
};

use rappel_render::{Glyph, Rgba, Scene};
use rappel_text::{
    Antialias, Bitmap, CellMetrics, Discovery, Face, FontChain, FontQuery, Format, FreeType,
    HintStyle, LcdFilter, Rasterizer, RenderOptions, Slant, Weight, cell_metrics, shape_cell,
};

use crate::Error;

const SAMPLE: &str = include_str!("../../rappel-textlab/fixtures/sample.txt");
const FAMILY: &str = "Ubuntu Mono";
const POINTS: f64 = 13.0;
const DPI: f64 = 96.0;
const FULL_BLOCK: char = '\u{2588}';
const FOREGROUND: Rgba = Rgba::opaque(0xff, 0xff, 0xff);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    Regular,
    Bold,
    Italic,
}

struct Placed {
    x: i32,
    y: i32,
    bitmap: Bitmap,
}

pub struct Grid {
    rows: Vec<Vec<(char, Style)>>,
    discovery: Discovery,
    chains: [FontChain; 3],
    antialias: Antialias,
    lcd_filter: LcdFilter,
    background: Rgba,
    placed: Vec<Placed>,
    scale: Option<f64>,
}

impl Grid {
    pub fn new(alpha: u8, subpixel: bool) -> Result<Grid, Error> {
        let discovery = Discovery::new()?;
        let mut lcd_filter = LcdFilter::Default;
        let mut chain = |style| -> Result<FontChain, Error> {
            let query = query(style);
            let found = discovery.best(&query)?;
            if style == Style::Regular {
                lcd_filter = found.lcd_filter.unwrap_or(LcdFilter::Default);
            }
            let face = Face::load(&found.candidate.path, found.candidate.index)?;
            Ok(FontChain::new(query, face))
        };
        let chains = [
            chain(Style::Regular)?,
            chain(Style::Bold)?,
            chain(Style::Italic)?,
        ];
        Ok(Grid {
            rows: parse(SAMPLE),
            discovery,
            chains,
            antialias: if subpixel {
                Antialias::Subpixel
            } else {
                Antialias::Gray
            },
            lcd_filter,
            background: Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: alpha,
            },
            placed: Vec::new(),
            scale: None,
        })
    }

    pub fn scene(
        &mut self,
        width: u32,
        height: u32,
        scale: f64,
        level: f64,
    ) -> Result<Scene<'_>, Error> {
        if self.scale != Some(scale) {
            self.placed = self.layout(scale)?;
            self.scale = Some(scale);
        }
        let color = faded(FOREGROUND, level);
        Ok(Scene {
            width: device(width, scale),
            height: device(height, scale),
            background: faded(self.background, level),
            glyphs: self
                .placed
                .iter()
                .map(|placed| Glyph {
                    x: placed.x,
                    y: placed.y,
                    bitmap: &placed.bitmap,
                    color,
                })
                .collect(),
        })
    }

    fn layout(&mut self, scale: f64) -> Result<Vec<Placed>, Error> {
        let pixels = POINTS * DPI / 72.0 * scale;
        let render = RenderOptions {
            pixels,
            antialias: self.antialias,
            hint_style: HintStyle::Slight,
            lcd_filter: self.lcd_filter,
        };
        let mut rasterizers = HashMap::new();
        let regular = self.chains[0].primary().clone();
        let cell = cell_metrics(rasterizer(&mut rasterizers, &regular, &render)?)?;
        let mut placed = Vec::new();
        for (row, chars) in self.rows.iter().enumerate() {
            let top = row as i32 * cell.height as i32;
            let baseline = top + cell.ascent as i32;
            for (column, &(ch, style)) in chars.iter().enumerate() {
                let left = column as i32 * cell.width as i32;
                if ch == FULL_BLOCK {
                    placed.push(block(left, top, cell));
                    continue;
                }
                if ch == ' ' {
                    continue;
                }
                let chain = &mut self.chains[style as usize];
                let face = chain.face_for(&self.discovery, ch).clone();
                let units = pixels / f64::from(face.font().units_per_em());
                let mut pen = 0.0;
                for glyph in shape_cell(&face, &ch.to_string())? {
                    let (x, phase) =
                        phase_of(f64::from(left) + (pen + f64::from(glyph.x_offset)) * units);
                    let bitmap =
                        rasterizer(&mut rasterizers, &face, &render)?.render(glyph.glyph, phase)?;
                    let lift = (f64::from(glyph.y_offset) * units).round() as i32;
                    placed.push(Placed {
                        x: x + bitmap.left,
                        y: baseline - bitmap.top - lift,
                        bitmap,
                    });
                    pen += f64::from(glyph.x_advance);
                }
            }
        }
        Ok(placed)
    }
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

fn query(style: Style) -> FontQuery {
    FontQuery {
        family: FAMILY.to_owned(),
        weight: if style == Style::Bold {
            Weight::Bold
        } else {
            Weight::Regular
        },
        slant: if style == Style::Italic {
            Slant::Italic
        } else {
            Slant::Roman
        },
        points: POINTS,
        dpi: DPI,
        hint_style: HintStyle::Slight,
    }
}

fn parse(text: &str) -> Vec<Vec<(char, Style)>> {
    text.lines()
        .map(|line| {
            let (style, body) = if let Some(body) = line.strip_prefix("@b ") {
                (Style::Bold, body)
            } else if let Some(body) = line.strip_prefix("@i ") {
                (Style::Italic, body)
            } else {
                (Style::Regular, line)
            };
            body.chars().map(|ch| (ch, style)).collect()
        })
        .collect()
}

fn rasterizer<'a>(
    rasterizers: &'a mut HashMap<(PathBuf, u32), FreeType>,
    face: &Face,
    render: &RenderOptions,
) -> Result<&'a mut FreeType, Error> {
    Ok(
        match rasterizers.entry((face.path().to_owned(), face.index())) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(FreeType::new(face, render)?),
        },
    )
}

fn phase_of(x: f64) -> (i32, u8) {
    let quarters = (x * 4.0).round() as i64;
    (quarters.div_euclid(4) as i32, quarters.rem_euclid(4) as u8)
}

fn block(left: i32, top: i32, cell: CellMetrics) -> Placed {
    Placed {
        x: left,
        y: top,
        bitmap: Bitmap {
            format: Format::Gray,
            width: cell.width,
            height: cell.height,
            left: 0,
            top: 0,
            data: vec![u8::MAX; (cell.width * cell.height) as usize],
        },
    }
}

fn device(logical: u32, scale: f64) -> u32 {
    (f64::from(logical) * scale).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(rows[6].iter().all(|&(_, style)| style == Style::Bold));
        assert!(rows[7].iter().all(|&(_, style)| style == Style::Italic));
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
        let first = &scene.glyphs[0];
        assert_eq!((first.x, first.y), (0, 0));
        assert_eq!(first.color, FOREGROUND);
        let cell = (first.bitmap.width, first.bitmap.height);
        // At scale 2 the scene takes twice the pixels, and the cells are
        // measured again at that size, where hinting rounds the font's
        // metrics anew.
        let scene = grid.scene(800, 300, 2.0, 1.0).unwrap();
        assert_eq!((scene.width, scene.height), (1600, 600));
        let first = &scene.glyphs[0];
        assert!(first.bitmap.width > cell.0 && first.bitmap.height > cell.1);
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
            scene.glyphs[0].color,
            Rgba {
                a: 128,
                ..FOREGROUND
            }
        );
        // At level 0, the whole band is transparent.
        let scene = grid.scene(800, 300, 1.0, 0.0).unwrap();
        assert_eq!(scene.background.a, 0);
        assert!(scene.glyphs.iter().all(|glyph| glyph.color.a == 0));
    }
}
