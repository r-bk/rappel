mod args;
mod grid;

mod errors {
    tighterror::include_errors!(errors);
}

use std::{process::ExitCode, time::Duration};

use rappel_linux::{Event, Platform, PlatformOptions};
use rappel_render::{Presented, RendererOptions, WindowRenderer};

use crate::{
    args::Options,
    errors::{Error, category},
    grid::Grid,
};

const APP_ID: &str = "io.rbk.rappel";
const BAND_HEIGHT: f64 = 0.5;
const RETRY: Duration = Duration::from_millis(16);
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
                Event::Frame => {}
                Event::Close => return Ok(()),
            }
        }
        if let (true, Some((width, height, scale))) = (pending, size) {
            let scene = grid.scene(width, height, scale)?;
            pending = renderer.present(&scene)? == Presented::Skipped;
        }
    }
}
