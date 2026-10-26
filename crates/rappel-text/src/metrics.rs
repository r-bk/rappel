use crate::{Error, Face, Rasterizer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellMetrics {
    pub width: u32,
    pub height: u32,
    pub ascent: u32,
}

pub fn cell_metrics(rasterizer: &mut dyn Rasterizer) -> Result<CellMetrics, Error> {
    let face = rasterizer.face().clone();
    let charmap = face.font().charmap();
    let mut width = 1.0_f64;
    for ch in '!'..='~' {
        if let Some(glyph) = charmap.map_unicode(ch) {
            width = width.max(rasterizer.advance(glyph.to_u32())?.round());
        }
    }
    let extents = rasterizer.extents();
    let mut ascent = extents.ascent.ceil();
    let mut height = (extents.ascent + extents.descent).ceil().max(1.0);
    let line = line_metrics(&face, rasterizer.pixels());
    let line_ascent = line.ascent.ceil();
    let line_height = (line.ascent + line.descent + line.gap).ceil();
    if line_ascent > 0.0 && line_height >= height {
        ascent = line_ascent;
        height = line_height;
    }
    Ok(CellMetrics {
        width: width as u32,
        height: height as u32,
        ascent: ascent as u32,
    })
}

struct Line {
    ascent: f64,
    descent: f64,
    gap: f64,
}

fn line_metrics(face: &Face, pixels: f64) -> Line {
    let metrics = face.font().metrics();
    let line = if metrics.use_typo_metrics {
        metrics.typo_line.or(metrics.hhea_line)
    } else {
        metrics.hhea_line.or(metrics.typo_line)
    };
    let scale = pixels / f64::from(metrics.units_per_em);
    match line {
        Some(line) => Line {
            ascent: line.ascender.to_f64() * scale,
            descent: -line.descender.to_f64() * scale,
            gap: line.line_gap.to_f64() * scale,
        },
        None => Line {
            ascent: 0.0,
            descent: 0.0,
            gap: 0.0,
        },
    }
}
