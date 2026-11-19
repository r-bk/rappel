mod common;

use std::sync::Arc;

#[cfg(feature = "freetype")]
use common::Image;
use common::{Grid, adwaita_mono, check_snapshot, options, pixels, sheet, system_face};
#[cfg(feature = "freetype")]
use rappel_text::FreeType;
use rappel_text::{
    Antialias, CellMetrics, Face, Format, Rasterizer, Skrifa, cell_metrics, errors::kind::*,
};

const SAMPLE: &str = "Hamburgefonstiv 0123 {}[]|";

fn skrifa(face: &Face, points: f64, scale: f64, antialias: Antialias) -> Skrifa {
    Skrifa::new(face, &options(pixels(points, scale), antialias)).unwrap()
}

#[cfg(feature = "freetype")]
fn freetype(face: &Face, points: f64, scale: f64, antialias: Antialias) -> FreeType {
    FreeType::new(face, &options(pixels(points, scale), antialias)).unwrap()
}

fn cell(width: u32, height: u32, ascent: u32) -> CellMetrics {
    CellMetrics {
        width,
        height,
        ascent,
    }
}

fn grid(rasterizer: &mut dyn Rasterizer) -> Grid {
    let cell = cell_metrics(rasterizer).unwrap();
    Grid {
        width: cell.width,
        height: cell.height,
        ascent: cell.ascent,
    }
}

#[cfg(feature = "freetype")]
fn difference(a: &Image, b: &Image) -> (u8, f64) {
    assert_eq!(
        (a.width, a.height, a.channels),
        (b.width, b.height, b.channels)
    );
    let mut max = 0u8;
    let mut sum = 0u64;
    for (x, y) in a.data.iter().zip(&b.data) {
        let d = x.abs_diff(*y);
        max = max.max(d);
        sum += u64::from(d);
    }
    (max, sum as f64 / a.data.len() as f64)
}

// Exercises cell metrics through the skrifa rasterizer.
// Simulates the bundled Adwaita Mono at three sizes, against the values
// Pango 1.58 gives VTE 0.84.
#[test]
fn cell_metrics_match_vte_for_adwaita_mono() {
    let face = adwaita_mono();
    // Each size gives the cell VTE computes.
    for (points, expected) in [
        (11.0, cell(9, 20, 15)),
        (13.0, cell(10, 22, 17)),
        (16.5, cell(13, 29, 22)),
    ] {
        let mut sk = skrifa(&face, points, 1.0, Antialias::Gray);
        assert_eq!(cell_metrics(&mut sk).unwrap(), expected, "{points} pt");
    }
}

// Exercises cell metrics for the Ubuntu fonts through skrifa.
// Simulates Ubuntu Mono 13 and Ubuntu Sans Mono 11 from the system;
// skipped when the fonts are missing.
#[test]
fn cell_metrics_match_vte_for_ubuntu_fonts() {
    // Ubuntu Mono 13, Guake's font.
    if let Some(face) = system_face("Ubuntu Mono", 13.0) {
        let mut sk = skrifa(&face, 13.0, 1.0, Antialias::Subpixel);
        assert_eq!(cell_metrics(&mut sk).unwrap(), cell(10, 21, 17));
    }
    // Ubuntu Sans Mono 11, GNOME's monospace font on Ubuntu.
    if let Some(face) = system_face("Ubuntu Sans Mono", 11.0) {
        let mut sk = skrifa(&face, 11.0, 1.0, Antialias::Gray);
        assert_eq!(cell_metrics(&mut sk).unwrap(), cell(8, 18, 14));
    }
}

