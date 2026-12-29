use std::{
    ops::RangeInclusive,
    path::{Path, PathBuf},
};

use rappel_config::{Config, Group};
use rappel_linux::{ColorScheme, Desktop, Placement};
use rappel_text::FontDescription;
use rappel_ui::{Theme, ThemeName};
use rappel_vt::ProgramState;
use tracing_subscriber::filter::{Directive, LevelFilter};

use crate::{
    Error,
    bindings::KeyMap,
    errors::kind::*,
    sysmon::MonitorSettings,
    themes::{OwnThemes, THEME, ThemeChoice},
};

const OPACITY: f64 = 1.0;
const BLUR: bool = false;
const HIDE_ON_FOCUS_LOSS: bool = false;
const CONFIRM_CLOSE: bool = true;
const NOTIFY_ON_BELL: bool = true;
const NOTIFY_ON_STATUS_BLOCKED: bool = true;
const NOTIFY_ON_STATUS_DONE: bool = true;
const NOTIFY_ON_STATUS_ERROR: bool = true;
const NOTIFY_ON_COMMAND_DONE: Option<f64> = None;
const COMMAND_SECONDS: RangeInclusive<f64> = 1.0..=86400.0;
const MARK_CLAUDE_TABS: bool = true;
const RESTORE_TABS: bool = true;
const RESUME_CLAUDE_SESSIONS_ON_START: bool = false;
const RESUME_PROGRAMS_ON_START: bool = false;
const SHELL_INTEGRATION: bool = true;
const DAMAGE_REGIONS: bool = true;
const INPUT_METHODS: &[(&str, InputMethod)] = &[("auto", InputMethod::Auto)];
pub const FONT_SIZES: RangeInclusive<f64> = 1.0..=200.0;
pub const LOG_LEVEL: &str = "warn";
const LOG_FILTERS: &str = "a level or a filter, such as \"info\" or \"warn,rappel_render=debug\"";
const TERMS: &str = "\"auto\" or the name of a terminfo entry, such as \"xterm-256color\"";
const PROMPTS: &str = "text without control characters, such as \"continue\"";
pub const THEMES: &[(&str, ThemeName)] = &[
    ("gnome-light", ThemeName::GnomeLight),
    ("gnome-dark", ThemeName::GnomeDark),
    ("solarized-dark", ThemeName::SolarizedDark),
    ("solarized-light", ThemeName::SolarizedLight),
    ("tango-dark", ThemeName::TangoDark),
    ("tango-light", ThemeName::TangoLight),
    ("ubuntu", ThemeName::Ubuntu),
    ("dracula", ThemeName::Dracula),
    ("nord", ThemeName::Nord),
    ("gruvbox-dark", ThemeName::GruvboxDark),
    ("gruvbox-light", ThemeName::GruvboxLight),
    ("catppuccin-mocha", ThemeName::CatppuccinMocha),
    ("catppuccin-macchiato", ThemeName::CatppuccinMacchiato),
    ("catppuccin-frappe", ThemeName::CatppuccinFrappe),
    ("catppuccin-latte", ThemeName::CatppuccinLatte),
    ("tokyo-night", ThemeName::TokyoNight),
    ("tokyo-night-storm", ThemeName::TokyoNightStorm),
    ("tokyo-night-moon", ThemeName::TokyoNightMoon),
    ("tokyo-night-day", ThemeName::TokyoNightDay),
    ("one-dark", ThemeName::OneDark),
    ("one-light", ThemeName::OneLight),
    ("github-dark-default", ThemeName::GithubDarkDefault),
    ("github-dark-dimmed", ThemeName::GithubDarkDimmed),
    ("github-light-default", ThemeName::GithubLightDefault),
    ("rose-pine", ThemeName::RosePine),
    ("rose-pine-moon", ThemeName::RosePineMoon),
    ("rose-pine-dawn", ThemeName::RosePineDawn),
    ("kanagawa-wave", ThemeName::KanagawaWave),
    ("kanagawa-dragon", ThemeName::KanagawaDragon),
    ("kanagawa-lotus", ThemeName::KanagawaLotus),
    ("everforest-dark", ThemeName::EverforestDark),
    ("everforest-light", ThemeName::EverforestLight),
    ("night-owl", ThemeName::NightOwl),
    ("light-owl", ThemeName::LightOwl),
    ("nightfox", ThemeName::Nightfox),
    ("carbonfox", ThemeName::Carbonfox),
    ("dayfox", ThemeName::Dayfox),
    ("flexoki-dark", ThemeName::FlexokiDark),
    ("flexoki-light", ThemeName::FlexokiLight),
    ("iceberg-dark", ThemeName::IcebergDark),
    ("iceberg-light", ThemeName::IcebergLight),
    ("palenight", ThemeName::Palenight),
    ("snazzy", ThemeName::Snazzy),
    ("selenized-dark", ThemeName::SelenizedDark),
    ("selenized-black", ThemeName::SelenizedBlack),
    ("selenized-light", ThemeName::SelenizedLight),
    ("selenized-white", ThemeName::SelenizedWhite),
    ("solarized-osaka", ThemeName::SolarizedOsaka),
    ("cobalt2", ThemeName::Cobalt2),
    ("cyberdream", ThemeName::Cyberdream),
    ("moonfly", ThemeName::Moonfly),
    ("nightfly", ThemeName::Nightfly),
    ("melange-dark", ThemeName::MelangeDark),
    ("melange-light", ThemeName::MelangeLight),
];
const SCHEMES: &[(&str, Scheme)] = &[
    ("system", Scheme::System),
    ("light", Scheme::Light),
    ("dark", Scheme::Dark),
];

