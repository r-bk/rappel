use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use skrifa::{Font, GlyphId, ScalerFont, font::glyph::bitmap::BitmapSource};

use crate::{Error, errors::kind::*};

const INSTANCE_SHIFT: u32 = 16;
const FACE_MASK: u32 = 0xffff;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FaceId(u64);

#[derive(Clone)]
pub struct Face {
    id: FaceId,
    path: PathBuf,
    index: u32,
    bytes: Arc<Vec<u8>>,
    font: Font,
    color_bitmaps: bool,
    color_layers: bool,
    outlines: bool,
}

impl Face {
    pub fn load(path: &Path, index: u32) -> Result<Self, Error> {
        let bytes = std::fs::read(path).map_err(|error| {
            tracing::warn!(path = %path.display(), %error, "cannot read a font file");
            READ_FAILED
        })?;
        Self::from_bytes(path, index, Arc::new(bytes))
    }

    pub fn from_bytes(path: &Path, index: u32, bytes: Arc<Vec<u8>>) -> Result<Self, Error> {
        let no_face = || {
            tracing::warn!(path = %path.display(), index, "the font file holds no such face");
            NO_FACE
        };
        let source: Arc<dyn AsRef<[u8]> + Send + Sync> = bytes.clone();
        let base = Font::new(source, index & FACE_MASK).ok_or_else(no_face)?;
        let font = match index >> INSTANCE_SHIFT {
            0 => base,
            instance if instance <= base.named_instances().len() => {
                base.instance_builder().named_instance(instance - 1).build()
            }
            _ => return no_face().into(),
        };
        let color_bitmaps = matches!(
            font.bitmap_strikes().source(),
            Some(BitmapSource::Sbix | BitmapSource::Cbdt)
        );
        let color_layers = !font.color_glyphs().is_empty();
        let outlines = ScalerFont::unhinted(font.clone(), None)
            .outline_source()
            .is_some();
        Ok(Self {
            id: FaceId(NEXT_ID.fetch_add(1, Ordering::Relaxed)),
            path: path.to_owned(),
            index,
            bytes,
            font,
            color_bitmaps,
            color_layers,
            outlines,
        })
    }

