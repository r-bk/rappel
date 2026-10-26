use harfrust::{Buffer, Direction, ShapeOptions, ShaperFont};

use crate::errors::kind;
use crate::{Error, Face};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapedGlyph {
    pub glyph: u32,
    pub x_advance: i32,
    pub x_offset: i32,
    pub y_offset: i32,
}

pub fn shape_cell(face: &Face, text: &str) -> Result<Vec<ShapedGlyph>, Error> {
    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    if buffer.direction() == Direction::Invalid {
        buffer.set_direction(Direction::LeftToRight);
    }
    let shaper = ShaperFont::new(face.font());
    harfrust::shape(&shaper, &mut buffer, ShapeOptions::new()).map_err(|error| {
        tracing::trace!(%error, text, "shaping failed");
        kind::SHAPE_FAILED
    })?;
    Ok(buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, position)| ShapedGlyph {
            glyph: info.glyph_id,
            x_advance: position.x_advance,
            x_offset: position.x_offset,
            y_offset: position.y_offset,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const ADWAITA_MONO: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/fonts/AdwaitaMono-Regular.ttf"
    );

    fn adwaita_mono() -> Face {
        Face::load(Path::new(ADWAITA_MONO), 0).unwrap()
    }

    // Exercises shaping of one cell holding one character.
    // Simulates the letter A in Adwaita Mono, which maps to one glyph with
    // the font's monospace advance.
    #[test]
    fn shapes_a_letter_to_its_glyph() {
        // Shape the cell.
        let face = adwaita_mono();
        let glyphs = shape_cell(&face, "A").unwrap();
        // One glyph, the one the font maps A to, with no offset.
        assert_eq!(glyphs.len(), 1);
        let expected = face.font().charmap().map_unicode('A').unwrap();
        assert_eq!(glyphs[0].glyph, expected.to_u32());
        assert_eq!((glyphs[0].x_offset, glyphs[0].y_offset), (0, 0));
        assert!(glyphs[0].x_advance > 0);
    }

    // Exercises shaping of a cell that holds a base letter and a combining
    // mark.
    // Simulates "e" followed by U+0301 COMBINING ACUTE ACCENT, which a
    // terminal keeps in one cell.
    #[test]
    fn shapes_a_letter_with_a_combining_mark_in_one_cell() {
        // Shape the cell.
        let glyphs = shape_cell(&adwaita_mono(), "e\u{301}").unwrap();
        // The font either composes the pair into one glyph or positions
        // the mark over the letter; either way nothing is lost.
        assert!(!glyphs.is_empty());
        assert!(glyphs.iter().all(|g| g.glyph != 0));
    }

    // Exercises a character the font does not cover.
    // Simulates a private-use code point, which shapes to glyph 0, the
    // missing glyph, instead of failing.
    #[test]
    fn shapes_an_uncovered_character_to_the_missing_glyph() {
        // Shape the cell.
        let glyphs = shape_cell(&adwaita_mono(), "\u{f0000}").unwrap();
        // One glyph, the missing one.
        assert_eq!(glyphs.len(), 1);
        assert_eq!(glyphs[0].glyph, 0);
    }

    // Exercises an empty cell.
    // Simulates a cell that holds no text.
    #[test]
    fn shapes_an_empty_cell_to_no_glyphs() {
        // Shape the empty cell.
        assert!(shape_cell(&adwaita_mono(), "").unwrap().is_empty());
    }
}
