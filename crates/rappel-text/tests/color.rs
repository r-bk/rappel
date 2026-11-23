mod common;

use common::{Image, check_snapshot, noto_color_emoji, options, pixels};
#[cfg(feature = "freetype")]
use rappel_text::FreeType;
use rappel_text::{
    Antialias, Bitmap, Face, Format, Rasterizer, RenderOptions, Room, Shaper, Skrifa,
    errors::kind::*,
};

const GRINNING_FACE: &str = "\u{1f600}";

fn glyph(face: &Face, text: &str) -> u32 {
    let mut shaper = Shaper::default();
    let shaped = shaper.shape(face, text).unwrap();
    assert_eq!(shaped.len(), 1);
    shaped[0].glyph
}

fn room(width: u32, height: u32, ascent: u32) -> Room {
    Room {
        width,
        height,
        ascent,
    }
}

fn color_options(points: f64, scale: f64) -> RenderOptions {
    RenderOptions {
        bitmaps: true,
        ..options(pixels(points, scale), Antialias::None)
    }
}

fn in_room(bitmap: &Bitmap, room: Room) -> Image {
    assert_eq!(bitmap.format, Format::Color);
    let (width, height) = (room.width as usize, room.height as usize);
    let mut data = vec![0u8; width * height * 4];
    let x0 = bitmap.left as usize;
    let y0 = (i64::from(room.ascent) - i64::from(bitmap.top)) as usize;
    for y in 0..bitmap.height as usize {
        for x in 0..bitmap.width as usize {
            let src = (y * bitmap.width as usize + x) * 4;
            let dst = ((y0 + y) * width + x0 + x) * 4;
            data[dst..dst + 4].copy_from_slice(&bitmap.data[src..src + 4]);
        }
    }
    Image {
        width,
        height,
        channels: 4,
        data,
    }
}

fn inside(bitmap: &Bitmap, room: Room) -> bool {
    let top = i64::from(room.ascent) - i64::from(bitmap.top);
    bitmap.left >= 0
        && bitmap.left as u32 + bitmap.width <= room.width
        && top >= 0
        && top + i64::from(bitmap.height) <= i64::from(room.height)
}

// Exercises a color emoji drawn by skrifa from the PNG bitmaps of CBDT.
// Simulates a grinning face from Noto Color Emoji in two cells of Adwaita
// Mono 13 at scales 1 and 2, against stored images.
#[test]
fn draws_a_color_emoji_inside_its_cells() {
    let face = noto_color_emoji();
    let glyph = glyph(&face, GRINNING_FACE);
    for (scale, room) in [(1.0, room(20, 22, 17)), (2.0, room(40, 44, 34))] {
        // The face has bitmaps and no outlines, and skrifa takes it.
        let mut sk = Skrifa::new(&face, &color_options(13.0, scale)).unwrap();
        // The emoji comes in color, inside the two cells.
        let bitmap = sk.render_within(glyph, 0, room).unwrap();
        assert!(inside(&bitmap, room), "{bitmap:?}");
        // Compare it with the stored image.
        let name = format!("skrifa-noto-color-emoji-13-x{}.pam", scale * 100.0);
        check_snapshot(&name, &in_room(&bitmap, room));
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

// Exercises the FreeType rasterizer on the same emoji as skrifa: it picks
// the strike by the same rule, loads it in color, and fits it alike.
// Simulates the grinning face at 13 pt in two cells; the two decoders of
// PNG may round the premultiplied colors apart by one.
#[cfg(feature = "freetype")]
#[test]
fn freetype_draws_the_color_emoji_of_skrifa() {
    let face = noto_color_emoji();
    let glyph = glyph(&face, GRINNING_FACE);
    let room = room(20, 22, 17);
    let options = color_options(13.0, 1.0);
    let ours = Skrifa::new(&face, &options)
        .unwrap()
        .render_within(glyph, 0, room)
        .unwrap();
    let theirs = FreeType::new(&face, &options)
        .unwrap()
        .render_within(glyph, 0, room)
        .unwrap();
    assert_eq!(
        (
            theirs.format,
            theirs.width,
            theirs.height,
            theirs.left,
            theirs.top
        ),
        (ours.format, ours.width, ours.height, ours.left, ours.top)
    );
    let most = ours
        .data
        .iter()
        .zip(&theirs.data)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(most <= 1, "{most}");
}
