use rappel_vt::Color;

use crate::Rgba;

const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    pub foreground: Rgba,
    pub background: Rgba,
    pub colors: [Rgba; 16],
}

impl Default for Palette {
    fn default() -> Self {
        Palette {
            foreground: Rgba::opaque(0xe6, 0xed, 0xf3),
            background: Rgba::opaque(0x0d, 0x11, 0x17),
            colors: [
                Rgba::opaque(0x48, 0x4f, 0x58),
                Rgba::opaque(0xff, 0x7b, 0x72),
                Rgba::opaque(0x3f, 0xb9, 0x50),
                Rgba::opaque(0xd2, 0x99, 0x22),
                Rgba::opaque(0x58, 0xa6, 0xff),
                Rgba::opaque(0xbc, 0x8c, 0xff),
                Rgba::opaque(0x39, 0xc5, 0xcf),
                Rgba::opaque(0xb1, 0xba, 0xc4),
                Rgba::opaque(0x6e, 0x76, 0x81),
                Rgba::opaque(0xff, 0xa1, 0x98),
                Rgba::opaque(0x56, 0xd3, 0x64),
                Rgba::opaque(0xe3, 0xb3, 0x41),
                Rgba::opaque(0x79, 0xc0, 0xff),
                Rgba::opaque(0xd2, 0xa8, 0xff),
                Rgba::opaque(0x56, 0xd4, 0xdd),
                Rgba::opaque(0xff, 0xff, 0xff),
            ],
        }
    }
}

impl Palette {
    pub fn color(&self, color: Color) -> Option<Rgba> {
        match color {
            Color::Default => None,
            Color::Indexed(index) => Some(self.indexed(index)),
            Color::Rgb(r, g, b) => Some(Rgba::opaque(r, g, b)),
        }
    }

    fn indexed(&self, index: u8) -> Rgba {
        match index {
            0..=15 => self.colors[usize::from(index)],
            16..=231 => {
                let cube = usize::from(index - 16);
                Rgba::opaque(CUBE[cube / 36], CUBE[cube / 6 % 6], CUBE[cube % 6])
            }
            232..=255 => {
                let level = 8 + 10 * (index - 232);
                Rgba::opaque(level, level, level)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the colors that a cell can name.
    // Simulates the default color, an RGB color and indexes at the edges
    // of the 16 named colors, the 6x6x6 cube and the gray ramp.
    #[test]
    fn resolves_the_colors_of_cells() {
        let palette = Palette::default();
        // The default color is left to the caller, which knows whether it
        // is a foreground or a background.
        assert_eq!(palette.color(Color::Default), None);
        // An RGB color is taken as it is, opaque.
        assert_eq!(
            palette.color(Color::Rgb(1, 2, 3)),
            Some(Rgba::opaque(1, 2, 3))
        );
        // The first 16 indexes are the named colors.
        assert_eq!(palette.color(Color::Indexed(1)), Some(palette.colors[1]));
        assert_eq!(palette.color(Color::Indexed(15)), Some(palette.colors[15]));
        // 16 to 231 are the cube, red the slowest axis and blue the
        // fastest, with levels 0, 95, 135, 175, 215 and 255.
        assert_eq!(
            palette.color(Color::Indexed(16)),
            Some(Rgba::opaque(0, 0, 0))
        );
        assert_eq!(
            palette.color(Color::Indexed(21)),
            Some(Rgba::opaque(0, 0, 255))
        );
        assert_eq!(
            palette.color(Color::Indexed(67)),
            Some(Rgba::opaque(95, 135, 175))
        );
        assert_eq!(
            palette.color(Color::Indexed(196)),
            Some(Rgba::opaque(255, 0, 0))
        );
        assert_eq!(
            palette.color(Color::Indexed(231)),
            Some(Rgba::opaque(255, 255, 255))
        );
        // 232 to 255 are 24 grays from 8 to 238, in steps of 10.
        assert_eq!(
            palette.color(Color::Indexed(232)),
            Some(Rgba::opaque(8, 8, 8))
        );
        assert_eq!(
            palette.color(Color::Indexed(255)),
            Some(Rgba::opaque(238, 238, 238))
        );
    }
}
