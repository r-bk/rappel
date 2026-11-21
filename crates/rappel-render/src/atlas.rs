use std::collections::HashMap;

use etagere::{AllocId, AtlasAllocator, size2};
use rappel_text::GlyphKey;

pub(crate) const MAX_GLYPHS: usize = 30_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    Kept((u32, u32)),
    New((u32, u32)),
    Once((u32, u32)),
    Full,
    TooMany,
}

pub(crate) struct Atlas {
    size: u32,
    space: AtlasAllocator,
    glyphs: HashMap<GlyphKey, Slot>,
    frame_only: Vec<AllocId>,
    frame: u64,
    evicts: bool,
}

struct Slot {
    id: AllocId,
    at: (u32, u32),
    size: (u32, u32),
    used: u64,
}

impl Atlas {
    pub(crate) fn new(size: u32) -> Self {
        Atlas {
            size,
            space: AtlasAllocator::new(size2(size as i32, size as i32)),
            glyphs: HashMap::new(),
            frame_only: Vec::new(),
            frame: 0,
            evicts: true,
        }
    }

    pub(crate) fn size(&self) -> u32 {
        self.size
    }

    pub(crate) fn begin_frame(&mut self, evicts: bool) {
        self.frame += 1;
        self.evicts = evicts;
        for id in self.frame_only.drain(..) {
            self.space.deallocate(id);
        }
    }

    pub(crate) fn touch(&mut self, key: GlyphKey) {
        if let Some(slot) = self.glyphs.get_mut(&key) {
            slot.used = self.frame;
        }
    }

    pub(crate) fn place(&mut self, key: Option<GlyphKey>, width: u32, height: u32) -> Placement {
        let mut key = key;
        if let Some(slot) = key.and_then(|key| self.glyphs.get_mut(&key)) {
            if slot.size == (width, height) {
                slot.used = self.frame;
                return Placement::Kept(slot.at);
            }
            key = None;
        }
        if width > self.size || height > self.size {
            return Placement::Full;
        }
        loop {
            let below_cap = self.glyphs.len() + self.frame_only.len() < MAX_GLYPHS;
            if below_cap
                && let Some(allocation) = self.space.allocate(size2(width as i32, height as i32))
            {
                let min = allocation.rectangle.min;
                let at = (min.x as u32, min.y as u32);
                return match key {
                    Some(key) => {
                        let slot = Slot {
                            id: allocation.id,
                            at,
                            size: (width, height),
                            used: self.frame,
                        };
                        self.glyphs.insert(key, slot);
                        Placement::New(at)
                    }
                    None => {
                        self.frame_only.push(allocation.id);
                        Placement::Once(at)
                    }
                };
            }
            if !self.evicts || !self.evict() {
                return if below_cap {
                    Placement::Full
                } else {
                    Placement::TooMany
                };
            }
        }
    }

