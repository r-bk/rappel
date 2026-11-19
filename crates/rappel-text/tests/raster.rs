#![cfg(feature = "freetype")]

mod common;

use common::{adwaita_mono, options, pixels};
use rappel_text::{Antialias, FreeType, Raster, RasterKind, Rasterizer, Skrifa, SubpixelOrder};

// Exercises the rasterizer picked at run time.
// Simulates a letter of Adwaita Mono at 13 pt drawn by each kind, in
// grayscale and in subpixel, next to the backend of that kind on its own.
#[test]
fn draws_as_the_backend_it_picks() {
    let face = adwaita_mono();
    let glyph = face.font().charmap().map_unicode('a').unwrap().to_u32();
    for antialias in [Antialias::Gray, Antialias::Subpixel(SubpixelOrder::Rgb)] {
        let options = options(pixels(13.0, 1.0), antialias);
        let mut freetype = FreeType::new(&face, &options).unwrap();
        let mut skrifa = Skrifa::new(&face, &options).unwrap();
        let mut by_freetype = Raster::new(RasterKind::FreeType, &face, &options).unwrap();
        let mut by_skrifa = Raster::new(RasterKind::Skrifa, &face, &options).unwrap();
        // Each kind draws the letter as its backend does, at a phase too.
        let drawn = freetype.render(glyph, 1).unwrap();
        assert_eq!(by_freetype.render(glyph, 1).unwrap(), drawn);
        assert_eq!(
            by_skrifa.render(glyph, 1).unwrap(),
            skrifa.render(glyph, 1).unwrap()
        );
        // The two backends draw it differently, so each kind picked its own.
        assert_ne!(skrifa.render(glyph, 1).unwrap(), drawn);
        // Each kind reports the advance, the extents, the size and the face
        // of its backend.
        assert_eq!(
            by_freetype.advance(glyph).unwrap(),
            freetype.advance(glyph).unwrap()
        );
        assert_eq!(
            by_skrifa.advance(glyph).unwrap(),
            skrifa.advance(glyph).unwrap()
        );
        assert_eq!(by_freetype.extents(), freetype.extents());
        assert_eq!(by_skrifa.extents(), skrifa.extents());
        assert_eq!(by_freetype.pixels(), freetype.pixels());
        assert_eq!(by_skrifa.pixels(), skrifa.pixels());
        assert_eq!(by_freetype.face().path(), face.path());
        assert_eq!(by_skrifa.face().path(), face.path());
    }
}
