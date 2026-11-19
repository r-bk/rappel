mod about;
mod args;
mod bindings;
mod blink;
mod font;
mod frame;
mod io;
mod pointer;
mod settings;
mod strip;
mod toggle;
mod version;

mod errors {
    tighterror::include_errors!(errors);
}

use std::{
    ffi::OsString,
    io::Write,
    path::Path,
    process::ExitCode,
    time::{Duration, Instant},
};

use rappel_linux::{
    Claim, Desktop, Event, Forwarded, Name, Platform, PlatformOptions, PointerEvent, PointerKind,
    PointerShape, Request, Requests, Selection, Shortcut,
};
use rappel_pty::{Shell, Size};
use rappel_render::{Instance, Presented, RendererOptions, WindowRenderer};
use rappel_text::CellMetrics;
use rappel_ui::{FontSpec, Fonts, Rgba, Scene, StripView, TerminalView, Theme};
use rappel_vt::{Colors, CopyTarget, KeyAction, Snapshot, Terminal};

use crate::{
    about::About,
    args::{Command, Mode, Options},
    bindings::{Binding, Bindings},
    blink::Blink,
    errors::{Error, category, kind::*},
    frame::{Frame, Hit, MARGIN},
    io::Io,
    pointer::Pointer,
    settings::{DEFAULTS, FontSetting, Settings},
    strip::{Action, Strip},
    toggle::{Effect, Motion, Toggle},
};

const APP_ID: &str = "io.rbk.rappel";
const TITLE: &str = "rappel";
const RETRY: Duration = Duration::from_millis(16);
const FRAME_WAIT: Duration = Duration::from_millis(50);
const SYNC_TIMEOUT: Duration = Duration::from_secs(1);
const DESKTOP_WAIT: Duration = Duration::from_millis(500);
const HOTKEY: &str = "toggle";
const RASTER: &str = "RAPPEL_RASTER";
const HOTKEY_TRIGGER: &str = "F11";
const WINDOW_COLS: u32 = 80;
const WINDOW_ROWS: u32 = 24;
const MIN_COLS: u32 = 2;
const QUICK_EXIT: Duration = Duration::from_secs(1);
const USAGE: &str = "usage: rappel [--hidden | --window] [--config <path>]
       rappel toggle [--config <path>]
       rappel quit
       rappel config defaults";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sync {
    Off,
    Holding(Instant),
    Expired,
}

impl Sync {
    fn allows(&mut self, synchronized: bool, now: Instant) -> bool {
        *self = match (*self, synchronized) {
            (_, false) => Sync::Off,
            (Sync::Off, true) => Sync::Holding(now + SYNC_TIMEOUT),
            (Sync::Holding(until), true) if now >= until => Sync::Expired,
            (sync, true) => sync,
        };
        !matches!(self, Sync::Holding(_))
    }