    pub fn id(&self) -> FaceId {
        self.id
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn index(&self) -> u32 {
        self.index
    }

    pub fn bytes(&self) -> &Arc<Vec<u8>> {
        &self.bytes
    }

    pub fn font(&self) -> &Font {
        &self.font
    }

    pub fn covers(&self, ch: char) -> bool {
        self.font.charmap().map_unicode(ch).is_some()
    }

    pub fn has_color_bitmaps(&self) -> bool {
        self.color_bitmaps
    }

    pub fn has_color_layers(&self) -> bool {
        self.color_layers
    }

    pub fn draws_in_color(&self, glyph: u32, bitmaps: bool) -> bool {
        bitmaps && self.color_bitmaps
            || self.color_layers && self.font.color_glyphs().get(GlyphId::new(glyph)).is_some()
    }

    pub fn has_outlines(&self) -> bool {
        self.outlines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADWAITA_MONO: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/fonts/AdwaitaMono-Regular.ttf"
    );
    const NOTO_COLOR_EMOJI: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/fonts/NotoColorEmoji-Subset.ttf"
    );
    const NOTO_COLRV1: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/fonts/Noto-COLRv1-Subset.ttf"
    );

    // Exercises loading a font file from disk and its coverage check.
    // Simulates the bundled Adwaita Mono, which covers Latin but not a
    // private-use code point.
    #[test]
    fn loads_a_font_file_and_reports_coverage() {
        // Load the fixture as fontconfig would name it: face 0, default
        // instance.
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        // Check that the face keeps where it came from.
        assert_eq!(face.path(), Path::new(ADWAITA_MONO));
        assert_eq!(face.index(), 0);
        // Check coverage of a Latin letter and of a private-use code point.
        assert!(face.covers('A'));
        assert!(!face.covers('\u{f0000}'));
    }

    // Exercises what a face tells of its glyphs: outlines, color bitmaps,
    // color layers, or a mix.
    // Simulates the text font and the two emoji fonts of the fixtures:
    // Adwaita Mono has outlines only, the CBDT build of Noto Color Emoji
    // has color bitmaps only, and its COLRv1 build has color layers made
    // of outlines.
    #[test]
    fn tells_outlines_from_color_bitmaps_and_layers() {
        let text = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        assert!(text.has_outlines() && !text.has_color_bitmaps() && !text.has_color_layers());
        let emoji = Face::load(Path::new(NOTO_COLOR_EMOJI), 0).unwrap();
        assert!(emoji.has_color_bitmaps() && !emoji.has_outlines() && !emoji.has_color_layers());
        let layers = Face::load(Path::new(NOTO_COLRV1), 0).unwrap();
        assert!(layers.has_color_layers() && layers.has_outlines() && !layers.has_color_bitmaps());
    }

    // Exercises whether a face draws a glyph in color: a glyph with color
    // layers always does, a face with color bitmaps only while embedded
    // bitmaps are allowed, and a glyph of a COLR face without layers does
    // not.
    // Simulates fontconfig's embeddedbitmap true and false for the text
    // font and the two emoji fonts of the fixtures, with the grinning face
    // and with glyph 0, which every font has for a missing character.
    #[test]
    fn draws_in_color_by_glyph_unless_bitmaps_are_off() {
        let text = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        assert!(!text.draws_in_color(0, true) && !text.draws_in_color(0, false));
        let bitmaps = Face::load(Path::new(NOTO_COLOR_EMOJI), 0).unwrap();
        assert!(bitmaps.draws_in_color(0, true) && !bitmaps.draws_in_color(0, false));
        let layers = Face::load(Path::new(NOTO_COLRV1), 0).unwrap();
        let face = layers
            .font()
            .charmap()
            .map_unicode('\u{1f600}')
            .unwrap()
            .to_u32();
        assert!(layers.draws_in_color(face, true) && layers.draws_in_color(face, false));
        assert!(!layers.draws_in_color(0, true));
    }

    // Exercises the id of a face.
    // Simulates two fallback chains that each load the same font file,
    // and a clone that a caller keeps of one of them.
    #[test]
    fn gives_each_load_an_id_that_its_clones_keep() {
        // Load the fixture twice and clone the first face.
        let first = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let second = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let clone = first.clone();
        // The clone keeps the id, and the second load gets another one.
        assert_eq!(clone.id(), first.id());
        assert_ne!(second.id(), first.id());
    }

    // Exercises the error for a file that does not exist.
    // Simulates a font that fontconfig still lists after it was removed.
    #[test]
    fn reports_a_missing_file() {
        // Load a path that does not exist.
        let path = Path::new("/nonexistent/rappel/font.ttf");
        let err = Face::load(path, 0).err().unwrap();
        // Check that the error is the one for an unreadable file.
        assert_eq!(err.kind(), READ_FAILED);
    }

    // Exercises the error for bytes that hold no font.
    // Simulates a corrupt or truncated font file.
    #[test]
    fn rejects_bytes_that_hold_no_font() {
        // Parse a short text as a font.
        let bytes = Arc::new(b"not a font".to_vec());
        let err = Face::from_bytes(Path::new("bad.ttf"), 0, bytes)
            .err()
            .unwrap();
        // Check that the error is the one for a missing face.
        assert_eq!(err.kind(), NO_FACE);
    }

    // Exercises the named-instance bits of a fontconfig index.
    // Simulates fontconfig naming instance 1 of a static font, which has
    // no named instances.
    #[test]
    fn rejects_a_named_instance_the_font_lacks() {
        // Ask the static fixture for its first named instance.
        let index = 1 << INSTANCE_SHIFT;
        let err = Face::load(Path::new(ADWAITA_MONO), index).err().unwrap();
        // Check that the error is the one for a missing face.
        assert_eq!(err.kind(), NO_FACE);
    }

    // Exercises the face bits of a fontconfig index.
    // Simulates fontconfig naming the second face of a file that holds
    // one face.
    #[test]
    fn rejects_a_face_the_file_lacks() {
        // Ask the single-face fixture for face 1.
        let err = Face::load(Path::new(ADWAITA_MONO), 1).err().unwrap();
        // Check that the error is the one for a missing face.
        assert_eq!(err.kind(), NO_FACE);
    }
}
