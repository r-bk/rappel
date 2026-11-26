use std::collections::HashMap;

use harfrust::{Buffer, Direction, Script, ShapeOptions, ShapePlan, ShaperFont};

use crate::{Error, Face, FaceId, errors::kind::*};

const JOINER: &str = "\u{200d}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapedGlyph {
    pub glyph: u32,
    pub x_advance: i32,
    pub x_offset: i32,
    pub y_offset: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Joins {
    pub before: bool,
    pub after: bool,
}

#[derive(Default)]
pub struct Shaper {
    buffer: Buffer,
    plans: HashMap<(FaceId, Option<Script>, Direction), ShapePlan>,
    glyphs: Vec<ShapedGlyph>,
}

impl Shaper {
    pub fn shape(&mut self, face: &Face, text: &str) -> Result<&[ShapedGlyph], Error> {
        self.shape_joined(face, text, Joins::default())
    }

    pub fn shape_joined(
        &mut self,
        face: &Face,
        text: &str,
        joins: Joins,
    ) -> Result<&[ShapedGlyph], Error> {
        let buffer = &mut self.buffer;
        buffer.clear();
        buffer.push_str(text);
        if joins.before {
            buffer.set_pre_context(JOINER);
        }
        if joins.after {
            buffer.set_post_context(JOINER);
        }
        buffer.guess_segment_properties();
        if buffer.direction() == Direction::Invalid {
            buffer.set_direction(Direction::LeftToRight);
        }
        let (script, direction) = (buffer.script(), buffer.direction());
        let plan = self
            .plans
            .entry((face.id(), script, direction))
            .or_insert_with(|| ShapePlan::new(face.font(), direction, script, None, &[]));
        let shaper = ShaperFont::new(face.font());
        harfrust::shape(&shaper, buffer, ShapeOptions::new().plan(Some(plan))).map_err(
            |error| {
                tracing::trace!(%error, "shaping failed");
                SHAPE_FAILED
            },
        )?;
        self.glyphs.clear();
        self.glyphs.extend(
            buffer
                .glyph_infos()
                .iter()
                .zip(buffer.glyph_positions())
                .map(|(info, position)| ShapedGlyph {
                    glyph: info.glyph_id,
                    x_advance: position.x_advance,
                    x_offset: position.x_offset,
                    y_offset: position.y_offset,
                }),
        );
        Ok(&self.glyphs)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const ADWAITA_MONO: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/fonts/AdwaitaMono-Regular.ttf"
    );

