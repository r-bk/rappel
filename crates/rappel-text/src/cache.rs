use crate::{Antialias, Face, FaceId, HintStyle, LcdFilter, PHASES, RenderOptions};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphKey {
    face: FaceId,
    glyph: u32,
    size: u32,
    x_phase: u8,
    antialias: Antialias,
    hint_style: HintStyle,
    lcd_filter: LcdFilter,
}

impl GlyphKey {
    pub fn new(face: &Face, glyph: u32, options: &RenderOptions, x_phase: u8) -> Self {
        GlyphKey {
            face: face.id(),
            glyph,
            size: (options.pixels * 64.0).round() as u32,
            x_phase: x_phase.min(PHASES - 1),
            antialias: options.antialias,
            hint_style: options.hint_style,
            lcd_filter: options.lcd_filter,
        }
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

    fn options(pixels: f64) -> RenderOptions {
        RenderOptions {
            pixels,
            antialias: Antialias::Gray,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
        }
    }

    // Exercises what makes two glyph keys equal.
    // Simulates one glyph of Adwaita Mono asked for again by a clone of its
    // face, and at sizes that FreeType cannot tell apart.
    #[test]
    fn names_the_same_glyph_with_the_same_key() {
        // Make the key of one glyph.
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let key = GlyphKey::new(&face, 36, &options(17.0), 1);
        // A clone of the face names the same glyph.
        assert_eq!(GlyphKey::new(&face.clone(), 36, &options(17.0), 1), key);
        // Sizes that round to the same 1/64 px are the same size.
        assert_eq!(GlyphKey::new(&face, 36, &options(17.001), 1), key);
        // Phases past the last one draw as the last one.
        let last = GlyphKey::new(&face, 36, &options(17.0), PHASES - 1);
        assert_eq!(GlyphKey::new(&face, 36, &options(17.0), PHASES + 2), last);
    }

    // Exercises each part of a glyph key.
    // Simulates the glyph of one cell drawn by another load of its font,
    // as another glyph, at another size, at another subpixel phase, and with
    // other render options.
    #[test]
    fn tells_glyphs_apart_by_each_part_of_the_key() {
        // Make the key of one glyph.
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let other = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let base = options(17.0);
        let key = GlyphKey::new(&face, 36, &base, 0);
        // Change one part at a time; each key differs from the first one.
        let changed = [
            GlyphKey::new(&other, 36, &base, 0),
            GlyphKey::new(&face, 37, &base, 0),
            GlyphKey::new(&face, 36, &options(17.5), 0),
            GlyphKey::new(&face, 36, &base, 1),
            GlyphKey::new(
                &face,
                36,
                &RenderOptions {
                    antialias: Antialias::Subpixel,
                    ..base
                },
                0,
            ),
            GlyphKey::new(
                &face,
                36,
                &RenderOptions {
                    hint_style: HintStyle::None,
                    ..base
                },
                0,
            ),
            GlyphKey::new(
                &face,
                36,
                &RenderOptions {
                    lcd_filter: LcdFilter::Light,
                    ..base
                },
                0,
            ),
        ];
        for other in changed {
            assert_ne!(other, key);
        }
    }
}
