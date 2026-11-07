use crate::{Error, Face, Rasterizer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellMetrics {
    pub width: u32,
    pub height: u32,
    pub ascent: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub top: u32,
    pub thickness: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strokes {
    pub underline: Stroke,
    pub strikeout: Stroke,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Stated {
    cap_height: Option<f64>,
    x_height: Option<f64>,
    underline: Option<(f64, f64)>,
    strikeout: Option<(f64, f64)>,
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

pub fn strokes(face: &Face, pixels: f64, cell: CellMetrics) -> Strokes {
    let font = face.font();
    let metrics = font.metrics();
    let style = font.style_metrics();
    let scale = pixels / f64::from(metrics.units_per_em);
    place_strokes(
        Stated {
            cap_height: metrics.cap_height.map(|value| value.to_f64() * scale),
            x_height: metrics.x_height.map(|value| value.to_f64() * scale),
            underline: style.underline.map(|stroke| {
                (
                    stroke.position.to_f64() * scale,
                    stroke.thickness.to_f64() * scale,
                )
            }),
            strikeout: style.strike_through.map(|stroke| {
                (
                    stroke.position.to_f64() * scale,
                    stroke.thickness.to_f64() * scale,
                )
            }),
        },
        cell,
    )
}

fn place_strokes(stated: Stated, cell: CellMetrics) -> Strokes {
    let positive = |value: Option<f64>| value.filter(|&value| value > 0.0);
    let cap_height = positive(stated.cap_height).unwrap_or(0.75 * f64::from(cell.ascent));
    let x_height = positive(stated.x_height).unwrap_or(0.75 * cap_height);
    let (position, thickness) = usable(stated.underline);
    let underline_thickness = thickness.unwrap_or(0.15 * x_height);
    let underline_position = position.unwrap_or(-underline_thickness);
    let (position, thickness) = usable(stated.strikeout);
    let strikeout_thickness = thickness.unwrap_or(underline_thickness);
    let strikeout_position = position.unwrap_or((x_height + strikeout_thickness) / 2.0);
    Strokes {
        underline: in_cell(cell, underline_position, underline_thickness),
        strikeout: in_cell(cell, strikeout_position, strikeout_thickness),
    }
}

fn usable(stated: Option<(f64, f64)>) -> (Option<f64>, Option<f64>) {
    let Some((position, thickness)) = stated else {
        return (None, None);
    };
    let broken = thickness <= 0.0;
    (
        (!broken || position != 0.0).then_some(position),
        (!broken).then_some(thickness),
    )
}

fn in_cell(cell: CellMetrics, position: f64, thickness: f64) -> Stroke {
    let thickness = (thickness.ceil().max(1.0) as u32).min(cell.height);
    let top = (f64::from(cell.ascent) - position).round().max(0.0) as u32;
    Stroke {
        top: top.min(cell.height - thickness),
        thickness,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: CellMetrics = CellMetrics {
        width: 10,
        height: 22,
        ascent: 17,
    };

    fn stroke(top: u32, thickness: u32) -> Stroke {
        Stroke { top, thickness }
    }

    // Exercises the strokes of a font that states neither underline nor
    // strikeout, nor its cap and x heights.
    // Simulates a font without post and OS/2 tables in a cell of 10x22 px
    // with its baseline 17 px from the top.
    #[test]
    fn estimates_the_strokes_a_font_does_not_state() {
        // The cap height is 3/4 of the ascent, 12.75 px, and the x height
        // 3/4 of that, 9.56 px. The underline is 15 percent of the x height
        // thick, 1.43 px, which rounds up to 2, and sits that far below the
        // baseline.
        let strokes = place_strokes(Stated::default(), CELL);
        assert_eq!(strokes.underline, stroke(18, 2));
        // The strikeout is as thick as the underline and centred on half
        // the x height: its top is 5.5 px above the baseline.
        assert_eq!(strokes.strikeout, stroke(12, 2));
    }

    // Exercises fonts whose post or OS/2 table gives a zero thickness.
    // Simulates a degenerate table that is all zeros, and one that gives a
    // position with a zero thickness.
    #[test]
    fn treats_a_zero_thickness_as_unstated() {
        let heights = Stated {
            cap_height: Some(12.0),
            x_height: Some(8.0),
            ..Stated::default()
        };
        // All zeros: the underline is estimated from the x height, 1.2 px
        // thick and as far below the baseline.
        let zeros = place_strokes(
            Stated {
                underline: Some((0.0, 0.0)),
                strikeout: Some((0.0, 0.0)),
                ..heights
            },
            CELL,
        );
        assert_eq!(zeros.underline, stroke(18, 2));
        assert_eq!(zeros.strikeout, stroke(12, 2));
        // A position without a thickness keeps the position.
        let placed = place_strokes(
            Stated {
                underline: Some((-3.0, 0.0)),
                strikeout: Some((6.0, 0.0)),
                ..heights
            },
            CELL,
        );
        assert_eq!(placed.underline, stroke(20, 2));
        assert_eq!(placed.strikeout, stroke(11, 2));
    }

    // Exercises strokes that do not fit in the cell.
    // Simulates a short cell of 10x12 px with an underline far below the
    // baseline, and a stroke thicker than the cell.
    #[test]
    fn keeps_the_strokes_inside_the_cell() {
        let cell = CellMetrics {
            width: 10,
            height: 12,
            ascent: 10,
        };
        // An underline 4 px below the baseline rises to the last row.
        let low = place_strokes(
            Stated {
                underline: Some((-4.0, 1.0)),
                ..Stated::default()
            },
            cell,
        );
        assert_eq!(low.underline, stroke(11, 1));
        // A stroke of 30 px fills the cell from its top.
        let thick = place_strokes(
            Stated {
                strikeout: Some((5.0, 30.0)),
                ..Stated::default()
            },
            cell,
        );
        assert_eq!(thick.strikeout, stroke(0, 12));
    }
}
