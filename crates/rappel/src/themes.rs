use std::path::Path;

use rappel_config::{Config, Group};
use rappel_ui::{Palette, Rgba, Theme, ThemeName};

use crate::{errors::CommandError, settings::THEMES};

pub const THEME: &str =
    "a built-in theme, which `rappel config themes` lists, or one of the group themes";
const BASE: &str = "a built-in theme, which `rappel config themes` lists";
const COLOR: &str = "a color such as \"#1d1d20\"";
const COLORS: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "bright-black",
    "bright-red",
    "bright-green",
    "bright-yellow",
    "bright-blue",
    "bright-magenta",
    "bright-cyan",
    "bright-white",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    BuiltIn(ThemeName),
    Own(Palette),
}

impl ThemeChoice {
    fn palette(&self) -> Palette {
        match self {
            ThemeChoice::BuiltIn(name) => name.palette(),
            ThemeChoice::Own(palette) => *palette,
        }
    }

    pub fn theme(&self, accent: Option<[u8; 3]>, high_contrast: bool) -> Theme {
        match self {
            ThemeChoice::BuiltIn(name) => Theme::named(*name, accent, high_contrast),
            ThemeChoice::Own(palette) => Theme::from_palette(palette, accent, high_contrast),
        }
    }
}

pub struct OwnThemes<'a>(Vec<(&'a str, Palette)>);

impl<'a> OwnThemes<'a> {
    pub fn read(appearance: &Group<'a>) -> OwnThemes<'a> {
        let groups = appearance.group("themes").named_groups("theme");
        let themes = groups
            .into_iter()
            .map(|(name, theme)| (name, palette(&theme)));
        OwnThemes(themes.collect())
    }

    pub fn find(&self, name: &str) -> Option<ThemeChoice> {
        let own = self.0.iter().find(|(own, _)| *own == name);
        own.map(|(_, palette)| ThemeChoice::Own(*palette))
            .or_else(|| built_in(name).map(ThemeChoice::BuiltIn))
    }

    fn names(&self) -> Vec<&str> {
        let own = self.0.iter().map(|(name, _)| *name);
        let built_in = THEMES.iter().map(|(name, _)| *name);
        let mut names: Vec<&str> = own.chain(built_in).collect();
        names.sort_unstable();
        names.dedup();
        names
    }
}

pub fn text<'a>(path: Option<&Path>, name: &'a str) -> Result<String, CommandError<'a>> {
    let config = path.map(load).transpose()?.unwrap_or_default();
    let themes = OwnThemes::read(&config.root().group("appearance"));
    let theme = themes.find(name).ok_or(CommandError::NoTheme { name })?;
    Ok(written(name, &theme.palette()))
}

pub fn list(path: Option<&Path>) -> Result<String, CommandError<'static>> {
    let config = path.map(load).transpose()?.unwrap_or_default();
    let themes = OwnThemes::read(&config.root().group("appearance"));
    Ok(themes.names().join("\n") + "\n")
}

fn load<'a>(path: &Path) -> Result<Config, CommandError<'a>> {
    let read = Config::read(path).map_err(|error| CommandError::ConfigUnreadable {
        path: path.to_owned(),
        error,
    });
    let config = read?.unwrap_or_default();
    let problem = match config.parsed() {
        true => None,
        false => config.problems().into_iter().next(),
    };
    match problem {
        Some(problem) => Err(CommandError::ConfigBroken {
            path: path.to_owned(),
            problem,
        }),
        None => Ok(config),
    }
}

fn written(name: &str, palette: &Palette) -> String {
    let main = [
        ("background", palette.background),
        ("foreground", palette.foreground),
    ];
    let colors = COLORS.into_iter().zip(palette.colors);
    let lines: String = main
        .into_iter()
        .chain(colors)
        .map(|(key, Rgba { r, g, b, .. })| format!("    {key} \"#{r:02x}{g:02x}{b:02x}\"\n"))
        .collect();
    format!("theme \"{name}\" {{\n{lines}}}\n")
}