pub const DEFAULTS: &str = concat!(
    "// Every setting of rappel ",
    env!("CARGO_PKG_VERSION"),
    r##" with its default. The config file is
// $XDG_CONFIG_HOME/rappel/config.kdl, ~/.config/rappel/config.kdl by
// default. It needs only the settings that it changes, and rappel reads
// it again on save.

// The look: the place of the band, its background, colors and font.
appearance {
    // Where the band shows.
    placement {
        // The edge of the screen that the band comes from: "top" drops
        // down from it, "bottom" rises from it.
        edge "top"

        // The monitor of the band: "auto" lets the desktop choose, on
        // GNOME the one under the pointer, or the name of an output, such
        // as "DP-1".
        monitor "auto"

        // The width and the height, in percent of the work area, from 1%
        // to 100%.
        width "80%"
        height "80%"

        // Where the band stands along its edge: "left", "center" or
        // "right".
        align "center"

        // The distance from the edge, in logical pixels, from 0 to 65535.
        gap 0
    }

    // The opacity of the background, from 0 to 1.
    opacity 1.0

    // #true blurs what shows through the background, where the desktop
    // offers blur.
    blur #false

    // "system" follows the style of the desktop, and "light" and "dark"
    // keep rappel light or dark.
    color-scheme "system"

    // The palette of the terminal in light and in dark, or one for both,
    // as in theme "nord". Run `rappel config themes` to list the names.
    theme light="gnome-light" dark="gnome-dark"

    // Themes of your own, which theme takes by their names. A name takes
    // ASCII letters, digits, - and _. A theme with the name of a built-in
    // one takes its place. The colors are background, foreground, black,
    // red, green, yellow, blue, magenta, cyan, white, and these eight with
    // bright- before them. A color left out comes from the built-in theme
    // that based-on names, or without it from gnome-light or gnome-dark,
    // whichever suits the background, or the foreground when the theme
    // gives no background. Remove the /- to set them. Run
    // `rappel config theme nord` to print a whole theme in this form.
    /-themes {
        theme "my-nord" {
            based-on "nord"
            bright-black "#7b88a1"
        }
    }

    // The font of the terminal and its size in points, from 1 to 200.
    // Without it rappel takes the monospace font of the desktop. Remove
    // the /- to set it.
    /-font {
        family "Ubuntu Sans Mono"
        size 13
    }
}

// #true hides the band when another window takes the focus.
hide-on-focus-loss #false

// #true asks before closing a pane or a tab in which a program runs, and
// before a quit or a restart ends such a program.
confirm-close #true

// #true posts a desktop notification when a tab rings the bell while
// rappel is hidden.
notify-on-bell #true

// #true posts a desktop notification when a program, such as Claude
// Code, changes its status while its tab does not show or rappel does
// not have the focus: blocked when it waits for you, done when it is
// done, and error when it fails.
notify-on-status-blocked #true
notify-on-status-done #true
notify-on-status-error #true

// The seconds, from 1 to 86400, that a command runs before its end posts
// a desktop notification while its tab does not show or rappel does not
// have the focus, or #false for none. Only a shell that marks its
// commands tells rappel when they start and end: fish and Nushell do, and
// bash and zsh do with shell-integration #true.
notify-on-command-done #false

// #true shows a sparkle on each tab that runs Claude Code.
mark-claude-tabs #true

// #true brings the tabs back when rappel starts again, with their names,
// splits and working directories.
restore-tabs #true

// #true resumes the Claude Code session of each restored pane that ran
// one. It needs restore-tabs #true.
resume-claude-sessions-on-start #false

// A first prompt for each Claude Code session that rappel resumes,
// without control characters. Remove the /- to set it.
/-resume-claude-sessions-prompt "continue"

// #true lets the programs in the foreground of the tabs, such as Copilot
// CLI, tell rappel how to resume them, and resumes them in the restored
// panes without asking. A program in a sandbox can tell it too, and its
// command then runs outside the sandbox. It needs restore-tabs #true.
resume-programs-on-start #false

// Text from input methods, such as IBus: "auto" takes it when the desktop
// has an input method set, #true always and #false never.
input-method "auto"

// The TERM of the shells of new tabs: "auto" gives xterm-rappel when its
// terminfo entry is installed for the system and xterm-256color
// otherwise, or the name of a terminfo entry, such as "xterm-256color".
term "auto"

// #true loads rappel's shell integration into the bash and zsh of new
// tabs, after your own startup files. It tells rappel where each command
// starts and ends, and gives ssh a TERM that other hosts know. fish and
// Nushell mark their commands on their own.
shell-integration #true

// #true tells GNOME Shell which parts of the band changed in each frame,
// so that it redraws only those, and #false makes it redraw the whole
// band.
damage-regions #true

// What rappel logs: "off", "error", "warn", "info", "debug" or "trace",
// or a filter, such as "warn,rappel_render=debug".
log-level "warn"

// The panel of live graphs of the system, which Ctrl+Shift+M shows and
// hides once it is enabled.
system-monitor {
    // #true turns the panel on. With #false it does not show, Ctrl+Shift+M
    // does nothing, and rappel runs no thread that samples for it.
    enabled #false

    // #true shows the panel at start, and #false leaves that to
    // Ctrl+Shift+M. It needs enabled #true.
    show #true

    // The cards and their order, from "cpu", "memory", "network", "disk",
    // "top", the programs that use the most CPU, memory or disk,
    // "claude-usage", the usage limits of Claude Code, and
    // "claude-sessions", its sessions and their subagents. The last two
    // need `rappel claude install`.
    cards "cpu" "memory" "network" "disk" "top"

    // #true adds the load of each core under the CPU graph.
    per-core #false

    // The seconds between samples, from 0.25 to 60.
    interval 1.0

    // How many samples the glow and fill graphs span, from 10 to 600. A
    // led graph shows a sample per column, as many as fit.
    history 60

    // #true keeps sampling while the panel or rappel is hidden, so that
    // the graphs show no gap.
    sample-while-hidden #false

    // #true halves the height of the panel, with one line per card.
    compact #false

    // The look of the cards: "glow" draws lines that glow over a fading
    // fill, "led" cells like a hardware meter, and "fill" graphs that fill
    // the card, with the value large over them.
    theme "glow"

    // The percent of CPU, of a core, of used memory, of the load per CPU
    // or of a usage limit of Claude Code above which it turns amber and
    // red, from 1 to 100, critical above warning.
    warning 70
    critical 90

    // Where the panel shows: "top" or "bottom" of the terminal, or "left"
    // or "right" of it, with the cards in a column. "auto" takes the edge
    // that the band comes from, and the top of a window.
    side "auto"
}

// The key bindings. bind gives a key an action, unbind takes a default
// binding away, and unbind "all" takes all of them. A key is the name of
// an xkb keysym, such as F12 or Page_Up, after any of the modifiers Ctrl,
// Shift, Alt and Super, as in "Ctrl+Shift+T". Every action has a binding
// below. switch-tab takes a tab from 1 to 99.
keys {
    bind "Ctrl+Shift+C" { copy }
    bind "Ctrl+Shift+L" { copy-last-output }
    bind "Ctrl+Shift+V" { paste }
    bind "Shift+Insert" { paste-selection }
    bind "Ctrl+Shift+T" { new-tab }
    bind "Ctrl+Shift+W" { close-tab }
    bind "Ctrl+Page_Up" { previous-tab }
    bind "Ctrl+Page_Down" { next-tab }
    bind "Ctrl+Shift+Page_Up" { move-tab-left }
    bind "Ctrl+Shift+Page_Down" { move-tab-right }
    bind "Alt+1" { switch-tab 1 }
    bind "Alt+2" { switch-tab 2 }
    bind "Alt+3" { switch-tab 3 }
    bind "Alt+4" { switch-tab 4 }
    bind "Alt+5" { switch-tab 5 }
    bind "Alt+6" { switch-tab 6 }
    bind "Alt+7" { switch-tab 7 }
    bind "Alt+8" { switch-tab 8 }
    bind "Alt+9" { switch-tab 9 }
    bind "Ctrl+Shift+O" { tab-list }
    bind "Ctrl+Shift+R" { rename-tab }
    bind "Ctrl+Shift+E" { split-right }
    bind "Ctrl+Shift+D" { split-down }
    bind "Ctrl+Shift+X" { close-pane }
    bind "Ctrl+Super+Left" { focus-pane-left }
    bind "Ctrl+Super+Right" { focus-pane-right }
    bind "Ctrl+Super+Up" { focus-pane-up }
    bind "Ctrl+Super+Down" { focus-pane-down }
    bind "Shift+Page_Up" { scroll-page-up }
    bind "Shift+Page_Down" { scroll-page-down }
    bind "Ctrl+Shift+Up" { scroll-line-up }
    bind "Ctrl+Shift+Down" { scroll-line-down }
    bind "Shift+Home" { scroll-to-top }
    bind "Shift+End" { scroll-to-bottom }
    bind "Ctrl+Shift+Left" { scroll-to-previous-prompt }
    bind "Ctrl+Shift+Right" { scroll-to-next-prompt }
    bind "Ctrl+Shift+F" { search }
    bind "Ctrl+Shift+P" { pick }
    bind "Ctrl+Shift+S" { copy-mode }
    bind "Ctrl+Shift+A" { next-tab-that-needs-you }
    bind "Ctrl+Shift+M" { toggle-system-monitor }
}
"##
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scheme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Themes {
    pub scheme: Scheme,
    pub light: ThemeChoice,
    pub dark: ThemeChoice,
}

impl Default for Themes {
    fn default() -> Self {
        Themes {
            scheme: Scheme::System,
            light: ThemeChoice::BuiltIn(ThemeName::GnomeLight),
            dark: ThemeChoice::BuiltIn(ThemeName::GnomeDark),
        }
    }
}

impl Themes {
    fn read(parent: &Group<'_>) -> Themes {
        let own = OwnThemes::read(parent);
        let name = |value: rappel_config::Value<'_>| value.parsed(THEME, |name| own.find(name));
        let mut defaults = Themes::default();
        for (name, theme) in [
            ("gnome-light", &mut defaults.light),
            ("gnome-dark", &mut defaults.dark),
        ] {
            *theme = own.find(name).unwrap_or(*theme);
        }
        let scheme = parent
            .setting("color-scheme")
            .and_then(|value| value.choice(SCHEMES))
            .unwrap_or(defaults.scheme);
        if parent.holds_value("theme") {
            return parent.setting("theme").and_then(name).map_or(
                Themes { scheme, ..defaults },
                |name| Themes {
                    scheme,
                    light: name,
                    dark: name,
                },
            );
        }
        let group = parent.group("theme");
        Themes {
            scheme,
            light: group
                .setting("light")
                .and_then(name)
                .unwrap_or(defaults.light),
            dark: group
                .setting("dark")
                .and_then(name)
                .unwrap_or(defaults.dark),
        }
    }

    pub fn pick(&self, desktop: &Desktop) -> Theme {
        let theme = match (self.scheme, desktop.color_scheme) {
            (Scheme::Dark, _) | (Scheme::System, ColorScheme::Dark) => self.dark,
            (Scheme::Light, _)
            | (Scheme::System, ColorScheme::Light | ColorScheme::NoPreference) => self.light,
        };
        theme.theme(desktop.accent, desktop.high_contrast)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FontSetting {
    pub name: Option<FontDescription>,
    pub size: Option<f64>,
}

impl FontSetting {
    fn read(parent: &Group<'_>) -> FontSetting {
        let group = parent.group("font");
        FontSetting {
            name: group
                .setting("family")
                .and_then(|value| value.string())
                .filter(|name| !name.trim().is_empty())
                .map(FontDescription::parse),
            size: group
                .setting("size")
                .and_then(|value| value.number(FONT_SIZES)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMethod {
    #[default]
    Auto,
    On,
    Off,
}

impl InputMethod {
    pub fn takes_text(self, desktop: &Desktop) -> bool {
        match self {
            InputMethod::Auto => desktop.input_methods,
            InputMethod::On => true,
            InputMethod::Off => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub opacity: f64,
    pub blur: bool,
    pub placement: Placement,
    pub hide_on_focus_loss: bool,
    pub confirm_close: bool,
    pub notify_on_bell: bool,
    pub notify_on_status_blocked: bool,
    pub notify_on_status_done: bool,
    pub notify_on_status_error: bool,
    pub notify_on_command_done: Option<f64>,
    pub mark_claude_tabs: bool,
    pub restore_tabs: bool,
    pub resume_claude_sessions_on_start: bool,
    pub resume_claude_sessions_prompt: Option<String>,
    pub resume_programs_on_start: bool,
    pub input_method: InputMethod,
    pub term: Option<String>,
    pub shell_integration: bool,
    pub damage_regions: bool,
    pub themes: Themes,
    pub font: FontSetting,
    pub log_level: String,
    pub system_monitor: MonitorSettings,
    pub keys: KeyMap,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            opacity: OPACITY,
            blur: BLUR,
            placement: Placement::default(),
            hide_on_focus_loss: HIDE_ON_FOCUS_LOSS,
            confirm_close: CONFIRM_CLOSE,
            notify_on_bell: NOTIFY_ON_BELL,
            notify_on_status_blocked: NOTIFY_ON_STATUS_BLOCKED,
            notify_on_status_done: NOTIFY_ON_STATUS_DONE,
            notify_on_status_error: NOTIFY_ON_STATUS_ERROR,
            notify_on_command_done: NOTIFY_ON_COMMAND_DONE,
            mark_claude_tabs: MARK_CLAUDE_TABS,
            restore_tabs: RESTORE_TABS,
            resume_claude_sessions_on_start: RESUME_CLAUDE_SESSIONS_ON_START,
            resume_claude_sessions_prompt: None,
            resume_programs_on_start: RESUME_PROGRAMS_ON_START,
            input_method: InputMethod::default(),
            term: None,
            shell_integration: SHELL_INTEGRATION,
            damage_regions: DAMAGE_REGIONS,
            themes: Themes::default(),
            font: FontSetting::default(),
            log_level: LOG_LEVEL.to_owned(),
            system_monitor: MonitorSettings::default(),
            keys: KeyMap::default(),
        }
    }
}

impl Settings {
    pub fn notifies_on(&self, state: ProgramState) -> bool {
        match state {
            ProgramState::Blocked => self.notify_on_status_blocked,
            ProgramState::Done => self.notify_on_status_done,
            ProgramState::Error => self.notify_on_status_error,
            ProgramState::Idle | ProgramState::Working => false,
        }
    }

    pub fn load(
        named: Option<&Path>,
        follow_log_level: impl FnOnce(&str),
    ) -> Result<Settings, Error> {
        let Some(path) = path(named) else {
            tracing::warn!(
                "neither XDG_CONFIG_HOME nor HOME is an absolute path, so rappel reads no config file"
            );
            return Ok(Settings::default());
        };
        let loaded = match named {
            Some(_) => Config::load(&path)?,
            None => Config::load(&path).ok().flatten(),
        };
        let Some(config) = loaded else {
            if named.is_some() {
                tracing::info!(path = %path.display(), "the file that --config names does not exist");
                return NO_SUCH_FILE.into();
            }
            tracing::info!(path = %path.display(), "rappel reads its settings from this file, if it exists");
            return Ok(Settings::default());
        };
        let settings = Settings::read(&config.root());
        follow_log_level(&settings.log_level);
        if named.is_some() {
            tracing::info!(path = %path.display(), "rappel reads its settings from the file that --config names");
        } else {
            tracing::info!(path = %path.display(), "rappel reads its settings from this file, if it exists");
        }
        for problem in config.problems() {
            tracing::warn!("{}:{problem}", path.display());
        }
        Ok(settings)
    }

    pub fn reload(named: Option<&Path>, follow_log_level: impl FnOnce(&str)) -> Option<Settings> {
        let path = path(named)?;
        let Ok(config) = Config::load(&path) else {
            tracing::warn!(path = %path.display(), "the config file cannot be read, so rappel keeps its settings");
            return None;
        };
        let Some(config) = config else {
            follow_log_level(LOG_LEVEL);
            tracing::info!(path = %path.display(), "the config file is gone, so rappel takes the defaults");
            return Some(Settings::default());
        };
        if !config.parsed() {
            for problem in config.problems() {
                tracing::warn!("{}:{problem}", path.display());
            }
            tracing::warn!(path = %path.display(), "the config file does not parse, so rappel keeps its settings");
            return None;
        }
        let settings = Settings::read(&config.root());
        follow_log_level(&settings.log_level);
        tracing::info!(path = %path.display(), "rappel reads its settings again from this file");
        for problem in config.problems() {
            tracing::warn!("{}:{problem}", path.display());
        }
        Some(settings)
    }

    pub fn read(root: &Group<'_>) -> Settings {
        let appearance = root.group("appearance");
        Settings {
            opacity: appearance
                .setting("opacity")
                .and_then(|value| value.number(0.0..=1.0))
                .unwrap_or(OPACITY),
            blur: appearance
                .setting("blur")
                .and_then(|value| value.boolean())
                .unwrap_or(BLUR),
            placement: Placement::read(&appearance),
            hide_on_focus_loss: root
                .setting("hide-on-focus-loss")
                .and_then(|value| value.boolean())
                .unwrap_or(HIDE_ON_FOCUS_LOSS),
            confirm_close: root
                .setting("confirm-close")
                .and_then(|value| value.boolean())
                .unwrap_or(CONFIRM_CLOSE),
            notify_on_bell: root
                .setting("notify-on-bell")
                .and_then(|value| value.boolean())
                .unwrap_or(NOTIFY_ON_BELL),
            notify_on_status_blocked: root
                .setting("notify-on-status-blocked")
                .and_then(|value| value.boolean())
                .unwrap_or(NOTIFY_ON_STATUS_BLOCKED),
            notify_on_status_done: root
                .setting("notify-on-status-done")
                .and_then(|value| value.boolean())
                .unwrap_or(NOTIFY_ON_STATUS_DONE),
            notify_on_status_error: root
                .setting("notify-on-status-error")
                .and_then(|value| value.boolean())
                .unwrap_or(NOTIFY_ON_STATUS_ERROR),
            notify_on_command_done: root
                .setting("notify-on-command-done")
                .and_then(|value| value.number_or_false(COMMAND_SECONDS))
                .unwrap_or(NOTIFY_ON_COMMAND_DONE),
            mark_claude_tabs: root
                .setting("mark-claude-tabs")
                .and_then(|value| value.boolean())
                .unwrap_or(MARK_CLAUDE_TABS),
            restore_tabs: root
                .setting("restore-tabs")
                .and_then(|value| value.boolean())
                .unwrap_or(RESTORE_TABS),
            resume_claude_sessions_on_start: root
                .setting("resume-claude-sessions-on-start")
                .and_then(|value| value.boolean())
                .unwrap_or(RESUME_CLAUDE_SESSIONS_ON_START),
            resume_claude_sessions_prompt: root
                .setting("resume-claude-sessions-prompt")
                .and_then(|value| value.parsed(PROMPTS, prompt))
                .unwrap_or_default(),
            resume_programs_on_start: root
                .setting("resume-programs-on-start")
                .and_then(|value| value.boolean())
                .unwrap_or(RESUME_PROGRAMS_ON_START),
            input_method: root
                .setting("input-method")
                .and_then(|value| {
                    value.choice_or_boolean(INPUT_METHODS, |on| match on {
                        true => InputMethod::On,
                        false => InputMethod::Off,
                    })
                })
                .unwrap_or_default(),
            term: root
                .setting("term")
                .and_then(|value| value.parsed(TERMS, term))
                .unwrap_or_default(),
            shell_integration: root
                .setting("shell-integration")
                .and_then(|value| value.boolean())
                .unwrap_or(SHELL_INTEGRATION),
            damage_regions: root
                .setting("damage-regions")
                .and_then(|value| value.boolean())
                .unwrap_or(DAMAGE_REGIONS),
            themes: Themes::read(&appearance),
            font: FontSetting::read(&appearance),
            log_level: root
                .setting("log-level")
                .and_then(|value| value.parsed(LOG_FILTERS, log_level))
                .unwrap_or_else(|| LOG_LEVEL.to_owned()),
            system_monitor: MonitorSettings::read(root),
            keys: KeyMap::read(root),
        }
    }

    pub fn term(&self) -> &str {
        match &self.term {
            Some(term) => term,
            None => rappel_pty::auto_term(),
        }
    }
}

fn term(text: &str) -> Option<Option<String>> {
    match text {
        "auto" => Some(None),
        _ if !text.is_empty()
            && text
                .bytes()
                .all(|byte| byte.is_ascii_graphic() && byte != b'/') =>
        {
            Some(Some(text.to_owned()))
        }
        _ => None,
    }
}

fn prompt(text: &str) -> Option<Option<String>> {
    match text {
        "" => Some(None),
        _ if !text.chars().any(char::is_control) => Some(Some(text.to_owned())),
        _ => None,
    }
}

pub fn path(named: Option<&Path>) -> Option<PathBuf> {
    named.map(Path::to_owned).or_else(rappel_config::path)
}

fn log_level(text: &str) -> Option<String> {
    let directives = text.split(',').all(|directive| {
        let level = directive.rsplit('=').next().unwrap_or_default().trim();
        !level.is_empty()
            && level.parse::<LevelFilter>().is_ok()
            && directive.parse::<Directive>().is_ok()
    });
    directives.then(|| text.to_owned())
}

#[cfg(test)]
pub(crate) fn comment_above(setting: &str) -> String {
    let lines: Vec<&str> = DEFAULTS.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.trim_start().starts_with(setting))
        .unwrap_or_else(|| panic!("{setting}"));
    let mut comment: Vec<&str> = lines[..at]
        .iter()
        .rev()
        .map_while(|line| line.trim_start().strip_prefix("// "))
        .collect();
    comment.reverse();
    comment.join(" ")
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use rappel_linux::{Align, Anchor};
    use rappel_text::{FontSize, Weight};

    use super::*;
    use crate::{errors::category, themes::ThemeChoice::BuiltIn};

    fn read(text: &str) -> (Settings, Vec<String>) {
        let config = Config::parse(text.as_bytes());
        let settings = Settings::read(&config.root());
        let problems = config.problems().iter().map(ToString::to_string).collect();
        (settings, problems)
    }

    fn problem(text: &str) -> String {
        let (_, problems) = read(text);
        let [problem] = problems.as_slice() else {
            panic!("{text}: {problems:?}");
        };
        problem.clone()
    }

    // Exercises the settings of a file without any.
    // Simulates a user who never wrote a config file.
    #[test]
    fn keeps_the_defaults_without_settings() {
        // An empty file leaves every default, without a problem.
        assert_eq!(read(""), (Settings::default(), vec![]));
    }

    // Exercises the file that --config names.
    // Simulates a user who names a file of their own, a missing file, and a
    // directory, which exists but cannot be read.
    #[test]
    fn loads_the_named_file() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        // The named file gives the settings.
        let settings = Settings::load(Some(&fixtures.join("narrow.kdl")), |_| {}).unwrap();
        assert_eq!(settings.placement.width, 0.5);
        assert_eq!(settings.placement.align, Align::Right);
        // Its log level is followed once the file is read.
        let mut followed = None;
        let follow = |level: &str| followed = Some(level.to_owned());
        Settings::load(Some(&fixtures.join("info.kdl")), follow).unwrap();
        assert_eq!(followed.as_deref(), Some("info"));
        // A missing file is an error of the command line.
        let error = Settings::load(Some(&fixtures.join("missing.kdl")), |_| {}).unwrap_err();
        assert_eq!(error.kind(), NO_SUCH_FILE);
        // A file that cannot be read is an error of rappel-config.
        let error = Settings::load(Some(&fixtures), |_| {}).unwrap_err();
        assert_eq!(error.category(), category::CONFIG);
    }

    // Exercises the reading of a file that changed.
    // Simulates a user who edits config.kdl while rappel runs: a change that
    // parses, a save halfway through an edit, which does not parse, and the
    // removal of the file.
    #[test]
    fn reads_the_file_again_unless_it_does_not_parse() {
        let dir = std::env::temp_dir().join(format!("rappel-reload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.kdl");
        let mut followed = Vec::new();
        // A file that parses gives its settings, and its log level is
        // followed.
        std::fs::write(&path, "appearance opacity=0.8\nlog-level \"info\"\n").unwrap();
        let settings = Settings::reload(Some(&path), |level| followed.push(level.to_owned()));
        assert_eq!(settings.map(|settings| settings.opacity), Some(0.8));
        // A file that does not parse gives none, and the level stays.
        std::fs::write(&path, "appearance opacity=\n").unwrap();
        let settings = Settings::reload(Some(&path), |level| followed.push(level.to_owned()));
        assert_eq!(settings, None);
        // A removed file gives the defaults, with their level.
        std::fs::remove_file(&path).unwrap();
        let settings = Settings::reload(Some(&path), |level| followed.push(level.to_owned()));
        assert_eq!(settings, Some(Settings::default()));
        assert_eq!(followed, ["info", LOG_LEVEL]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the text that `rappel config defaults` prints.
    // Simulates a user who copies it into config.kdl: it reads back as the
    // defaults that rappel takes, without a problem.
    #[test]
    fn prints_the_defaults_that_rappel_takes() {
        // The text reads as the defaults, without a problem.
        assert_eq!(read(DEFAULTS), (Settings::default(), vec![]));
    }

    // Exercises the comments of the text that `rappel config defaults`
    // prints.
    // Simulates a user who reads there which values a setting takes: the
    // comment above each setting with choices names every value that
    // rappel lists when the setting is written wrong, and the one above
    // theme the command that lists the themes.
    #[test]
    fn names_every_choice_above_its_setting() {
        // The start of the line of each setting with choices, and a file
        // that gives it a value that rappel lacks.
        let settings = [
            ("edge ", "appearance {\n    placement edge=\"x\"\n}"),
            ("align ", "appearance {\n    placement align=\"x\"\n}"),
            ("color-scheme ", "appearance color-scheme=\"x\""),
            ("input-method ", "input-method \"x\""),
            ("cards ", "system-monitor {\n    cards \"x\"\n}"),
            ("theme \"glow\"", "system-monitor theme=\"x\""),
            ("side ", "system-monitor side=\"x\""),
        ];
        for (setting, wrong) in settings {
            // The values that the problem of the wrong value lists.
            let problem = problem(wrong);
            let (_, listed) = problem.split_once(" takes ").unwrap();
            // The comment above the setting names each one, as it is
            // written in the file.
            let comment = comment_above(setting);
            for value in listed.split(", ").flat_map(|part| part.split(" or ")) {
                let written = match value.starts_with('#') {
                    true => value.to_owned(),
                    false => format!("\"{value}\""),
                };
                assert!(comment.contains(&written), "{setting}{written}");
            }
        }
        // The problem of a wrong theme and the comment above theme list no
        // names, and both name the command that does.
        let command = "`rappel config themes`";
        assert!(problem("appearance theme=\"x\"").contains(command));
        assert!(comment_above("theme light=").contains(command));
    }

    // Exercises the comments of the text that `rappel config defaults`
    // prints.
    // Simulates a user who reads there the range of a setting: the comment
    // above each setting with a range states the range that rappel names
    // when a value is out of it.
    #[test]
    fn states_every_range_above_its_setting() {
        // The start of the line whose comment states the range, and a file
        // that gives the setting a value out of it.
        let settings = [
            ("width ", "appearance {\n    placement width=\"0%\"\n}"),
            ("width ", "appearance {\n    placement height=\"0%\"\n}"),
            ("gap ", "appearance {\n    placement gap=-1\n}"),
            ("opacity ", "appearance opacity=2"),
            ("/-font ", "appearance {\n    font size=0\n}"),
            ("interval ", "system-monitor interval=0"),
            ("history ", "system-monitor history=0"),
            ("warning ", "system-monitor warning=0"),
            ("warning ", "system-monitor critical=0"),
            ("notify-on-command-done ", "notify-on-command-done 0"),
        ];
        for (setting, wrong) in settings {
            // The range that the problem names, such as "from 1 to 200".
            let problem = problem(wrong);
            let (_, range) = problem.split_once(" from ").unwrap();
            let range: Vec<&str> = range.split_whitespace().take(3).collect();
            let range = format!("from {}", range.join(" ").trim_end_matches(','));
            // The comment above the setting states it.
            assert!(comment_above(setting).contains(&range), "{setting}{range}");
        }
    }

    // Exercises the comments of the text that `rappel config defaults`
    // prints.
    // Simulates a user who looks up a setting there: each setting and
    // group has a comment right above it, with a blank line above the
    // comment unless it opens its group. The settings that share the
    // comment of the setting before them, the settings of the font, those
    // of the example of a theme and the bindings, which the comment of their
    // group covers, follow the line before them.
    #[test]
    fn puts_every_setting_under_a_comment_after_a_blank_line() {
        // The lines that the comment of a line before them covers.
        let covered = [
            "height ",
            "notify-on-status-done ",
            "notify-on-status-error ",
            "critical ",
            "family ",
            "size ",
            "theme \"my-nord\"",
            "based-on ",
            "bright-black ",
            "bind ",
        ];
        let lines: Vec<&str> = DEFAULTS.lines().map(str::trim_start).collect();
        for (at, &line) in lines.iter().enumerate() {
            let bare = line.is_empty() || line.starts_with("//") || line == "}";
            if bare || covered.iter().any(|start| line.starts_with(start)) {
                continue;
            }
            // Any other line opens a setting or a group, under a comment.
            let comment = lines[..at]
                .iter()
                .rev()
                .take_while(|line| line.starts_with("//"))
                .count();
            assert!(comment > 0, "{line}");
            // A blank line stands above the comment, unless the comment
            // opens its group.
            let above = (at - comment).checked_sub(1).map(|above| lines[above]);
            let apart = above.is_some_and(|above| above.is_empty() || above.ends_with('{'));
            assert!(apart, "{line}");
        }
    }

    // Exercises every setting that rappel reads.
    // Simulates a translucent band that rises from the bottom.
    #[test]
    fn reads_the_opacity_and_the_placement() {
        // Read an opacity and two settings of the placement.
        let (settings, problems) =
            read("appearance opacity=0.8 {\n    placement edge=\"bottom\" align=\"left\"\n}");
        // Each one is taken, without a problem.
        assert_eq!(settings.opacity, 0.8);
        assert_eq!(settings.placement.edge, Anchor::Bottom);
        assert_eq!(settings.placement.align, Align::Left);
        assert_eq!(problems, Vec::<String>::new());
    }

    // Exercises the setting that blurs what shows through the band.
    // Simulates a user who turns it on, and one who writes a value that is
    // not a boolean.
    #[test]
    fn reads_blur() {
        // #true turns it on, without a problem.
        let (settings, problems) = read("appearance blur=#true");
        assert!(settings.blur);
        assert_eq!(problems, Vec::<String>::new());
        // A number keeps it off, and is reported at its place.
        let (settings, problems) = read("appearance blur=1");
        assert!(!settings.blur);
        assert_eq!(problems, ["1:12: blur takes #true or #false"]);
    }

    // Exercises the setting that hides the band when it loses the focus.
    // Simulates a user who turns it on, and one who writes a value that is
    // not a boolean.
    #[test]
    fn reads_hide_on_focus_loss() {
        // #true turns it on, without a problem.
        let (settings, problems) = read("hide-on-focus-loss #true");
        assert!(settings.hide_on_focus_loss);
        assert_eq!(problems, Vec::<String>::new());
        // A string keeps it off, and is reported at its place.
        let (settings, problems) = read("hide-on-focus-loss \"yes\"");
        assert!(!settings.hide_on_focus_loss);
        assert_eq!(problems, ["1:20: hide-on-focus-loss takes #true or #false"]);
    }

    // Exercises the setting that asks before busy tabs close.
    // Simulates a user who turns it off, and one who writes a value that is
    // not a boolean.
    #[test]
    fn reads_confirm_close() {
        // #false turns it off, without a problem.
        let (settings, problems) = read("confirm-close #false");
        assert!(!settings.confirm_close);
        assert_eq!(problems, Vec::<String>::new());
        // A number keeps it on, and is reported at its place.
        let (settings, problems) = read("confirm-close 0");
        assert!(settings.confirm_close);
        assert_eq!(problems, ["1:15: confirm-close takes #true or #false"]);
    }

    // Exercises the setting that posts a notification when a tab rings the
    // bell while rappel is hidden.
    // Simulates a user who turns it off, and one who writes a value that is
    // not a boolean.
    #[test]
    fn reads_notify_on_bell() {
        // #false turns it off, without a problem.
        let (settings, problems) = read("notify-on-bell #false");
        assert!(!settings.notify_on_bell);
        assert_eq!(problems, Vec::<String>::new());
        // A string keeps it on, and is reported at its place.
        let (settings, problems) = read("notify-on-bell \"off\"");
        assert!(settings.notify_on_bell);
        assert_eq!(problems, ["1:16: notify-on-bell takes #true or #false"]);
    }

    // Exercises the setting that posts a notification when a long command
    // ends: none by default, any number of seconds in its range, or none.
    // Simulates a user who leaves the default, one who waits a minute, one
    // who writes #false, and one who writes a number out of the range.
    #[test]
    fn reads_notify_on_command_done() {
        // The default is none.
        let (settings, problems) = read("");
        assert_eq!(settings.notify_on_command_done, None);
        assert_eq!(problems, Vec::<String>::new());
        // A number of seconds and #false are taken without a problem.
        let (settings, problems) = read("notify-on-command-done 60");
        assert_eq!(settings.notify_on_command_done, Some(60.0));
        assert_eq!(problems, Vec::<String>::new());
        let (settings, problems) = read("notify-on-command-done #false");
        assert_eq!(settings.notify_on_command_done, None);
        assert_eq!(problems, Vec::<String>::new());
        // A number out of the range keeps the default, and is reported.
        let (settings, problems) = read("notify-on-command-done 0.5");
        assert_eq!(settings.notify_on_command_done, None);
        let problem = "1:24: notify-on-command-done takes a number from 1 to 86400, or #false";
        assert_eq!(problems, [problem]);
    }

    // Exercises the settings that post a notification when the status of a
    // program turns blocked, done or error: each is on by default and turns
    // off alone, and idle and working never notify.
    // Simulates a user who leaves the defaults, one who turns the
    // notification of done off, and one who writes a value that is not a
    // boolean.
    #[test]
    fn reads_the_notifications_of_program_statuses() {
        let states = [
            ProgramState::Idle,
            ProgramState::Working,
            ProgramState::Blocked,
            ProgramState::Done,
            ProgramState::Error,
        ];
        let notifies = |settings: &Settings| states.map(|state| settings.notifies_on(state));
        // By default blocked, done and error notify.
        let (settings, problems) = read("");
        assert_eq!(notifies(&settings), [false, false, true, true, true]);
        assert_eq!(problems, Vec::<String>::new());
        // #false turns done off alone.
        let (settings, problems) = read("notify-on-status-done #false");
        assert_eq!(notifies(&settings), [false, false, true, false, true]);
        assert_eq!(problems, Vec::<String>::new());
        // A string keeps error on, and is reported at its place.
        let (settings, problems) = read("notify-on-status-error \"no\"");
        assert_eq!(notifies(&settings), [false, false, true, true, true]);
        assert_eq!(
            problems,
            ["1:24: notify-on-status-error takes #true or #false"]
        );
        // So does a number for blocked.
        let (settings, problems) = read("notify-on-status-blocked 0");
        assert!(settings.notifies_on(ProgramState::Blocked));
        assert_eq!(
            problems,
            ["1:26: notify-on-status-blocked takes #true or #false"]
        );
    }

    // Exercises the setting that marks the tabs that run Claude Code.
    // Simulates a user who leaves the default, one who turns it off, and
    // one who writes a value that is not a boolean.
    #[test]
    fn reads_mark_claude_tabs() {
        // It is on by default.
        let (settings, problems) = read("");
        assert!(settings.mark_claude_tabs);
        assert_eq!(problems, Vec::<String>::new());
        // #false turns it off, without a problem.
        let (settings, problems) = read("mark-claude-tabs #false");
        assert!(!settings.mark_claude_tabs);
        assert_eq!(problems, Vec::<String>::new());
        // A string keeps it on, and is reported at its place.
        let (settings, problems) = read("mark-claude-tabs \"no\"");
        assert!(settings.mark_claude_tabs);
        assert_eq!(problems, ["1:18: mark-claude-tabs takes #true or #false"]);
    }

    // Exercises the setting that restores the tabs after a restart.
    // Simulates a user who turns it off, and one who writes a value that is
    // not a boolean.
    #[test]
    fn reads_restore_tabs() {
        // #false turns it off, without a problem.
        let (settings, problems) = read("restore-tabs #false");
        assert!(!settings.restore_tabs);
        assert_eq!(problems, Vec::<String>::new());
        // A string keeps it on, and is reported at its place.
        let (settings, problems) = read("restore-tabs \"no\"");
        assert!(settings.restore_tabs);
        assert_eq!(problems, ["1:14: restore-tabs takes #true or #false"]);
    }

    // Exercises the setting that resumes the Claude Code sessions of the
    // restored tabs.
    // Simulates a user who leaves the default, one who turns it on, and
    // one who writes a value that is not a boolean.
    #[test]
    fn reads_resume_claude_sessions_on_start() {
        // It is off by default.
        let (settings, problems) = read("");
        assert!(!settings.resume_claude_sessions_on_start);
        assert_eq!(problems, Vec::<String>::new());
        // #true turns it on, without a problem.
        let (settings, problems) = read("resume-claude-sessions-on-start #true");
        assert!(settings.resume_claude_sessions_on_start);
        assert_eq!(problems, Vec::<String>::new());
        // A string keeps it off, and is reported at its place.
        let (settings, problems) = read("resume-claude-sessions-on-start \"yes\"");
        assert!(!settings.resume_claude_sessions_on_start);
        assert_eq!(
            problems,
            ["1:33: resume-claude-sessions-on-start takes #true or #false"]
        );
    }

    // Exercises the setting that lets programs tell rappel how to resume
    // them.
    // Simulates a user who leaves the default, one who turns it on, and
    // one who writes a value that is not a boolean.
    #[test]
    fn reads_resume_programs_on_start() {
        // It is off by default.
        let (settings, problems) = read("");
        assert!(!settings.resume_programs_on_start);
        assert_eq!(problems, Vec::<String>::new());
        // #true turns it on, without a problem.
        let (settings, problems) = read("resume-programs-on-start #true");
        assert!(settings.resume_programs_on_start);
        assert_eq!(problems, Vec::<String>::new());
        // A number keeps it off, and is reported at its place.
        let (settings, problems) = read("resume-programs-on-start 1");
        assert!(!settings.resume_programs_on_start);
        assert_eq!(
            problems,
            ["1:26: resume-programs-on-start takes #true or #false"]
        );
    }

    // Exercises the damage-regions setting.
    // Simulates a config without it, one that turns it off, and one that
    // writes a value that is not a boolean.
    #[test]
    fn reads_damage_regions() {
        // It is on by default.
        let (settings, problems) = read("");
        assert!(settings.damage_regions);
        assert_eq!(problems, Vec::<String>::new());
        // #false turns it off, without a problem.
        let (settings, problems) = read("damage-regions #false");
        assert!(!settings.damage_regions);
        assert_eq!(problems, Vec::<String>::new());
        // A number keeps it on, and is reported at its place.
        let (settings, problems) = read("damage-regions 0");
        assert!(settings.damage_regions);
        assert_eq!(problems, ["1:16: damage-regions takes #true or #false"]);
    }

    // Exercises the resume-claude-sessions-prompt setting.
    // Simulates a config without it, with a prompt that holds quotes and
    // a backslash, with an empty one, with ones that hold a newline, a tab
    // and an escape, with a number, and the example that the defaults
    // print.
    #[test]
    fn reads_resume_claude_sessions_prompt() {
        // It is unset by default.
        let (settings, problems) = read("");
        assert_eq!(settings.resume_claude_sessions_prompt, None);
        assert_eq!(problems, Vec::<String>::new());
        // A text is taken as it is, without a problem.
        let (settings, problems) =
            read(r#"resume-claude-sessions-prompt "go on, it's \\ \"done\"""#);
        assert_eq!(
            settings.resume_claude_sessions_prompt.as_deref(),
            Some(r#"go on, it's \ "done""#)
        );
        assert_eq!(problems, Vec::<String>::new());
        // An empty text is no prompt, without a problem.
        let (settings, problems) = read(r#"resume-claude-sessions-prompt """#);
        assert_eq!(settings.resume_claude_sessions_prompt, None);
        assert_eq!(problems, Vec::<String>::new());
        // A control character leaves it unset, and is reported at its
        // place.
        let wanted = "resume-claude-sessions-prompt takes text without control characters, such as \"continue\"";
        for text in [r#""a\nb""#, r#""a\tb""#, r#""a\u{1b}b""#, "1"] {
            let (settings, problems) = read(&format!("resume-claude-sessions-prompt {text}"));
            assert_eq!(settings.resume_claude_sessions_prompt, None, "{text}");
            assert_eq!(problems, [format!("1:31: {wanted}")], "{text}");
        }
        // The printed example, without its slashdash, is taken.
        let printed = DEFAULTS.replace(
            "/-resume-claude-sessions-prompt",
            "resume-claude-sessions-prompt",
        );
        let (settings, problems) = read(&printed);
        assert_eq!(
            settings.resume_claude_sessions_prompt.as_deref(),
            Some("continue")
        );
        assert_eq!(problems, Vec::<String>::new());
    }

    // Exercises the setting that takes text from input methods: auto takes
    // it when the desktop has an input method set, #true and #false decide
    // whatever it has.
    // Simulates a user who leaves the default, one who turns input methods
    // on, one who turns them off to spare each key the round trip through
    // the input method, and one who writes a value that rappel lacks, on a
    // desktop with a keyboard layout alone and on one with an input method.
    #[test]
    fn reads_input_method() {
        let layout = Desktop::default();
        let engine = Desktop {
            input_methods: true,
            ..Desktop::default()
        };
        let takes = |text| {
            let (settings, problems) = read(text);
            let takes = (
                settings.input_method.takes_text(&layout),
                settings.input_method.takes_text(&engine),
            );
            (takes, problems)
        };
        // By default and with auto, the desktop decides.
        assert_eq!(takes(""), ((false, true), vec![]));
        assert_eq!(takes("input-method \"auto\""), ((false, true), vec![]));
        // #true and #false decide whatever the desktop has.
        assert_eq!(takes("input-method #true"), ((true, true), vec![]));
        assert_eq!(takes("input-method #false"), ((false, false), vec![]));
        // A value that rappel lacks keeps auto, and is reported at its
        // place.
        assert_eq!(
            takes("input-method \"on\""),
            (
                (false, true),
                vec!["1:14: input-method takes #true, #false or auto".to_owned()]
            )
        );
    }

    // Exercises the themes that the file names.
    // Simulates a user who keeps the dark theme whatever the desktop's
    // style, one who swaps the two, one who picks palettes of other
    // projects, and one who names a theme that rappel lacks.
    #[test]
    fn reads_the_themes() {
        let both = |name| Themes {
            light: BuiltIn(name),
            dark: BuiltIn(name),
            ..Themes::default()
        };
        // One name stands for both styles, without a problem.
        let (settings, problems) = read("appearance {\n    theme \"gnome-dark\"\n}");
        assert_eq!(settings.themes, both(ThemeName::GnomeDark));
        assert_eq!(problems, Vec::<String>::new());
        // A name for each style.
        let (settings, problems) =
            read("appearance {\n    theme light=\"gnome-dark\" dark=\"gnome-light\"\n}");
        let swapped = Themes {
            light: BuiltIn(ThemeName::GnomeDark),
            dark: BuiltIn(ThemeName::GnomeLight),
            ..Themes::default()
        };
        assert_eq!(settings.themes, swapped);
        assert_eq!(problems, Vec::<String>::new());
        // A built-in palette of another project, for each style.
        let (settings, problems) =
            read("appearance {\n    theme light=\"solarized-light\" dark=\"tokyo-night\"\n}");
        let palettes = Themes {
            light: BuiltIn(ThemeName::SolarizedLight),
            dark: BuiltIn(ThemeName::TokyoNight),
            ..Themes::default()
        };
        assert_eq!(settings.themes, palettes);
        assert_eq!(problems, Vec::<String>::new());
        // A name rappel lacks keeps the default, and is reported.
        let wanted = "takes a built-in theme, which `rappel config themes` lists, or one of the group themes";
        let (settings, problems) = read("appearance {\n    theme dark=\"tango\"\n}");
        assert_eq!(settings.themes, Themes::default());
        assert_eq!(problems, [format!("2:11: dark {wanted}")]);
        let (settings, problems) = read("appearance {\n    theme \"tango\"\n}");
        assert_eq!(settings.themes, Themes::default());
        assert_eq!(problems, [format!("2:11: theme {wanted}")]);
    }

    // Exercises the color scheme that the file sets.
    // Simulates a user who pins the dark scheme with a theme for each
    // style, one who pins the light scheme with one theme for both, one who
    // pins the dark scheme beside a theme that rappel lacks, one who asks
    // for the desktop's style, and one who names a scheme that rappel
    // lacks.
    #[test]
    fn reads_the_color_scheme() {
        // The dark scheme with a theme for each style, without a problem.
        let (settings, problems) = read(
            "appearance {\n    color-scheme \"dark\"\n    theme light=\"solarized-light\" dark=\"nord\"\n}",
        );
        let dark = Themes {
            scheme: Scheme::Dark,
            light: BuiltIn(ThemeName::SolarizedLight),
            dark: BuiltIn(ThemeName::Nord),
        };
        assert_eq!(settings.themes, dark);
        assert_eq!(problems, Vec::<String>::new());
        // The light scheme with one theme for both styles.
        let (settings, problems) =
            read("appearance {\n    color-scheme \"light\"\n    theme \"nord\"\n}");
        let light = Themes {
            scheme: Scheme::Light,
            light: BuiltIn(ThemeName::Nord),
            dark: BuiltIn(ThemeName::Nord),
        };
        assert_eq!(settings.themes, light);
        assert_eq!(problems, Vec::<String>::new());
        // A theme that rappel lacks keeps the default themes, and the
        // scheme beside it still applies.
        let (settings, _) = read("appearance {\n    color-scheme \"dark\"\n    theme \"tango\"\n}");
        let pinned = Themes {
            scheme: Scheme::Dark,
            ..Themes::default()
        };
        assert_eq!(settings.themes, pinned);
        // The desktop's style is the default.
        let (settings, problems) = read("appearance {\n    color-scheme \"system\"\n}");
        assert_eq!(settings.themes, Themes::default());
        assert_eq!(problems, Vec::<String>::new());
        // A scheme that rappel lacks keeps the default, and is reported
        // with the schemes that rappel knows.
        let (settings, problems) = read("appearance {\n    color-scheme \"auto\"\n}");
        assert_eq!(settings.themes, Themes::default());
        assert_eq!(problems, ["2:18: color-scheme takes system, light or dark"]);
    }

    // Exercises the table of the theme names.
    // Simulates a slip in a row of the table that gives a name the palette
    // of another one, and a palette whose scheme does not suit its colors.
    #[test]
    fn gives_every_theme_name_its_own_palette() {
        let mut palettes = Vec::new();
        for (name, _) in THEMES {
            // Read the name as the theme of both styles, without a problem.
            let (settings, problems) = read(&format!("appearance {{\n    theme \"{name}\"\n}}"));
            assert_eq!(problems, Vec::<String>::new());
            // The name picks the variant of the same words, as
            // tokyo-night-day picks TokyoNightDay.
            let variant: String = name
                .split('-')
                .map(|word| word[..1].to_uppercase() + &word[1..])
                .collect();
            let BuiltIn(theme) = settings.themes.dark else {
                panic!("{name}");
            };
            assert_eq!(format!("{theme:?}"), variant);
            palettes.push(theme.palette());
            // The scheme that the palette states is the one that its
            // colors give a theme of the user's own.
            let scheme = Theme::named(theme, None, false).scheme;
            assert_eq!(theme.palette().scheme(), scheme, "{name}");
        }
        // No two names show the same palette.
        for (i, palette) in palettes.iter().enumerate() {
            assert!(!palettes[i + 1..].contains(palette), "{}", THEMES[i].0);
        }
    }

    // Exercises the TERM of new shells.
    // Simulates a user who leaves the choice to rappel, one who names the
    // entry of xterm, and ones who write an empty name, a name with a
    // space and a path, which no terminfo entry has.
    #[test]
    fn reads_the_term() {
        // auto leaves the choice to rappel, without a problem.
        let (settings, problems) = read("term \"auto\"");
        assert_eq!(settings.term, None);
        assert_eq!(problems, Vec::<String>::new());
        // A name is taken as it is.
        let (settings, problems) = read("term \"xterm-256color\"");
        assert_eq!(settings.term.as_deref(), Some("xterm-256color"));
        assert_eq!(settings.term(), "xterm-256color");
        assert_eq!(problems, Vec::<String>::new());
        // A name no entry can have keeps the default, and is reported.
        let wanted =
            "term takes \"auto\" or the name of a terminfo entry, such as \"xterm-256color\"";
        for text in ["\"\"", "\"xterm rappel\"", "\"../xterm\""] {
            let (settings, problems) = read(&format!("term {text}"));
            assert_eq!(settings.term, None, "{text}");
            assert_eq!(problems, [format!("1:6: {wanted}")], "{text}");
        }
    }

    // Exercises the shell-integration setting.
    // Simulates a user who leaves the default, one who turns it off, and
    // one who writes a value that is not a boolean.
    #[test]
    fn reads_shell_integration() {
        // It is on by default.
        let (settings, problems) = read("");
        assert!(settings.shell_integration);
        assert_eq!(problems, Vec::<String>::new());
        // #false turns it off, without a problem.
        let (settings, problems) = read("shell-integration #false");
        assert!(!settings.shell_integration);
        assert_eq!(problems, Vec::<String>::new());
        // A text keeps it on, and is reported at its place.
        let (settings, problems) = read("shell-integration \"bash\"");
        assert!(settings.shell_integration);
        assert_eq!(problems, ["1:19: shell-integration takes #true or #false"]);
    }

    // Exercises the log level.
    // Simulates a user who raises it to info, one who gives a filter with a
    // level for one crate, one who writes a word that names no level, which
    // tracing-subscriber would take for a crate and so hide every log, one
    // whose filter does not parse, and one who leaves the level empty, alone
    // or after a crate.
    #[test]
    fn reads_the_log_level() {
        // A level, without a problem.
        let (settings, problems) = read("log-level \"info\"");
        assert_eq!(settings.log_level, "info");
        assert_eq!(problems, Vec::<String>::new());
        // A filter with a level for one crate.
        let (settings, _) = read("log-level \"warn,rappel_render=debug\"");
        assert_eq!(settings.log_level, "warn,rappel_render=debug");
        // A word that names no level keeps the default, and is reported.
        let wanted =
            "log-level takes a level or a filter, such as \"info\" or \"warn,rappel_render=debug\"";
        let (settings, problems) = read("log-level \"verbose\"");
        assert_eq!(settings.log_level, LOG_LEVEL);
        assert_eq!(problems, [format!("1:11: {wanted}")]);
        // A filter that does not parse keeps the default, and is reported.
        let (settings, problems) = read("log-level \"rappel=loud\"");
        assert_eq!(settings.log_level, LOG_LEVEL);
        assert_eq!(problems, [format!("1:11: {wanted}")]);
        // An empty level keeps the default, and is reported.
        for empty in ["", "rappel="] {
            let (settings, problems) = read(&format!("log-level \"{empty}\""));
            assert_eq!(settings.log_level, LOG_LEVEL, "{empty}");
            assert_eq!(problems, [format!("1:11: {wanted}")], "{empty}");
        }
    }

    // Exercises the settings of the look outside the appearance group.
    // Simulates a config.kdl written before the group: rappel reads none of
    // them and reports each one, and still reads hide-on-focus-loss, which
    // is no setting of the look.
    #[test]
    fn reads_the_look_only_in_the_appearance_group() {
        // An opacity, a placement and hide-on-focus-loss at the top level.
        let (settings, problems) =
            read("opacity 0.8\nplacement height=\"50%\"\nhide-on-focus-loss #true");
        // The look keeps its defaults, and each name is reported.
        assert_eq!(
            (settings.opacity, settings.placement),
            (OPACITY, Placement::default())
        );
        assert_eq!(
            problems,
            [
                "1:1: opacity is not a setting",
                "2:1: placement is not a setting"
            ]
        );
        // hide-on-focus-loss is read at the top level.
        assert!(settings.hide_on_focus_loss);
    }

    // Exercises the font group.
    // Simulates a user who names a family and a size, one who names a
    // style and a size in the family, one who names a size alone, one
    // whose size is out of range, one who names an empty family, and the
    // group that `rappel config defaults` prints with its slashdash taken
    // off.
    #[test]
    fn reads_the_font() {
        // A family and a size, without a problem.
        let (settings, problems) = read("appearance { font { family \"Ubuntu Mono\"; size 13 }; }");
        let both = FontSetting {
            name: Some(FontDescription::parse("Ubuntu Mono")),
            size: Some(13.0),
        };
        assert_eq!(settings.font, both);
        assert_eq!(problems, Vec::<String>::new());
        // A family read as a font name, with a weight and a size.
        let (settings, problems) =
            read("appearance { font { family \"Ubuntu Mono Medium 13\"; }; }");
        let name = settings.font.name.unwrap();
        assert_eq!(
            (name.family.as_deref(), name.weight, name.size),
            (
                Some("Ubuntu Mono"),
                Weight(500),
                Some(FontSize::Points(13.0))
            )
        );
        assert_eq!(problems, Vec::<String>::new());
        // A size alone leaves the font name to the desktop.
        let (settings, _) = read("appearance { font { size 10.5 }; }");
        assert_eq!((settings.font.name, settings.font.size), (None, Some(10.5)));
        // A size out of range follows the desktop, and is reported.
        let (settings, problems) = read("appearance { font { size 0 }; }");
        assert_eq!(settings.font, FontSetting::default());
        assert_eq!(problems, ["1:26: size takes a number from 1 to 200"]);
        // An empty family follows the desktop too.
        let (settings, _) = read("appearance { font { family \"\" }; }");
        assert_eq!(settings.font, FontSetting::default());
        // The printed group, without its slashdash, names Ubuntu's font.
        let printed = DEFAULTS.replace("/-font", "font");
        let (settings, problems) = read(&printed);
        let ubuntu = FontSetting {
            name: Some(FontDescription::parse("Ubuntu Sans Mono")),
            size: Some(13.0),
        };
        assert_eq!(settings.font, ubuntu);
        assert_eq!(problems, Vec::<String>::new());
    }

    // Exercises the theme that the desktop's settings pick.
    // Simulates GNOME's Default, dark and light styles, an accent and high
    // contrast, with the default themes, with one theme for both, with
    // palettes of other projects and with a scheme that the config pins.
    #[test]
    fn picks_the_theme_of_the_desktops_style() {
        let desktop = |color_scheme| Desktop {
            color_scheme,
            accent: Some([0x21, 0x90, 0xa4]),
            high_contrast: true,
            ..Desktop::default()
        };
        let themes = Themes::default();
        // GNOME's Default style is light, as in libadwaita.
        let light = Theme::gnome(
            rappel_vt::ColorScheme::Light,
            Some([0x21, 0x90, 0xa4]),
            true,
        );
        let dark = Theme::gnome(rappel_vt::ColorScheme::Dark, Some([0x21, 0x90, 0xa4]), true);
        assert_eq!(themes.pick(&desktop(ColorScheme::NoPreference)), light);
        assert_eq!(themes.pick(&desktop(ColorScheme::Light)), light);
        assert_eq!(themes.pick(&desktop(ColorScheme::Dark)), dark);
        // One theme for both ignores the style, and keeps the accent and
        // the contrast.
        let fixed = Themes {
            light: BuiltIn(ThemeName::GnomeDark),
            dark: BuiltIn(ThemeName::GnomeDark),
            ..Themes::default()
        };
        assert_eq!(fixed.pick(&desktop(ColorScheme::Light)), dark);
        // A built-in palette of another project takes its own theme, with
        // the accent and the contrast of the desktop.
        let palettes = Themes {
            light: BuiltIn(ThemeName::SolarizedLight),
            dark: BuiltIn(ThemeName::Nord),
            ..Themes::default()
        };
        let nord = Theme::named(ThemeName::Nord, Some([0x21, 0x90, 0xa4]), true);
        assert_eq!(palettes.pick(&desktop(ColorScheme::Dark)), nord);
        // A scheme that the config pins takes its theme whatever the
        // desktop's style, and keeps the accent and the contrast.
        let pinned = |scheme| Themes {
            scheme,
            ..Themes::default()
        };
        assert_eq!(
            pinned(Scheme::Dark).pick(&desktop(ColorScheme::Light)),
            dark
        );
        assert_eq!(
            pinned(Scheme::Dark).pick(&desktop(ColorScheme::NoPreference)),
            dark
        );
        assert_eq!(
            pinned(Scheme::Light).pick(&desktop(ColorScheme::Dark)),
            light
        );
    }

    // Exercises wrong and unknown settings.
    // Simulates an opacity out of range and a misspelled setting, which
    // keep the defaults and are reported.
    #[test]
    fn reports_wrong_and_unknown_settings() {
        // Read an opacity out of range and two misspelled settings.
        let (settings, problems) =
            read("appearance {\n    opacity 2\n    opactiy 0.5\n    placement heigth=\"50%\"\n}");
        // Every setting keeps its default, and each mistake is reported at
        // its place.
        assert_eq!(settings, Settings::default());
        assert_eq!(
            problems,
            [
                "2:13: opacity takes a number from 0 to 1",
                "3:5: opactiy is not a setting of appearance",
                "4:15: heigth is not a setting of placement",
            ]
        );
    }

    fn site_page(name: &str) -> String {
        let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/docs");
        fs::read_to_string(docs.join(name).join("index.html")).unwrap()
    }

    // Exercises the settings that the documentation on the site explains.
    // Simulates a new setting, a removed one and a changed default that
    // leave the page as it was.
    #[test]
    fn the_site_explains_every_setting() {
        // Take each setting of the defaults with its value, those behind a
        // slashdash too. The themes are one setting, and the shortcuts have
        // a page of their own.
        let (settings, _) = DEFAULTS.split_once("\nkeys {").unwrap();
        let mut expected = Vec::new();
        let mut in_themes = false;
        for line in settings.lines() {
            let setting = line.trim_start().trim_start_matches("/-");
            if setting == "themes {" {
                expected.push("themes".to_owned());
                in_themes = true;
            } else if in_themes {
                in_themes = line != "    }";
            } else if !(setting.is_empty()
                || setting == "}"
                || setting.starts_with("//")
                || setting.ends_with('{'))
            {
                expected.push(setting.to_owned());
            }
        }
        // The page names the same ones, in an order of its own.
        let page = site_page("settings");
        let mut shown: Vec<String> = page
            .split("<section class=\"setting\"")
            .skip(1)
            .map(|section| {
                let (_, rest) = section.split_once("<code>").unwrap();
                rest.split_once("</code>").unwrap().0.to_owned()
            })
            .collect();
        expected.sort();
        shown.sort();
        assert_eq!(shown, expected);
    }

    // Exercises the shortcuts that the documentation on the site lists.
    // Simulates a new shortcut, a removed one and a changed key that leave
    // the page as it was.
    #[test]
    fn the_site_lists_every_shortcut() {
        // The page sums up the keys of the second tab to the ninth.
        let summed: Vec<String> = (2..=9)
            .map(|tab| format!("bind \"Alt+{tab}\" {{ switch-tab {tab} }}"))
            .collect();
        let (mut expected, rest): (Vec<&str>, Vec<&str>) = DEFAULTS
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("bind "))
            .partition(|line| !summed.iter().any(|bind| bind == line));
        assert_eq!(rest, summed);
        // Each row holds the keys and then the action.
        let page = site_page("shortcuts");
        let mut shown: Vec<String> = page
            .split("<table class=\"keys\">")
            .skip(1)
            .flat_map(|table| {
                table
                    .split_once("</table>")
                    .unwrap()
                    .0
                    .split("<tr>")
                    .skip(1)
            })
            .map(|row| {
                let (keys, rest) = row.split_once("</td>").unwrap();
                let keys: Vec<&str> = keys
                    .split("<kbd>")
                    .skip(1)
                    .map(|key| key.split_once("</kbd>").unwrap().0)
                    .collect();
                let (_, rest) = rest.split_once("<code>").unwrap();
                let (action, _) = rest.split_once("</code>").unwrap();
                format!("bind \"{}\" {{ {action} }}", keys.join("+"))
            })
            .collect();
        expected.sort();
        shown.sort();
        assert_eq!(shown, expected);
    }
}
