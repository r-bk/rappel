#![cfg(feature = "freetype")]

mod common;

use common::{Grid, adwaita_mono, check_subpixel_orders, options, pixels, sheet};
use rappel_text::{Antialias, Face, Format, FreeType, Rasterizer, SubpixelOrder};

fn freetype(face: &Face, points: f64, scale: f64, antialias: Antialias) -> FreeType {
    FreeType::new(face, &options(pixels(points, scale), antialias)).unwrap()
}

// Exercises the bitmap formats of the two antialiasing modes.
// Simulates the letter A in Adwaita Mono 13, drawn grayscale and subpixel.
#[test]
fn renders_gray_and_lcd_bitmaps() {
    let face = adwaita_mono();
    let glyph = face.font().charmap().map_unicode('A').unwrap().to_u32();
    // Grayscale: one byte per pixel.
    let gray = freetype(&face, 13.0, 1.0, Antialias::Gray)
        .render(glyph, 0)
        .unwrap();
    assert_eq!(gray.format, Format::Gray);
    assert_eq!(gray.data.len(), (gray.width * gray.height) as usize);
    // Subpixel: three bytes per pixel, and the filter spreads the glyph
    // into the pixels around it.
    let lcd = freetype(&face, 13.0, 1.0, Antialias::Subpixel(SubpixelOrder::Rgb))
        .render(glyph, 0)
        .unwrap();
    assert_eq!(lcd.format, Format::Lcd);
    assert_eq!(lcd.data.len(), (lcd.width * lcd.height * 3) as usize);
    assert!(lcd.width >= gray.width);
    // The glyph sits on the baseline at the same height in both modes.
    assert_eq!(lcd.top, gray.top);
}

// Exercises drawing without antialiasing.
// Simulates the letter A in Adwaita Mono 13 with `font-antialiasing` set
// to `none`, which FreeType draws with one bit per pixel.
#[test]
fn renders_aliased_bitmaps() {
    let face = adwaita_mono();
    let glyph = face.font().charmap().map_unicode('A').unwrap().to_u32();
    let bitmap = freetype(&face, 13.0, 1.0, Antialias::None)
        .render(glyph, 0)
        .unwrap();
    // A grayscale bitmap whose pixels are either empty or fully covered.
    assert_eq!(bitmap.format, Format::Gray);
    assert_eq!(bitmap.data.len(), (bitmap.width * bitmap.height) as usize);
    assert!(bitmap.data.iter().all(|&v| v == 0 || v == u8::MAX));
    assert!(bitmap.data.contains(&u8::MAX));
}

// Exercises the four subpixel orders of `font-rgba-order`.
// Simulates the sample line in Adwaita Mono 13 on screens whose subpixels
// run red to blue or blue to red, across or down, which FreeType draws as
// cairo asks it to.
#[test]
fn follows_the_subpixel_order() {
    let face = adwaita_mono();
    let grid = Grid {
        width: 10,
        height: 22,
        ascent: 17,
    };
    check_subpixel_orders(&mut |order| {
        let mut ft = freetype(&face, 13.0, 1.0, Antialias::Subpixel(order));
        sheet(grid, &mut ft, "Hamburgefonstiv 0123 {}[]|", 0, Format::Lcd)
    });
}

// Exercises the size and face a rasterizer reports.
// Simulates Adwaita Mono 13 at scale 1.25, which cell metrics read back.
#[test]
fn reports_its_face_and_size() {
    let face = adwaita_mono();
    let ft = freetype(&face, 13.0, 1.25, Antialias::Gray);
    assert_eq!(ft.face().path(), face.path());
    assert!((ft.pixels() - pixels(13.0, 1.25)).abs() < 1e-9);
    // The extents are whole pixels, as FreeType rounds them.
    let extents = ft.extents();
    assert_eq!(extents.ascent.fract(), 0.0);
    assert_eq!(extents.descent.fract(), 0.0);
    assert!(extents.ascent > 0.0 && extents.descent > 0.0);
}

// Exercises the horizontal phase used at fractional scales.
// Simulates GTK 4 placing a glyph half a pixel to the right, as it does for
// Ptyxis at scale 1.25.
#[test]
fn shifts_a_glyph_by_its_phase() {
    let face = adwaita_mono();
    let mut ft = freetype(&face, 13.0, 1.25, Antialias::Gray);
    let grid = Grid {
        width: 16,
        height: 32,
        ascent: 24,
    };
    // Draw a letter at phase 0 and phase 2, half a pixel apart.
    let at_0 = sheet(grid, &mut ft, "l", 0, Format::Gray);
    let at_2 = sheet(grid, &mut ft, "l", 2, Format::Gray);
    // The ink moves right by about half a pixel and keeps its amount.
    let shift = at_2.centroid_x() - at_0.centroid_x();
    assert!((shift - 0.5).abs() < 0.15, "shift {shift}");
    let ratio = at_2.ink() as f64 / at_0.ink() as f64;
    assert!((ratio - 1.0).abs() < 0.05, "ink ratio {ratio}");
}
