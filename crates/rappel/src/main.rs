mod args;
mod grid;
mod toggle;

mod errors {
    tighterror::include_errors!(errors);
}

use std::{
    process::ExitCode,
    time::{Duration, Instant},
};

use rappel_linux::{Event, Platform, PlatformOptions, Shortcut};
use rappel_render::{Presented, RendererOptions, WindowRenderer};
use rappel_vt::{KeyAction, KeyEvent, Mods};

use crate::{
    args::Options,
    errors::{Error, category},
    grid::Grid,
    toggle::{MAP, Step, Toggle, UNMINIMIZE},
};

const APP_ID: &str = "io.rbk.rappel";
const BAND_HEIGHT: f64 = 0.5;
const RETRY: Duration = Duration::from_millis(16);
const FRAME_WAIT: Duration = Duration::from_millis(50);
const HOTKEY: &str = "toggle";
const HOTKEY_TRIGGER: &str = "F11";
const USAGE: &str = "usage: rappel [--opacity <0 to 1>] [--remap] [--monitor <connector>]";

fn main() -> ExitCode {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    match Options::parse(&args).and_then(|options| run(&options)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rappel: {e}");
            if e.category() == category::ARGS {
                eprintln!("{USAGE}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(options: &Options) -> Result<(), Error> {
    let mut platform = Platform::connect(&PlatformOptions {
        app_id: APP_ID.to_owned(),
        title: "rappel".to_owned(),
        band_height: BAND_HEIGHT,
        monitor: options.monitor.clone(),
    })?;
    let mut renderer = WindowRenderer::new(RendererOptions::default(), platform.band_handle()?)?;
    tracing::info!(
        adapter = renderer.adapter_name(),
        software = renderer.is_software(),
        "the band is drawn by this GPU"
    );
    let alpha = if renderer.draws_translucent() {
        grid::alpha(options.opacity)
    } else {
        if options.opacity < 1.0 {
            tracing::warn!(
                adapter = renderer.adapter_name(),
                "the GPU cannot draw a translucent band, so it stays opaque"
            );
        }
        u8::MAX
    };
    let mut opaque = alpha == u8::MAX;
    platform.set_opaque(opaque);
    let mut grid = Grid::new(alpha, renderer.draws_subpixel())?;
    platform.bind_hotkey(Shortcut {
        id: HOTKEY.to_owned(),
        description: "Show and hide rappel".to_owned(),
        trigger: HOTKEY_TRIGGER.to_owned(),
    })?;
    let mut toggle = Toggle::new(if options.remap { MAP } else { UNMINIMIZE });
    let mut focused = false;
    let mut size = None;
    let mut pending = false;
    let mut awaited: Option<Instant> = None;
    loop {
        let timeout = timeout(Instant::now(), pending, awaited, toggle.deadline());
        for event in platform.dispatch(timeout)? {
            match event {
                Event::Configure {
                    width,
                    height,
                    scale,
                } => {
                    size = Some((width, height, scale));
                    pending = true;
                }
                Event::Frame => awaited = None,
                Event::Focus(has) => {
                    focused = has;
                    toggle.focus(Instant::now(), has);
                }
                Event::Close => return Ok(()),
                Event::Hotkey { token: Some(token) } => {
                    if toggle.hotkey(Instant::now(), focused) {
                        platform.map();
                        platform.activate(token);
                    }
                }
                Event::Key(event) => {
                    if typed(&event).is_some_and(|text| grid.type_text(text)) {
                        pending = true;
                    }
                }
                Event::Hotkey { token: None } => {
                    tracing::info!(
                        "the hotkey came without an activation token, so rappel ignores it"
                    );
                }
                Event::Wake => {}
            }
        }
        let now = Instant::now();
        let mut animated = false;
        if awaited.is_none_or(|at| now >= at + FRAME_WAIT) {
            awaited = None;
            match toggle.step(now) {
                Step::Idle => {}
                Step::Draw => {
                    pending = true;
                    animated = true;
                }
                Step::Hide if options.remap => platform.unmap(),
                Step::Hide => platform.minimize(),
            }
        }
        if toggle.is_hidden() {
            pending = false;
        }
        if let (true, Some((width, height, scale))) = (pending, size) {
            let level = toggle.level(now);
            let wanted = alpha == u8::MAX && level == 1.0;
            if wanted != opaque {
                platform.set_opaque(wanted);
                opaque = wanted;
            }
            if animated {
                platform.request_frame();
                awaited = Some(now);
            }
            let scene = grid.scene(width, height, scale, level)?;
            pending = renderer.present(&scene)? == Presented::Skipped;
        }
    }
}

fn typed(event: &KeyEvent) -> Option<&str> {
    let command = [Mods::CTRL, Mods::ALT, Mods::SUPER, Mods::HYPER, Mods::META]
        .into_iter()
        .any(|m| event.mods.contains(m) && !event.consumed.contains(m));
    (event.action != KeyAction::Release && !command).then_some(event.text.as_str())
}

fn timeout(
    now: Instant,
    pending: bool,
    awaited: Option<Instant>,
    deadline: Option<Instant>,
) -> Option<Duration> {
    [
        pending.then_some(RETRY),
        awaited.map(|at| (at + FRAME_WAIT).saturating_duration_since(now)),
        deadline.map(|at| at.saturating_duration_since(now)),
    ]
    .into_iter()
    .flatten()
    .min()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rappel_vt::Key;

    use super::*;

    // Exercises which keys the sample takes the text of.
    // Simulates presses, repeats and releases, with and without modifiers
    // that the layout did not consume.
    #[test]
    fn types_the_text_of_keys_without_commands() {
        let key = |action, mods, consumed, text: &str| KeyEvent {
            key: Key::Char('a'),
            action,
            mods,
            consumed,
            text: text.to_owned(),
            base: Some('a'),
        };
        let none = Mods::default();
        // Presses and repeats give their text, releases none.
        assert_eq!(typed(&key(KeyAction::Press, none, none, "a")), Some("a"));
        assert_eq!(typed(&key(KeyAction::Repeat, none, none, "a")), Some("a"));
        assert_eq!(typed(&key(KeyAction::Release, none, none, "a")), None);
        // Shift and the locks leave the text as it is.
        let shift = Mods::SHIFT | Mods::CAPS_LOCK;
        assert_eq!(typed(&key(KeyAction::Press, shift, none, "A")), Some("A"));
        // Ctrl, Alt, Super, Hyper and Meta make a command of the key.
        for command in [Mods::CTRL, Mods::ALT, Mods::SUPER, Mods::HYPER, Mods::META] {
            assert_eq!(typed(&key(KeyAction::Press, command, none, "a")), None);
        }
        // A modifier that the layout consumed to give the text does not.
        let alt = key(KeyAction::Press, Mods::ALT, Mods::ALT, "\u{e5}");
        assert_eq!(typed(&alt), Some("\u{e5}"));
    }

    // Exercises the desktop file that comes with rappel.
    // Simulates GNOME matching the window's app ID with the file's name,
    // and reading the file's keys.
    #[test]
    fn has_a_desktop_file_named_after_the_app_id() {
        // The file is named after the app ID.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data")
            .join(format!("{APP_ID}.desktop"));
        let text = std::fs::read_to_string(path).unwrap();
        // It describes an application that runs the rappel binary.
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "[Desktop Entry]");
        assert!(lines.contains(&"Type=Application"));
        assert!(lines.contains(&"Exec=rappel"));
    }
}
