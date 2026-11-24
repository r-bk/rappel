mod common;

use common::{Image, check_snapshot, noto_color_emoji, noto_colrv0, noto_colrv1, options, pixels};
#[cfg(feature = "freetype")]
use rappel_text::FreeType;
use rappel_text::{
    Antialias, Bitmap, Face, Format, Rasterizer, RenderOptions, Room, Shaper, Skrifa,
    errors::kind::*,
};

const GRINNING_FACE: &str = "\u{1f600}";
const HEART: &str = "\u{2764}";
const WARNING_SIGN: &str = "\u{26a0}";
const FLAG_OF_ISRAEL: &str = "\u{1f1ee}\u{1f1f1}";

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

fn on_baseline(bitmap: &Bitmap, size: usize, baseline: i64) -> Image {
    assert_eq!(bitmap.format, Format::Color);
    let mut data = vec![0u8; size * size * 4];
    let y0 = baseline - i64::from(bitmap.top);
    for y in 0..i64::from(bitmap.height) {
        for x in 0..i64::from(bitmap.width) {
            let (dx, dy) = (i64::from(bitmap.left) + x, y0 + y);
            if dx < 0 || dy < 0 || dx >= size as i64 || dy >= size as i64 {
                continue;
            }
            let src = ((y * i64::from(bitmap.width) + x) * 4) as usize;
            let dst = ((dy as usize) * size + dx as usize) * 4;
            data[dst..dst + 4].copy_from_slice(&bitmap.data[src..src + 4]);
        }
    }
    Image {
        width: size,
        height: size,
        channels: 4,
        data,
    }
}

fn mean_difference(a: &Image, b: &Image) -> f64 {
    assert_eq!(
        (a.width, a.height, a.channels),
        (b.width, b.height, b.channels)
    );
    let total: u64 = a
        .data
        .iter()
        .zip(&b.data)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    total as f64 / a.data.len() as f64
}

// Exercises a COLRv0 glyph: layers of solid colors without a clip box, so
// that its ink box comes from what it paints, the top one in the color of
// the text.
// Simulates the heart of the COLRv1 fixture rebuilt as COLRv0, whose
// highlight takes the color of the text, in two cells at 13 pt, against
// a stored image.
#[test]
fn paints_a_colr_v0_emoji_in_the_color_of_the_text() {
    let face = noto_colrv0();
    let room = room(20, 22, 17);
    let bitmap = Skrifa::new(&face, &color_options(13.0, 1.0))
        .unwrap()
        .render_within(glyph(&face, HEART), 0, room)
        .unwrap();
    assert!(inside(&bitmap, room), "{bitmap:?}");
    // The heart is red, and its highlight black, the color of the text
    // when the palette is not for dark backgrounds.
    let pixels = bitmap.data.as_chunks::<4>().0;
    let red = |&[r, g, b, a]: &[u8; 4]| a > 200 && r > 200 && g < 100 && b < 100;
    let black = |&[r, g, b, a]: &[u8; 4]| a > 200 && r < 60 && g < 60 && b < 60;
    assert!(pixels.iter().any(red));
    assert!(pixels.iter().any(black));
    // Compare it with the stored image.
    check_snapshot(
        "skrifa-noto-colrv0-heart-13-x100.pam",
        &in_room(&bitmap, room),
    );
}

// Exercises a color emoji painted by skrifa from the layers of COLRv1,
// whose shapes are filled with solid colors of the palette.
// Simulates the red heart of the COLRv1 build of Noto Color Emoji in two
// cells of Adwaita Mono 13 at scales 1 and 2, against stored images.
#[test]
fn paints_a_colr_emoji_of_solid_colors_inside_its_cells() {
    let face = noto_colrv1();
    assert!(face.has_color_layers() && !face.has_color_bitmaps());
    let glyph = glyph(&face, HEART);
    for (scale, room) in [(1.0, room(20, 22, 17)), (2.0, room(40, 44, 34))] {
        // The heart comes in color, inside the two cells.
        let mut sk = Skrifa::new(&face, &color_options(13.0, scale)).unwrap();
        let bitmap = sk.render_within(glyph, 0, room).unwrap();
        assert!(inside(&bitmap, room), "{bitmap:?}");
        // Compare it with the stored image.
        let name = format!("skrifa-noto-colrv1-heart-13-x{}.pam", scale * 100.0);
        check_snapshot(&name, &in_room(&bitmap, room));
    }
}

