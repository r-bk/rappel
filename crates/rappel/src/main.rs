mod args;
mod grid;

mod errors {
    tighterror::include_errors!(errors);
}

use std::{process::ExitCode, time::Duration};

use rappel_linux::{Event, Platform, PlatformOptions, Shortcut};
use rappel_render::{Presented, RendererOptions, WindowRenderer};

use crate::{
    args::Options,
    errors::{Error, category},
    grid::Grid,
};

const APP_ID: &str = "io.rbk.rappel";
const BAND_HEIGHT: f64 = 0.5;
const RETRY: Duration = Duration::from_millis(16);
const HOTKEY: &str = "toggle";
const HOTKEY_TRIGGER: &str = "F12";
const USAGE: &str = "usage: rappel [--opacity <0 to 1>]";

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
    platform.set_opaque(alpha == u8::MAX);
    let mut grid = Grid::new(alpha, renderer.draws_subpixel())?;
    platform.bind_hotkey(Shortcut {
        id: HOTKEY.to_owned(),
        description: "Show and hide rappel".to_owned(),
        trigger: HOTKEY_TRIGGER.to_owned(),
    })?;
    let mut size = None;
    let mut pending = false;
    loop {
        for event in platform.dispatch(pending.then_some(RETRY))? {
            match event {
                Event::Configure {
                    width,
                    height,
                    scale,
                } => {
                    size = Some((width, height, scale));
                    pending = true;
                }
                Event::Frame | Event::Focus(_) => {}
                Event::Close => return Ok(()),
                Event::Hotkey { token: Some(token) } => platform.activate(token),
                Event::Hotkey { token: None } => {
                    tracing::info!("the hotkey came without an activation token");
                }
            }
        }
        if let (true, Some((width, height, scale))) = (pending, size) {
            let scene = grid.scene(width, height, scale)?;
            pending = renderer.present(&scene)? == Presented::Skipped;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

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
