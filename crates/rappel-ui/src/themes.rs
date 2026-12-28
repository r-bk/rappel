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
    CatppuccinMacchiato,
    CatppuccinFrappe,
    CatppuccinLatte,
    TokyoNight,
    TokyoNightStorm,
    TokyoNightMoon,
    TokyoNightDay,
    OneDark,
    OneLight,
    GithubDarkDefault,
    GithubDarkDimmed,
    GithubLightDefault,
    RosePine,
    RosePineMoon,
    RosePineDawn,
    KanagawaWave,
    KanagawaDragon,
    KanagawaLotus,
    EverforestDark,
    EverforestLight,
    NightOwl,
    LightOwl,
    Nightfox,
    Carbonfox,
    Dayfox,
    FlexokiDark,
    FlexokiLight,
    IcebergDark,
    IcebergLight,
    Palenight,
    Snazzy,
    SelenizedDark,
    SelenizedBlack,
    SelenizedLight,
    SelenizedWhite,
    SolarizedOsaka,
    Cobalt2,
    Cyberdream,
    Moonfly,
    Nightfly,
    MelangeDark,
    MelangeLight,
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

const CATPPUCCIN_MACCHIATO: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x24273a,
    foreground: 0xcad3f5,
    colors: [
        0x494d64, 0xed8796, 0xa6da95, 0xeed49f, 0x8aadf4, 0xf5bde6, 0x8bd5ca, 0xa5adcb, 0x5b6078,
        0xec7486, 0x8ccf7f, 0xe1c682, 0x78a1f6, 0xf2a9dd, 0x63cbc0, 0xb8c0e0,
    ],
};

const CATPPUCCIN_FRAPPE: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x303446,
    foreground: 0xc6d0f5,
    colors: [
        0x51576d, 0xe78284, 0xa6d189, 0xe5c890, 0x8caaee, 0xf4b8e4, 0x81c8be, 0xa5adce, 0x626880,
        0xe67172, 0x8ec772, 0xd9ba73, 0x7b9ef0, 0xf2a4db, 0x5abfb5, 0xb5bfe2,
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

const TOKYO_NIGHT_STORM: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x24283b,
    foreground: 0xc0caf5,
    colors: [
        0x1d202f, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6, 0x414868,
        0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
    ],
};

const TOKYO_NIGHT_MOON: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x222436,
    foreground: 0xc8d3f5,
    colors: [
        0x1b1d2b, 0xff757f, 0xc3e88d, 0xffc777, 0x82aaff, 0xc099ff, 0x86e1fc, 0x828bb8, 0x444a73,
        0xff757f, 0xc3e88d, 0xffc777, 0x82aaff, 0xc099ff, 0x86e1fc, 0xc8d3f5,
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

const GITHUB_DARK_DIMMED: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x22272e,
    foreground: 0xadbac7,
    colors: [
        0x545d68, 0xf47067, 0x57ab5a, 0xc69026, 0x539bf5, 0xb083f0, 0x39c5cf, 0x909dab, 0x636e7b,
        0xff938a, 0x6bc46d, 0xdaaa3f, 0x6cb6ff, 0xdcbdfb, 0x56d4dd, 0xcdd9e5,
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

const ROSE_PINE: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x191724,
    foreground: 0xe0def4,
    colors: [
        0x26233a, 0xeb6f92, 0x31748f, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4, 0x6e6a86,
        0xeb6f92, 0x31748f, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4,
    ],
};

const ROSE_PINE_MOON: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x232136,
    foreground: 0xe0def4,
    colors: [
        0x393552, 0xeb6f92, 0x3e8fb0, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xea9a97, 0xe0def4, 0x6e6a86,
        0xeb6f92, 0x3e8fb0, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xea9a97, 0xe0def4,
    ],
};

const ROSE_PINE_DAWN: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xfaf4ed,
    foreground: 0x464261,
    colors: [
        0xf2e9e1, 0xb4637a, 0x286983, 0xea9d34, 0x56949f, 0x907aa9, 0xd7827e, 0x464261, 0x9893a5,
        0xb4637a, 0x286983, 0xea9d34, 0x56949f, 0x907aa9, 0xd7827e, 0x464261,
    ],
};