// Exercises the FreeType rasterizer against the skrifa one on the same
// text.
// Simulates the sample line in Adwaita Mono 13 at scales 1, 1.25 and 2,
// without antialiasing, grayscale and subpixel, laid out in FreeType's
// cells; the two must stay close, and the measured difference is printed
// for the M1 comparison.
#[cfg(feature = "freetype")]
#[test]
fn freetype_stays_close_to_skrifa() {
    let face = adwaita_mono();
    for scale in [1.0, 1.25, 2.0] {
        for (antialias, format) in [
            (Antialias::None, Format::Gray),
            (Antialias::Gray, Format::Gray),
            (Antialias::Subpixel, Format::Lcd),
        ] {
            // Draw the sample with both rasterizers in the same cells.
            let mut ft = freetype(&face, 13.0, scale, antialias);
            let cells = grid(&mut ft);
            let mut sk = skrifa(&face, 13.0, scale, antialias);
            let a = sheet(cells, &mut ft, SAMPLE, 0, format);
            let b = sheet(cells, &mut sk, SAMPLE, 0, format);
            // Report the difference and keep it small on average.
            let (max, mean) = difference(&a, &b);
            eprintln!("x{scale} {antialias:?}: max {max}, mean {mean:.3}");
            assert!(mean < 4.0, "x{scale} {antialias:?}: mean {mean}");
            // Both draw the same amount of ink, within 5 percent.
            let ratio = b.ink() as f64 / a.ink() as f64;
            assert!((ratio - 1.0).abs() < 0.05, "ink ratio {ratio}");
        }
    }
}

// Exercises the full skrifa path against stored images.
// Simulates a line of Adwaita Mono 13 at scales 1, 1.25 and 2, without
// antialiasing, grayscale and subpixel; rerun with RAPPEL_BLESS=1 to
// accept a reviewed change.
#[test]
fn draws_the_sample_as_stored() {
    let face = adwaita_mono();
    for scale in [1.0, 1.25, 2.0] {
        for (antialias, format, end) in [
            (Antialias::None, Format::Gray, "-none.pgm"),
            (Antialias::Gray, Format::Gray, ".pgm"),
            (Antialias::Subpixel, Format::Lcd, ".ppm"),
        ] {
            // Draw the sample line into a cell grid.
            let mut sk = skrifa(&face, 13.0, scale, antialias);
            let cells = grid(&mut sk);
            let image = sheet(cells, &mut sk, SAMPLE, 0, format);
            // Compare it with the stored image.
            let name = format!("skrifa-adwaita-mono-13-x{}{end}", scale * 100.0);
            check_snapshot(&name, &image);
        }
    }
}

// Exercises an empty outline.
// Simulates the space character, which draws nothing but still advances.
#[test]
fn draws_nothing_for_a_space() {
    let face = adwaita_mono();
    let glyph = face.font().charmap().map_unicode(' ').unwrap().to_u32();
    // Every antialiasing mode gives an empty bitmap and a positive advance.
    for antialias in [Antialias::None, Antialias::Gray, Antialias::Subpixel] {
        let mut sk = skrifa(&face, 13.0, 1.0, antialias);
        let bitmap = sk.render(glyph, 0).unwrap();
        assert_eq!((bitmap.width, bitmap.height), (0, 0));
        assert!(sk.advance(glyph).unwrap() > 0.0);
    }
}

// Exercises drawing without antialiasing.
// Simulates the sample line in Adwaita Mono 13 with `font-antialiasing`
// set to `none`, next to the same line in grayscale.
#[test]
fn draws_without_antialiasing() {
    let face = adwaita_mono();
    let mut gray = skrifa(&face, 13.0, 1.0, Antialias::Gray);
    let cells = grid(&mut gray);
    let mut aliased = skrifa(&face, 13.0, 1.0, Antialias::None);
    let smooth = sheet(cells, &mut gray, SAMPLE, 0, Format::Gray);
    let sharp = sheet(cells, &mut aliased, SAMPLE, 0, Format::Gray);
    // Every pixel is either empty or fully covered.
    assert!(sharp.data.iter().all(|&v| v == 0 || v == u8::MAX));
    // The line keeps about the ink of its grayscale form.
    let ratio = sharp.ink() as f64 / smooth.ink() as f64;
    assert!((ratio - 1.0).abs() < 0.15, "ink ratio {ratio}");
}