    fn evict(&mut self) -> bool {
        let mut unused: Vec<(u64, GlyphKey)> = self
            .glyphs
            .iter()
            .filter(|(_, slot)| slot.used < self.frame)
            .map(|(&key, slot)| (slot.used, key))
            .collect();
        if unused.is_empty() {
            return false;
        }
        unused.sort_unstable_by_key(|&(used, _)| used);
        let count = unused.len().div_ceil(4);
        for (_, key) in &unused[..count] {
            if let Some(slot) = self.glyphs.remove(key) {
                self.space.deallocate(slot.id);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rappel_text::{Antialias, Face, HintStyle, LcdFilter, RenderOptions};

    use super::*;

    const ADWAITA_MONO: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../rappel-text/fixtures/fonts/AdwaitaMono-Regular.ttf"
    );

    fn keys(count: u32) -> Vec<GlyphKey> {
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let options = RenderOptions {
            pixels: 17.0,
            antialias: Antialias::Gray,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
            autohint: false,
            bitmaps: true,
        };
        (0..count)
            .map(|glyph| GlyphKey::new(&face, glyph, &options, 0))
            .collect()
    }

    // Exercises a glyph kept from one frame to the next.
    // Simulates a letter that two frames draw, and a full block of the
    // sample, which has no key.
    #[test]
    fn keeps_a_glyph_with_a_key_across_frames() {
        let key = keys(1)[0];
        let mut atlas = Atlas::new(64);
        // The first frame finds space for both and asks for both bitmaps.
        atlas.begin_frame(true);
        let Placement::New(first) = atlas.place(Some(key), 8, 8) else {
            panic!("the letter is not placed");
        };
        assert!(matches!(atlas.place(None, 8, 8), Placement::Once(_)));
        // The next frame finds the letter where it was, and asks for the
        // block again.
        atlas.begin_frame(true);
        assert_eq!(atlas.place(Some(key), 8, 8), Placement::Kept(first));
        assert!(matches!(atlas.place(None, 8, 8), Placement::Once(_)));
    }

    // Exercises a key given with a bitmap of another size.
    // Simulates a caller that breaks the rule that a key always names the
    // same bitmap, for one frame.
    #[test]
    fn places_a_key_with_another_size_for_its_frame_only() {
        let key = keys(1)[0];
        let mut atlas = Atlas::new(64);
        atlas.begin_frame(true);
        let Placement::New(first) = atlas.place(Some(key), 8, 8) else {
            panic!("the letter is not placed");
        };
        // The larger bitmap gets a place of its own.
        atlas.begin_frame(true);
        let Placement::Once(other) = atlas.place(Some(key), 16, 16) else {
            panic!("the larger bitmap is not placed");
        };
        assert_ne!(other, first);
        // The key still finds its first bitmap, and the frame after frees
        // the place of the larger one.
        atlas.begin_frame(true);
        assert_eq!(atlas.place(Some(key), 8, 8), Placement::Kept(first));
        assert!(atlas.frame_only.is_empty());
    }

    // Exercises the space of glyphs without a key.
    // Simulates frames that each fill the atlas with such glyphs.
    #[test]
    fn frees_glyphs_without_a_key_after_their_frame() {
        let mut atlas = Atlas::new(64);
        for _ in 0..3 {
            // Each frame has the whole atlas to itself.
            atlas.begin_frame(true);
            assert!(matches!(atlas.place(None, 64, 64), Placement::Once(_)));
            assert_eq!(atlas.place(None, 1, 1), Placement::Full);
        }
    }

    // Exercises the eviction of glyphs that frames stopped drawing.
    // Simulates 16 letters of 16x16, each drawn last in a frame of its
    // own, that fill a 64x64 atlas, and a new letter in the frame after
    // them.
    #[test]
    fn evicts_the_least_recently_used_quarter() {
        let keys = keys(17);
        let mut atlas = Atlas::new(64);
        // Fill the atlas, one letter per frame.
        for &key in &keys[..16] {
            atlas.begin_frame(true);
            atlas.place(Some(key), 16, 16);
        }
        // The new letter drops the 4 letters drawn longest ago and takes
        // the place of one of them.
        atlas.begin_frame(true);
        assert!(matches!(
            atlas.place(Some(keys[16]), 16, 16),
            Placement::New(_)
        ));
        assert!(keys[..4].iter().all(|key| !atlas.glyphs.contains_key(key)));
        assert!(keys[4..].iter().all(|key| atlas.glyphs.contains_key(key)));
    }

    // Exercises a frame that must not evict.
    // Simulates 16 letters of 16x16 from earlier frames that fill a 64x64
    // atlas, a new letter in a frame that keeps rows drawn with the old
    // ones, and the same letter in a frame that may evict, after touching
    // the first letter.
    #[test]
    fn evicts_only_in_frames_that_allow_it() {
        let keys = keys(17);
        let mut atlas = Atlas::new(64);
        for &key in &keys[..16] {
            atlas.begin_frame(true);
            atlas.place(Some(key), 16, 16);
        }
        // Without eviction the new letter does not fit, and every old one
        // stays.
        atlas.begin_frame(false);
        assert_eq!(atlas.place(Some(keys[16]), 16, 16), Placement::Full);
        assert_eq!(atlas.glyphs.len(), 16);
        // With eviction it fits. The touched first letter counts as drawn
        // in this frame, so the four letters drawn longest ago after it
        // leave.
        atlas.begin_frame(true);
        atlas.touch(keys[0]);
        assert!(matches!(
            atlas.place(Some(keys[16]), 16, 16),
            Placement::New(_)
        ));
        assert!(atlas.glyphs.contains_key(&keys[0]));
        assert!(keys[1..5].iter().all(|key| !atlas.glyphs.contains_key(key)));
    }

    // Exercises a frame whose own glyphs fill the atlas.
    // Simulates 16 letters of 16x16 drawn in one frame, which fill a 64x64
    // atlas, and a 17th in the same frame.
    #[test]
    fn keeps_the_glyphs_of_the_frame_when_full() {
        let keys = keys(17);
        let mut atlas = Atlas::new(64);
        atlas.begin_frame(true);
        for &key in &keys[..16] {
            assert!(matches!(atlas.place(Some(key), 16, 16), Placement::New(_)));
        }
        // The 17th does not fit, and none of the others leaves.
        assert_eq!(atlas.place(Some(keys[16]), 16, 16), Placement::Full);
        assert_eq!(atlas.glyphs.len(), 16);
    }

    // Exercises a glyph larger than the atlas.
    // Simulates a bitmap one pixel wider than the atlas, while the atlas
    // holds a letter from an earlier frame.
    #[test]
    fn refuses_a_glyph_larger_than_the_atlas_without_evicting() {
        let key = keys(1)[0];
        let mut atlas = Atlas::new(64);
        atlas.begin_frame(true);
        atlas.place(Some(key), 8, 8);
        // The wide bitmap is refused, and the letter stays.
        atlas.begin_frame(true);
        assert_eq!(atlas.place(None, 65, 1), Placement::Full);
        assert!(atlas.glyphs.contains_key(&key));
    }

    // Exercises the cap on the number of glyphs.
    // Simulates a frame that draws more distinct one-pixel glyphs than the
    // cap, in an atlas with space for all of them, and the frame after it.
    #[test]
    fn caps_the_number_of_glyphs() {
        let keys = keys(MAX_GLYPHS as u32 + 1);
        let mut atlas = Atlas::new(4096);
        // The frame places glyphs up to the cap, and no more.
        atlas.begin_frame(true);
        for &key in &keys[..MAX_GLYPHS] {
            assert!(matches!(atlas.place(Some(key), 1, 1), Placement::New(_)));
        }
        assert_eq!(
            atlas.place(Some(keys[MAX_GLYPHS]), 1, 1),
            Placement::TooMany
        );
        // In the next frame the same glyph takes the place of old ones.
        atlas.begin_frame(true);
        assert!(matches!(
            atlas.place(Some(keys[MAX_GLYPHS]), 1, 1),
            Placement::New(_)
        ));
        assert!(atlas.glyphs.len() <= MAX_GLYPHS);
    }
}