const KANAGAWA_WAVE: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x1f1f28,
    foreground: 0xdcd7ba,
    colors: [
        0x16161d, 0xc34043, 0x76946a, 0xc0a36e, 0x7e9cd8, 0x957fb8, 0x6a9589, 0xc8c093, 0x727169,
        0xe82424, 0x98bb6c, 0xe6c384, 0x7fb4ca, 0x938aa9, 0x7aa89f, 0xdcd7ba,
    ],
};

const KANAGAWA_DRAGON: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x181616,
    foreground: 0xc5c9c5,
    colors: [
        0x0d0c0c, 0xc4746e, 0x8a9a7b, 0xc4b28a, 0x8ba4b0, 0xa292a3, 0x8ea4a2, 0xc8c093, 0xa6a69c,
        0xe46876, 0x87a987, 0xe6c384, 0x7fb4ca, 0x938aa9, 0x7aa89f, 0xc5c9c5,
    ],
};

const KANAGAWA_LOTUS: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xf2ecbc,
    foreground: 0x545464,
    colors: [
        0x1f1f28, 0xc84053, 0x6f894e, 0x77713f, 0x4d699b, 0xb35b79, 0x597b75, 0x545464, 0x8a8980,
        0xd7474b, 0x6e915f, 0x836f4a, 0x6693bf, 0x624c83, 0x5e857a, 0x43436c,
    ],
};

const EVERFOREST_DARK: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x2d353b,
    foreground: 0xd3c6aa,
    colors: [
        0x475258, 0xe67e80, 0xa7c080, 0xdbbc7f, 0x7fbbb3, 0xd699b6, 0x83c092, 0xd3c6aa, 0x475258,
        0xe67e80, 0xa7c080, 0xdbbc7f, 0x7fbbb3, 0xd699b6, 0x83c092, 0xd3c6aa,
    ],
};

const EVERFOREST_LIGHT: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xfdf6e3,
    foreground: 0x5c6a72,
    colors: [
        0x5c6a72, 0xf85552, 0x8da101, 0xdfa000, 0x3a94c5, 0xdf69ba, 0x35a77c, 0xe6e2cc, 0x5c6a72,
        0xf85552, 0x8da101, 0xdfa000, 0x3a94c5, 0xdf69ba, 0x35a77c, 0xe6e2cc,
    ],
};

const NIGHT_OWL: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x011627,
    foreground: 0xd6deeb,
    colors: [
        0x011627, 0xef5350, 0x22da6e, 0xc5e478, 0x82aaff, 0xc792ea, 0x21c7a8, 0xffffff, 0x575656,
        0xef5350, 0x22da6e, 0xffeb95, 0x82aaff, 0xc792ea, 0x7fdbca, 0xffffff,
    ],
};

const LIGHT_OWL: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xf6f6f6,
    foreground: 0x403f53,
    colors: [
        0x403f53, 0xde3d3b, 0x08916a, 0xe0af02, 0x288ed7, 0xd6438a, 0x2aa298, 0x93a1a1, 0x403f53,
        0xde3d3b, 0x08916a, 0xdaaa01, 0x288ed7, 0xd6438a, 0x2aa298, 0x93a1a1,
    ],
};

const NIGHTFOX: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x192330,
    foreground: 0xcdcecf,
    colors: [
        0x393b44, 0xc94f6d, 0x81b29a, 0xdbc074, 0x719cd6, 0x9d79d6, 0x63cdcf, 0xdfdfe0, 0x575860,
        0xd16983, 0x8ebaa4, 0xe0c989, 0x86abdc, 0xbaa1e2, 0x7ad5d6, 0xe4e4e5,
    ],
};

const CARBONFOX: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x161616,
    foreground: 0xf2f4f8,
    colors: [
        0x282828, 0xee5396, 0x25be6a, 0x08bdba, 0x78a9ff, 0xbe95ff, 0x33b1ff, 0xdfdfe0, 0x484848,
        0xf16da6, 0x46c880, 0x2dc7c4, 0x8cb6ff, 0xc8a5ff, 0x52bdff, 0xe4e4e5,
    ],
};

