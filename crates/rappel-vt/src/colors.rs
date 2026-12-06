const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorScheme {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub scheme: ColorScheme,
}

pub fn fixed_color(index: u8) -> Option<[u8; 3]> {
    match index {
        0..=15 => None,
        16..=231 => {
            let cube = usize::from(index - 16);
            Some([CUBE[cube / 36], CUBE[cube / 6 % 6], CUBE[cube % 6]])
        }
        232..=255 => Some([8 + 10 * (index - 232); 3]),
    }
}