    const NOTO_SANS_ARABIC: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/fonts/NotoSansArabic-Subset.ttf"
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
        let mut shaper = Shaper::default();
        let glyphs = shaper.shape(&face, "A").unwrap();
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
        let mut shaper = Shaper::default();
        let glyphs = shaper.shape(&adwaita_mono(), "e\u{301}").unwrap();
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
        let mut shaper = Shaper::default();
        let glyphs = shaper.shape(&adwaita_mono(), "\u{f0000}").unwrap();
        // One glyph, the missing one.
        assert_eq!(glyphs.len(), 1);
        assert_eq!(glyphs[0].glyph, 0);
    }

    // Exercises an empty cell.
    // Simulates a cell that holds no text.
    #[test]
    fn shapes_an_empty_cell_to_no_glyphs() {
        // Shape the empty cell.
        assert!(
            Shaper::default()
                .shape(&adwaita_mono(), "")
                .unwrap()
                .is_empty()
        );
    }

    // Exercises the plans the shaper keeps.
    // Simulates Latin letters, a digit, a Cyrillic letter and a Hebrew
    // letter in Adwaita Mono, then a Latin letter in a second load of the
    // same font.
    #[test]
    fn keeps_a_plan_per_face_script_and_direction() {
        let face = adwaita_mono();
        let mut shaper = Shaper::default();
        // Two Latin letters share one plan.
        shaper.shape(&face, "A").unwrap();
        shaper.shape(&face, "b").unwrap();
        assert_eq!(shaper.plans.len(), 1);
        // A digit belongs to no script and gets a plan without one.
        shaper.shape(&face, "1").unwrap();
        assert_eq!(shaper.plans.len(), 2);
        // A Cyrillic letter gets a plan for its script.
        shaper.shape(&face, "\u{416}").unwrap();
        assert_eq!(shaper.plans.len(), 3);
        // A Hebrew letter gets a plan for its script, right to left.
        shaper.shape(&face, "\u{5d0}").unwrap();
        assert_eq!(shaper.plans.len(), 4);
        // Another load of the font gets plans of its own.
        shaper.shape(&adwaita_mono(), "A").unwrap();
        assert_eq!(shaper.plans.len(), 5);
    }

    // Exercises shaping with a kept plan.
    // Simulates the cells of a line shaped one after another by one
    // shaper, compared with harfrust shaping each cell with a plan of its
    // own, as it does when given no plan.
    #[test]
    fn shapes_as_a_plan_made_for_each_cell() {
        let face = adwaita_mono();
        let mut shaper = Shaper::default();
        let cells = [
            "A",
            "1",
            "\u{416}",
            "e\u{301}",
            "\u{5d0}",
            "A",
            "\u{f0000}",
            " ",
        ];
        for text in cells {
            // Shape the cell with a plan made for it alone.
            let mut buffer = Buffer::new();
            buffer.push_str(text);
            buffer.guess_segment_properties();
            let font = ShaperFont::new(face.font());
            harfrust::shape(&font, &mut buffer, ShapeOptions::new()).unwrap();
            let expected: Vec<_> = buffer
                .glyph_infos()
                .iter()
                .zip(buffer.glyph_positions())
                .map(|(info, at)| (info.glyph_id, at.x_advance, at.x_offset, at.y_offset))
                .collect();
            // The shaper gives the same glyphs at the same positions.
            let actual: Vec<_> = shaper
                .shape(&face, text)
                .unwrap()
                .iter()
                .map(|glyph| (glyph.glyph, glyph.x_advance, glyph.x_offset, glyph.y_offset))
                .collect();
            assert_eq!(actual, expected, "{text:?}");
        }
    }

    // Exercises the joins of a cell: a letter shaped alone, with a joiner
    // before or after it only as context, takes the glyphs that it takes
    // in a word, and no glyph for the joiner.
    // Simulates the three cells of a word of three behs, compared with
    // harfrust shaping the whole word, and a beh standing alone. The font
    // draws a beh as its body and its dot.
    #[test]
    fn shapes_a_letter_in_the_form_that_its_joins_call_for() {
        let face = Face::load(Path::new(NOTO_SANS_ARABIC), 0).unwrap();
        // Shape the word whole, and take the glyphs of each letter, which
        // starts two bytes after the one before it.
        let mut buffer = Buffer::new();
        buffer.push_str("\u{628}\u{628}\u{628}");
        buffer.guess_segment_properties();
        let font = ShaperFont::new(face.font());
        harfrust::shape(&font, &mut buffer, ShapeOptions::new()).unwrap();
        let infos = buffer.glyph_infos();
        let expected: Vec<Vec<u32>> = [0, 2, 4]
            .into_iter()
            .map(|cluster| {
                let glyphs = infos.iter().filter(|info| info.cluster == cluster);
                glyphs.map(|info| info.glyph_id).collect()
            })
            .collect();
        // Shape each beh alone with the joins of its place in the word.
        let mut shaper = Shaper::default();
        let mut glyphs = |joins| -> Vec<u32> {
            let shaped = shaper.shape_joined(&face, "\u{628}", joins).unwrap();
            shaped.iter().map(|glyph| glyph.glyph).collect()
        };
        let places = [(false, true), (true, true), (true, false)];
        let mut forms: Vec<Vec<u32>> = places
            .into_iter()
            .map(|(before, after)| glyphs(Joins { before, after }))
            .collect();
        assert_eq!(forms, expected);
        // A beh without joins takes a fourth form, the isolated one.
        forms.push(glyphs(Joins::default()));
        forms.sort();
        forms.dedup();
        assert_eq!(forms.len(), 4);
    }
}