const DAYFOX: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xf6f2ee,
    foreground: 0x3d2b5a,
    colors: [
        0x352c24, 0xa5222f, 0x396847, 0xac5402, 0x2848a9, 0x6e33ce, 0x287980, 0xf2e9e1, 0x534c45,
        0xb3434e, 0x577f63, 0xb86e28, 0x4863b6, 0x8452d5, 0x488d93, 0xf4ece6,
    ],
};

const FLEXOKI_DARK: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x100f0f,
    foreground: 0xcecdc3,
    colors: [
        0x100f0f, 0xaf3029, 0x66800b, 0xad8301, 0x205ea6, 0xa02f6f, 0x24837b, 0x878580, 0x6f6e69,
        0xd14d41, 0x879a39, 0xd0a215, 0x4385be, 0xce5d97, 0x3aa99f, 0xcecdc3,
    ],
};

const FLEXOKI_LIGHT: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xfffcf0,
    foreground: 0x100f0f,
    colors: [
        0x100f0f, 0xd14d41, 0x879a39, 0xd0a215, 0x4385be, 0xce5d97, 0x3aa99f, 0xfffcf0, 0x6f6e69,
        0xaf3029, 0x66800b, 0xad8301, 0x205ea6, 0xa02f6f, 0x24837b, 0xf2f0e5,
    ],
};

const ICEBERG_DARK: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x161821,
    foreground: 0xc6c8d1,
    colors: [
        0x1e2132, 0xe27878, 0xb4be82, 0xe2a478, 0x84a0c6, 0xa093c7, 0x89b8c2, 0xc6c8d1, 0x6b7089,
        0xe98989, 0xc0ca8e, 0xe9b189, 0x91acd1, 0xada0d3, 0x95c4ce, 0xd2d4de,
    ],
};

const ICEBERG_LIGHT: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xe8e9ec,
    foreground: 0x33374c,
    colors: [
        0xdcdfe7, 0xcc517a, 0x668e3d, 0xc57339, 0x2d539e, 0x7759b4, 0x3f83a6, 0x33374c, 0x8389a3,
        0xcc3768, 0x598030, 0xb6662d, 0x22478e, 0x6845ad, 0x327698, 0x262a3f,
    ],
};

const PALENIGHT: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x292d3e,
    foreground: 0xbfc7d5,
    colors: [
        0x676e95, 0xff5572, 0xa9c77d, 0xffcb6b, 0x82aaff, 0xc792ea, 0x89ddff, 0xffffff, 0x676e95,
        0xff5572, 0xc3e88d, 0xffcb6b, 0x82aaff, 0xc792ea, 0x89ddff, 0xffffff,
    ],
};

const SNAZZY: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x282a36,
    foreground: 0xeff0eb,
    colors: [
        0x000000, 0xff5c57, 0x5af78e, 0xf3f99d, 0x57c7ff, 0xff6ac1, 0x9aedfe, 0xf1f1f0, 0x686868,
        0xff5c57, 0x5af78e, 0xf3f99d, 0x57c7ff, 0xff6ac1, 0x9aedfe, 0xf1f1f0,
    ],
};

const SELENIZED_DARK: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x103c48,
    foreground: 0xadbcbc,
    colors: [
        0x184956, 0xfa5750, 0x75b938, 0xdbb32d, 0x4695f7, 0xf275be, 0x41c7b9, 0x72898f, 0x2d5b69,
        0xff665c, 0x84c747, 0xebc13d, 0x58a3ff, 0xff84cd, 0x53d6c7, 0xcad8d9,
    ],
};

const SELENIZED_BLACK: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x181818,
    foreground: 0xb9b9b9,
    colors: [
        0x252525, 0xed4a46, 0x70b433, 0xdbb32d, 0x368aeb, 0xeb6eb7, 0x3fc5b7, 0x777777, 0x3b3b3b,
        0xff5e56, 0x83c746, 0xefc541, 0x4f9cfe, 0xff81ca, 0x56d8c9, 0xdedede,
    ],
};

