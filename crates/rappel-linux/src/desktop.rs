use std::{
    collections::HashMap, future::poll_fn, path::PathBuf, sync::Arc, task::Poll, thread,
    time::Duration,
};

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::{Connection, Message, MessageStream, OwnedVariant, Variant};

use crate::{
    Error,
    errors::kind::*,
    portal::{BUS, BUS_PATH, PORTAL, PORTAL_PATH, bad_reply, call, poll_next, signals},
    scope::{Queue, Scope},
};

const SETTINGS: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const INTERFACE: &str = "org.gnome.desktop.interface";
const MOUSE: &str = "org.gnome.desktop.peripherals.mouse";
const WM: &str = "org.gnome.desktop.wm.preferences";
const INPUT_SOURCES: &str = "org.gnome.desktop.input-sources";
const VIRTUAL_KEYBOARD: &str = "org.kde.VirtualKeyboard";

const KEYS: [(&str, &[&str]); 5] = [
    (
        APPEARANCE,
        &["color-scheme", "accent-color", "contrast", "reduced-motion"],
    ),
    (
        INTERFACE,
        &[
            "font-name",
            "monospace-font-name",
            "text-scaling-factor",
            "font-antialiasing",
            "font-rgba-order",
            "font-hinting",
            "cursor-blink",
            "cursor-blink-time",
            "cursor-blink-timeout",
            "enable-animations",
            "gtk-enable-primary-paste",
            "accent-color",
        ],
    ),
    (MOUSE, &["double-click", "drag-threshold"]),
    (
        WM,
        &[
            "button-layout",
            "action-double-click-titlebar",
            "action-middle-click-titlebar",
            "action-right-click-titlebar",
        ],
    ),
    (INPUT_SOURCES, &["sources"]),
];

const ACCENTS: [(&str, [u8; 3]); 9] = [
    ("blue", [0x35, 0x84, 0xe4]),
    ("teal", [0x21, 0x90, 0xa4]),
    ("green", [0x3a, 0x94, 0x4a]),
    ("yellow", [0xc8, 0x88, 0x00]),
    ("orange", [0xed, 0x5b, 0x00]),
    ("red", [0xe6, 0x2d, 0x42]),
    ("pink", [0xd5, 0x61, 0x99]),
    ("purple", [0x91, 0x41, 0xac]),
    ("slate", [0x6f, 0x83, 0x96]),
];

type All = HashMap<String, HashMap<String, OwnedVariant>>;

