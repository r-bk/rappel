use rappel_vt::ColorScheme;

use crate::{Palette, Rgba, Theme, theme::lightness};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeName {
    GnomeLight,
    GnomeDark,
    SolarizedDark,
    SolarizedLight,
    TangoDark,
    TangoLight,
    Ubuntu,
    Dracula,
    Nord,
    GruvboxDark,
    GruvboxLight,
    CatppuccinMocha,
    CatppuccinLatte,
    TokyoNight,
    TokyoNightDay,
    OneDark,
    OneLight,
    GithubDarkDefault,
    GithubLightDefault,
}

pub(crate) enum Colors {
    Gnome(ColorScheme),
    Palette(&'static Builtin),
}

pub(crate) struct Builtin {
    pub(crate) scheme: ColorScheme,
    pub(crate) background: u32,
    pub(crate) foreground: u32,
    pub(crate) colors: [u32; 16],
}

const SOLARIZED_DARK: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x002b36,
    foreground: 0x839496,
    colors: [
        0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5, 0x002b36,
        0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
    ],
};

const SOLARIZED_LIGHT: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xfdf6e3,
    foreground: 0x657b83,
    colors: SOLARIZED_DARK.colors,
};

const TANGO_DARK: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x000000,
    foreground: 0xd3d7cf,
    colors: [
        0x000000, 0xcc0000, 0x4e9a06, 0xc4a000, 0x3465a4, 0x75507b, 0x06989a, 0xd3d7cf, 0x555753,
        0xef2929, 0x8ae234, 0xfce94f, 0x729fcf, 0xad7fa8, 0x34e2e2, 0xeeeeec,
    ],
};

const TANGO_LIGHT: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xffffff,
    foreground: 0x555753,
    colors: TANGO_DARK.colors,
};

const UBUNTU: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x2c001e,
    foreground: 0xeeeeec,
    colors: [
        0x2e3436, 0xcc0000, 0x4e9a06, 0xc4a000, 0x3465a4, 0x75507b, 0x06989a, 0xd3d7cf, 0x555753,
        0xef2929, 0x8ae234, 0xfce94f, 0x729fcf, 0xad7fa8, 0x34e2e2, 0xeeeeec,
    ],
};

const DRACULA: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x282a36,
    foreground: 0xf8f8f2,
    colors: [
        0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2, 0x6272a4,
        0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
    ],
};

const NORD: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x2e3440,
    foreground: 0xd8dee9,
    colors: [
        0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0, 0x4c566a,
        0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4,
    ],
};

const GRUVBOX_DARK: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x282828,
    foreground: 0xebdbb2,
    colors: [
        0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984, 0x928374,
        0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
    ],
};

const GRUVBOX_LIGHT: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xfbf1c7,
    foreground: 0x3c3836,
    colors: [
        0xfbf1c7, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0x7c6f64, 0x928374,
        0x9d0006, 0x79740e, 0xb57614, 0x076678, 0x8f3f71, 0x427b58, 0x3c3836,
    ],
};

const CATPPUCCIN_MOCHA: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x1e1e2e,
    foreground: 0xcdd6f4,
    colors: [
        0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8, 0x585b70,
        0xf37799, 0x89d88b, 0xebd391, 0x74a8fc, 0xf2aede, 0x6bd7ca, 0xbac2de,
    ],
};

const CATPPUCCIN_LATTE: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xeff1f5,
    foreground: 0x4c4f69,
    colors: [
        0x5c5f77, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xacb0be, 0x6c6f85,
        0xde293e, 0x49af3d, 0xeea02d, 0x456eff, 0xfe85d8, 0x2d9fa8, 0xbcc0cc,
    ],
};

const TOKYO_NIGHT: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x1a1b26,
    foreground: 0xc0caf5,
    colors: [
        0x15161e, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6, 0x414868,
        0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
    ],
};

const TOKYO_NIGHT_DAY: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xe1e2e7,
    foreground: 0x3760bf,
    colors: [
        0xb4b5b9, 0xf52a65, 0x587539, 0x8c6c3e, 0x2e7de9, 0x9854f1, 0x007197, 0x6172b0, 0xa1a6c5,
        0xf52a65, 0x587539, 0x8c6c3e, 0x2e7de9, 0x9854f1, 0x007197, 0x3760bf,
    ],
};

