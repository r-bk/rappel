use std::{collections::HashMap, rc::Rc};

use crate::{
    Antialias, Bitmap, Error, Face, FaceId, HintStyle, Icon, LcdFilter, PHASES, RenderOptions,
    Room, errors::ErrorKind,
};

const SLOT_BYTES: usize = size_of::<GlyphKey>() + size_of::<Slot>() + size_of::<Bitmap>();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphKey(Key);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Key {
    Font {
        face: FaceId,
        glyph: u32,
        size: u32,
        x_phase: u8,
        antialias: Antialias,
        hint_style: HintStyle,
        lcd_filter: LcdFilter,
        autohint: bool,
        bitmaps: bool,
    },
    Color {
        face: FaceId,
        glyph: u32,
        size: u32,
        room: Room,
    },
    Drawn {
        ch: char,
        width: u32,
        height: u32,
    },
    Icon {
        icon: Icon,
        size: u32,
    },
}

impl GlyphKey {
    pub fn new(face: &Face, glyph: u32, options: &RenderOptions, x_phase: u8) -> Self {
        GlyphKey(Key::Font {
            face: face.id(),
            glyph,
            size: (options.pixels * 64.0).round() as u32,
            x_phase: x_phase.min(PHASES - 1),
            antialias: options.antialias,
            hint_style: options.hint_style,
            lcd_filter: options.lcd_filter,
            autohint: options.autohint,
            bitmaps: options.bitmaps,
        })
    }

    pub fn color(face: &Face, glyph: u32, pixels: f64, room: Room) -> Self {
        GlyphKey(Key::Color {
            face: face.id(),
            glyph,
            size: (pixels * 64.0).round() as u32,
            room,
        })
    }

    pub fn drawn(ch: char, width: u32, height: u32) -> Self {
        GlyphKey(Key::Drawn { ch, width, height })
    }

    pub fn icon(icon: Icon, size: u32) -> Self {
        GlyphKey(Key::Icon { icon, size })
    }
}

pub struct GlyphCache {
    slots: HashMap<GlyphKey, Slot>,
    limit: usize,
    bytes: usize,
    clock: u64,
}

struct Slot {
    glyph: Result<Rc<Bitmap>, ErrorKind>,
    used: u64,
}

impl GlyphCache {
    pub fn new(limit: usize) -> Self {
        GlyphCache {
            slots: HashMap::new(),
            limit,
            bytes: 0,
            clock: 0,
        }
    }

    pub fn glyph(
        &mut self,
        key: GlyphKey,
        render: impl FnOnce() -> Result<Bitmap, Error>,
    ) -> Result<Rc<Bitmap>, Error> {
        self.clock += 1;
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.used = self.clock;
            return slot.glyph.clone().map_err(Into::into);
        }
        let glyph = render().map(Rc::new).map_err(|error| error.kind());
        self.bytes += cost(&glyph);
        self.slots.insert(
            key,
            Slot {
                glyph: glyph.clone(),
                used: self.clock,
            },
        );
        if self.bytes > self.limit {
            self.evict();
        }
        glyph.map_err(Into::into)
    }

    fn evict(&mut self) {
        let keep = self.limit / 4 * 3;
        let mut by_use: Vec<(u64, GlyphKey)> = self
            .slots
            .iter()
            .map(|(&key, slot)| (slot.used, key))
            .collect();
        by_use.sort_unstable_by_key(|&(used, _)| used);
        for (_, key) in by_use {
            if self.bytes <= keep {
                break;
            }
            if let Some(slot) = self.slots.remove(&key) {
                self.bytes -= cost(&slot.glyph);
            }
        }
    }
}

