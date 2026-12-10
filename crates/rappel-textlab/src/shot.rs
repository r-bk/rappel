use std::{
    collections::{HashMap, hash_map::Entry},
    path::PathBuf,
    rc::Rc,
};

use rappel_render::{Correction, Renderer, RendererOptions};
use rappel_text::{
    Antialias, Bitmap, Candidate, CellMetrics, Discovery, Face, FontChain, FontQuery, Format,
    HintStyle, LcdFilter, Match, Raster, RasterKind, Rasterizer, RenderOptions, Shaper, Slant,
    Weight, cell_metrics,
};
use rappel_ui::{Area, Glyph, Rgba, Row, Scene, Terminal};

use crate::{
    errors::Error,
    image::Image,
    sample::{FULL_BLOCK, Sample, Style},
};

pub const DPI: f64 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Device,
    Gtk4,
}

#[derive(Clone, Debug)]
pub struct ShotOptions {
    pub family: String,
    pub font_file: Option<PathBuf>,
    pub points: f64,
    pub scale: f64,
    pub antialias: Antialias,
    pub raster: RasterKind,
    pub layout: Layout,
    pub gpu: bool,
    pub correction: Correction,
    pub foreground: Rgba,
    pub background: Rgba,
}

pub struct Placed {
    pub x: i32,
    pub y: i32,
    pub bitmap: Bitmap,
}

struct Fonts {
    discovery: Discovery,
    regular: FontChain,
    bold: FontChain,
    italic: FontChain,
    rasterizers: HashMap<(PathBuf, u32), Raster>,
    render: RenderOptions,
    raster: RasterKind,
}

impl Fonts {
    fn new(options: &ShotOptions, pixels: f64) -> Result<Fonts, Error> {
        let discovery = Discovery::new()?;
        let mut lcd_filter = LcdFilter::Default;
        let mut chain = |style| -> Result<FontChain, Error> {
            let query = query(options, style);
            let (face, found) = match &options.font_file {
                Some(path) => {
                    let candidate = Candidate {
                        family: String::new(),
                        style: String::new(),
                        path: path.clone(),
                        index: 0,
                    };
                    (Face::load(path, 0)?, Match::unmatched(candidate))
                }
                None => {
                    let found = discovery.best(&query)?;
                    if style == Style::Regular {
                        lcd_filter = found.lcd_filter.unwrap_or(LcdFilter::Default);
                    }
                    let face = Face::load(&found.candidate.path, found.candidate.index)?;
                    (face, found)
                }
            };
            Ok(FontChain::new(query, face, found))
        };
        let regular = chain(Style::Regular)?;
        let bold = chain(Style::Bold)?;
        let italic = chain(Style::Italic)?;
        Ok(Fonts {
            discovery,
            regular,
            bold,
            italic,
            rasterizers: HashMap::new(),
            render: RenderOptions {
                pixels,
                antialias: options.antialias,
                hint_style: HintStyle::Slight,
                lcd_filter,
                autohint: false,
                bitmaps: true,
            },
            raster: options.raster,
        })
    }

    fn rasterizer(&mut self, face: &Face) -> Result<&mut Raster, Error> {
        let key = (face.path().to_owned(), face.index());
        Ok(match self.rasterizers.entry(key) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(Raster::new(self.raster, face, &self.render)?),
        })
    }

    fn face(&mut self, style: Style, ch: char) -> Face {
        let chain = match style {
            Style::Regular => &mut self.regular,
            Style::Bold => &mut self.bold,
            Style::Italic => &mut self.italic,
        };
        chain.face_for(&self.discovery, ch).clone()
    }
}

fn query(options: &ShotOptions, style: Style) -> FontQuery {
    FontQuery {
        family: options.family.clone(),
        weight: if style == Style::Bold {
            Weight::BOLD
        } else {
            Weight::REGULAR
        },
        slant: if style == Style::Italic {
            Slant::Italic
        } else {
            Slant::Roman
        },
        points: options.points,
        dpi: DPI,
        hint_style: HintStyle::Slight,
    }
}

pub fn phase_of(x: f64) -> (i32, u8) {
    let quarters = (x * 4.0).round() as i64;
    (quarters.div_euclid(4) as i32, quarters.rem_euclid(4) as u8)
}