    fn deadline(self) -> Option<Instant> {
        match self {
            Sync::Holding(until) => Some(until),
            Sync::Off | Sync::Expired => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterExit {
    Quit,
    GiveUp,
    Respawn,
}

fn main() -> ExitCode {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let result = Command::parse(&args).and_then(|command| match command {
        Command::Run(options) => start(&options),
        Command::Quit => quit(),
        Command::Defaults => print_defaults(),
    });
    match result {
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

fn print_defaults() -> Result<(), Error> {
    std::io::stdout()
        .write_all(DEFAULTS.as_bytes())
        .map_err(|error| {
            tracing::warn!(%error, "cannot print the default settings");
            WRITE_FAILED
        })?;
    Ok(())
}

fn start(options: &Options) -> Result<(), Error> {
    let config = options.config.as_deref();
    let request = match options.mode {
        Mode::Window => {
            let settings = Settings::load(config)?;
            return run(options, &settings, None, None);
        }
        Mode::Show => Some(Request::Show),
        Mode::Toggle => Some(Request::Toggle),
        Mode::Hidden => None,
    };
    let token = args::token(|name| std::env::var_os(name));
    if let Some(request) = request
        && forward(request, token.clone(), config)?
    {
        return Ok(());
    }
    let mut retried = false;
    let resident = loop {
        match rappel_linux::claim(APP_ID)? {
            Claim::Owner(requests, name) => break (requests, name),
            Claim::Taken => {
                let Some(request) = request else {
                    tracing::info!("another rappel runs, so this one exits");
                    return Ok(());
                };
                if forward(request, token.clone(), config)? {
                    return Ok(());
                }
                if std::mem::replace(&mut retried, true) {
                    tracing::warn!(
                        "the rappels that took the name quit before they took the command"
                    );
                    return RESIDENT_GONE.into();
                }
            }
        }
    };
    let settings = Settings::load(config)?;
    run(options, &settings, Some(resident), token)
}

fn forward(request: Request, token: Option<String>, config: Option<&Path>) -> Result<bool, Error> {
    match rappel_linux::forward(APP_ID, request, token)? {
        Forwarded::Done => {
            if let Some(path) = config {
                tracing::warn!(
                    path = %path.display(),
                    "the running rappel read its settings when it started, so it ignores --config"
                );
            }
            Ok(true)
        }
        Forwarded::NoResident => Ok(false),
    }
}

fn quit() -> Result<(), Error> {
    if rappel_linux::forward(APP_ID, Request::Quit, None)? == Forwarded::NoResident {
        tracing::info!("no rappel runs, so there is nothing to quit");
    }
    Ok(())
}

fn run(
    options: &Options,
    settings: &Settings,
    resident: Option<(Requests, Name)>,
    token: Option<String>,
) -> Result<(), Error> {
    let window = options.mode == Mode::Window;
    let hidden = options.mode == Mode::Hidden;
    let instance = Instance::default();
    let mut platform = Platform::connect(&PlatformOptions {
        app_id: APP_ID.to_owned(),
        title: TITLE.to_owned(),
        placement: settings.placement.clone(),
        window,
        hidden,
    })?;
    if let (Some(token), false) = (token, hidden) {
        platform.activate(token);
    }
    let asked = Instant::now();
    platform.follow_desktop()?;
    let mut renderer = WindowRenderer::new(
        &instance,
        RendererOptions::default(),
        platform.surface_handle()?,
    )?;
    tracing::info!(
        adapter = renderer.adapter_name(),
        software = renderer.is_software(),
        "the band is drawn by this GPU"
    );
    let alpha = if renderer.draws_translucent() {
        alpha(settings.opacity)
    } else {
        if settings.opacity < 1.0 {
            tracing::warn!(
                adapter = renderer.adapter_name(),
                "the GPU cannot draw a translucent background, so it stays opaque"
            );
        }
        u8::MAX
    };
    let mut opaque = alpha == u8::MAX;
    platform.set_opaque(opaque);
    let subpixel = renderer.draws_subpixel();
    let raster = args::raster(std::env::var_os(RASTER).as_deref());
    tracing::info!(?raster, "the text is drawn by this rasterizer");
    let desktop = match platform.first_desktop(asked + DESKTOP_WAIT)? {
        Some(desktop) => desktop,
        None => {
            tracing::info!(
                "the desktop's settings did not come within half a second, so rappel starts with GNOME's defaults"
            );
            Desktop::default()
        }
    };
    let (mut fonts, mut refused) = font::set_up_or(
        font::terminal(&desktop, &settings.font, subpixel),
        &font::terminal(&font::fallback(&desktop), &FontSetting::default(), subpixel),
        raster,
    )?;
    log_font(fonts.spec(), "the terminal draws this font");
    let (mut ui_fonts, mut ui_refused) = font::set_up_or(
        font::interface(&desktop),
        &font::interface(&font::fallback(&desktop)),
        raster,
    )?;
    log_font(
        ui_fonts.spec(),
        "the strip and the About window draw this font",
    );
    if window {
        let cell = fonts.cell(1.0)?;
        let height = WINDOW_ROWS * cell.height + StripView::height(1.0);
        platform.set_window_size(WINDOW_COLS * cell.width, height);
        let (min_width, min_height) = min_size(cell);
        platform.set_min_size(min_width, min_height);
        if renderer.draws_translucent() {
            platform.set_margin(MARGIN);
        }
    }
    let mut theme = settings.themes.pick(&desktop);
    let mut focused = false;
    let mut strip = window.then(|| StripView::new(TITLE, focused, theme.strip));
    let mut strip_input = Strip::new(desktop.double_click);
    let mut chrome: Option<PointerShape> = None;
    let mut colors = terminal_colors(&theme);
    let mut background = theme.palette.background;
    let mut about =
        (!window).then(|| About::new(version::about(TITLE), &theme, desktop.double_click));
    let mut view = TerminalView::new(theme.clone());
    let waker = platform.waker()?;
    if !window {
        platform.bind_hotkey(Shortcut {
            id: HOTKEY.to_owned(),
            description: "Show and hide rappel".to_owned(),
            trigger: HOTKEY_TRIGGER.to_owned(),
        })?;
    }
    let icon = match window {
        true => None,
        false => Some(platform.serve_icon(TITLE, !hidden)?),
    };
    let mut toggle = if hidden {
        Toggle::hidden()
    } else {
        Toggle::new()
    };
    toggle.set_motion(Motion::of(&desktop));
    let mut blink = Blink::new(&desktop);
    let mut blinked = true;
    view.set_focus(focused);
    let mut frame: Option<Frame> = None;
    let mut resized = false;
    let mut cells = None;
    let mut io: Option<Io> = None;
    let mut spawned = Instant::now();
    let mut respawn = false;
    if let (true, Some((width, height, scale))) = (hidden, platform.band_size()) {
        let estimate = Frame {
            width,
            height,
            scale,
            margin: 0,
            resizable: false,
            strip: false,
        };
        let grid = grid(&mut fonts, estimate)?;
        cells = Some(grid);
        let waker = waker.clone();
        io = Some(start_shell(grid, colors, focused, move || waker.wake())?);
        spawned = Instant::now();
    }
    let mut pointer = Pointer::new(desktop.double_click, desktop.primary_paste);
    let mut bindings = Bindings::default();
    let mut snapshot = Snapshot::default();
    let mut sync = Sync::Off;
    let mut visible = true;
    let mut pending = false;
    let mut awaited: Option<Instant> = None;
    let _name = match resident {
        Some((requests, name)) => {
            platform.serve(requests)?;
            Some(name)
        }
        None => None,
    };
    loop {
        let started = Instant::now();
        let deadline = sync.deadline().into_iter().chain(blink.deadline(started));
        let timeout = timeout(
            started,
            pending && awaited.is_none(),
            awaited,
            deadline.min(),
        );
        for event in platform.dispatch(timeout)? {
            match event {
                Event::Configure {
                    width,
                    height,
                    scale,
                    margin,
                    resizable,
                } => {
                    frame = Some(Frame {
                        width,
                        height,
                        scale,
                        margin,
                        resizable,
                        strip: strip.is_some(),
                    });
                    resized = true;
                    pending = true;
                }
                Event::Frame => awaited = None,
                Event::Focus(has) => {
                    let lost = focused && !has && frame.is_some();
                    focused = has;
                    if let Some(strip) = &mut strip {
                        strip.set_focus(has);
                    }
                    view.set_focus(has);
                    blink.set_focus(has, Instant::now());
                    if let Some(io) = &io {
                        io.set_focus(has);
                    }
                    pending = true;
                    if lost && settings.hide_on_focus_loss && !window {
                        let effect = toggle.request(Instant::now(), Request::Hide, focused, false);
                        if effect == Effect::Fade {
                            tracing::info!("the band lost the focus, so it hides");
                        }
                    }
                }
                Event::Close if window => return Ok(()),
                Event::Close => {
                    tracing::info!("the window of the band was asked to close, so the band hides");
                    let effect = toggle.request(Instant::now(), Request::Hide, focused, false);
                    pending |= effect == Effect::Fade;
                }
                Event::OpenAbout { token } => {
                    let opened = about
                        .as_mut()
                        .map(|about| about.open(&mut platform, &mut ui_fonts, token));
                    if let Some(Err(error)) = opened {
                        tracing::warn!(%error, "the About window cannot be laid out");
                    }
                }
                Event::Desktop(desktop) => {
                    toggle.set_motion(Motion::of(&desktop));
                    blink.set_desktop(&desktop, Instant::now());
                    pointer.set_clicks(desktop.double_click, desktop.primary_paste);
                    strip_input.set_double_click(desktop.double_click);
                    if let Some(about) = &mut about {
                        about.set_double_click(desktop.double_click);
                    }
                    let picked = settings.themes.pick(&desktop);
                    if picked != theme {
                        tracing::info!(
                            scheme = ?picked.scheme,
                            "rappel takes the colors of the desktop's new style or accent"
                        );
                        theme = picked;
                        colors = terminal_colors(&theme);
                        background = theme.palette.background;
                        view.set_theme(theme.clone());
                        if let Some(strip) = &mut strip {
                            strip.set_colors(theme.strip);
                        }
                        if let Some(io) = &io {
                            io.set_colors(colors);
                        }
                        let recolored = about
                            .as_mut()
                            .map(|about| about.set_theme(&mut platform, &mut ui_fonts, &theme));
                        if let Some(Err(error)) = recolored {
                            tracing::warn!(%error, "the About window cannot be drawn");
                        }
                        pending = true;
                    }
                    let scale = frame.map_or(1.0, |frame| frame.scale);
                    let wanted = font::terminal(&desktop, &settings.font, subpixel);
                    if font::change(&mut fonts, &mut refused, wanted, raster, scale) {
                        log_font(fonts.spec(), "the terminal takes the desktop's new font");
                        resized = true;
                        pending = true;
                        if let (true, Ok(cell)) = (window, fonts.cell(1.0)) {
                            let (min_width, min_height) = min_size(cell);
                            platform.set_min_size(min_width, min_height);
                        }
                    }
                    let wanted = font::interface(&desktop);
                    if font::change(&mut ui_fonts, &mut ui_refused, wanted, raster, scale) {
                        log_font(
                            ui_fonts.spec(),
                            "the strip and the About window take the desktop's new font",
                        );
                        pending = true;
                        let refitted = about
                            .as_mut()
                            .map(|about| about.set_fonts(&mut platform, &mut ui_fonts));
                        if let Some(Err(error)) = refitted {
                            tracing::warn!(%error, "the About window cannot be drawn");
                        }
                    }
                }
                Event::About(event) => {
                    let handled = about
                        .as_mut()
                        .map(|about| about.handle(&mut platform, &mut ui_fonts, event));
                    if let Some(Err(error)) = handled {
                        tracing::warn!(%error, "the About window cannot be drawn");
                    }
                }
                Event::Request {
                    request: Request::Quit,
                    ..
                } => {
                    tracing::info!("rappel quits, as asked");
                    return Ok(());
                }
                Event::Request { request, token } => {
                    let effect = toggle.request(Instant::now(), request, focused, token.is_some());
                    match effect {
                        Effect::Map | Effect::Activate => {
                            platform.map();
                            if let Some(token) = token {
                                platform.activate(token);
                            }
                        }
                        Effect::Remap if frame.is_none() => {}
                        Effect::Remap => {
                            platform.unmap();
                            frame = None;
                            platform.map();
                        }
                        Effect::Fade => pending = true,
                        Effect::Nothing => {}
                    }
                }
                Event::Key(event) => {
                    let Some(io) = &io else {
                        continue;
                    };
                    if matches!(event.action, KeyAction::Press | KeyAction::Repeat) {
                        blink.key(Instant::now());
                    }
                    match bindings.take(&event) {
                        Some(Binding::Copy) => {
                            let text = io.update(|terminal, _| terminal.selection_text());
                            if let Some(text) = text.filter(|text| !text.is_empty()) {
                                platform.copy(Selection::Clipboard, text);
                            }
                        }
                        Some(Binding::Paste) => platform.paste(Selection::Clipboard),
                        Some(Binding::Held) => {}
                        None => pending |= io.send_key(&event),
                    }
                }
                Event::Pointer(event) => {
                    let leave = event.kind == PointerKind::Leave;
                    let held = strip_input.holds() || pointer.holds();
                    let hit = frame.map_or(
                        Hit {
                            content: true,
                            ..Hit::default()
                        },
                        |frame| frame.hit(&event, held),
                    );
                    if let (Some(edge), true) = (hit.edge, hit.resize) {
                        platform.start_resize(edge);
                    }
                    let edge = hit.edge.map(PointerShape::Resize);
                    if !hit.content {
                        chrome = Some(edge.unwrap_or(PointerShape::Arrow));
                        platform.set_pointer_shape(pointer_shape(chrome, pointer.tracking()));
                        continue;
                    }
                    let on_strip =
                        !leave && (strip_input.holds() || pointer.above_terminal(&event));
                    if let (Some(frame), true) = (frame, strip.is_some() && (on_strip || leave)) {
                        let (left, top) = frame.strip_origin();
                        let local = PointerEvent {
                            x: event.x - left,
                            y: event.y - top,
                            ..event
                        };
                        match strip_input.handle(&local, Instant::now(), frame.close_button()) {
                            Some(Action::Move) => platform.start_move(),
                            Some(Action::ToggleMaximized) => platform.toggle_maximized(),
                            Some(Action::Menu { x, y }) => {
                                platform.show_window_menu(x + left, y + top);
                            }
                            Some(Action::Close) => return Ok(()),
                            None => {}
                        }
                    }
                    chrome = edge.or(on_strip.then_some(PointerShape::Arrow));
                    platform.set_pointer_shape(pointer_shape(chrome, pointer.tracking()));
                    if on_strip {
                        continue;
                    }
                    if pointer.without_terminal(&event) {
                        continue;
                    }
                    if let Some(io) = &io {
                        let (outcome, tracking) = io.update(|terminal, input| {
                            let outcome = pointer.handle(&event, Instant::now(), terminal, input);
                            (outcome, terminal.mouse_tracking())
                        });
                        pending |= outcome.redraw;
                        platform.set_pointer_shape(pointer_shape(chrome, tracking));
                        if let Some(text) = outcome.copy {
                            platform.copy(Selection::Primary, text);
                        }
                        if outcome.paste {
                            platform.paste(Selection::Primary);
                        }
                    }
                }
                Event::Paste(text) => {
                    if let Some(io) = &io {
                        pending |= io.paste(&text);
                    }
                }
                Event::Wake => {
                    if let Some(io) = &io {
                        let state = io.state()?;
                        if let (Some(status), false) = (state.exited, respawn) {
                            match after_exit(window, spawned.elapsed()) {
                                AfterExit::Quit => {
                                    tracing::info!(%status, "the shell exited, so rappel exits");
                                    return Ok(());
                                }
                                AfterExit::GiveUp => {
                                    tracing::warn!(
                                        %status,
                                        "the shell exited within a second of its start, so rappel exits rather than start it again"
                                    );
                                    return SHELL_EXITS_AT_ONCE.into();
                                }
                                AfterExit::Respawn => {
                                    tracing::info!(
                                        %status,
                                        "the shell exited, so the band hides and a new shell starts"
                                    );
                                    let effect = toggle.request(
                                        Instant::now(),
                                        Request::Hide,
                                        focused,
                                        false,
                                    );
                                    pending |= effect == Effect::Fade;
                                    respawn = true;
                                }
                            }
                        }
                        pending |= state.damaged;
                        pointer.set_tracking(state.tracking);
                        platform.set_pointer_shape(pointer_shape(chrome, state.tracking));
                        for event in state.events {
                            match event {
                                rappel_vt::Event::Copy { target, text } => {
                                    copy(&mut platform, focused, target, text);
                                }
                                rappel_vt::Event::Title(title) => {
                                    if let Some(strip) = &mut strip {
                                        strip.set_title(&title);
                                        platform.set_title(&title);
                                        pending = true;
                                    }
                                }
                                rappel_vt::Event::WorkingDirectory { .. } => {}
                            }
                        }
                    }
                }
            }
        }
        if let (true, Some(frame)) = (std::mem::take(&mut resized), frame) {
            let cell = fonts.cell(frame.scale)?;
            pointer.set_cell((cell.width, cell.height), frame.scale);
            pointer.set_origin(frame.terminal_origin());
            let grid = grid(&mut fonts, frame)?;
            if cells.replace(grid) != Some(grid) {
                match &io {
                    Some(io) => io.resize(grid.cols, grid.rows),
                    None => {
                        let waker = waker.clone();
                        io = Some(start_shell(grid, colors, focused, move || waker.wake())?);
                        spawned = Instant::now();
                    }
                }
            }
        }
        let now = Instant::now();
        if awaited.is_some_and(|at| now >= at + FRAME_WAIT) {
            awaited = None;
        }
        if toggle.step(now) {
            pending = true;
        }
        let shown = !toggle.is_hidden();
        if shown != visible {
            visible = shown;
            if let Some(io) = &io {
                io.set_visible(visible);
            }
            if let Some(icon) = &icon {
                icon.set_shown(visible);
            }
        }
        blink.set_shown(visible, now);
        if blink.cursor_shown(now) != blinked {
            pending = true;
        }
        if sync.deadline().is_some_and(|until| now >= until) {
            pending = true;
        }
        if !visible {
            pending = false;
        }
        if toggle.is_cleared() && awaited.is_none() {
            platform.unmap();
            frame = None;
            toggle.unmapped();
        }
        if let (true, false, Some(grid)) = (respawn, toggle.is_hiding(), cells) {
            let shown = !toggle.is_hidden();
            let waker = waker.clone();
            let shell = start_shell(grid, colors, focused, move || waker.wake())?;
            shell.set_visible(shown);
            io = Some(shell);
            spawned = Instant::now();
            respawn = false;
            pending |= shown;
        }
        if let (true, Some(drawn), true, None) = (toggle.faded_out(now), frame, pending, awaited) {
            if opaque {
                platform.set_opaque(false);
                opaque = false;
            }
            platform.request_frame();
            if renderer.present(&cleared(drawn, background))? == Presented::Skipped {
                tracing::info!(
                    "the empty frame of the hide was skipped, so the next show may start with the band as it was"
                );
            }
            pending = false;
            awaited = Some(now);
            toggle.cleared();
            continue;
        }
        let (Some(io), Some(frame), true, None) = (&io, frame, pending, awaited) else {
            continue;
        };
        if !io.snapshot(&mut snapshot, |synchronized| sync.allows(synchronized, now)) {
            pending = false;
            continue;
        }
        blink.set_cursor(blink::Cursor::of(&snapshot), now);
        blinked = blink.cursor_shown(now);
        view.set_cursor_shown(blinked);
        let level = toggle.level(now);
        let wanted = alpha == u8::MAX && level == 1.0;
        if wanted != opaque {
            platform.set_opaque(wanted);
            opaque = wanted;
        }
        let scale = frame.scale;
        let terminal = frame.terminal();
        let mut scene = view.scene(&snapshot, &mut fonts, scale, frame.device(), terminal)?;
        if let (Some(strip), Some(area)) = (&mut strip, frame.strip()) {
            let row = strip.row(&mut ui_fonts, scale, (area.x, area.y), area.width)?;
            scene.strips.push(row);
        }
        scene.body = (frame.margin > 0).then(|| frame.body());
        scene.background.a = alpha;
        scene.opacity = toggle.opacity(now) as f32;
        scene.zoom = toggle.zoom(now) as f32;
        platform.request_frame();
        pending = renderer.present(&scene)? == Presented::Skipped;
        if !pending {
            awaited = Some(now);
        }
    }
}

fn start_shell(
    grid: Size,
    colors: Colors,
    focused: bool,
    waker: impl Fn() + Send + 'static,
) -> Result<Io, Error> {
    let mut terminal = Terminal::new(grid.cols, grid.rows);
    terminal.set_colors(colors);
    terminal.set_focus(focused);
    let size = Size {
        cols: terminal.cols(),
        rows: terminal.rows(),
    };
    let shell = Shell::spawn(std::env::vars_os(), size)?;
    tracing::info!(
        pid = shell.pid(),
        cols = size.cols,
        rows = size.rows,
        "the shell started"
    );
    Io::start(shell, terminal, waker)
}

fn log_font(spec: &FontSpec, message: &str) {
    tracing::info!(
        family = spec.family,
        points = spec.points,
        dpi = spec.dpi,
        weight = spec.regular.0,
        antialias = ?spec.antialias,
        hint_style = ?spec.hint_style,
        "{message}"
    );
}

fn terminal_colors(theme: &Theme) -> Colors {
    Colors {
        foreground: rgb(theme.palette.foreground),
        background: rgb(theme.palette.background),
        scheme: theme.scheme,
    }
}

fn after_exit(window: bool, lived: Duration) -> AfterExit {
    if window {
        AfterExit::Quit
    } else if lived < QUICK_EXIT {
        AfterExit::GiveUp
    } else {
        AfterExit::Respawn
    }
}

fn cleared(frame: Frame, background: Rgba) -> Scene<'static> {
    let (width, height) = frame.device();
    Scene {
        width,
        height,
        background: Rgba { a: 0, ..background },
        ..Scene::default()
    }
}

fn min_size(cell: CellMetrics) -> (u32, u32) {
    (
        (MIN_COLS * cell.width).max(StripView::min_width(1.0)),
        StripView::height(1.0) + cell.height,
    )
}

fn grid(fonts: &mut Fonts, frame: Frame) -> Result<Size, Error> {
    let cell = fonts.cell(frame.scale)?;
    let terminal = frame.terminal();
    let count = |pixels: u32, cell: u32| u16::try_from(pixels / cell.max(1)).unwrap_or(u16::MAX);
    Ok(Size {
        cols: count(terminal.width, cell.width),
        rows: count(terminal.height, cell.height),
    })
}

fn copy(platform: &mut Platform, focused: bool, target: CopyTarget, text: String) {
    if !focused {
        tracing::info!(
            "a program wrote the clipboard while rappel had no focus, so rappel drops it"
        );
        return;
    }
    let selection = match target {
        CopyTarget::Clipboard => Selection::Clipboard,
        CopyTarget::Primary => Selection::Primary,
    };
    platform.copy(selection, text);
}

fn pointer_shape(chrome: Option<PointerShape>, tracking: bool) -> PointerShape {
    match chrome {
        Some(shape) => shape,
        None if tracking => PointerShape::Arrow,
        None => PointerShape::Text,
    }
}

fn alpha(opacity: f64) -> u8 {
    (opacity * f64::from(u8::MAX)).round() as u8
}

fn rgb(color: Rgba) -> [u8; 3] {
    [color.r, color.g, color.b]
}

fn timeout(
    now: Instant,
    retry: bool,
    awaited: Option<Instant>,
    deadline: Option<Instant>,
) -> Option<Duration> {
    [
        retry.then_some(RETRY),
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

    use super::*;

    // Exercises how long synchronized output holds frames back.
    // Simulates a program that sets mode 2026 and resets it within the
    // timeout, and one that keeps it set past the timeout.
    #[test]
    fn holds_frames_during_synchronized_output_until_a_timeout() {
        let start = Instant::now();
        let mut sync = Sync::Off;
        // Without the mode, every frame is drawn.
        assert!(sync.allows(false, start));
        assert_eq!(sync.deadline(), None);
        // Setting the mode holds frames until the timeout.
        assert!(!sync.allows(true, start));
        assert_eq!(sync.deadline(), Some(start + SYNC_TIMEOUT));
        assert!(!sync.allows(true, start + SYNC_TIMEOUT / 2));
        // Resetting the mode draws at once.
        assert!(sync.allows(false, start + SYNC_TIMEOUT / 2));
        assert_eq!(sync, Sync::Off);
        // A mode kept set past the timeout no longer holds frames, until
        // it is reset and set again.
        let later = start + SYNC_TIMEOUT;
        assert!(!sync.allows(true, later));
        assert!(sync.allows(true, later + SYNC_TIMEOUT));
        assert!(sync.allows(true, later + SYNC_TIMEOUT * 3));
        assert_eq!(sync.deadline(), None);
        assert!(sync.allows(false, later + SYNC_TIMEOUT * 3));
        assert!(!sync.allows(true, later + SYNC_TIMEOUT * 4));
    }

    // Exercises how long the main loop waits for its next event.
    // Simulates a frame to retry, a frame callback awaited and the end of
    // synchronized output.
    #[test]
    fn waits_for_the_nearest_deadline() {
        let now = Instant::now();
        // Nothing to wait for waits for events alone.
        assert_eq!(timeout(now, false, None, None), None);
        // A frame to retry comes back soon.
        assert_eq!(timeout(now, true, None, None), Some(RETRY));
        // An awaited frame callback is waited for at most FRAME_WAIT.
        let awaited = Some(now - Duration::from_millis(10));
        assert_eq!(
            timeout(now, false, awaited, None),
            Some(FRAME_WAIT - Duration::from_millis(10))
        );
        // The nearest of them wins, and a past deadline is due now.
        assert_eq!(
            timeout(now, true, awaited, Some(now + Duration::from_millis(5))),
            Some(Duration::from_millis(5))
        );
        assert_eq!(
            timeout(now, false, None, Some(now - RETRY)),
            Some(Duration::ZERO)
        );
    }

    // Exercises what rappel does when the shell exits.
    // Simulates a shell that exits in window mode, in the band after a
    // while, and in the band within a second of its start, as a shell that
    // cannot start does.
    #[test]
    fn starts_a_new_shell_in_the_band_unless_it_exits_at_once() {
        let long = Duration::from_secs(60);
        // Window mode ends with its shell, however long it ran.
        assert_eq!(after_exit(true, long), AfterExit::Quit);
        assert_eq!(after_exit(true, Duration::ZERO), AfterExit::Quit);
        // The band starts a new shell after one that ran a second or more.
        assert_eq!(after_exit(false, long), AfterExit::Respawn);
        assert_eq!(after_exit(false, QUICK_EXIT), AfterExit::Respawn);
        // A shell that exits within a second is not started again.
        let quick = QUICK_EXIT - Duration::from_millis(1);
        assert_eq!(after_exit(false, quick), AfterExit::GiveUp);
    }

    // Exercises the alpha of the background of the band.
    // Simulates the opacity setting at both ends and at 80 percent.
    #[test]
    fn turns_the_opacity_into_an_alpha() {
        assert_eq!(alpha(0.0), 0);
        assert_eq!(alpha(0.8), 204);
        assert_eq!(alpha(1.0), u8::MAX);
    }

    fn data(path: &str) -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("data")
                .join(path),
        )
        .unwrap()
    }

    // Exercises the desktop file that comes with rappel.
    // Simulates GNOME matching the window's app ID with the file's name,
    // and GIO reading the file's keys: it activates rappel over D-Bus with
    // a token, and lists its actions.
    #[test]
    fn has_a_desktop_file_named_after_the_app_id() {
        // The file is named after the app ID.
        let text = data(&format!("{APP_ID}.desktop"));
        // It describes an application that runs the rappel binary.
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "[Desktop Entry]");
        assert!(lines.contains(&"Type=Application"));
        assert!(lines.contains(&"Exec=rappel"));
        // It names the icons, which are named after the app ID too.
        assert!(lines.contains(&format!("Icon={APP_ID}").as_str()));
        // GIO calls the running rappel, with a token, rather than start one.
        assert!(lines.contains(&"DBusActivatable=true"));
        assert!(lines.contains(&"StartupNotify=true"));
        // Each action runs the command of its name.
        assert!(lines.contains(&"Actions=toggle;quit;"));
        for action in ["toggle", "quit"] {
            let group = format!("[Desktop Action {action}]");
            let at = lines.iter().position(|line| *line == group).unwrap();
            let exec = format!("Exec=rappel {action}");
            assert!(lines[at..].iter().take(3).any(|line| *line == exec));
        }
    }

    // Exercises the icons that come with rappel.
    // Simulates GNOME looking up an icon by the app ID, in its full form for
    // the app grid and the dock, and in its symbolic form for the top bar.
    #[test]
    fn has_icons_named_after_the_app_id() {
        // Both icons are SVG files named after the app ID.
        for name in [
            format!("icons/{APP_ID}.svg"),
            format!("icons/{APP_ID}-symbolic.svg"),
        ] {
            assert!(data(&name).starts_with("<svg "), "{name}");
        }
    }

    // Exercises the D-Bus service file and the user unit that come with
    // rappel.
    // Simulates the session bus starting rappel for a call to its name,
    // through systemd where the bus can, and systemd starting rappel with
    // the session.
    #[test]
    fn starts_hidden_from_the_bus_and_the_unit() {
        // The service file names the app ID, starts rappel hidden, and
        // names the unit.
        let service = data(&format!("dbus-1/{APP_ID}.service"));
        let lines: Vec<&str> = service.lines().collect();
        assert_eq!(lines[0], "[D-BUS Service]");
        assert!(lines.contains(&format!("Name={APP_ID}").as_str()));
        assert!(lines.contains(&"Exec=/usr/bin/rappel --hidden"));
        let unit = format!("app-{APP_ID}.service");
        assert!(lines.contains(&format!("SystemdService={unit}").as_str()));
        // The unit of that name starts rappel hidden, counts it started
        // once it owns the name, and comes and goes with the session.
        let text = data(&format!("systemd/{unit}"));
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.contains(&"Type=dbus"));
        assert!(lines.contains(&format!("BusName={APP_ID}").as_str()));
        assert!(lines.contains(&"ExecStart=/usr/bin/rappel --hidden"));
        assert!(lines.contains(&"PartOf=graphical-session.target"));
        assert!(lines.contains(&"After=graphical-session.target"));
        assert!(lines.contains(&"AssertEnvironment=WAYLAND_DISPLAY"));
        assert!(lines.contains(&"WantedBy=graphical-session.target"));
    }
}