// Exercises the layers of COLR glyphs against the bitmaps of the same
// emoji: the two builds of Noto Color Emoji come from the same drawings,
// so at the size of the text they cover the same pixels in about the
// same colors. A bitmap holds margins that a clip box leaves out, so the
// two are placed by their bearings rather than fitted to cells.
// Simulates the red heart, of solid colors, and the grinning face, whose
// face is a radial gradient, at 13 pt and scale 2, from the COLRv1 build
// and from the CBDT build of the same release.
#[test]
fn paints_colr_emoji_close_to_their_bitmaps() {
    let options = color_options(13.0, 2.0);
    for text in [HEART, GRINNING_FACE] {
        let draw = |face: &Face| {
            let glyph = glyph(face, text);
            let bitmap = Skrifa::new(face, &options)
                .unwrap()
                .render(glyph, 0)
                .unwrap();
            on_baseline(&bitmap, 48, 38)
        };
        let painted = draw(&noto_colrv1());
        let decoded = draw(&noto_color_emoji());
        let difference = mean_difference(&painted, &decoded);
        assert!(difference < 4.0, "{text:?} {difference}");
    }
}

// Exercises COLRv1 emoji whose layers are gradients and blends: a radial
// gradient, linear gradients cut by src_in, and soft light over linear
// gradients.
// Simulates the grinning face, the warning sign and the flag of Israel
// from the COLRv1 build of Noto Color Emoji in two cells of Adwaita Mono
// 13 at scales 1 and 2, against stored images.
#[test]
fn paints_colr_gradients_and_blends_inside_their_cells() {
    let face = noto_colrv1();
    for (name, text) in [
        ("grinning-face", GRINNING_FACE),
        ("warning-sign", WARNING_SIGN),
        ("flag-of-israel", FLAG_OF_ISRAEL),
    ] {
        let glyph = glyph(&face, text);
        for (scale, room) in [(1.0, room(20, 22, 17)), (2.0, room(40, 44, 34))] {
            // The emoji comes in color, inside the two cells.
            let mut sk = Skrifa::new(&face, &color_options(13.0, scale)).unwrap();
            let bitmap = sk.render_within(glyph, 0, room).unwrap();
            assert!(inside(&bitmap, room), "{name} {bitmap:?}");
            // Compare it with the stored image.
            let name = format!("skrifa-noto-colrv1-{name}-13-x{}.pam", scale * 100.0);
            check_snapshot(&name, &in_room(&bitmap, room));
        }
    }
}

// Exercises a COLR font when the desktop turns embedded bitmaps off: its
// layers are outlines, so it still paints in color.
// Simulates fontconfig's embeddedbitmap false for the COLRv1 build of
// Noto Color Emoji.
#[test]
fn paints_colr_layers_without_bitmaps() {
    let face = noto_colrv1();
    let without = RenderOptions {
        bitmaps: false,
        ..color_options(13.0, 1.0)
    };
    let bitmap = Skrifa::new(&face, &without)
        .unwrap()
        .render_within(glyph(&face, HEART), 0, room(20, 22, 17))
        .unwrap();
    assert_eq!(bitmap.format, Format::Color);
    assert!(
        bitmap
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] == u8::MAX)
    );
}

// Exercises the FreeType rasterizer on COLR glyphs: FreeType paints no
// COLRv1 glyph itself, so it hands them to the painter that skrifa uses
// and draws them alike.
// Simulates the grinning face and the flag of Israel of the COLRv1 build
// of Noto Color Emoji in two cells at 13 pt.
#[cfg(feature = "freetype")]
#[test]
fn freetype_paints_the_colr_emoji_of_skrifa() {
    let face = noto_colrv1();
    let room = room(20, 22, 17);
    let options = color_options(13.0, 1.0);
    for text in [GRINNING_FACE, FLAG_OF_ISRAEL] {
        let glyph = glyph(&face, text);
        let ours = Skrifa::new(&face, &options)
            .unwrap()
            .render_within(glyph, 0, room)
            .unwrap();
        let theirs = FreeType::new(&face, &options)
            .unwrap()
            .render_within(glyph, 0, room)
            .unwrap();
        assert_eq!(theirs, ours, "{text:?}");
    }
}