// Exercises the horizontal phase used at fractional scales.
// Simulates GTK 4 placing a glyph half a pixel to the right, as it does for
// Ptyxis at scale 1.25.
#[test]
fn shifts_a_glyph_by_its_phase() {
    let face = adwaita_mono();
    let mut sk = skrifa(&face, 13.0, 1.25, Antialias::Gray);
    let cells = Grid {
        width: 16,
        height: 32,
        ascent: 24,
    };
    // Draw a letter at phase 0 and phase 2, half a pixel apart.
    let at_0 = sheet(cells, &mut sk, "l", 0, Format::Gray);
    let at_2 = sheet(cells, &mut sk, "l", 2, Format::Gray);
    // The ink moves right by about half a pixel and keeps its amount.
    let shift = at_2.centroid_x() - at_0.centroid_x();
    assert!((shift - 0.5).abs() < 0.15, "shift {shift}");
    let ratio = at_2.ink() as f64 / at_0.ink() as f64;
    assert!((ratio - 1.0).abs() < 0.05, "ink ratio {ratio}");
}

// Exercises a glyph number the font does not have.
// Simulates a glyph id from another font reaching this rasterizer.
#[test]
fn reports_a_glyph_the_font_lacks() {
    let face = adwaita_mono();
    let mut sk = skrifa(&face, 13.0, 1.0, Antialias::Gray);
    // One past the last glyph.
    let glyph = face.font().num_glyphs();
    assert_eq!(sk.render(glyph, 0).err().unwrap().kind(), NO_GLYPH);
    assert_eq!(sk.advance(glyph).err().unwrap().kind(), NO_GLYPH);
}

// Exercises the LCD filter setting.
// Simulates fontconfig asking for no filter, the light filter and the
// legacy filter, which FreeType 2.14 dropped.
#[test]
fn follows_the_lcd_filter_setting() {
    let face = adwaita_mono();
    let glyph = face.font().charmap().map_unicode('l').unwrap().to_u32();
    let render = |lcd_filter| {
        let mut options = options(pixels(13.0, 1.0), Antialias::Subpixel);
        options.lcd_filter = lcd_filter;
        Skrifa::new(&face, &options).map(|mut sk| sk.render(glyph, 0).unwrap())
    };
    // The default filter, the light one and none draw the glyph
    // differently.
    let default = render(rappel_text::LcdFilter::Default).unwrap();
    let light = render(rappel_text::LcdFilter::Light).unwrap();
    let none = render(rappel_text::LcdFilter::None).unwrap();
    assert_ne!(default.data, light.data);
    assert_ne!(default.data, none.data);
    // The legacy filter draws as the default one, as FreeType 2.14 draws
    // it.
    let legacy = render(rappel_text::LcdFilter::Legacy).unwrap();
    assert_eq!(legacy.data, default.data);
}

// Exercises a face that holds no outlines.
// Simulates a font of bitmaps only, such as Noto Color Emoji, with Adwaita
// Mono whose glyf table is renamed so that no table of outlines is left.
#[test]
fn refuses_a_face_without_outlines() {
    let face = adwaita_mono();
    let mut bytes = face.bytes().as_ref().clone();
    // Rename glyf to glyx in the table directory, which keeps it sorted.
    let tables = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
    let record = (0..tables)
        .map(|table| 12 + 16 * table)
        .find(|&at| &bytes[at..at + 4] == b"glyf")
        .unwrap();
    bytes[record + 3] = b'x';
    let hidden = Face::from_bytes(face.path(), face.index(), Arc::new(bytes)).unwrap();
    // skrifa refuses the face rather than fail on every glyph.
    let refused = Skrifa::new(&hidden, &options(pixels(13.0, 1.0), Antialias::Gray));
    assert_eq!(refused.err().unwrap().kind(), NO_OUTLINES);
}
