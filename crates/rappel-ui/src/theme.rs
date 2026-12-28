use rappel_vt::ColorScheme;

use crate::{
    Palette, Rgba,
    themes::{Colors, ThemeName, rgb},
};

const BLUE: [u8; 3] = [0x35, 0x84, 0xe4];
const TEAL: [u8; 3] = [0x21, 0x90, 0xa4];
const SHADE: [u8; 3] = [0x00, 0x00, 0x06];

const BLUE_1: Rgba = Rgba::opaque(0x99, 0xc1, 0xf1);
const BLUE_3: Rgba = Rgba::opaque(0x35, 0x84, 0xe4);
const BLUE_4: Rgba = Rgba::opaque(0x1c, 0x71, 0xd8);
const GREEN_2: Rgba = Rgba::opaque(0x57, 0xe3, 0x89);
const GREEN_4: Rgba = Rgba::opaque(0x2e, 0xc2, 0x7e);
const GREEN_5: Rgba = Rgba::opaque(0x26, 0xa2, 0x69);
const YELLOW_2: Rgba = Rgba::opaque(0xf8, 0xe4, 0x5c);
const YELLOW_4: Rgba = Rgba::opaque(0xf5, 0xc2, 0x11);
const YELLOW_5: Rgba = Rgba::opaque(0xe5, 0xa5, 0x0a);
const RED_1: Rgba = Rgba::opaque(0xf6, 0x61, 0x51);
const RED_2: Rgba = Rgba::opaque(0xed, 0x33, 0x3b);
const RED_3: [u8; 3] = [0xe0, 0x1b, 0x24];
const RED_4: Rgba = Rgba::opaque(0xc0, 0x1c, 0x28);
const PURPLE_1: Rgba = Rgba::opaque(0xdc, 0x8a, 0xdd);
const PURPLE_2: Rgba = Rgba::opaque(0xc0, 0x61, 0xcb);
const PURPLE_4: Rgba = Rgba::opaque(0x81, 0x3d, 0x9c);
const LIGHT_1: Rgba = Rgba::opaque(0xff, 0xff, 0xff);
const LIGHT_3: Rgba = Rgba::opaque(0xde, 0xdd, 0xda);
const LIGHT_5: Rgba = Rgba::opaque(0x9a, 0x99, 0x96);
const DARK_1: Rgba = Rgba::opaque(0x77, 0x76, 0x7b);
const DARK_3: Rgba = Rgba::opaque(0x3d, 0x38, 0x46);
const DARK_4: Rgba = Rgba::opaque(0x24, 0x1f, 0x31);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StripColors {
    pub background: Rgba,
    pub backdrop: Rgba,
    pub foreground: Rgba,
    pub line: Rgba,
    pub buttons: ButtonColors,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonColors {
    pub rest: Rgba,
    pub hover: Rgba,
    pub active: Rgba,
    pub ring: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabBarColors {
    pub background: Rgba,
    pub backdrop: Rgba,
    pub foreground: Rgba,
    pub line: Rgba,
    pub divider: Rgba,
    pub hover: Rgba,
    pub attention: Rgba,
    pub accent: Rgba,
    pub error: Rgba,
    pub buttons: ButtonColors,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabListColors {
    pub background: Rgba,
    pub foreground: Rgba,
    pub icon: Rgba,
    pub attention: Rgba,
    pub error: Rgba,
    pub border: Rgba,
    pub separator: Rgba,
    pub selected: Rgba,
    pub row_hover: Rgba,
    pub row_ring: Rgba,
    pub text_selection: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchColors {
    pub field: TabListColors,
    pub hover: Rgba,
    pub active: Rgba,
    pub checked: Rgba,
    pub error: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyLabelColors {
    pub background: Rgba,
    pub foreground: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AboutColors {
    pub background: Rgba,
    pub foreground: Rgba,
    pub hover: Rgba,
    pub active: Rgba,
    pub ring: Rgba,
    pub toast: Rgba,
    pub toast_text: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuestionColors {
    pub dimming: Rgba,
    pub background: Rgba,
    pub foreground: Rgba,
    pub subtitle: Rgba,
    pub outline: Rgba,
    pub edge: Rgba,
    pub card: Rgba,
    pub card_ring: Rgba,
    pub separator: Rgba,
    pub button: ButtonColors,
    pub destructive: Rgba,
    pub destructive_button: ButtonColors,
    pub focus: Rgba,
    pub destructive_focus: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorColors {
    pub background: Rgba,
    pub popup: Rgba,
    pub ink: Rgba,
    pub shade: Rgba,
    pub line: Rgba,
    pub sunken: Rgba,
    pub cpu: [Rgba; 3],
    pub memory: Rgba,
    pub received: Rgba,
    pub sent: Rgba,
    pub read: Rgba,
    pub written: Rgba,
    pub claude: Rgba,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub scheme: ColorScheme,
    pub palette: Palette,
    pub cursor: Rgba,
    pub reverse_cursor: Rgba,
    pub selection: Rgba,
    pub unfocused_selection: Rgba,
    pub reverse_unfocused_selection: Rgba,
    pub found: Rgba,
    pub strip: StripColors,
    pub tab_bar: TabBarColors,
    pub tab_list: TabListColors,
    pub search: SearchColors,
    pub copy_label: CopyLabelColors,
    pub about: AboutColors,
    pub question: QuestionColors,
    pub monitor: MonitorColors,
}

struct TextColors {
    background: Rgba,
    ink: Rgba,
    colors: [Rgba; 16],
}

impl Theme {
    pub fn gnome(scheme: ColorScheme, accent: Option<[u8; 3]>, high_contrast: bool) -> Theme {
        let teal = Rgba::opaque(TEAL[0], TEAL[1], TEAL[2]);
        let (background, ink) = view(scheme);
        let colors = match scheme {
            ColorScheme::Dark => [
                DARK_3,
                RED_2,
                GREEN_5,
                YELLOW_5,
                BLUE_3,
                PURPLE_2,
                teal,
                LIGHT_3,
                DARK_1,
                RED_1,
                GREEN_2,
                YELLOW_2,
                BLUE_1,
                PURPLE_1,
                standalone(TEAL, scheme),
                LIGHT_1,
            ],
            ColorScheme::Light => [
                DARK_4,
                RED_4,
                GREEN_5,
                YELLOW_5,
                BLUE_4,
                PURPLE_4,
                standalone(TEAL, scheme),
                LIGHT_5,
                DARK_1,
                RED_2,
                GREEN_4,
                YELLOW_4,
                BLUE_3,
                PURPLE_2,
                teal,
                LIGHT_3,
            ],
        };
        let text = TextColors {
            background,
            ink,
            colors,
        };
        Theme::build(scheme, accent, high_contrast, text)
    }

    pub fn named(name: ThemeName, accent: Option<[u8; 3]>, high_contrast: bool) -> Theme {
        match name.colors() {
            Colors::Gnome(scheme) => Theme::gnome(scheme, accent, high_contrast),
            Colors::Palette(palette) => {
                let text = TextColors {
                    background: rgb(palette.background),
                    ink: rgb(palette.foreground),
                    colors: palette.colors.map(rgb),
                };
                Theme::build(palette.scheme, accent, high_contrast, text)
            }
        }
    }

    pub fn from_palette(palette: &Palette, accent: Option<[u8; 3]>, high_contrast: bool) -> Theme {
        let text = TextColors {
            background: palette.background,
            ink: palette.foreground,
            colors: palette.colors,
        };
        Theme::build(palette.scheme(), accent, high_contrast, text)
    }

    fn build(
        scheme: ColorScheme,
        accent: Option<[u8; 3]>,
        high_contrast: bool,
        text: TextColors,
    ) -> Theme {
        let accent = accent.unwrap_or(BLUE);
        let (background, ink) = view(scheme);
        let (headerbar, backdrop) = match scheme {
            ColorScheme::Dark => (
                Rgba::opaque(0x2e, 0x2e, 0x32),
                Rgba::opaque(0x22, 0x22, 0x26),
            ),
            ColorScheme::Light => (
                Rgba::opaque(0xff, 0xff, 0xff),
                Rgba::opaque(0xfa, 0xfa, 0xfb),
            ),
        };
        let opposite = match scheme {
            ColorScheme::Dark => ColorScheme::Light,
            ColorScheme::Light => ColorScheme::Dark,
        };
        let (sidebar, sidebar_backdrop, popover) = match scheme {
            ColorScheme::Dark => (
                Rgba::opaque(0x2e, 0x2e, 0x32),
                Rgba::opaque(0x28, 0x28, 0x2c),
                Rgba::opaque(0x36, 0x36, 0x3a),
            ),
            ColorScheme::Light => (
                Rgba::opaque(0xeb, 0xeb, 0xed),
                Rgba::opaque(0xf2, 0xf2, 0xf4),
                Rgba::opaque(0xff, 0xff, 0xff),
            ),
        };
        let (dialog, card, shade, red) = match scheme {
            ColorScheme::Dark => (
                Rgba::opaque(0x36, 0x36, 0x3a),
                translucent([0xff, 0xff, 0xff], 0.08),
                0.25,
                [RED_4.r, RED_4.g, RED_4.b],
            ),
            ColorScheme::Light => (
                Rgba::opaque(0xfa, 0xfa, 0xfb),
                Rgba::opaque(0xff, 0xff, 0xff),
                0.07,
                RED_3,
            ),
        };
        let card_shade = match scheme {
            ColorScheme::Dark => translucent(SHADE, 0.36),
            ColorScheme::Light => translucent(SHADE, 0.07),
        };
        let destructive = standalone(red, scheme);
        let border = faded(ink, if high_contrast { 0.5 } else { 0.15 });
        let buttons = ButtonColors {
            rest: faded(ink, 0.1),
            hover: faded(ink, 0.15),
            active: faded(ink, 0.3),
            ring: if high_contrast {
                border
            } else {
                Rgba::default()
            },
        };
        let tab_list = TabListColors {
            background: popover,
            foreground: ink,
            icon: faded(ink, if high_contrast { 0.85 } else { 0.7 }),
            attention: standalone(accent, scheme),
            error: destructive,
            border: if high_contrast {
                border
            } else {
                translucent([0, 0, 0], 0.14)
            },
            separator: border,
            selected: translucent(accent, 0.25),
            row_hover: faded(ink, 0.1),
            row_ring: if high_contrast {
                border
            } else {
                Rgba::default()
            },
            text_selection: translucent(accent, 0.3),
        };
        Theme {
            scheme,
            palette: Palette {
                foreground: over(text.ink, text.background),
                background: text.background,
                colors: text.colors,
            },
            cursor: standalone(accent, scheme),
            reverse_cursor: standalone(accent, opposite),
            selection: translucent(accent, 0.3),
            unfocused_selection: faded(text.ink, 0.1),
            reverse_unfocused_selection: faded(text.background, 0.1),
            found: translucent(accent, 0.3),
            strip: StripColors {
                background: headerbar,
                backdrop,
                foreground: ink,
                line: border,
                buttons,
            },
            tab_bar: TabBarColors {
                background: sidebar,
                backdrop: sidebar_backdrop,
                foreground: ink,
                line: border,
                divider: border,
                hover: faded(ink, 0.07),
                attention: faded(
                    standalone(accent, scheme),
                    if high_contrast { 1.0 } else { 0.5 },
                ),
                accent: standalone(accent, scheme),
                error: destructive,
                buttons,
            },
            tab_list,
            search: SearchColors {
                field: tab_list,
                hover: faded(ink, 0.07),
                active: faded(ink, 0.16),
                checked: translucent(accent, 0.25),
                error: destructive,
            },
            copy_label: CopyLabelColors {
                background: YELLOW_5,
                foreground: translucent([0, 0, 0], 0.8),
            },
            about: AboutColors {
                background,
                foreground: over(ink, background),
                hover: faded(ink, 0.07),
                active: faded(ink, 0.16),
                ring: if high_contrast {
                    border
                } else {
                    Rgba::default()
                },
                toast: Rgba::opaque(0x50, 0x50, 0x53),
                toast_text: Rgba::opaque(0xff, 0xff, 0xff),
            },
            question: QuestionColors {
                dimming: translucent(SHADE, 2.0 * shade),
                background: dialog,
                foreground: ink,
                subtitle: faded(ink, if high_contrast { 0.9 } else { 0.55 }),
                outline: translucent([0xff, 0xff, 0xff], if high_contrast { 0.3 } else { 0.07 }),
                edge: translucent([0, 0, 0], if high_contrast { 0.8 } else { 0.05 }),
                card,
                card_ring: if high_contrast {
                    border
                } else {
                    translucent(SHADE, 0.03)
                },
                separator: if high_contrast { border } else { card_shade },
                button: buttons,
                destructive,
                destructive_button: ButtonColors {
                    rest: faded(destructive, 0.15),
                    hover: faded(destructive, 0.2),
                    active: faded(destructive, 0.35),
                    ring: buttons.ring,
                },
                focus: faded(
                    standalone(accent, scheme),
                    if high_contrast { 0.8 } else { 0.5 },
                ),
                destructive_focus: faded(destructive, if high_contrast { 0.8 } else { 0.5 }),
            },
            monitor: monitor(scheme, text.background, border),
        }
    }
}

fn monitor(scheme: ColorScheme, background: Rgba, line: Rgba) -> MonitorColors {
    let hex = |value: u32| Rgba::opaque((value >> 16) as u8, (value >> 8) as u8, value as u8);
    let (ink, shade) = view_ink(scheme);
    let [
        cpu,
        warning,
        critical,
        memory,
        received,
        sent,
        read,
        written,
        claude,
    ] = match scheme {
        ColorScheme::Dark => [
            0x0fae9c, 0xfbb315, 0xdc3c3d, 0xa855f7, 0x0ea5e9, 0xf06a12, 0x65a30d, 0xe0408f,
            0x818cf8,
        ],
        ColorScheme::Light => [
            0x0d9488, 0xc26a00, 0x991b1b, 0x7e22ce, 0x0369a1, 0xc2410c, 0x3f6212, 0xdb2777,
            0x4f46e5,
        ],
    }
    .map(hex);
    let sunken = match scheme {
        ColorScheme::Dark => over(faded(Rgba::opaque(0, 0, 0), 0.4), background),
        ColorScheme::Light => over(faded(shade, 0.06), background),
    };
    let popup = match scheme {
        ColorScheme::Dark => hex(0x23_23_27),
        ColorScheme::Light => hex(0xff_ff_ff),
    };
    MonitorColors {
        background,
        popup,
        ink,
        shade,
        line,
        sunken,
        cpu: [cpu, warning, critical],
        memory,
        received,
        sent,
        read,
        written,
        claude,
    }
}

fn view_ink(scheme: ColorScheme) -> (Rgba, Rgba) {
    let (_, ink) = view(scheme);
    (ink, Rgba { a: 255, ..ink })
}

fn view(scheme: ColorScheme) -> (Rgba, Rgba) {
    match scheme {
        ColorScheme::Dark => (
            Rgba::opaque(0x1d, 0x1d, 0x20),
            Rgba::opaque(0xff, 0xff, 0xff),
        ),
        ColorScheme::Light => (Rgba::opaque(0xff, 0xff, 0xff), translucent(SHADE, 0.8)),
    }
}

pub(crate) fn lightness(color: Rgba) -> f64 {
    oklab([color.r, color.g, color.b])[0]
}

pub(crate) fn over(top: Rgba, bottom: Rgba) -> Rgba {
    let a = u32::from(top.a);
    let mix = |top: u8, bottom: u8| {
        let mixed = (u32::from(top) * a + u32::from(bottom) * (255 - a) + 127) / 255;
        mixed as u8
    };
    Rgba::opaque(
        mix(top.r, bottom.r),
        mix(top.g, bottom.g),
        mix(top.b, bottom.b),
    )
}

fn translucent([r, g, b]: [u8; 3], alpha: f64) -> Rgba {
    Rgba {
        r,
        g,
        b,
        a: (alpha * 255.0).round() as u8,
    }
}

fn faded(color: Rgba, by: f64) -> Rgba {
    Rgba {
        a: (f64::from(color.a) * by).round() as u8,
        ..color
    }
}

fn standalone(color: [u8; 3], scheme: ColorScheme) -> Rgba {
    let [lightness, a, b] = oklab(color);
    let lightness = match scheme {
        ColorScheme::Dark => lightness.max(0.85),
        ColorScheme::Light => lightness.min(0.5),
    };
    let [r, g, b] = srgb([lightness, a, b]);
    Rgba::opaque(r, g, b)
}

fn oklab(color: [u8; 3]) -> [f64; 3] {
    linear_oklab(color.map(|channel| linear(f64::from(channel) / 255.0)))
}

fn linear_oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

fn srgb([lightness, a, b]: [f64; 3]) -> [u8; 3] {
    let l = (lightness + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (lightness - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (lightness - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ]
    .map(|channel| (encoded(channel.clamp(0.0, 1.0)) * 255.0).round() as u8)
}

fn linear(channel: f64) -> f64 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn encoded(channel: f64) -> f64 {
    if channel <= 0.0031308 {
        12.92 * channel
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use super::*;

    fn hex(color: Rgba) -> String {
        let mut out = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        if color.a != u8::MAX {
            write!(out, "/{:02x}", color.a).unwrap();
        }
        out
    }

    fn colors(theme: &Theme) -> Vec<String> {
        theme.palette.colors.iter().copied().map(hex).collect()
    }

    // Exercises the dark theme of GNOME.
    // Simulates a desktop in the dark style that sets no accent color, as a
    // portal without the key reports it.
    #[test]
    fn builds_the_dark_theme() {
        let theme = Theme::gnome(ColorScheme::Dark, None, false);
        assert_eq!(theme.scheme, ColorScheme::Dark);
        // The background and the foreground are those of libadwaita's views
        // in the dark style.
        assert_eq!(hex(theme.palette.background), "#1d1d20");
        assert_eq!(hex(theme.palette.foreground), "#ffffff");
        // The 16 colors come from GNOME's palette, cyan from the teal
        // accent and bright cyan from its standalone color.
        assert_eq!(
            colors(&theme),
            [
                "#3d3846", "#ed333b", "#26a269", "#e5a50a", "#3584e4", "#c061cb", "#2190a4",
                "#deddda", "#77767b", "#f66151", "#57e389", "#f8e45c", "#99c1f1", "#dc8add",
                "#7bdff4", "#ffffff",
            ]
        );
        // The cursor takes the standalone color of the default blue accent,
        // the selection the accent at 30%, and the selection of an unfocused
        // window the foreground at 10%.
        assert_eq!(hex(theme.cursor), "#81d0ff");
        assert_eq!(hex(theme.selection), "#3584e4/4d");
        assert_eq!(hex(theme.unfocused_selection), "#ffffff/1a");
        // Reverse video shows the background in the foreground's place, so
        // the cursor takes the standalone blue of the light style, and the
        // unfocused selection the background at 10%.
        assert_eq!(hex(theme.reverse_cursor), "#0461be");
        assert_eq!(hex(theme.reverse_unfocused_selection), "#1d1d20/1a");
        // The matches of a search take the accent at 30%. The search field
        // lights its toggles in the foreground at 7% and 16%, as the flat
        // buttons of About, and a checked one in the accent at 25%, and it
        // takes the destructive red for a text that it does not find.
        assert_eq!(hex(theme.found), "#3584e4/4d");
        let search = theme.search;
        assert_eq!(
            [search.hover, search.active, search.checked, search.error].map(hex),
            ["#ffffff/12", "#ffffff/29", "#3584e4/40", "#ff938c"]
        );
        // The strip takes the colors of libadwaita's header bar, its line
        // the border color, as the line under the tab bar, and its close
        // button the colors of the window buttons.
        assert_eq!(
            theme.strip,
            StripColors {
                background: Rgba::opaque(0x2e, 0x2e, 0x32),
                backdrop: Rgba::opaque(0x22, 0x22, 0x26),
                foreground: Rgba::opaque(0xff, 0xff, 0xff),
                line: Rgba {
                    r: 255,
                    g: 255,
                    b: 255,
                    a: 38,
                },
                buttons: theme.tab_bar.buttons,
            }
        );
        // The tab bar takes the colors of libadwaita's sidebar, its line
        // and its dividers the border color and its hover the foreground at
        // 7%.
        let bar = theme.tab_bar;
        assert_eq!(
            [bar.background, bar.backdrop, bar.foreground].map(hex),
            ["#2e2e32", "#28282c", "#ffffff"]
        );
        assert_eq!(
            [bar.line, bar.divider, bar.hover].map(hex),
            ["#ffffff/26", "#ffffff/26", "#ffffff/12"]
        );
        // The window buttons take the colors of libadwaita's buttons, the
        // foreground at 10%, 15% under the pointer and 30% while pressed,
        // and no ring.
        let buttons = bar.buttons;
        assert_eq!(
            [buttons.rest, buttons.hover, buttons.active, buttons.ring].map(hex),
            ["#ffffff/1a", "#ffffff/26", "#ffffff/4d", "#000000/00"]
        );
        // The tab list takes the colors of a popover, its search icon the
        // foreground at 70%, as libadwaita dims the icons of an entry, and
        // its selected row the accent at 25%, as libadwaita selects a row
        // in a view.
        let list = theme.tab_list;
        assert_eq!(
            [list.background, list.foreground, list.icon].map(hex),
            ["#36363a", "#ffffff", "#ffffff/b3"]
        );
        assert_eq!(
            [list.border, list.selected].map(hex),
            ["#000000/24", "#3584e4/40"]
        );
        // The values of the About window take the foreground at 7% under
        // the pointer and 16% while pressed, and no ring, as libadwaita's
        // flat buttons.
        let about = theme.about;
        assert_eq!(
            [about.hover, about.active, about.ring].map(hex),
            ["#ffffff/12", "#ffffff/29", "#000000/00"]
        );
        // The toast takes libadwaita's colors of a toast.
        assert_eq!(
            [about.toast, about.toast_text].map(hex),
            ["#505053", "#ffffff"]
        );
        // The About window takes the colors of libadwaita's views, which
        // the GNOME themes give the terminal too.
        assert_eq!(
            [about.background, about.foreground],
            [theme.palette.background, theme.palette.foreground]
        );
    }

    // Exercises the light theme of GNOME.
    // Simulates a desktop in the light style that sets no accent color.
    #[test]
    fn builds_the_light_theme() {
        let theme = Theme::gnome(ColorScheme::Light, None, false);
        assert_eq!(theme.scheme, ColorScheme::Light);
        // The foreground of libadwaita's light views is translucent, and
        // the palette takes it over the background, opaque.
        assert_eq!(hex(theme.palette.background), "#ffffff");
        assert_eq!(hex(theme.palette.foreground), "#333338");
        // The light theme takes the darker shades of the palette, cyan from
        // the standalone color of the teal accent and bright cyan from the
        // accent itself.
        assert_eq!(
            colors(&theme),
            [
                "#241f31", "#c01c28", "#26a269", "#e5a50a", "#1c71d8", "#813d9c", "#007184",
                "#9a9996", "#77767b", "#ed333b", "#2ec27e", "#f5c211", "#3584e4", "#c061cb",
                "#2190a4", "#deddda",
            ]
        );
        // The standalone blue is darker in the light style, and the
        // foreground at 10% keeps the 80% of the foreground.
        assert_eq!(hex(theme.cursor), "#0461be");
        assert_eq!(hex(theme.selection), "#3584e4/4d");
        assert_eq!(hex(theme.unfocused_selection), "#000006/14");
        // In reverse video the colors of the dark style take their place.
        assert_eq!(hex(theme.reverse_cursor), "#81d0ff");
        assert_eq!(hex(theme.reverse_unfocused_selection), "#ffffff/1a");
        // The strip's text keeps the header bar's translucent foreground,
        // and its close button the colors of the window buttons.
        assert_eq!(
            theme.strip,
            StripColors {
                background: Rgba::opaque(0xff, 0xff, 0xff),
                backdrop: Rgba::opaque(0xfa, 0xfa, 0xfb),
                foreground: Rgba {
                    r: 0,
                    g: 0,
                    b: 6,
                    a: 204,
                },
                line: Rgba {
                    r: 0,
                    g: 0,
                    b: 6,
                    a: 31,
                },
                buttons: theme.tab_bar.buttons,
            }
        );
        // The light sidebar is darker than the white view, so the active
        // tab stands out from the bar.
        let bar = theme.tab_bar;
        assert_eq!(
            [bar.background, bar.backdrop, bar.foreground].map(hex),
            ["#ebebed", "#f2f2f4", "#000006/cc"]
        );
        assert_eq!(
            [bar.line, bar.divider, bar.hover].map(hex),
            ["#000006/1f", "#000006/1f", "#000006/0e"]
        );
        let list = theme.tab_list;
        assert_eq!(
            [list.background, list.foreground, list.icon].map(hex),
            ["#ffffff", "#000006/cc", "#000006/8f"]
        );
        assert_eq!(
            [list.border, list.selected].map(hex),
            ["#000000/24", "#3584e4/40"]
        );
        // The fills of the values of the About window take the foreground
        // at 7% and 16%, which is itself 80% opaque in the light style.
        let about = theme.about;
        assert_eq!(
            [about.hover, about.active].map(hex),
            ["#000006/0e", "#000006/21"]
        );
        // The toast keeps its colors in the light style.
        assert_eq!(
            [about.toast, about.toast_text].map(hex),
            ["#505053", "#ffffff"]
        );
        assert_eq!(
            [about.background, about.foreground],
            [theme.palette.background, theme.palette.foreground]
        );
    }

    // Exercises a theme built on the palette of another project.
    // Simulates Solarized Dark and Solarized Light with Ubuntu's orange
    // accent and high contrast, and GNOME's own names.
    #[test]
    fn keeps_adwaitas_colors_around_another_palette() {
        let accent = Some([0xed, 0x5b, 0x00]);
        for (name, scheme) in [
            (ThemeName::SolarizedDark, ColorScheme::Dark),
            (ThemeName::SolarizedLight, ColorScheme::Light),
        ] {
            let theme = Theme::named(name, accent, true);
            let gnome = Theme::gnome(scheme, accent, true);
            // The theme takes the scheme of its palette.
            assert_eq!(theme.scheme, scheme);
            // The header bar, the tab bar, the tab list, the search field,
            // the About window and the close question keep Adwaita's
            // colors of that scheme.
            assert_eq!(theme.strip, gnome.strip);
            assert_eq!(theme.tab_bar, gnome.tab_bar);
            assert_eq!(theme.tab_list, gnome.tab_list);
            assert_eq!(theme.search, gnome.search);
            assert_eq!(theme.about, gnome.about);
            assert_eq!(theme.question, gnome.question);
            // The cursor, the selection and the matches of a search keep
            // following the accent.
            assert_eq!(
                [
                    theme.cursor,
                    theme.reverse_cursor,
                    theme.selection,
                    theme.found
                ],
                [
                    gnome.cursor,
                    gnome.reverse_cursor,
                    gnome.selection,
                    gnome.found
                ]
            );
        }
        // The terminal takes the palette's background, foreground and 16
        // colors.
        let dark = Theme::named(ThemeName::SolarizedDark, None, false);
        assert_eq!(hex(dark.palette.background), "#002b36");
        assert_eq!(hex(dark.palette.foreground), "#839496");
        assert_eq!(
            colors(&dark),
            [
                "#073642", "#dc322f", "#859900", "#b58900", "#268bd2", "#d33682", "#2aa198",
                "#eee8d5", "#002b36", "#cb4b16", "#586e75", "#657b83", "#839496", "#6c71c4",
                "#93a1a1", "#fdf6e3",
            ]
        );
        // The selection of an unfocused window takes the palette's
        // foreground at 10%, and in reverse video its background.
        assert_eq!(hex(dark.unfocused_selection), "#839496/1a");
        assert_eq!(hex(dark.reverse_unfocused_selection), "#002b36/1a");
        let light = Theme::named(ThemeName::SolarizedLight, None, false);
        assert_eq!(hex(light.palette.background), "#fdf6e3");
        assert_eq!(hex(light.palette.foreground), "#657b83");
        assert_eq!(colors(&light), colors(&dark));
        // GNOME's names give GNOME's themes.
        assert_eq!(
            Theme::named(ThemeName::GnomeDark, accent, true),
            Theme::gnome(ColorScheme::Dark, accent, true)
        );
        assert_eq!(
            Theme::named(ThemeName::GnomeLight, accent, true),
            Theme::gnome(ColorScheme::Light, accent, true)
        );
    }

    // Exercises the scheme of every built-in palette.
    // Simulates a palette given the wrong scheme, which would put a dark
    // terminal under Adwaita's light tab bar.
    #[test]
    fn gives_every_palette_the_scheme_of_its_background() {
        for name in [
            ThemeName::SolarizedDark,
            ThemeName::SolarizedLight,
            ThemeName::TangoDark,
            ThemeName::TangoLight,
            ThemeName::Ubuntu,
            ThemeName::Dracula,
            ThemeName::Nord,
            ThemeName::GruvboxDark,
            ThemeName::GruvboxLight,
            ThemeName::CatppuccinMocha,
            ThemeName::CatppuccinMacchiato,
            ThemeName::CatppuccinFrappe,
            ThemeName::CatppuccinLatte,
            ThemeName::TokyoNight,
            ThemeName::TokyoNightStorm,
            ThemeName::TokyoNightMoon,
            ThemeName::TokyoNightDay,
            ThemeName::OneDark,
            ThemeName::OneLight,
            ThemeName::GithubDarkDefault,
            ThemeName::GithubDarkDimmed,
            ThemeName::GithubLightDefault,
            ThemeName::RosePine,
            ThemeName::RosePineMoon,
            ThemeName::RosePineDawn,
            ThemeName::KanagawaWave,
            ThemeName::KanagawaDragon,
            ThemeName::KanagawaLotus,
            ThemeName::EverforestDark,
            ThemeName::EverforestLight,
            ThemeName::NightOwl,
            ThemeName::LightOwl,
            ThemeName::Nightfox,
            ThemeName::Carbonfox,
            ThemeName::Dayfox,
            ThemeName::FlexokiDark,
            ThemeName::FlexokiLight,
            ThemeName::IcebergDark,
            ThemeName::IcebergLight,
            ThemeName::Palenight,
            ThemeName::Snazzy,
            ThemeName::SelenizedDark,
            ThemeName::SelenizedBlack,
            ThemeName::SelenizedLight,
            ThemeName::SelenizedWhite,
            ThemeName::SolarizedOsaka,
            ThemeName::Cobalt2,
            ThemeName::Cyberdream,
            ThemeName::Moonfly,
            ThemeName::Nightfly,
            ThemeName::MelangeDark,
            ThemeName::MelangeLight,
        ] {
            let theme = Theme::named(name, None, false);
            let Rgba { r, g, b, .. } = theme.palette.background;
            // A background darker than the middle of oklab's lightness is
            // a dark palette.
            let scheme = if oklab([r, g, b])[0] < 0.5 {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            };
            assert_eq!(theme.scheme, scheme, "{name:?}");
        }
    }

    // Exercises a theme built from a palette alone.
    // Simulates the user's own themes with the colors of built-in ones,
    // dark and light, with an accent and high contrast, and ones whose
    // foreground and background are both dark or both light.
    #[test]
    fn builds_a_theme_from_a_palette() {
        let accent = Some([0xed, 0x5b, 0x00]);
        for name in [
            ThemeName::GnomeDark,
            ThemeName::GnomeLight,
            ThemeName::Nord,
            ThemeName::SolarizedDark,
            ThemeName::SolarizedLight,
        ] {
            let built_in = Theme::named(name, accent, true);
            // The name gives the palette of its theme.
            assert_eq!(name.palette(), built_in.palette);
            // The palette gives the theme back: its scheme, the colors
            // around the terminal, and the cursor and the selection.
            let theme = Theme::from_palette(&name.palette(), accent, true);
            assert_eq!(
                theme,
                Theme {
                    unfocused_selection: theme.unfocused_selection,
                    ..built_in.clone()
                },
                "{name:?}"
            );
            // The unfocused selection fades the opaque foreground of the
            // palette, where gnome-light fades a translucent one.
            assert_eq!(
                theme.unfocused_selection,
                faded(built_in.palette.foreground, 0.1)
            );
        }
        // A foreground lighter than its background makes a dark theme,
        // also where both are dark or both are light.
        let scheme = |foreground, background| {
            let palette = Palette {
                foreground,
                background,
                ..ThemeName::Nord.palette()
            };
            Theme::from_palette(&palette, None, false).scheme
        };
        let [black, gray, silver, white] = [0x00, 0x40, 0xc0, 0xff].map(|v| Rgba::opaque(v, v, v));
        assert_eq!(scheme(gray, black), ColorScheme::Dark);
        assert_eq!(scheme(black, gray), ColorScheme::Light);
        assert_eq!(scheme(white, silver), ColorScheme::Dark);
        assert_eq!(scheme(silver, white), ColorScheme::Light);
    }

    // Exercises the GNOME theme that suits a background or a foreground.
    // Simulates a theme of the user's own that names only one of them: a
    // dark one, a light one, and grays on both sides of the middle of
    // oklab's lightness.
    #[test]
    fn picks_the_gnome_theme_that_suits_a_color() {
        // A dark background takes the dark theme, and a light one the
        // light theme.
        let on = |r, g, b| ThemeName::gnome_on(Rgba::opaque(r, g, b));
        assert_eq!(on(0x0d, 0x19, 0x26), ThemeName::GnomeDark);
        assert_eq!(on(0xfd, 0xf6, 0xe3), ThemeName::GnomeLight);
        assert_eq!(on(0x60, 0x60, 0x60), ThemeName::GnomeDark);
        assert_eq!(on(0x68, 0x68, 0x68), ThemeName::GnomeLight);
        // A dark foreground takes the light theme, and a light one the
        // dark theme.
        let under = |r, g, b| ThemeName::gnome_under(Rgba::opaque(r, g, b));
        assert_eq!(under(0x00, 0x00, 0x00), ThemeName::GnomeLight);
        assert_eq!(under(0xff, 0xff, 0xff), ThemeName::GnomeDark);
        assert_eq!(under(0x60, 0x60, 0x60), ThemeName::GnomeLight);
        assert_eq!(under(0x68, 0x68, 0x68), ThemeName::GnomeDark);
    }

    // Exercises the cursor's standalone color for accents of the desktop.
    // Simulates Ubuntu's orange accent, yellow, whose lighter color leaves
    // the sRGB gamut, and accents already light or dark enough.
    #[test]
    fn takes_the_standalone_color_of_the_accent() {
        let cursor = |scheme, accent| hex(Theme::gnome(scheme, Some(accent), false).cursor);
        // The dark style raises the lightness to at least 0.85 and the
        // light style lowers it to at most 0.5.
        assert_eq!(cursor(ColorScheme::Dark, [0xed, 0x5b, 0x00]), "#ff9c5b");
        assert_eq!(cursor(ColorScheme::Light, [0xed, 0x5b, 0x00]), "#b62200");
        // A channel outside the gamut is clamped, as libadwaita does.
        assert_eq!(cursor(ColorScheme::Dark, [0xc8, 0x88, 0x00]), "#ffc057");
        // An accent already light enough for the dark style, or dark
        // enough for the light one, stays as it is.
        assert_eq!(cursor(ColorScheme::Dark, [0xf9, 0xf0, 0x6b]), "#f9f06b");
        assert_eq!(cursor(ColorScheme::Light, [0x61, 0x35, 0x83]), "#613583");
        // The selection takes the accent as the desktop gives it.
        let theme = Theme::gnome(ColorScheme::Dark, Some([0xed, 0x5b, 0x00]), false);
        assert_eq!(hex(theme.selection), "#ed5b00/4d");
    }

    // Exercises high contrast.
    // Simulates the desktop's high contrast setting in both styles.
    #[test]
    fn raises_the_lines_and_borders_in_high_contrast() {
        for scheme in [ColorScheme::Dark, ColorScheme::Light] {
            let normal = Theme::gnome(scheme, None, false);
            let high = Theme::gnome(scheme, None, true);
            // The line takes the foreground at half its opacity, as
            // libadwaita's borders with high contrast.
            let ink = normal.strip.foreground;
            assert_eq!(high.strip.line, faded(ink, 0.5));
            // So do the line under the tab bar, its dividers, the border
            // of the tab list and the line of the system monitor panel.
            assert_eq!(high.tab_bar.line, faded(ink, 0.5));
            assert_eq!(high.tab_bar.divider, faded(ink, 0.5));
            assert_eq!(high.tab_list.border, faded(ink, 0.5));
            assert_eq!(high.monitor.line, faded(ink, 0.5));
            // The line that parts the tabs that need the user from the rest
            // takes it too, as libadwaita's separators with high contrast.
            assert_eq!(normal.tab_list.separator, faded(ink, 0.15));
            assert_eq!(high.tab_list.separator, faded(ink, 0.5));
            // The window buttons, the close button of the About window, the
            // selected row of the menu of a tab and the fills of the values
            // of the About window gain a ring in the border color, as
            // libadwaita's window buttons, rows of a popover menu and flat
            // buttons with high contrast.
            assert_eq!(high.tab_bar.buttons.ring, faded(ink, 0.5));
            assert_eq!(high.strip.buttons.ring, faded(ink, 0.5));
            assert_eq!(high.tab_list.row_ring, faded(ink, 0.5));
            assert_eq!(high.about.ring, faded(ink, 0.5));
            // The search icon of the tab list takes the foreground at 85%,
            // as libadwaita raises the icons of an entry.
            assert_eq!(high.tab_list.icon, faded(ink, 0.85));
            // The search field draws in the colors of the tab list, as a
            // popover of the same kind.
            assert_eq!(high.search.field, high.tab_list);
            // The close question rings its buttons and its card in the
            // border color, and draws the separators of its rows in it, as
            // libadwaita's buttons and boxed lists. Its outline, its edge,
            // the dimmed subtitles and the focus rings grow stronger, as
            // libadwaita's dialogs, dimmed labels and focus rings.
            let question = high.question;
            assert_eq!(question.button.ring, faded(ink, 0.5));
            assert_eq!(question.destructive_button.ring, faded(ink, 0.5));
            assert_eq!(question.card_ring, faded(ink, 0.5));
            assert_eq!(question.separator, faded(ink, 0.5));
            assert_eq!(hex(question.outline), "#ffffff/4d");
            assert_eq!(hex(question.edge), "#000000/cc");
            assert_eq!(question.subtitle, faded(ink, 0.9));
            assert_eq!(question.focus.a, 204);
            assert_eq!(question.destructive_focus.a, 204);
            // The line under a tab that wants the user takes the accent
            // whole, as libadwaita's needs-attention indicator.
            assert_eq!(high.tab_bar.attention.a, 255);
            assert_eq!(normal.tab_bar.attention.a, 128);
            // Everything else keeps its colors.
            let lined = |theme: Theme| Theme {
                strip: StripColors {
                    line: Rgba::default(),
                    buttons: ButtonColors {
                        ring: Rgba::default(),
                        ..theme.strip.buttons
                    },
                    ..theme.strip
                },
                tab_bar: TabBarColors {
                    line: Rgba::default(),
                    divider: Rgba::default(),
                    attention: Rgba::default(),
                    buttons: ButtonColors {
                        ring: Rgba::default(),
                        ..theme.tab_bar.buttons
                    },
                    ..theme.tab_bar
                },
                tab_list: TabListColors {
                    icon: Rgba::default(),
                    border: Rgba::default(),
                    separator: Rgba::default(),
                    row_ring: Rgba::default(),
                    ..theme.tab_list
                },
                search: SearchColors {
                    field: TabListColors {
                        icon: Rgba::default(),
                        border: Rgba::default(),
                        separator: Rgba::default(),
                        row_ring: Rgba::default(),
                        ..theme.search.field
                    },
                    ..theme.search
                },
                about: AboutColors {
                    ring: Rgba::default(),
                    ..theme.about
                },
                question: QuestionColors {
                    subtitle: Rgba::default(),
                    outline: Rgba::default(),
                    edge: Rgba::default(),
                    card_ring: Rgba::default(),
                    separator: Rgba::default(),
                    button: ButtonColors {
                        ring: Rgba::default(),
                        ..theme.question.button
                    },
                    destructive_button: ButtonColors {
                        ring: Rgba::default(),
                        ..theme.question.destructive_button
                    },
                    focus: Rgba::default(),
                    destructive_focus: Rgba::default(),
                    ..theme.question
                },
                monitor: MonitorColors {
                    line: Rgba::default(),
                    ..theme.monitor
                },
                ..theme
            };
            assert_eq!(lined(high), lined(normal));
        }
        assert_eq!(
            hex(Theme::gnome(ColorScheme::Dark, None, true).strip.line),
            "#ffffff/80"
        );
        assert_eq!(
            hex(Theme::gnome(ColorScheme::Light, None, true).strip.line),
            "#000006/66"
        );
    }

    // Exercises the sunken surface of the cards of the system monitor.
    // Simulates both color schemes without high contrast.
    #[test]
    fn sinks_the_cards_of_the_system_monitor() {
        // The dark scheme darkens the background by 40% black.
        let dark = Theme::gnome(ColorScheme::Dark, None, false).monitor;
        assert_eq!(hex(dark.sunken), "#111113");
        // The light scheme darkens it by 6% of its ink.
        let light = Theme::gnome(ColorScheme::Light, None, false).monitor;
        assert_eq!(hex(light.sunken), "#f0f0f0");
    }

    // Exercises the colors of the close question.
    // Simulates both styles without high contrast and with the default
    // accent.
    #[test]
    fn takes_the_colors_of_an_alert_dialog() {
        let dark = Theme::gnome(ColorScheme::Dark, None, false).question;
        let light = Theme::gnome(ColorScheme::Light, None, false).question;
        // The dialog takes libadwaita's dialog colors, over a dimming of
        // the shade color at twice its opacity.
        assert_eq!(hex(dark.background), "#36363a");
        assert_eq!(hex(light.background), "#fafafb");
        assert_eq!(hex(dark.foreground), "#ffffff");
        assert_eq!(hex(light.foreground), "#000006/cc");
        assert_eq!(hex(dark.dimming), "#000006/80");
        assert_eq!(hex(light.dimming), "#000006/24");
        // Its card takes the colors of a card, its separators the shade of
        // a card.
        assert_eq!(hex(dark.card), "#ffffff/14");
        assert_eq!(hex(light.card), "#ffffff");
        assert_eq!(hex(dark.separator), "#000006/5c");
        assert_eq!(hex(light.separator), "#000006/12");
        // The destructive button takes the standalone color of red 4 in
        // the dark style and of red 3 in the light one, and its fills are
        // that color at 15%, 20% and 35%.
        assert_eq!(hex(dark.destructive), "#ff938c");
        assert_eq!(hex(light.destructive), "#c30000");
        assert_eq!(hex(dark.destructive_button.rest), "#ff938c/26");
        assert_eq!(hex(dark.destructive_button.hover), "#ff938c/33");
        assert_eq!(hex(dark.destructive_button.active), "#ff938c/59");
        // The focus ring takes the accent at half its opacity.
        assert_eq!(hex(dark.focus), "#81d0ff/80");
    }

    // Exercises the mix of a translucent color over an opaque one.
    // Simulates the selection over the dark background and over a cell
    // that a program colored red.
    #[test]
    fn mixes_a_translucent_color_over_another() {
        let theme = Theme::gnome(ColorScheme::Dark, None, false);
        let background = theme.palette.background;
        // The accent at 30% over the dark background.
        assert_eq!(hex(over(theme.selection, background)), "#243c5b");
        // The same over red.
        assert_eq!(hex(over(theme.selection, RED_2)), "#b54b6e");
        // An opaque color covers, and a clear one leaves the other.
        assert_eq!(over(RED_2, background), RED_2);
        assert_eq!(over(Rgba::default(), background), background);
    }

    // Exercises the colors of the system monitor against color blindness
    // and the light surface.
    // Simulates protanopia, deuteranopia and tritanopia with the matrices
    // of Machado, Oliveira and Fernandes (2009) at full severity, in both
    // color schemes.
    #[test]
    fn keeps_the_colors_of_the_system_monitor_apart() {
        const BLINDNESS: [[[f64; 3]; 3]; 3] = [
            [
                [0.152286, 1.052583, -0.204868],
                [0.114503, 0.786281, 0.099216],
                [-0.003882, -0.048116, 1.051998],
            ],
            [
                [0.367322, 0.860646, -0.227968],
                [0.280085, 0.672501, 0.047413],
                [-0.011820, 0.042940, 0.968881],
            ],
            [
                [1.255528, -0.076749, -0.178779],
                [-0.078411, 0.930809, 0.147602],
                [0.004733, 0.691367, 0.303900],
            ],
        ];
        let rgb = |color: Rgba| [color.r, color.g, color.b].map(|c| linear(f64::from(c) / 255.0));
        let seen = |color: Rgba, matrix: &[[f64; 3]; 3]| {
            let channels = rgb(color);
            linear_oklab(matrix.map(|row| {
                let mixed: f64 = row.iter().zip(channels).map(|(m, c)| m * c).sum();
                mixed.clamp(0.0, 1.0)
            }))
        };
        let luminance = |color: Rgba| {
            let [r, g, b] = rgb(color);
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        for scheme in [ColorScheme::Dark, ColorScheme::Light] {
            let colors = Theme::gnome(scheme, None, false).monitor;
            let [cpu, warning, critical] = colors.cpu;
            let cards = [
                vec![cpu, warning, critical],
                vec![colors.memory, warning, critical],
                vec![colors.received, colors.sent],
                vec![colors.read, colors.written],
                vec![colors.claude, warning, critical],
            ];
            // Every two colors of a card stay 12 apart in OKLab (x100)
            // under each kind of color blindness.
            for card in &cards {
                for (index, &one) in card.iter().enumerate() {
                    for &other in &card[index + 1..] {
                        for matrix in &BLINDNESS {
                            let [a, b] = [seen(one, matrix), seen(other, matrix)];
                            let distance = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>();
                            assert!(distance.sqrt() * 100.0 >= 12.0, "{one:?} {other:?}");
                        }
                    }
                }
            }
            // In the light scheme every color keeps a contrast of 3:1
            // against the panel and its sunken cards.
            if scheme == ColorScheme::Light {
                for surface in [colors.background, colors.sunken] {
                    for color in cards.iter().flatten() {
                        let ratio = (luminance(surface) + 0.05) / (luminance(*color) + 0.05);
                        assert!(ratio >= 3.0, "{color:?} on {surface:?}");
                    }
                }
            }
        }
    }
}