const SELENIZED_LIGHT: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xfbf3db,
    foreground: 0x53676d,
    colors: [
        0xece3cc, 0xd2212d, 0x489100, 0xad8900, 0x0072d4, 0xca4898, 0x009c8f, 0x909995, 0xd5cdb6,
        0xcc1729, 0x428b00, 0xa78300, 0x006dce, 0xc44392, 0x00978a, 0x3a4d53,
    ],
};

const SELENIZED_WHITE: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xffffff,
    foreground: 0x474747,
    colors: [
        0xebebeb, 0xd6000c, 0x1d9700, 0xc49700, 0x0064e4, 0xdd0f9d, 0x00ad9c, 0x878787, 0xcdcdcd,
        0xbf0000, 0x008400, 0xaf8500, 0x0054cf, 0xc7008b, 0x009a8a, 0x282828,
    ],
};

const SOLARIZED_OSAKA: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x001419,
    foreground: 0x839395,
    colors: [
        0x001419, 0xdb302d, 0x849900, 0xb28500, 0x268bd3, 0xd23681, 0x29a298, 0xfdf5e2, 0x063540,
        0xf55350, 0xb7f900, 0xffbf00, 0x46acf5, 0xf254a0, 0x2aeddd, 0xffffff,
    ],
};

const COBALT2: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x122738,
    foreground: 0xffffff,
    colors: [
        0x000000, 0xff628c, 0x3ad900, 0xffc600, 0x0088ff, 0xfb94ff, 0x80fcff, 0xffffff, 0x0050a4,
        0xff628c, 0x3ad900, 0xffc600, 0x0088ff, 0xfb94ff, 0x80fcff, 0xffffff,
    ],
};

const CYBERDREAM: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x16181a,
    foreground: 0xffffff,
    colors: [
        0x16181a, 0xff6e5e, 0x5eff6c, 0xf1ff5e, 0x5ea1ff, 0xbd5eff, 0x5ef1ff, 0xffffff, 0x3c4048,
        0xff6e5e, 0x5eff6c, 0xf1ff5e, 0x5ea1ff, 0xbd5eff, 0x5ef1ff, 0xffffff,
    ],
};

const MOONFLY: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x080808,
    foreground: 0xbdbdbd,
    colors: [
        0x323437, 0xff5d5d, 0x8cc85f, 0xe3c78a, 0x80a0ff, 0xcf87e8, 0x79dac8, 0xc6c6c6, 0x949494,
        0xff5189, 0x36c692, 0xc6c684, 0x74b2ff, 0xae81ff, 0x85dc85, 0xe4e4e4,
    ],
};

const NIGHTFLY: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x011627,
    foreground: 0xbdc1c6,
    colors: [
        0x1d3b53, 0xfc514e, 0xa1cd5e, 0xe3d18a, 0x82aaff, 0xc792ea, 0x7fdbca, 0xa1aab8, 0x7c8f8f,
        0xff5874, 0x21c7a8, 0xecc48d, 0x82aaff, 0xae81ff, 0x7fdbca, 0xd6deeb,
    ],
};

const MELANGE_DARK: Builtin = Builtin {
    scheme: ColorScheme::Dark,
    background: 0x292522,
    foreground: 0xece1d7,
    colors: [
        0x34302c, 0xbd8183, 0x78997a, 0xe49b5d, 0x7f91b2, 0xb380b0, 0x7b9695, 0xc1a78e, 0x867462,
        0xd47766, 0x85b695, 0xebc06d, 0xa3a9ce, 0xcf9bc2, 0x89b3b6, 0xece1d7,
    ],
};

