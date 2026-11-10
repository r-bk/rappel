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
            foreground: Rgba::opaque(0xff, 0xff, 0xff),
            background: Rgba::opaque(0x00, 0x00, 0x00),
            colors: [
                Rgba::opaque(0x00, 0x00, 0x00),
                Rgba::opaque(0xd3, 0x08, 0x08),
                Rgba::opaque(0x5a, 0xa8, 0x0f),
                Rgba::opaque(0xcf, 0xaf, 0x10),
                Rgba::opaque(0x40, 0x71, 0xad),
                Rgba::opaque(0x80, 0x59, 0x84),
                Rgba::opaque(0x0f, 0xa7, 0xa8),
                Rgba::opaque(0xd8, 0xdc, 0xd5),
                Rgba::opaque(0x55, 0x57, 0x53),
                Rgba::opaque(0xef, 0x29, 0x29),
                Rgba::opaque(0x8a, 0xe2, 0x34),
                Rgba::opaque(0xfc, 0xe9, 0x4f),
                Rgba::opaque(0x72, 0x9f, 0xcf),
                Rgba::opaque(0xad, 0x7f, 0xa8),
                Rgba::opaque(0x34, 0xe2, 0xe2),
                Rgba::opaque(0xee, 0xee, 0xec),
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