pub fn layout(sample: &Sample, options: &ShotOptions) -> Result<(u32, u32, Vec<Placed>), Error> {
    let logical = options.points * DPI / 72.0;
    let device = logical * options.scale;
    let mut fonts = Fonts::new(options, device)?;
    let regular = fonts.face(Style::Regular, 'M');
    let cell = match options.layout {
        Layout::Device => cell_metrics(fonts.rasterizer(&regular)?)?,
        Layout::Gtk4 => {
            let render = RenderOptions {
                pixels: logical,
                ..fonts.render
            };
            let mut at_one = Raster::new(options.raster, &regular, &render)?;
            cell_metrics(&mut at_one)?
        }
    };
    let scale = match options.layout {
        Layout::Device => 1.0,
        Layout::Gtk4 => options.scale,
    };
    let width = (sample.columns as f64 * f64::from(cell.width) * scale).ceil() as u32;
    let height = (sample.rows.len() as f64 * f64::from(cell.height) * scale).ceil() as u32;
    let mut placed = Vec::new();
    let mut shaper = Shaper::default();
    for (row, chars) in sample.rows.iter().enumerate() {
        for (column, &(ch, style)) in chars.iter().enumerate() {
            let x = column as f64 * f64::from(cell.width) * scale;
            let top = row as f64 * f64::from(cell.height) * scale;
            if ch == FULL_BLOCK {
                placed.push(block(x, top, cell, scale));
                continue;
            }
            if ch == ' ' {
                continue;
            }
            let face = fonts.face(style, ch);
            let units = device / f64::from(face.font().units_per_em());
            let baseline = ((row as f64 * f64::from(cell.height) + f64::from(cell.ascent)) * scale)
                .round() as i32;
            let mut pen = 0.0;
            for glyph in shaper.shape(&face, &ch.to_string())? {
                let (left, phase) = phase_of(x + (pen + f64::from(glyph.x_offset)) * units);
                let rasterizer = fonts.rasterizer(&face)?;
                let bitmap = rasterizer.render(glyph.glyph, phase)?;
                let lift = (f64::from(glyph.y_offset) * units).round() as i32;
                placed.push(Placed {
                    x: left + bitmap.left,
                    y: baseline - bitmap.top - lift,
                    bitmap,
                });
                pen += f64::from(glyph.x_advance);
            }
        }
    }
    Ok((width, height, placed))
}

fn block(x: f64, top: f64, cell: CellMetrics, scale: f64) -> Placed {
    let left = x.round() as i32;
    let right = (x + f64::from(cell.width) * scale).round() as i32;
    let y = top.round() as i32;
    let bottom = (top + f64::from(cell.height) * scale).round() as i32;
    let width = (right - left).max(0) as u32;
    let height = (bottom - y).max(0) as u32;
    Placed {
        x: left,
        y,
        bitmap: Bitmap {
            format: Format::Gray,
            width,
            height,
            left: 0,
            top: 0,
            data: vec![255; (width * height) as usize],
        },
    }
}

pub fn shot(sample: &Sample, options: &ShotOptions) -> Result<Image, Error> {
    let (width, height, placed) = layout(sample, options)?;
    if options.gpu {
        let mut renderer = Renderer::new(RendererOptions {
            correction: options.correction,
            ..Default::default()
        })?;
        let glyphs = glyphs(&placed, options.foreground);
        let frame = renderer.draw(&scene((width, height), options.background, &glyphs))?;
        Ok(unpremultiply(Image {
            width: frame.width,
            height: frame.height,
            pixels: frame.pixels,
        }))
    } else {
        Ok(unpremultiply(composite(
            width,
            height,
            &placed,
            options.foreground,
            options.background,
        )))
    }
}

fn premultiplied(color: Rgba) -> [f64; 4] {
    let a = f64::from(color.a) / 255.0;
    [
        f64::from(color.r) / 255.0 * a,
        f64::from(color.g) / 255.0 * a,
        f64::from(color.b) / 255.0 * a,
        a,
    ]
}

pub fn glyphs(placed: &[Placed], color: Rgba) -> Vec<Glyph> {
    placed
        .iter()
        .map(|p| Glyph {
            x: p.x,
            y: p.y,
            key: None,
            bitmap: Rc::new(p.bitmap.clone()),
            color,
        })
        .collect()
}

pub fn scene((width, height): (u32, u32), background: Rgba, glyphs: &[Glyph]) -> Scene<'_> {
    Scene {
        width,
        height,
        background,
        body: None,
        frame: None,
        opacity: 1.0,
        zoom: 1.0,
        terminals: vec![Terminal {
            key: 0,
            area: Area {
                x: 0,
                y: 0,
                width,
                height,
            },
            offset: 0,
            rows: vec![Row {
                id: 0,
                y: 0,
                damaged: true,
                backgrounds: &[],
                corners: &[],
                rings: &[],
                glyphs,
                decorations: &[],
                graphs: &[],
                samples: &[],
            }],
            images: &[],
            cursor: &[],
        }],
        strips: Vec::new(),
        popup: None,
    }
}