fn cost(glyph: &Result<Rc<Bitmap>, ErrorKind>) -> usize {
    SLOT_BYTES + glyph.as_ref().map_or(0, |bitmap| bitmap.data.len())
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, path::Path};

    use super::*;
    use crate::{Format, SubpixelOrder, errors::kind::*};

    const ADWAITA_MONO: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/fonts/AdwaitaMono-Regular.ttf"
    );

    fn bitmap(bytes: usize) -> Bitmap {
        Bitmap {
            format: Format::Gray,
            width: bytes as u32,
            height: 1,
            left: 0,
            top: 0,
            data: vec![0xff; bytes],
        }
    }

    fn keys(count: u32) -> Vec<GlyphKey> {
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        (0..count)
            .map(|glyph| GlyphKey::new(&face, glyph, &options(17.0), 0))
            .collect()
    }

    fn options(pixels: f64) -> RenderOptions {
        RenderOptions {
            pixels,
            antialias: Antialias::Gray,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
            autohint: false,
            bitmaps: true,
        }
    }

    // Exercises what makes two glyph keys equal.
    // Simulates one glyph of Adwaita Mono asked for again by a clone of its
    // face, and at sizes that FreeType cannot tell apart.
    #[test]
    fn names_the_same_glyph_with_the_same_key() {
        // Make the key of one glyph.
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let key = GlyphKey::new(&face, 36, &options(17.0), 1);
        // A clone of the face names the same glyph.
        assert_eq!(GlyphKey::new(&face.clone(), 36, &options(17.0), 1), key);
        // Sizes that round to the same 1/64 px are the same size.
        assert_eq!(GlyphKey::new(&face, 36, &options(17.001), 1), key);
        // Phases past the last one draw as the last one.
        let last = GlyphKey::new(&face, 36, &options(17.0), PHASES - 1);
        assert_eq!(GlyphKey::new(&face, 36, &options(17.0), PHASES + 2), last);
    }

    // Exercises each part of a glyph key.
    // Simulates the glyph of one cell drawn by another load of its font,
    // as another glyph, at another size, at another subpixel phase, and
    // with other render options, and a color glyph fitted to cells of two
    // sizes.
    #[test]
    fn tells_glyphs_apart_by_each_part_of_the_key() {
        // Make the key of one glyph.
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let other = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let base = options(17.0);
        let key = GlyphKey::new(&face, 36, &base, 0);
        // Change one part at a time; each key differs from the first one.
        let changed = [
            GlyphKey::new(&other, 36, &base, 0),
            GlyphKey::new(&face, 37, &base, 0),
            GlyphKey::new(&face, 36, &options(17.5), 0),
            GlyphKey::new(&face, 36, &base, 1),
            GlyphKey::new(
                &face,
                36,
                &RenderOptions {
                    antialias: Antialias::Subpixel(SubpixelOrder::Rgb),
                    ..base
                },
                0,
            ),
            GlyphKey::new(
                &face,
                36,
                &RenderOptions {
                    hint_style: HintStyle::None,
                    ..base
                },
                0,
            ),
            GlyphKey::new(
                &face,
                36,
                &RenderOptions {
                    lcd_filter: LcdFilter::Light,
                    ..base
                },
                0,
            ),
            GlyphKey::new(
                &face,
                36,
                &RenderOptions {
                    autohint: true,
                    ..base
                },
                0,
            ),
            GlyphKey::new(
                &face,
                36,
                &RenderOptions {
                    bitmaps: false,
                    ..base
                },
                0,
            ),
        ];
        for other in changed {
            assert_ne!(other, key);
        }
        // A color glyph of the same face, number and size has a key of
        // its own, and two rooms of other sizes make two keys.
        let wide = Room {
            width: 20,
            height: 22,
            ascent: 17,
        };
        let color = GlyphKey::color(&face, 36, 17.0, wide);
        assert_ne!(color, key);
        assert_eq!(color, GlyphKey::color(&face, 36, 17.0, wide));
        let narrow = Room { width: 10, ..wide };
        assert_ne!(color, GlyphKey::color(&face, 36, 17.0, narrow));
    }

    // Exercises the keys of glyphs that rappel-text draws itself.
    // Simulates a vertical line drawn again in the same cell, in a cell of
    // another width or height, and another character in the same cell.
    #[test]
    fn names_a_drawn_glyph_by_its_character_and_cell() {
        // The same character in a cell of the same size has the same key.
        let key = GlyphKey::drawn('\u{2502}', 9, 20);
        assert_eq!(GlyphKey::drawn('\u{2502}', 9, 20), key);
        // Another character, width or height has another one.
        let changed = [
            GlyphKey::drawn('\u{2503}', 9, 20),
            GlyphKey::drawn('\u{2502}', 10, 20),
            GlyphKey::drawn('\u{2502}', 9, 21),
        ];
        for other in changed {
            assert_ne!(other, key);
        }
    }

    // Exercises a glyph asked for twice.
    // Simulates a letter that a terminal draws on every frame.
    #[test]
    fn renders_a_glyph_once() {
        // Count the renders of one glyph.
        let key = keys(1)[0];
        let mut cache = GlyphCache::new(1 << 20);
        let renders = Cell::new(0);
        let render = || {
            renders.set(renders.get() + 1);
            Ok(bitmap(10))
        };
        // The first request renders the glyph.
        let first = cache.glyph(key, render).unwrap();
        // The second returns the same bitmap without rendering it again.
        let second = cache.glyph(key, render).unwrap();
        assert!(Rc::ptr_eq(&first, &second));
        assert_eq!(renders.get(), 1);
        assert_eq!(cache.bytes, SLOT_BYTES + 10);
    }

    // Exercises a glyph that fails to render, asked for twice.
    // Simulates a glyph that FreeType cannot load, in a cell drawn on every
    // frame.
    #[test]
    fn renders_a_failing_glyph_once() {
        // Count the renders of one glyph, which always fail.
        let key = keys(1)[0];
        let mut cache = GlyphCache::new(1 << 20);
        let renders = Cell::new(0);
        let render = || -> Result<Bitmap, Error> {
            renders.set(renders.get() + 1);
            FREETYPE_FAILED.into()
        };
        // The first request tries to render the glyph, and fails.
        let first = cache.glyph(key, render).unwrap_err();
        assert_eq!(first.kind(), FREETYPE_FAILED);
        // The second fails with the same kind without trying again.
        let second = cache.glyph(key, render).unwrap_err();
        assert_eq!(second.kind(), FREETYPE_FAILED);
        assert_eq!(renders.get(), 1);
    }

    // Exercises the limit of the cache.
    // Simulates four glyphs that fill the cache, the first of them drawn
    // again, and a fifth glyph that goes past the limit.
    #[test]
    fn drops_the_least_recently_used_glyphs_past_its_limit() {
        // Make a cache that holds four glyphs of 100 bytes.
        let keys = keys(5);
        let size = SLOT_BYTES + 100;
        let mut cache = GlyphCache::new(4 * size);
        // Fill the cache with four glyphs, then use the first one again.
        let drawn: Vec<Rc<Bitmap>> = keys[..4]
            .iter()
            .map(|&key| cache.glyph(key, || Ok(bitmap(100))).unwrap())
            .collect();
        cache.glyph(keys[0], || Ok(bitmap(100))).unwrap();
        assert_eq!(cache.bytes, 4 * size);
        // A fifth glyph goes past the limit: the two glyphs used least
        // recently go, which leaves three quarters of the limit.
        cache.glyph(keys[4], || Ok(bitmap(100))).unwrap();
        assert_eq!(cache.bytes, 3 * size);
        let held: Vec<bool> = keys
            .iter()
            .map(|key| cache.slots.contains_key(key))
            .collect();
        assert_eq!(held, [true, false, false, true, true]);
        // A dropped bitmap stays whole for a caller that still holds it.
        assert_eq!(drawn[1].data.len(), 100);
    }
}
