#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Charset {
    #[default]
    Ascii,
    Uk,
    DecSpecial,
}

const DEC_SPECIAL: [char; 32] = [
    '\u{00a0}', '\u{25c6}', '\u{2592}', '\u{2409}', '\u{240c}', '\u{240d}', '\u{240a}', '\u{00b0}',
    '\u{00b1}', '\u{2424}', '\u{240b}', '\u{2518}', '\u{2510}', '\u{250c}', '\u{2514}', '\u{253c}',
    '\u{23ba}', '\u{23bb}', '\u{2500}', '\u{23bc}', '\u{23bd}', '\u{251c}', '\u{2524}', '\u{2534}',
    '\u{252c}', '\u{2502}', '\u{2264}', '\u{2265}', '\u{03c0}', '\u{2260}', '\u{00a3}', '\u{00b7}',
];

impl Charset {
    pub(crate) fn from_final(byte: u8) -> Option<Charset> {
        match byte {
            b'B' => Some(Charset::Ascii),
            b'A' => Some(Charset::Uk),
            b'0' => Some(Charset::DecSpecial),
            _ => None,
        }
    }

    pub(crate) fn map(self, c: char) -> char {
        match self {
            Charset::Ascii => c,
            Charset::Uk if c == '#' => '\u{00a3}',
            Charset::Uk => c,
            Charset::DecSpecial => match c {
                '_'..='~' => DEC_SPECIAL[c as usize - '_' as usize],
                _ => c,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Charset;

    // The DEC Special Graphics set replaces the 32 characters from `_` to `~`
    // and leaves the rest of ASCII alone, as a VT100 drew line art.
    #[test]
    fn dec_special_maps_only_its_range() {
        // Simulate text printed after `ESC ( 0`: the line drawing letters.
        assert_eq!(Charset::DecSpecial.map('q'), '\u{2500}');
        assert_eq!(Charset::DecSpecial.map('x'), '\u{2502}');
        assert_eq!(Charset::DecSpecial.map('l'), '\u{250c}');
        // The ends of the range map too.
        assert_eq!(Charset::DecSpecial.map('_'), '\u{00a0}');
        assert_eq!(Charset::DecSpecial.map('~'), '\u{00b7}');
        // Characters below the range keep their own glyphs.
        assert_eq!(Charset::DecSpecial.map('A'), 'A');
        assert_eq!(Charset::DecSpecial.map('^'), '^');
    }

    // The UK set differs from ASCII only in `#`, which becomes the pound sign.
    #[test]
    fn uk_maps_only_the_hash() {
        // Simulate text printed after `ESC ( A`.
        assert_eq!(Charset::Uk.map('#'), '\u{00a3}');
        assert_eq!(Charset::Uk.map('q'), 'q');
    }
}