pub fn composite(
    width: u32,
    height: u32,
    placed: &[Placed],
    foreground: Rgba,
    background: Rgba,
) -> Image {
    let fill = premultiplied(background).map(|v| (v * 255.0).round() as u8);
    let mut image = Image::new(width, height, fill);
    let color = premultiplied(foreground);
    for p in placed {
        let bitmap = &p.bitmap;
        let channels = bitmap.format.bytes_per_pixel();
        for y in 0..bitmap.height as i32 {
            for x in 0..bitmap.width as i32 {
                let (tx, ty) = (p.x + x, p.y + y);
                if tx < 0 || ty < 0 || tx >= width as i32 || ty >= height as i32 {
                    continue;
                }
                let src = ((y * bitmap.width as i32 + x) as usize) * channels;
                let (color, mask) = match bitmap.format {
                    Format::Gray => (color, [f64::from(bitmap.data[src]) / 255.0; 4]),
                    Format::Lcd => {
                        let coverage = [0, 1, 2].map(|c| f64::from(bitmap.data[src + c]) / 255.0);
                        (color, [coverage[0], coverage[1], coverage[2], coverage[1]])
                    }
                    Format::Color => (
                        std::array::from_fn(|c| f64::from(bitmap.data[src + c]) / 255.0 * color[3]),
                        [1.0; 4],
                    ),
                };
                let old = image.get(tx as u32, ty as u32);
                let mut new = [0u8; 4];
                for c in 0..4 {
                    let value =
                        color[c] * mask[c] + f64::from(old[c]) / 255.0 * (1.0 - color[3] * mask[c]);
                    new[c] = (value * 255.0).round().clamp(0.0, 255.0) as u8;
                }
                image.set(tx as u32, ty as u32, new);
            }
        }
    }
    image
}

fn unpremultiply(mut image: Image) -> Image {
    for px in image.pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(px[3]);
        if a != 0 && a != 255 {
            for c in px.iter_mut().take(3) {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the split of a fractional x into a pixel and a phase.
    // Simulates GTK 4 positions at scale 1.25, where a 10 px cell lands on
    // quarter pixels.
    #[test]
    fn splits_positions_into_pixels_and_quarter_phases() {
        // Whole pixels have phase 0.
        assert_eq!(phase_of(25.0), (25, 0));
        // A half pixel is phase 2, a quarter is phase 1.
        assert_eq!(phase_of(12.5), (12, 2));
        assert_eq!(phase_of(37.25), (37, 1));
        // A position just short of a pixel rounds up to it.
        assert_eq!(phase_of(9.9), (10, 0));
    }

    // Exercises a full block, which VTE draws as the cell's rectangle.
    // Simulates a cell of 10x21 px at scale 1 and at 1.25.
    #[test]
    fn draws_a_full_block_as_the_cell() {
        let cell = CellMetrics {
            width: 10,
            height: 21,
            ascent: 17,
        };
        // At scale 1 the block is the cell.
        let at_one = block(20.0, 42.0, cell, 1.0);
        assert_eq!((at_one.x, at_one.y), (20, 42));
        assert_eq!((at_one.bitmap.width, at_one.bitmap.height), (10, 21));
        // At 1.25 its edges round to whole pixels.
        let scaled = block(12.5, 0.0, cell, 1.25);
        assert_eq!((scaled.x, scaled.bitmap.width), (13, 12));
        assert_eq!(scaled.bitmap.height, 26);
    }

    // Exercises the CPU compositor with a translucent background.
    // Simulates one fully covered gray pixel of white text over black at
    // 73 percent opacity, written out with straight alpha.
    #[test]
    fn composites_over_a_translucent_background() {
        // One covered pixel and one empty one.
        let placed = [Placed {
            x: 0,
            y: 0,
            bitmap: Bitmap {
                format: Format::Gray,
                width: 1,
                height: 1,
                left: 0,
                top: 0,
                data: vec![255],
            },
        }];
        let background = Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 186,
        };
        let image = unpremultiply(composite(
            2,
            1,
            &placed,
            Rgba::opaque(255, 255, 255),
            background,
        ));
        // The covered pixel is opaque white; the empty one keeps the
        // background.
        assert_eq!(image.get(0, 0), [255, 255, 255, 255]);
        assert_eq!(image.get(1, 0), [0, 0, 0, 186]);
    }
}
