use std::path::{Path, PathBuf};
use std::sync::Arc;

use skrifa::Font;

use crate::Error;
use crate::errors::kind;

const INSTANCE_SHIFT: u32 = 16;
const FACE_MASK: u32 = 0xffff;

#[derive(Clone)]
pub struct Face {
    path: PathBuf,
    index: u32,
    bytes: Arc<Vec<u8>>,
    font: Font,
}

impl Face {
    pub fn load(path: &Path, index: u32) -> Result<Self, Error> {
        let bytes = std::fs::read(path).map_err(|error| {
            tracing::warn!(path = %path.display(), %error, "cannot read a font file");
            kind::READ_FAILED
        })?;
        Self::from_bytes(path, index, Arc::new(bytes))
    }

    pub fn from_bytes(path: &Path, index: u32, bytes: Arc<Vec<u8>>) -> Result<Self, Error> {
        let no_face = || {
            tracing::warn!(path = %path.display(), index, "the font file holds no such face");
            Error::from(kind::NO_FACE)
        };
        let source: Arc<dyn AsRef<[u8]> + Send + Sync> = bytes.clone();
        let base = Font::new(source, index & FACE_MASK).ok_or_else(no_face)?;
        let font = match index >> INSTANCE_SHIFT {
            0 => base,
            instance if instance <= base.named_instances().len() => {
                base.instance_builder().named_instance(instance - 1).build()
            }
            _ => return Err(no_face()),
        };
        Ok(Self {
            path: path.to_owned(),
            index,
            bytes,
            font,
        })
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
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADWAITA_MONO: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/fonts/AdwaitaMono-Regular.ttf"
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

    // Exercises the error for a file that does not exist.
    // Simulates a font that fontconfig still lists after it was removed.
    #[test]
    fn reports_a_missing_file() {
        // Load a path that does not exist.
        let path = Path::new("/nonexistent/rappel/font.ttf");
        let err = Face::load(path, 0).err().unwrap();
        // Check that the error is the one for an unreadable file.
        assert_eq!(err.kind(), kind::READ_FAILED);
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
        assert_eq!(err.kind(), kind::NO_FACE);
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
        assert_eq!(err.kind(), kind::NO_FACE);
    }

    // Exercises the face bits of a fontconfig index.
    // Simulates fontconfig naming the second face of a file that holds
    // one face.
    #[test]
    fn rejects_a_face_the_file_lacks() {
        // Ask the single-face fixture for face 1.
        let err = Face::load(Path::new(ADWAITA_MONO), 1).err().unwrap();
        // Check that the error is the one for a missing face.
        assert_eq!(err.kind(), kind::NO_FACE);
    }
}