const MELANGE_LIGHT: Builtin = Builtin {
    scheme: ColorScheme::Light,
    background: 0xf1f1f1,
    foreground: 0x54433a,
    colors: [
        0xe9e1db, 0xc77b8b, 0x6e9b72, 0xbc5c00, 0x7892bd, 0xbe79bb, 0x739797, 0x7d6658, 0xa98a78,
        0xbf0021, 0x3a684a, 0xa06d00, 0x465aa4, 0x904180, 0x3d6568, 0x54433a,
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
            ThemeName::CatppuccinMacchiato => Colors::Palette(&CATPPUCCIN_MACCHIATO),
            ThemeName::CatppuccinFrappe => Colors::Palette(&CATPPUCCIN_FRAPPE),
            ThemeName::CatppuccinLatte => Colors::Palette(&CATPPUCCIN_LATTE),
            ThemeName::TokyoNight => Colors::Palette(&TOKYO_NIGHT),
            ThemeName::TokyoNightStorm => Colors::Palette(&TOKYO_NIGHT_STORM),
            ThemeName::TokyoNightMoon => Colors::Palette(&TOKYO_NIGHT_MOON),
            ThemeName::TokyoNightDay => Colors::Palette(&TOKYO_NIGHT_DAY),
            ThemeName::OneDark => Colors::Palette(&ONE_DARK),
            ThemeName::OneLight => Colors::Palette(&ONE_LIGHT),
            ThemeName::GithubDarkDefault => Colors::Palette(&GITHUB_DARK_DEFAULT),
            ThemeName::GithubDarkDimmed => Colors::Palette(&GITHUB_DARK_DIMMED),
            ThemeName::GithubLightDefault => Colors::Palette(&GITHUB_LIGHT_DEFAULT),
            ThemeName::RosePine => Colors::Palette(&ROSE_PINE),
            ThemeName::RosePineMoon => Colors::Palette(&ROSE_PINE_MOON),
            ThemeName::RosePineDawn => Colors::Palette(&ROSE_PINE_DAWN),
            ThemeName::KanagawaWave => Colors::Palette(&KANAGAWA_WAVE),
            ThemeName::KanagawaDragon => Colors::Palette(&KANAGAWA_DRAGON),
            ThemeName::KanagawaLotus => Colors::Palette(&KANAGAWA_LOTUS),
            ThemeName::EverforestDark => Colors::Palette(&EVERFOREST_DARK),
            ThemeName::EverforestLight => Colors::Palette(&EVERFOREST_LIGHT),
            ThemeName::NightOwl => Colors::Palette(&NIGHT_OWL),
            ThemeName::LightOwl => Colors::Palette(&LIGHT_OWL),
            ThemeName::Nightfox => Colors::Palette(&NIGHTFOX),
            ThemeName::Carbonfox => Colors::Palette(&CARBONFOX),
            ThemeName::Dayfox => Colors::Palette(&DAYFOX),
            ThemeName::FlexokiDark => Colors::Palette(&FLEXOKI_DARK),
            ThemeName::FlexokiLight => Colors::Palette(&FLEXOKI_LIGHT),
            ThemeName::IcebergDark => Colors::Palette(&ICEBERG_DARK),
            ThemeName::IcebergLight => Colors::Palette(&ICEBERG_LIGHT),
            ThemeName::Palenight => Colors::Palette(&PALENIGHT),
            ThemeName::Snazzy => Colors::Palette(&SNAZZY),
            ThemeName::SelenizedDark => Colors::Palette(&SELENIZED_DARK),
            ThemeName::SelenizedBlack => Colors::Palette(&SELENIZED_BLACK),
            ThemeName::SelenizedLight => Colors::Palette(&SELENIZED_LIGHT),
            ThemeName::SelenizedWhite => Colors::Palette(&SELENIZED_WHITE),
            ThemeName::SolarizedOsaka => Colors::Palette(&SOLARIZED_OSAKA),
            ThemeName::Cobalt2 => Colors::Palette(&COBALT2),
            ThemeName::Cyberdream => Colors::Palette(&CYBERDREAM),
            ThemeName::Moonfly => Colors::Palette(&MOONFLY),
            ThemeName::Nightfly => Colors::Palette(&NIGHTFLY),
            ThemeName::MelangeDark => Colors::Palette(&MELANGE_DARK),
            ThemeName::MelangeLight => Colors::Palette(&MELANGE_LIGHT),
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
