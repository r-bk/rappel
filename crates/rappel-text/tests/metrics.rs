mod common;

use common::{adwaita_mono, options, pixels, system_face};
use rappel_text::{Antialias, CellMetrics, Face, FreeType, cell_metrics};

fn cell(width: u32, height: u32, ascent: u32) -> CellMetrics {
    CellMetrics {
        width,
        height,
        ascent,
    }
}

fn measure(face: &Face, points: f64, antialias: Antialias) -> CellMetrics {
    let mut ft = FreeType::new(face, &options(pixels(points, 1.0), antialias)).unwrap();
    cell_metrics(&mut ft).unwrap()
}

// Exercises cell metrics against what VTE computes through Pango.
// Simulates the bundled Adwaita Mono at three sizes, at 96 dpi with hinted
// metrics; the expected values were measured with Pango 1.58 the way VTE
// 0.84 measures them.
#[test]
fn match_vte_for_adwaita_mono() {
    let face = adwaita_mono();
    // 11 pt: the measured height wins over Pango's line height.
    assert_eq!(measure(&face, 11.0, Antialias::Gray), cell(9, 20, 15));
    // 13 pt: Pango's line height equals the measured one.
    assert_eq!(measure(&face, 13.0, Antialias::Gray), cell(10, 22, 17));
    // 16.5 pt: a fractional point size.
    assert_eq!(measure(&face, 16.5, Antialias::Gray), cell(13, 29, 22));
}

// Exercises cell metrics for the fonts of Guake and of GNOME's default
// monospace setting.
// Simulates Ubuntu Mono 13 and Ubuntu Sans Mono 11 from the system, with
// values measured with Pango 1.58 the way VTE 0.84 measures them; skipped
// when the fonts are missing.
#[test]
fn match_vte_for_ubuntu_fonts() {
    // Ubuntu Mono 13, Guake's font.
    if let Some(face) = system_face("Ubuntu Mono", 13.0) {
        assert_eq!(measure(&face, 13.0, Antialias::Subpixel), cell(10, 21, 17));
    }
    // Ubuntu Sans Mono 11, GNOME's monospace font on Ubuntu.
    if let Some(face) = system_face("Ubuntu Sans Mono", 11.0) {
        assert_eq!(measure(&face, 11.0, Antialias::Gray), cell(8, 18, 14));
    }
}