fn built_in(name: &str) -> Option<ThemeName> {
    let theme = THEMES.iter().find(|(theme, _)| *theme == name);
    theme.map(|(_, theme)| *theme)
}

fn palette(theme: &Group<'_>) -> Palette {
    let read = |key| {
        theme
            .setting(key)
            .and_then(|value| value.parsed(COLOR, color))
    };
    let (background, foreground) = (read("background"), read("foreground"));
    let base = theme
        .setting("based-on")
        .and_then(|value| value.parsed(BASE, built_in))
        .or_else(|| background.map(ThemeName::gnome_on))
        .or_else(|| foreground.map(ThemeName::gnome_under))
        .unwrap_or(ThemeName::GnomeDark)
        .palette();
    let mut colors = base.colors;
    for (key, color) in COLORS.iter().zip(&mut colors) {
        *color = read(key).unwrap_or(*color);
    }
    Palette {
        foreground: foreground.unwrap_or(base.foreground),
        background: background.unwrap_or(base.background),
        colors,
    }
}

fn color(text: &str) -> Option<Rgba> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some(Rgba::opaque(r, g, b))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rappel_config::Config;
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::settings::{DEFAULTS, Settings, Themes};

    fn read(text: &str) -> (Themes, Vec<String>) {
        let config = Config::parse(text.as_bytes());
        let settings = Settings::read(&config.root());
        let problems = config.problems().iter().map(ToString::to_string).collect();
        (settings.themes, problems)
    }

    fn own(theme: &str) -> (Palette, Vec<String>) {
        let text = format!("appearance {{\n    themes {{\n{theme}\n    }}\n    theme \"own\"\n}}");
        let (themes, problems) = read(&text);
        let ThemeChoice::Own(palette) = themes.dark else {
            panic!("{theme}: {themes:?}");
        };
        assert_eq!(themes.light, themes.dark, "{theme}");
        (palette, problems)
    }

    fn rgb(hex: u32) -> Rgba {
        let [_, r, g, b] = hex.to_be_bytes();
        Rgba::opaque(r, g, b)
    }

    // Exercises a theme of the user's own with every color.
    // Simulates a user who writes all 18 of them, a few as properties on
    // the line of the theme and in capital letters.
    #[test]
    fn reads_every_color_of_a_theme() {
        // Give each color a value of its own.
        let (palette, problems) = own(
            "theme \"own\" background=\"#0D1926\" foreground=\"#b4e1fd\" {
                black \"#000001\"; red \"#000002\"; green \"#000003\"; yellow \"#000004\"
                blue \"#000005\"; magenta \"#000006\"; cyan \"#000007\"; white \"#000008\"
                bright-black \"#000009\"; bright-red \"#00000a\"
                bright-green \"#00000b\"; bright-yellow \"#00000C\"
                bright-blue \"#00000d\"; bright-magenta \"#00000e\"
                bright-cyan \"#00000f\"; bright-white \"#000010\"
            }",
        );
        // Each one lands in its place, in the order of the ANSI colors.
        assert_eq!(palette.background, rgb(0x0d1926));
        assert_eq!(palette.foreground, rgb(0xb4e1fd));
        assert_eq!(palette.colors, std::array::from_fn(|i| rgb(i as u32 + 1)));
        assert_eq!(problems, Vec::<String>::new());
    }

    // Exercises the colors that a theme leaves out.
    // Simulates a user who changes one color of a built-in theme, and ones
    // who name a theme without a base: with a dark or a light background,
    // with a dark or a light foreground, with a red alone, and empty.
    #[test]
    fn fills_in_the_colors_that_a_theme_leaves_out() {
        // The colors come from the theme that based-on names.
        let (palette, problems) =
            own("theme \"own\" { based-on \"nord\"; bright-black \"#7b88a1\" }");
        let mut nord = ThemeName::Nord.palette();
        nord.colors[8] = rgb(0x7b88a1);
        assert_eq!(palette, nord);
        assert_eq!(problems, Vec::<String>::new());
        // Without based-on they come from the GNOME theme that suits the
        // background, or else the foreground, and from the dark one
        // without either.
        for (theme, base) in [
            ("{ background \"#0d1926\" }", ThemeName::GnomeDark),
            ("{ background \"#fdf6e3\" }", ThemeName::GnomeLight),
            ("{ foreground \"#000000\" }", ThemeName::GnomeLight),
            ("{ foreground \"#ffffff\" }", ThemeName::GnomeDark),
            ("{ red \"#ff5c72\" }", ThemeName::GnomeDark),
            ("", ThemeName::GnomeDark),
        ] {
            let (palette, problems) = own(&format!("theme \"own\" {theme}"));
            let base = base.palette();
            assert_eq!(palette.colors[2..], base.colors[2..], "{theme}");
            assert_eq!(palette.scheme(), base.scheme(), "{theme}");
            assert_eq!(problems, Vec::<String>::new(), "{theme}");
        }
    }

    // Exercises the names under which theme finds a theme.
    // Simulates a user with a dark and a light theme of their own, one of
    // them with a space in its name, one for each style of the desktop, who
    // also mixes one with a built-in theme.
    #[test]
    fn picks_themes_by_the_names_that_the_user_gives() {
        let themes = "themes {
            theme \"deep-sea\" { background \"#0d1926\"; foreground \"#b4e1fd\" }
            theme \"sand\" { background \"#fdf6e3\"; foreground \"#4a4238\" }
        }";
        let read = |theme| read(&format!("appearance {{\n{themes}\n{theme}\n}}"));
        let background = |choice: ThemeChoice| choice.theme(None, false).palette.background;
        let scheme = |choice: ThemeChoice| choice.theme(None, false).scheme;
        // Each style takes its own theme, which is dark or light by its
        // colors.
        let (picked, problems) = read("theme light=\"sand\" dark=\"deep-sea\"");
        assert_eq!(background(picked.light), rgb(0xfdf6e3));
        assert_eq!(background(picked.dark), rgb(0x0d1926));
        assert_eq!(scheme(picked.light), ColorScheme::Light);
        assert_eq!(scheme(picked.dark), ColorScheme::Dark);
        assert_eq!(problems, Vec::<String>::new());
        // A built-in theme goes beside one of the user's own.
        let (picked, problems) = read("theme light=\"sand\" dark=\"nord\"");
        assert_eq!(background(picked.light), rgb(0xfdf6e3));
        assert_eq!(picked.dark, ThemeChoice::BuiltIn(ThemeName::Nord));
        assert_eq!(problems, Vec::<String>::new());
        // Themes that theme does not name change nothing.
        let (picked, problems) = read("");
        assert_eq!(picked, Themes::default());
        assert_eq!(problems, Vec::<String>::new());
    }

    // Exercises a theme of the user's own under the name of a built-in one.
    // Simulates a user who changes the background of nord and keeps its
    // name, and one who changes gnome-dark, the default, and sets no theme.
    #[test]
    fn takes_the_place_of_a_built_in_theme() {
        // The user's nord is picked, over the colors of the built-in one.
        let (picked, problems) = read(
            "appearance {\n    themes { theme \"nord\" based-on=\"nord\" background=\"#000000\" }\n    theme \"nord\"\n}",
        );
        let black = Palette {
            background: rgb(0),
            ..ThemeName::Nord.palette()
        };
        assert_eq!(picked.dark, ThemeChoice::Own(black));
        assert_eq!(problems, Vec::<String>::new());
        // The default theme of the dark style is the user's gnome-dark,
        // as it would be if theme named it, and the light one stays.
        let (picked, problems) =
            read("appearance {\n    themes { theme \"gnome-dark\" background=\"#000000\" }\n}");
        let black = Palette {
            background: rgb(0),
            ..ThemeName::GnomeDark.palette()
        };
        assert_eq!(picked.dark, ThemeChoice::Own(black));
        assert_eq!(picked.light, ThemeChoice::BuiltIn(ThemeName::GnomeLight));
        assert_eq!(problems, Vec::<String>::new());
    }

    // Exercises a change of the file while rappel runs, which recolors the
    // terminal when the themes differ.
    // Simulates a user who edits one color of the theme in use, and one of
    // a theme that is not in use.
    #[test]
    fn tells_a_changed_color_of_the_theme_in_use() {
        let read = |used: &str, unused: &str| {
            let text = format!(
                "appearance {{
                    themes {{
                        theme \"used\" red=\"{used}\"
                        theme \"unused\" red=\"{unused}\"
                    }}
                    theme \"used\"
                }}"
            );
            read(&text).0
        };
        // The color of the theme in use makes the themes differ, and that
        // of the other theme does not.
        let before = read("#ff0000", "#ff0000");
        assert_ne!(read("#fe0000", "#ff0000"), before);
        assert_eq!(read("#ff0000", "#fe0000"), before);
    }

    // Exercises what is wrong in a theme.
    // Simulates values that are no color, a color name that rappel lacks, a
    // base that is not built in, one theme given twice, one without a name,
    // and one with its name in the place of theme.
    #[test]
    fn reports_what_is_wrong_in_a_theme() {
        // A value that is no color is reported at its place, and the color
        // comes from the base.
        let wrong = [
            "\"red\"",
            "\"ff5c72\"",
            "\"#f57\"",
            "\"#ff5c7\"",
            "\"#ff5c72ff\"",
            "\"#+f5c72\"",
            "\"#ff5c7\u{e9}\"",
            "\"\"",
            "16",
            "#true",
        ];
        for value in wrong {
            let (palette, problems) = own(&format!(
                "theme \"own\" based-on=\"nord\" {{\nred {value}\n}}"
            ));
            assert_eq!(palette, ThemeName::Nord.palette(), "{value}");
            assert_eq!(
                problems,
                ["4:5: red takes a color such as \"#1d1d20\""],
                "{value}"
            );
        }
        // A name that no color has.
        let (palette, problems) = own("theme \"own\" {\nbright-orange \"#ff8800\"\n}");
        assert_eq!(palette, ThemeName::GnomeDark.palette());
        assert_eq!(problems, ["4:1: bright-orange is not a setting of theme"]);
        // A base that is not built in leaves the GNOME theme that suits the
        // background, also when it is a theme of the user's own.
        let (palette, problems) = own(
            "theme \"own\" {\nbackground \"#ffffff\"\nbased-on \"other\"\n}\ntheme \"other\" red=\"#ff0000\"",
        );
        assert_eq!(palette.colors, ThemeName::GnomeLight.palette().colors);
        assert_eq!(
            problems,
            ["5:10: based-on takes a built-in theme, which `rappel config themes` lists"]
        );
        // Of two themes of one name the later one is kept, and takes no
        // color from the earlier one.
        let (palette, problems) =
            own("theme \"own\" red=\"#000001\" green=\"#000002\"\ntheme \"own\" red=\"#000003\"");
        let dark = ThemeName::GnomeDark.palette();
        assert_eq!(palette.colors[1..3], [rgb(3), dark.colors[2]]);
        assert_eq!(
            problems,
            ["3:1: theme \"own\" is set again at 4:1, so this theme is ignored"]
        );
        // A theme without a name, and one whose name stands where theme
        // should, are reported and leave the others alone.
        let (_, problems) = own(
            "theme { red \"#000001\" }\nmy-nord { red \"#000002\" }\ntheme \"own\" red=\"#000003\"",
        );
        assert_eq!(
            problems,
            [
                "3:1: theme takes one name of ASCII letters, digits, - and _, as in theme \"name\"",
                "4:1: my-nord is not a setting of themes"
            ]
        );
    }

    // Exercises the text that `rappel config theme` prints for a built-in
    // theme.
    // Simulates a user who puts the text of each one into the group themes
    // of config.kdl, under its own name and under another one.
    #[test]
    fn prints_every_built_in_theme_as_the_file_takes_it() {
        for (name, theme) in THEMES {
            // Print the theme, and give a copy of the text another name.
            let printed = text(None, name).unwrap();
            let renamed = printed.replace(&format!("\"{name}\""), "\"deep-sea\"");
            assert_ne!(renamed, printed, "{name}");
            // Both read back as the same colors, without a problem.
            for (new, own) in [(*name, printed), ("deep-sea", renamed)] {
                let (picked, problems) = read(&format!(
                    "appearance {{\n    themes {{\n{own}    }}\n    theme \"{new}\"\n}}"
                ));
                assert_eq!(picked.dark, ThemeChoice::Own(theme.palette()), "{name}");
                assert_eq!(problems, Vec::<String>::new(), "{name}");
            }
        }
    }

    // Exercises the copy of the built-in themes that the site draws its
    // sample with, and their names in its documentation.
    // Simulates a change of the themes that leaves the site as it was.
    #[test]
    fn the_site_shows_every_built_in_theme() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site");
        // The site holds the colors of each theme in the order in which
        // `rappel config theme` prints them, and the themes in the order of
        // `rappel config themes`.
        let mut expected = String::from("export const themes = {\n");
        for name in list(None).unwrap().lines() {
            let printed = text(None, name).unwrap();
            let colors: Vec<&str> = printed
                .split('"')
                .filter_map(|part| part.strip_prefix('#'))
                .collect();
            expected.push_str(&format!("    \"{name}\": \"{}\",\n", colors.join(" ")));
        }
        expected.push_str("};\n");
        let themes = fs::read_to_string(site.join("themes.js")).unwrap();
        assert_eq!(themes, expected);
        // Its heading gives their number.
        let page = fs::read_to_string(site.join("index.html")).unwrap();
        assert!(page.contains(&format!("<h2>{} themes", THEMES.len())));
        // The documentation lists the same names.
        let page = fs::read_to_string(site.join("docs/themes/index.html")).unwrap();
        let (_, gallery) = page.split_once("<ul class=\"gallery\">").unwrap();
        let (gallery, _) = gallery.split_once("</ul>").unwrap();
        let listed: Vec<&str> = gallery
            .split("<li>")
            .skip(1)
            .map(|item| item.split_once("</li>").unwrap().0)
            .collect();
        let names = list(None).unwrap();
        assert_eq!(listed, names.lines().collect::<Vec<_>>());
    }

    // Exercises the shortcuts that the site lists.
    // Simulates a change of a default shortcut that leaves the site as it
    // was.
    #[test]
    fn the_site_shows_the_default_shortcuts() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site");
        let page = fs::read_to_string(site.join("index.html")).unwrap();
        let mut shown = 0;
        // Each button that names an action holds its keys after it.
        for button in page.split("data-action=\"").skip(1) {
            let (action, rest) = button.split_once('"').unwrap();
            let (rest, _) = rest.split_once("</button>").unwrap();
            let keys: Vec<&str> = rest
                .split("<kbd>")
                .skip(1)
                .map(|key| key.split_once("</kbd>").unwrap().0)
                .collect();
            let bind = format!("bind \"{}\" {{ {action} }}", keys.join("+"));
            assert!(DEFAULTS.contains(&bind), "{bind}");
            shown += 1;
        }
        assert!(shown > 0);
    }

    // Exercises the example that `rappel config defaults` prints.
    // Simulates a user who takes its slashdash off and picks the theme.
    #[test]
    fn prints_an_example_that_works() {
        // The example reads as nord with its own bright black.
        let printed = DEFAULTS
            .replace("/-themes", "themes")
            .replace("dark=\"gnome-dark\"", "dark=\"my-nord\"");
        let (picked, problems) = read(&printed);
        let mut nord = ThemeName::Nord.palette();
        nord.colors[8] = rgb(0x7b88a1);
        assert_eq!(picked.dark, ThemeChoice::Own(nord));
        assert_eq!(problems, Vec::<String>::new());
        // The comment above it names every color.
        let comment = crate::settings::comment_above("/-themes ");
        for name in ["background", "foreground"].iter().chain(&COLORS[..8]) {
            assert!(comment.contains(name), "{name}");
        }
    }
}
