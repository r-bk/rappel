mod common;

use common::{noto_color_emoji, options, pixels};
use rappel_text::{
    Antialias, Face, Format, Rasterizer, RenderOptions, Shaper, Skrifa, errors::kind::*,
};

const GRINNING_FACE: &str = "\u{1f600}";

fn glyph(face: &Face, text: &str) -> u32 {
    let mut shaper = Shaper::default();
    let shaped = shaper.shape(face, text).unwrap();
    assert_eq!(shaped.len(), 1);
    shaped[0].glyph
}

fn color_options(points: f64, scale: f64) -> RenderOptions {
    RenderOptions {
        bitmaps: true,
        ..options(pixels(points, scale), Antialias::None)
    }
}

// Exercises a color emoji drawn without cells to fit, as for the text of
// the tab bar.
// Simulates the grinning face at 13 pt, whose 109 px strike shrinks by
// the size of the text over the size of the strike.
#[test]
fn scales_a_color_emoji_by_its_strike() {
    let face = noto_color_emoji();
    let glyph = glyph(&face, GRINNING_FACE);
    let mut sk = Skrifa::new(&face, &color_options(13.0, 1.0)).unwrap();
    // 136 by 128 pixels at 109 px make 21.6 by 20.4 at 17.3 px.
    let bitmap = sk.render(glyph, 0).unwrap();
    assert_eq!(bitmap.format, Format::Color);
    assert_eq!((bitmap.width, bitmap.height), (22, 20));
    assert_eq!((bitmap.left, bitmap.top), (0, 16));
}

// Exercises a font with color bitmaps only when the desktop turns embedded
// bitmaps off.
// Simulates fontconfig's embeddedbitmap false for Noto Color Emoji: skrifa
// finds nothing to draw.
#[test]
fn refuses_a_color_font_without_bitmaps() {
    let face = noto_color_emoji();
    let without = RenderOptions {
        bitmaps: false,
        ..color_options(13.0, 1.0)
    };
    let error = Skrifa::new(&face, &without).err().unwrap();
    assert_eq!(error.kind(), NO_OUTLINES);
}
