mod common;

use common::{adwaita_mono, options, pixels, system_face};
use rappel_text::{
    Antialias, CellMetrics, Face, Raster, RasterKind, Stroke, SubpixelOrder, cell_metrics, strokes,
};

fn cell(width: u32, height: u32, ascent: u32) -> CellMetrics {
    CellMetrics {
        width,
        height,
        ascent,
    }
}

const KINDS: &[RasterKind] = &[
    RasterKind::Skrifa,
    #[cfg(feature = "freetype")]
    RasterKind::FreeType,
];

fn measure(face: &Face, points: f64, antialias: Antialias) -> CellMetrics {
    let options = options(pixels(points, 1.0), antialias);
    let cells: Vec<CellMetrics> = KINDS
        .iter()
        .map(|&kind| cell_metrics(&mut Raster::new(kind, face, &options).unwrap()).unwrap())
        .collect();
    // Every rasterizer in the build gives the same cell.
    assert!(cells.windows(2).all(|pair| pair[0] == pair[1]), "{cells:?}");
    cells[0]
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
        assert_eq!(
            measure(&face, 13.0, Antialias::Subpixel(SubpixelOrder::Rgb)),
            cell(10, 21, 17)
        );
    }
    // Ubuntu Sans Mono 11, GNOME's monospace font on Ubuntu.
    if let Some(face) = system_face("Ubuntu Sans Mono", 11.0) {
        assert_eq!(measure(&face, 11.0, Antialias::Gray), cell(8, 18, 14));
    }
}

// Exercises the strokes that a font states in its post and OS/2 tables.
// Simulates the bundled Adwaita Mono at 13 and 16.5 pt, at 96 dpi: its
// em has 1000 units, its underline is 50 units thick with its top 50 units
// below the baseline, and its strikeout is 51 units thick with its top 265
// units above it.
#[test]
fn place_the_strokes_of_adwaita_mono() {
    let face = adwaita_mono();
    // 13 pt, 17.33 px per em: the underline is 0.87 px thick, which rounds
    // up to 1, and its top is 0.87 px below the baseline at 17 px, so it
    // starts at 18. The strikeout starts 4.59 px above the baseline.
    let cell = measure(&face, 13.0, Antialias::Gray);
    let at_13 = strokes(&face, pixels(13.0, 1.0), cell);
    assert_eq!(
        at_13.underline,
        Stroke {
            top: 18,
            thickness: 1
        }
    );
    assert_eq!(
        at_13.strikeout,
        Stroke {
            top: 12,
            thickness: 1
        }
    );
    // 16.5 pt, 22 px per em: both strokes are 1.1 px thick, so 2 px.
    let cell = measure(&face, 16.5, Antialias::Gray);
    let at_16 = strokes(&face, pixels(16.5, 1.0), cell);
    assert_eq!(
        at_16.underline,
        Stroke {
            top: 23,
            thickness: 2
        }
    );
    assert_eq!(
        at_16.strikeout,
        Stroke {
            top: 16,
            thickness: 2
        }
    );
}