enum Next {
    Signal(usize, Message),
    Shell((u32, PathBuf)),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorScheme {
    NoPreference,
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Antialiasing {
    None,
    Grayscale,
    Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubpixelOrder {
    Rgb,
    Bgr,
    Vrgb,
    Vbgr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hinting {
    None,
    Slight,
    Medium,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitlebarAction {
    ToggleShade,
    ToggleMaximize,
    ToggleMaximizeHorizontally,
    ToggleMaximizeVertically,
    Minimize,
    None,
    Lower,
    Menu,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Desktop {
    pub plasma: bool,
    pub color_scheme: ColorScheme,
    pub accent: Option<[u8; 3]>,
    pub accent_by_name: bool,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub font: String,
    pub monospace_font: String,
    pub text_scaling: f64,
    pub antialiasing: Antialiasing,
    pub subpixel_order: SubpixelOrder,
    pub hinting: Hinting,
    pub cursor_blink: bool,
    pub cursor_blink_time: Duration,
    pub cursor_blink_timeout: Duration,
    pub animations: bool,
    pub primary_paste: bool,
    pub double_click: Duration,
    pub drag_threshold: u32,
    pub button_layout: String,
    pub double_click_titlebar: TitlebarAction,
    pub middle_click_titlebar: TitlebarAction,
    pub right_click_titlebar: TitlebarAction,
    pub input_methods: bool,
}

impl Default for Desktop {
    fn default() -> Self {
        Desktop {
            plasma: false,
            color_scheme: ColorScheme::NoPreference,
            accent: None,
            accent_by_name: true,
            high_contrast: false,
            reduced_motion: false,
            font: "Ubuntu Sans, Adwaita Sans 11".to_owned(),
            monospace_font: "Ubuntu Sans Mono, Adwaita Mono, Monospace 11".to_owned(),
            text_scaling: 1.0,
            antialiasing: Antialiasing::Grayscale,
            subpixel_order: SubpixelOrder::Rgb,
            hinting: Hinting::Slight,
            cursor_blink: true,
            cursor_blink_time: Duration::from_millis(1200),
            cursor_blink_timeout: Duration::from_secs(10),
            animations: true,
            primary_paste: false,
            double_click: Duration::from_millis(400),
            drag_threshold: 8,
            button_layout: "appmenu:close".to_owned(),
            double_click_titlebar: TitlebarAction::ToggleMaximize,
            middle_click_titlebar: TitlebarAction::None,
            right_click_titlebar: TitlebarAction::Menu,
            input_methods: false,
        }
    }
}

impl Desktop {
    fn read(all: &All) -> Desktop {
        let mut desktop = Desktop::default();
        for (namespace, keys) in KEYS {
            let Some(values) = all.get(namespace) else {
                tracing::info!(
                    namespace,
                    "the desktop portal serves no settings in this namespace, so they keep \
                     the defaults"
                );
                continue;
            };
            for key in keys {
                match values.get(*key) {
                    Some(value) => {
                        desktop.set(namespace, key, value);
                    }
                    None => tracing::info!(
                        namespace,
                        key,
                        "the desktop portal lacks a setting, so it keeps the default"
                    ),
                }
            }
        }
        if let Some(keyboard) = all.get(VIRTUAL_KEYBOARD) {
            desktop.plasma = true;
            if let Some(available) = keyboard.get("available") {
                desktop.set(VIRTUAL_KEYBOARD, "available", available);
            }
        }
        desktop
    }

    fn set(&mut self, namespace: &str, key: &str, value: &Variant<'_>) -> Option<bool> {
        let value = innermost(value);
        let changed = match (namespace, key) {
            (APPEARANCE, "color-scheme") => assign(
                &mut self.color_scheme,
                u32::try_from(value).ok().map(|scheme| match scheme {
                    1 => ColorScheme::Dark,
                    2 => ColorScheme::Light,
                    _ => ColorScheme::NoPreference,
                }),
                |defaults| defaults.color_scheme,
                key,
            ),
            (APPEARANCE, "accent-color") => {
                self.accent_by_name = false;
                assign(
                    &mut self.accent,
                    accent(value),
                    |defaults| defaults.accent,
                    key,
                )
            }
            (INTERFACE, "accent-color") if self.accent_by_name => assign(
                &mut self.accent,
                nick(value, named_accent).map(Some),
                |defaults| defaults.accent,
                key,
            ),
            (APPEARANCE, "contrast") => assign(
                &mut self.high_contrast,
                u32::try_from(value).ok().map(|contrast| contrast == 1),
                |defaults| defaults.high_contrast,
                key,
            ),
            (APPEARANCE, "reduced-motion") => assign(
                &mut self.reduced_motion,
                u32::try_from(value).ok().map(|motion| motion == 1),
                |defaults| defaults.reduced_motion,
                key,
            ),
            (INTERFACE, "font-name") => assign(
                &mut self.font,
                String::try_from(value).ok(),
                |defaults| defaults.font,
                key,
            ),
            (INTERFACE, "monospace-font-name") => assign(
                &mut self.monospace_font,
                String::try_from(value).ok(),
                |defaults| defaults.monospace_font,
                key,
            ),
            (INTERFACE, "text-scaling-factor") => assign(
                &mut self.text_scaling,
                f64::try_from(value)
                    .ok()
                    .filter(|factor| factor.is_finite() && *factor > 0.0),
                |defaults| defaults.text_scaling,
                key,
            ),
            (INTERFACE, "font-antialiasing") => assign(
                &mut self.antialiasing,
                nick(value, |nick| match nick {
                    "none" => Some(Antialiasing::None),
                    "grayscale" => Some(Antialiasing::Grayscale),
                    "rgba" => Some(Antialiasing::Rgba),
                    _ => None,
                }),
                |defaults| defaults.antialiasing,
                key,
            ),
            (INTERFACE, "font-rgba-order") => assign(
                &mut self.subpixel_order,
                nick(value, |nick| match nick {
                    "rgb" => Some(SubpixelOrder::Rgb),
                    "bgr" => Some(SubpixelOrder::Bgr),
                    "vrgb" => Some(SubpixelOrder::Vrgb),
                    "vbgr" => Some(SubpixelOrder::Vbgr),
                    _ => None,
                }),
                |defaults| defaults.subpixel_order,
                key,
            ),
            (INTERFACE, "font-hinting") => assign(
                &mut self.hinting,
                nick(value, |nick| match nick {
                    "none" => Some(Hinting::None),
                    "slight" => Some(Hinting::Slight),
                    "medium" => Some(Hinting::Medium),
                    "full" => Some(Hinting::Full),
                    _ => None,
                }),
                |defaults| defaults.hinting,
                key,
            ),
            (INTERFACE, "cursor-blink") => assign(
                &mut self.cursor_blink,
                bool::try_from(value).ok(),
                |defaults| defaults.cursor_blink,
                key,
            ),
            (INTERFACE, "cursor-blink-time") => assign(
                &mut self.cursor_blink_time,
                positive(value).map(Duration::from_millis),
                |defaults| defaults.cursor_blink_time,
                key,
            ),
            (INTERFACE, "cursor-blink-timeout") => assign(
                &mut self.cursor_blink_timeout,
                positive(value).map(Duration::from_secs),
                |defaults| defaults.cursor_blink_timeout,
                key,
            ),
            (INTERFACE, "enable-animations") => assign(
                &mut self.animations,
                bool::try_from(value).ok(),
                |defaults| defaults.animations,
                key,
            ),
            (INTERFACE, "gtk-enable-primary-paste") => assign(
                &mut self.primary_paste,
                bool::try_from(value).ok(),
                |defaults| defaults.primary_paste,
                key,
            ),
            (MOUSE, "double-click") => assign(
                &mut self.double_click,
                positive(value).map(Duration::from_millis),
                |defaults| defaults.double_click,
                key,
            ),
            (MOUSE, "drag-threshold") => assign(
                &mut self.drag_threshold,
                positive(value).and_then(|value| u32::try_from(value).ok()),
                |defaults| defaults.drag_threshold,
                key,
            ),
            (WM, "button-layout") => assign(
                &mut self.button_layout,
                String::try_from(value).ok(),
                |defaults| defaults.button_layout,
                key,
            ),
            (WM, "action-double-click-titlebar") => assign(
                &mut self.double_click_titlebar,
                nick(value, titlebar_action),
                |defaults| defaults.double_click_titlebar,
                key,
            ),
            (WM, "action-middle-click-titlebar") => assign(
                &mut self.middle_click_titlebar,
                nick(value, titlebar_action),
                |defaults| defaults.middle_click_titlebar,
                key,
            ),
            (WM, "action-right-click-titlebar") => assign(
                &mut self.right_click_titlebar,
                nick(value, titlebar_action),
                |defaults| defaults.right_click_titlebar,
                key,
            ),
            (INPUT_SOURCES, "sources") if !self.plasma => assign(
                &mut self.input_methods,
                input_methods(value),
                |defaults| defaults.input_methods,
                key,
            ),
            (VIRTUAL_KEYBOARD, "available") => assign(
                &mut self.input_methods,
                bool::try_from(value).ok(),
                |defaults| defaults.input_methods,
                key,
            ),
            _ => return None,
        };
        Some(changed)
    }
}

pub(crate) fn spawn(changes: Sender<Desktop>, shells: Option<Arc<Queue>>) {
    let fallback = (changes.clone(), shells.clone());
    let spawned = thread::Builder::new()
        .name("dbus-desktop".to_owned())
        .spawn(move || {
            let mut sent = false;
            let ran = zbus::block_on(run(&changes, shells.as_deref(), &mut sent));
            if let Some(shells) = &shells {
                shells.end();
            }
            if let Err(error) = ran {
                tracing::warn!(%error, "rappel no longer follows the desktop's settings");
                if shells.is_some() {
                    tracing::warn!(
                        "the shells of the tabs that start from now on stay in rappel's cgroup"
                    );
                }
                if !sent {
                    let _ = changes.send(Desktop::default());
                }
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(
            %error,
            "cannot start the D-Bus thread, so the desktop's settings keep the defaults, \
             and the shells of the tabs stay in rappel's cgroup"
        );
        let (changes, shells) = fallback;
        if let Some(shells) = shells {
            shells.end();
        }
        let _ = changes.send(Desktop::default());
    }
}

async fn run(
    changes: &Sender<Desktop>,
    shells: Option<&Queue>,
    sent: &mut bool,
) -> Result<(), Error> {
    let bus = Connection::session().await.map_err(|error| {
        tracing::warn!(%error, "cannot connect to the session bus");
        NO_SESSION_BUS
    })?;
    let mut owners = signals(
        &bus,
        BUS,
        BUS,
        Some("NameOwnerChanged"),
        BUS_PATH,
        Some(PORTAL),
    )
    .await?;
    let mut changed = signals(
        &bus,
        PORTAL,
        SETTINGS,
        Some("SettingChanged"),
        PORTAL_PATH,
        None,
    )
    .await?;
    let mut desktop = match read_all(&bus).await {
        Ok(all) => Desktop::read(&all),
        Err(_) => {
            tracing::warn!(
                "the desktop portal does not answer, so the desktop's settings keep GNOME's \
                 defaults until it starts"
            );
            Desktop::default()
        }
    };
    tracing::info!(?desktop, "the desktop's settings");
    *sent = true;
    if changes.send(desktop.clone()).is_err() {
        return Ok(());
    }
    loop {
        let fresh = match next(&mut [&mut changed, &mut owners], shells).await? {
            Next::Shell(shell) => {
                if let Some(scope) = Scope::of(shell) {
                    scope.start(&bus).await;
                }
                continue;
            }
            Next::Signal(0, message) => match changed_setting(&mut desktop, &message) {
                Some(()) => desktop.clone(),
                None => continue,
            },
            Next::Signal(_, message) => {
                let owner: Result<(String, String, String), _> = message.body().deserialize();
                if !owner.is_ok_and(|(_, _, new)| !new.is_empty()) {
                    continue;
                }
                let Ok(all) = read_all(&bus).await else {
                    continue;
                };
                let fresh = Desktop::read(&all);
                if fresh == desktop {
                    continue;
                }
                tracing::info!(desktop = ?fresh, "the desktop portal started again");
                desktop = fresh;
                desktop.clone()
            }
        };
        if changes.send(fresh).is_err() {
            return Ok(());
        }
    }
}

async fn next(streams: &mut [&mut MessageStream], shells: Option<&Queue>) -> Result<Next, Error> {
    poll_fn(|cx| {
        if let Some(shell) = shells.and_then(|shells| shells.poll(cx.waker())) {
            return Poll::Ready(Ok(Next::Shell(shell)));
        }
        poll_next(streams, cx).map(|next| next.map(|(index, message)| Next::Signal(index, message)))
    })
    .await
}

async fn read_all(bus: &Connection) -> Result<All, Error> {
    let namespaces: Vec<&str> = KEYS
        .iter()
        .map(|(namespace, _)| *namespace)
        .chain([VIRTUAL_KEYBOARD])
        .collect();
    let reply = call(bus, SETTINGS, "ReadAll", &(namespaces,)).await?;
    reply.body().deserialize().map_err(bad_reply)
}

fn changed_setting(desktop: &mut Desktop, message: &Message) -> Option<()> {
    let setting: Result<(String, String, OwnedVariant), _> = message.body().deserialize();
    let (namespace, key, value) = setting
        .inspect_err(|error| tracing::info!(%error, "skipped a setting that cannot be read"))
        .ok()?;
    if !desktop.set(&namespace, &key, &value)? {
        return None;
    }
    tracing::info!(namespace, key, value = %*value, "a desktop setting changed");
    Some(())
}

fn assign<T: PartialEq>(
    slot: &mut T,
    value: Option<T>,
    default: impl FnOnce(Desktop) -> T,
    key: &str,
) -> bool {
    let value = value.unwrap_or_else(|| {
        tracing::warn!(
            key,
            "a desktop setting has a value that rappel cannot read, so it takes the default"
        );
        default(Desktop::default())
    });
    if *slot == value {
        return false;
    }
    *slot = value;
    true
}

fn innermost<'a, 'b>(mut value: &'a Variant<'b>) -> &'a Variant<'b> {
    while let Variant::Variant(inner) = value {
        value = inner;
    }
    value
}

fn accent(value: &Variant<'_>) -> Option<Option<[u8; 3]>> {
    let (r, g, b) = <(f64, f64, f64)>::try_from(value).ok()?;
    let channel = |c: f64| (0.0..=1.0).contains(&c).then(|| (c * 255.0).round() as u8);
    Some(
        channel(r)
            .zip(channel(g))
            .zip(channel(b))
            .map(|((r, g), b)| [r, g, b]),
    )
}

fn named_accent(nick: &str) -> Option<[u8; 3]> {
    ACCENTS
        .iter()
        .find_map(|(name, color)| (*name == nick).then_some(*color))
}

fn nick<T>(value: &Variant<'_>, parse: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    parse(<&str>::try_from(value).ok()?)
}

fn input_methods(value: &Variant<'_>) -> Option<bool> {
    let Variant::Array(sources) = value else {
        return None;
    };
    let mut ibus = false;
    for source in sources.inner() {
        let Variant::Structure(source) = source else {
            return None;
        };
        let [kind, _] = source.fields() else {
            return None;
        };
        ibus |= <&str>::try_from(kind).ok()? != "xkb";
    }
    Some(ibus)
}

fn positive(value: &Variant<'_>) -> Option<u64> {
    i32::try_from(value)
        .ok()
        .filter(|value| *value > 0)
        .and_then(|value| u64::try_from(value).ok())
}

fn titlebar_action(nick: &str) -> Option<TitlebarAction> {
    Some(match nick {
        "toggle-shade" => TitlebarAction::ToggleShade,
        "toggle-maximize" => TitlebarAction::ToggleMaximize,
        "toggle-maximize-horizontally" => TitlebarAction::ToggleMaximizeHorizontally,
        "toggle-maximize-vertically" => TitlebarAction::ToggleMaximizeVertically,
        "minimize" => TitlebarAction::Minimize,
        "none" => TitlebarAction::None,
        "lower" => TitlebarAction::Lower,
        "menu" => TitlebarAction::Menu,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use zbus::Array;

    use super::*;

    fn variant<'a>(value: impl Into<Variant<'a>>) -> OwnedVariant {
        OwnedVariant::try_from(value.into()).unwrap()
    }

    fn sources<'a>(sources: Vec<(&'a str, &'a str)>) -> Variant<'a> {
        Variant::Array(Array::from(sources))
    }

    fn gnome() -> All {
        let appearance = HashMap::from([
            ("color-scheme".to_owned(), variant(1u32)),
            (
                "accent-color".to_owned(),
                variant(Variant::new((1.0, 0.5, 0.0))),
            ),
            ("contrast".to_owned(), variant(1u32)),
            ("reduced-motion".to_owned(), variant(1u32)),
        ]);
        let interface = HashMap::from([
            ("font-name".to_owned(), variant("Ubuntu Sans 11")),
            (
                "monospace-font-name".to_owned(),
                variant("Ubuntu Sans Mono 11"),
            ),
            ("text-scaling-factor".to_owned(), variant(1.25)),
            ("font-antialiasing".to_owned(), variant("rgba")),
            ("font-rgba-order".to_owned(), variant("bgr")),
            ("font-hinting".to_owned(), variant("full")),
            ("cursor-blink".to_owned(), variant(false)),
            ("cursor-blink-time".to_owned(), variant(1000i32)),
            ("cursor-blink-timeout".to_owned(), variant(5i32)),
            ("enable-animations".to_owned(), variant(false)),
            ("gtk-enable-primary-paste".to_owned(), variant(true)),
            ("accent-color".to_owned(), variant("purple")),
            ("gtk-theme".to_owned(), variant("Yaru")),
        ]);
        let mouse = HashMap::from([
            ("double-click".to_owned(), variant(300i32)),
            ("drag-threshold".to_owned(), variant(12i32)),
        ]);
        let wm = HashMap::from([
            (
                "button-layout".to_owned(),
                variant(":minimize,maximize,close"),
            ),
            (
                "action-double-click-titlebar".to_owned(),
                variant("minimize"),
            ),
            ("action-middle-click-titlebar".to_owned(), variant("lower")),
            ("action-right-click-titlebar".to_owned(), variant("none")),
        ]);
        let input_sources = HashMap::from([(
            "sources".to_owned(),
            variant(sources(vec![("xkb", "us"), ("ibus", "mozc-jp")])),
        )]);
        HashMap::from([
            (APPEARANCE.to_owned(), appearance),
            (INTERFACE.to_owned(), interface),
            (MOUSE.to_owned(), mouse),
            (WM.to_owned(), wm),
            (INPUT_SOURCES.to_owned(), input_sources),
        ])
    }

    // Exercises reading the settings that the portal serves.
    // Simulates the reply of GNOME's portal to ReadAll on a desktop where
    // every setting rappel reads differs from GNOME's default, with a key
    // that rappel does not read.
    #[test]
    fn reads_the_settings_of_the_portal() {
        // Every setting comes from the reply.
        let desktop = Desktop::read(&gnome());
        assert_eq!(
            desktop,
            Desktop {
                plasma: false,
                color_scheme: ColorScheme::Dark,
                accent: Some([255, 128, 0]),
                accent_by_name: false,
                high_contrast: true,
                reduced_motion: true,
                font: "Ubuntu Sans 11".to_owned(),
                monospace_font: "Ubuntu Sans Mono 11".to_owned(),
                text_scaling: 1.25,
                antialiasing: Antialiasing::Rgba,
                subpixel_order: SubpixelOrder::Bgr,
                hinting: Hinting::Full,
                cursor_blink: false,
                cursor_blink_time: Duration::from_millis(1000),
                cursor_blink_timeout: Duration::from_secs(5),
                animations: false,
                primary_paste: true,
                double_click: Duration::from_millis(300),
                drag_threshold: 12,
                button_layout: ":minimize,maximize,close".to_owned(),
                double_click_titlebar: TitlebarAction::Minimize,
                middle_click_titlebar: TitlebarAction::Lower,
                right_click_titlebar: TitlebarAction::None,
                input_methods: true,
            }
        );
    }

    // Exercises reading the input sources of the desktop: an IBus engine
    // among them asks for input methods, keyboard layouts alone do not,
    // and a value of another type takes GNOME's default, which has none.
    // Simulates GNOME's sources with a US layout alone, with a Japanese
    // engine added, with no source at all, and a malformed value.
    #[test]
    fn tells_whether_an_input_source_is_an_input_method() {
        let mut desktop = Desktop::default();
        // A keyboard layout alone needs no input method.
        let layout = sources(vec![("xkb", "us")]);
        assert_eq!(desktop.set(INPUT_SOURCES, "sources", &layout), Some(false));
        assert!(!desktop.input_methods);
        // An IBus engine among the sources does.
        let engine = sources(vec![("xkb", "us"), ("ibus", "mozc-jp")]);
        assert_eq!(desktop.set(INPUT_SOURCES, "sources", &engine), Some(true));
        assert!(desktop.input_methods);
        // No source at all, GNOME's default, needs none.
        let none = sources(Vec::new());
        assert_eq!(desktop.set(INPUT_SOURCES, "sources", &none), Some(true));
        assert!(!desktop.input_methods);
        // A value of another type takes the default.
        desktop.input_methods = true;
        let malformed = Variant::from("ibus");
        desktop.set(INPUT_SOURCES, "sources", &malformed);
        assert!(!desktop.input_methods);
    }

    // Exercises the settings that KDE's portal alone serves: they tell that
    // the desktop is Plasma, and whether KWin runs an input method, which
    // GNOME's input sources do not decide there.
    // Simulates Kubuntu, whose portal also serves the settings of GNOME, with
    // no input method, with one that the user then picks, and with an IBus
    // engine left in GNOME's sources by a session of GNOME.
    #[test]
    fn reads_the_input_method_of_plasma() {
        let serving = |available: bool| {
            let mut all = gnome();
            let keyboard = HashMap::from([
                ("available".to_owned(), variant(available)),
                ("enabled".to_owned(), variant(true)),
            ]);
            all.insert(VIRTUAL_KEYBOARD.to_owned(), keyboard);
            Desktop::read(&all)
        };
        // Without an input method rappel uses none, whatever GNOME's sources
        // hold, and the settings of GNOME still apply.
        let mut desktop = serving(false);
        assert!(desktop.plasma);
        assert!(!desktop.input_methods);
        assert_eq!(desktop.monospace_font, "Ubuntu Sans Mono 11");
        // The portal signals the one that the user picks.
        let picked = Variant::from(true);
        assert_eq!(
            desktop.set(VIRTUAL_KEYBOARD, "available", &picked),
            Some(true)
        );
        assert_eq!(desktop, serving(true));
        assert!(desktop.input_methods);
        // A change of GNOME's sources does not take it away.
        let layout = sources(vec![("xkb", "us")]);
        assert_eq!(desktop.set(INPUT_SOURCES, "sources", &layout), None);
        assert!(desktop.input_methods);
    }

    // Exercises the settings that the portal does not give.
    // Simulates a portal with no namespaces of GNOME, one that
    // lacks a key, and one that sends values of the wrong type or outside
    // their range.
    #[test]
    fn keeps_gnome_defaults_for_what_the_portal_lacks() {
        // Without any namespace every setting keeps GNOME's default.
        assert_eq!(Desktop::read(&HashMap::new()), Desktop::default());
        // A missing key keeps its default, and the others are read.
        let mut all = gnome();
        all.get_mut(INTERFACE)
            .unwrap()
            .remove("monospace-font-name");
        let desktop = Desktop::read(&all);
        assert_eq!(
            desktop.monospace_font,
            "Ubuntu Sans Mono, Adwaita Mono, Monospace 11"
        );
        assert_eq!(desktop.font, "Ubuntu Sans 11");
        // A value of the wrong type, an unknown name or a number out of
        // range takes the default.
        let interface = all.get_mut(INTERFACE).unwrap();
        interface.insert("font-name".to_owned(), variant(11i32));
        interface.insert("font-hinting".to_owned(), variant("extreme"));
        interface.insert("cursor-blink-time".to_owned(), variant(0i32));
        interface.insert("text-scaling-factor".to_owned(), variant(f64::NAN));
        let desktop = Desktop::read(&all);
        assert_eq!(desktop.font, "Ubuntu Sans, Adwaita Sans 11");
        assert_eq!(desktop.hinting, Hinting::Slight);
        assert_eq!(desktop.cursor_blink_time, Duration::from_millis(1200));
        assert_eq!(desktop.text_scaling, 1.0);
    }

    // Exercises the accent color of a portal that gives only its name.
    // Simulates Budgie, whose portal has the accent of GNOME's interface
    // settings and none in the appearance namespace: at the start, after a
    // change, with a name that rappel does not know; then GNOME, whose
    // portal signals a change under both names.
    #[test]
    fn takes_the_accent_by_its_name_where_the_portal_gives_no_color() {
        let mut all = gnome();
        all.get_mut(APPEARANCE).unwrap().remove("accent-color");
        // The name gives the color that libadwaita has for it.
        let mut desktop = Desktop::read(&all);
        assert_eq!(desktop.accent, Some([0x91, 0x41, 0xac]));
        // A change of the name changes the color.
        let green = Variant::from("green");
        assert_eq!(desktop.set(INTERFACE, "accent-color", &green), Some(true));
        assert_eq!(desktop.accent, Some([0x3a, 0x94, 0x4a]));
        // An unknown name takes the default, which is no accent.
        let unknown = Variant::from("brown");
        assert_eq!(desktop.set(INTERFACE, "accent-color", &unknown), Some(true));
        assert_eq!(desktop.accent, None);
        // Where the portal gives the color, a change of the name alone
        // changes nothing.
        let mut desktop = Desktop::read(&gnome());
        assert_eq!(desktop.set(INTERFACE, "accent-color", &green), None);
        assert_eq!(desktop.accent, Some([255, 128, 0]));
    }

    // Exercises the values of the appearance keys that the spec defines.
    // Simulates a portal that sends unknown values, which the spec reads as
    // no preference, and an accent outside the sRGB range, which it reads
    // as no accent.
    #[test]
    fn reads_unknown_appearance_values_as_no_preference() {
        let mut desktop = Desktop::read(&gnome());
        // An unknown color scheme, contrast or motion is no preference.
        assert_eq!(
            desktop.set(APPEARANCE, "color-scheme", &Variant::from(7u32)),
            Some(true)
        );
        assert_eq!(desktop.color_scheme, ColorScheme::NoPreference);
        assert_eq!(
            desktop.set(APPEARANCE, "contrast", &Variant::from(2u32)),
            Some(true)
        );
        assert!(!desktop.high_contrast);
        assert_eq!(
            desktop.set(APPEARANCE, "reduced-motion", &Variant::from(9u32)),
            Some(true)
        );
        assert!(!desktop.reduced_motion);
        // An accent outside the range is no accent.
        let outside = Variant::new((1.5, 0.0, 0.0));
        assert_eq!(
            desktop.set(APPEARANCE, "accent-color", &outside),
            Some(true)
        );
        assert_eq!(desktop.accent, None);
    }

    // Exercises reading a SettingChanged signal.
    // Simulates a signal with the arguments of the spec, the same signal
    // again, and one whose arguments have other types.
    #[test]
    fn reads_the_signals_of_changes() {
        let mut desktop = Desktop::default();
        // A signal with the spec's arguments changes the setting.
        let dark = Message::signal(PORTAL_PATH, SETTINGS, "SettingChanged")
            .build(&(APPEARANCE, "color-scheme", Variant::from(1u32)))
            .unwrap();
        assert_eq!(changed_setting(&mut desktop, &dark), Some(()));
        assert_eq!(desktop.color_scheme, ColorScheme::Dark);
        // The same signal again changes nothing.
        assert_eq!(changed_setting(&mut desktop, &dark), None);
        // A signal whose arguments have other types is skipped.
        let malformed = Message::signal(PORTAL_PATH, SETTINGS, "SettingChanged")
            .build(&(APPEARANCE, 1u32))
            .unwrap();
        assert_eq!(changed_setting(&mut desktop, &malformed), None);
        assert_eq!(
            desktop,
            Desktop {
                color_scheme: ColorScheme::Dark,
                ..Desktop::default()
            }
        );
    }

    // Exercises applying a change that the portal signals.
    // Simulates SettingChanged for a setting rappel reads, again with the
    // same value, for a key it does not read, and a value wrapped in a
    // second variant, as the deprecated Read returns it.
    #[test]
    fn applies_the_changes_it_reads() {
        let mut desktop = Desktop::default();
        // A new value changes the setting.
        let dark = Variant::from(1u32);
        assert_eq!(desktop.set(APPEARANCE, "color-scheme", &dark), Some(true));
        assert_eq!(desktop.color_scheme, ColorScheme::Dark);
        // The same value again changes nothing.
        assert_eq!(desktop.set(APPEARANCE, "color-scheme", &dark), Some(false));
        // A key that rappel does not read is skipped.
        assert_eq!(
            desktop.set(INTERFACE, "gtk-theme", &Variant::from("Yaru")),
            None
        );
        assert_eq!(
            desktop.set(INTERFACE, "color-scheme", &Variant::from("prefer-light")),
            None
        );
        assert_eq!(
            desktop,
            Desktop {
                color_scheme: ColorScheme::Dark,
                ..Desktop::default()
            }
        );
        // A value in a second variant is read through it.
        let wrapped = Variant::Variant(Box::new(Variant::from("Ubuntu Mono 13")));
        assert_eq!(
            desktop.set(INTERFACE, "monospace-font-name", &wrapped),
            Some(true)
        );
        assert_eq!(desktop.monospace_font, "Ubuntu Mono 13");
    }
}