const ONE_DARK: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x1e2127,
    foreground: 0xabb2bf,
    colors: [
        0x1e2127, 0xe06c75, 0x98c379, 0xd19a66, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf, 0x5c6370,
        0xe06c75, 0x98c379, 0xd19a66, 0x61afef, 0xc678dd, 0x56b6c2, 0xffffff,
    ],
};

const ONE_LIGHT: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xf9f9f9,
    foreground: 0x383a42,
    colors: [
        0x000000, 0xe45649, 0x50a14f, 0x986801, 0x4078f2, 0xa626a4, 0x0184bc, 0xa0a1a7, 0x383a42,
        0xe45649, 0x50a14f, 0x986801, 0x4078f2, 0xa626a4, 0x0184bc, 0xffffff,
    ],
};

const GITHUB_DARK_DEFAULT: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x0d1117,
    foreground: 0xe6edf3,
    colors: [
        0x484f58, 0xff7b72, 0x3fb950, 0xd29922, 0x58a6ff, 0xbc8cff, 0x39c5cf, 0xb1bac4, 0x6e7681,
        0xffa198, 0x56d364, 0xe3b341, 0x79c0ff, 0xd2a8ff, 0x56d4dd, 0xffffff,
    ],
};

const GITHUB_LIGHT_DEFAULT: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xffffff,
    foreground: 0x1f2328,
    colors: [
        0x24292f, 0xcf222e, 0x116329, 0x4d2d00, 0x0969da, 0x8250df, 0x1b7c83, 0x6e7781, 0x57606a,
        0xa40e26, 0x1a7f37, 0x633c01, 0x218bff, 0xa475f9, 0x3192aa, 0x8c959f,
    ],
};

impl ThemeName {
    pub fn gnome_on(background: Rgba) -> ThemeName {
        match is_dark(background) {
            true => ThemeName::GnomeDark,
            false => ThemeName::GnomeLight,
        }
    }

    pub fn gnome_under(foreground: Rgba) -> ThemeName {
        match is_dark(foreground) {
            true => ThemeName::GnomeLight,
            false => ThemeName::GnomeDark,
        }
    }

    pub fn palette(self) -> Palette {
        Theme::named(self, None, false).palette
    }

    pub(crate) fn colors(self) -> Colors {
        match self {
            ThemeName::GnomeLight => Colors::Gnome(ColorScheme::Light),
            ThemeName::GnomeDark => Colors::Gnome(ColorScheme::Dark),
            ThemeName::SolarizedDark => Colors::Palette(&SOLARIZED_DARK),
            ThemeName::SolarizedLight => Colors::Palette(&SOLARIZED_LIGHT),
            ThemeName::TangoDark => Colors::Palette(&TANGO_DARK),
            ThemeName::TangoLight => Colors::Palette(&TANGO_LIGHT),
            ThemeName::Ubuntu => Colors::Palette(&UBUNTU),
            ThemeName::Dracula => Colors::Palette(&DRACULA),
            ThemeName::Nord => Colors::Palette(&NORD),
            ThemeName::GruvboxDark => Colors::Palette(&GRUVBOX_DARK),
            ThemeName::GruvboxLight => Colors::Palette(&GRUVBOX_LIGHT),
            ThemeName::CatppuccinMocha => Colors::Palette(&CATPPUCCIN_MOCHA),
            ThemeName::CatppuccinLatte => Colors::Palette(&CATPPUCCIN_LATTE),
            ThemeName::TokyoNight => Colors::Palette(&TOKYO_NIGHT),
            ThemeName::TokyoNightDay => Colors::Palette(&TOKYO_NIGHT_DAY),
            ThemeName::OneDark => Colors::Palette(&ONE_DARK),
            ThemeName::OneLight => Colors::Palette(&ONE_LIGHT),
            ThemeName::GithubDarkDefault => Colors::Palette(&GITHUB_DARK_DEFAULT),
            ThemeName::GithubLightDefault => Colors::Palette(&GITHUB_LIGHT_DEFAULT),
        }
    }
}

fn is_dark(color: Rgba) -> bool {
    lightness(color) < 0.5
}

pub(crate) fn rgb(hex: u32) -> Rgba {
    let [_, r, g, b] = hex.to_be_bytes();
    Rgba::opaque(r, g, b)
}
