mod about;
mod args;
mod bindings;
mod blink;
mod budgie;
mod busy;
mod claude;
mod clicks;
mod closing;
mod copying;
mod drops;
mod finder;
mod font;
mod frame;
mod install;
mod io;
mod layout;
mod links;
mod logging;
mod marks;
mod moves;
mod notices;
mod pane;
mod pick;
mod pointer;
mod report;
mod resume;
mod sampling;
mod session;
mod settings;
mod shell;
mod slowness;
mod strip;
mod sysmon;
mod tab;
mod terminfo;
mod themes;
mod tips;
mod toggle;
mod version;

mod errors {
    tighterror::include_errors!(errors);
}

use std::{
    collections::VecDeque,
    ffi::OsString,
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant},
};

use clap::{CommandFactory, Parser};
use rappel_linux::{
    Anchor, Caret, Claim, Desktop, Event, Forwarded, InputPurpose, Name, Platform, PlatformOptions,
    PointerKind, PointerShape, Preedit, Request, Requests, Scopes, Selection, Shortcut, TextInput,
    TitlebarAction, Waker, Watch,
};
use rappel_render::{Acquired, Instance, RendererOptions, WindowRenderer};
use rappel_store::{SavedPane, Session, Store, TabId};
use rappel_sysmon::LinuxSampler;
use rappel_text::CellMetrics;
use rappel_ui::{
    Area, Control, ControlsView, FontSpec, Fonts, FrameStyle, ListAnchor, ListHit, Mark,
    MenuAnchor, MenuHit, MenuItem, MonitorSide, MonitorView, NameAnchor, QuestionHit, Rect,
    Response, Rgba, Row, Scene, SearchHit, TabBarView, TabHit, TabListView, TabMenuView,
    TabNameView, Theme, WINDOW_MARGIN, WINDOW_RADIUS, WindowState,
};
use rappel_vt::{
    Colors, CopyTarget, Key, KeyAction, ModifierKey, Mods, MouseButton, PointerName, Snapshot,
};

use crate::{
    about::About,
    args::{ClaudeCommand, Cli, Command, ConfigCommand, Options, TerminfoCommand},
    bindings::{
        Binding, Bindings, ListKey, QuestionKey, Taken, list_key, question_key, scroll, search_key,
    },
    blink::Blink,
    clicks::TabClicks,
    closing::{Answer, Closer, Closing, busy_panes},
    copying::Copier,
    errors::{CommandError, Error, kind::*},
    finder::Finder,
    frame::{Bar, Frame, Hit, Lined, Panel, REACH, padded},
    io::{Grid, Restored},
    layout::{Direction, Side},
    links::Linker,
    logging::Logging,
    marks::Spin,
    moves::Moves,
    notices::Notices,
    pane::{Launch, Pane},
    pick::{Outcome, Picked, Picker},
    pointer::Pointer,
    resume::Records,
    session::Keeper,
    settings::{DEFAULTS, FontSetting, Settings},
    slowness::{Clock, Slowness},
    strip::{Action, Strip},
    sysmon::SystemMonitor,
    tab::{Owner, Tab},
    tips::TabTips,
    toggle::{Effect, Motion, Toggle},
};

const APP_ID: &str = "io.rbk.rappel";
const BELL_GAP: Duration = Duration::from_millis(100);
const DROP_LOG_GAP: Duration = Duration::from_secs(1);
const FAILED: &str = "rappel closed this tab after an error in it";
const PANE_FAILED: &str = "rappel closed a pane of this tab after an error in it";
const FILL_ROW: u64 = u64::MAX;
const TITLE: &str = "rappel";
const RETRY: Duration = Duration::from_millis(16);
const FRAME_WAIT: Duration = Duration::from_millis(50);
const SYNC_TIMEOUT: Duration = Duration::from_secs(1);
const DESKTOP_WAIT: Duration = Duration::from_millis(500);
const HOTKEY: &str = "toggle";
const RASTER: &str = "RAPPEL_RASTER";
const HOTKEY_TRIGGER: &str = "F12";
const WINDOW_COLS: u32 = 80;
const WINDOW_ROWS: u32 = 24;
const MIN_COLS: u32 = 2;
const QUICK_EXIT: Duration = Duration::from_secs(1);
const RESTART_STATUS: u8 = 75;
const MISTAKE_STATUS: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sync {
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
enum TabAction {
    New,
    Close { index: usize, asked: bool },
    Switch(usize),
    Previous,
    Next,
    Scroll(bool),
    MoveLeft,
    MoveRight,
    List,
    Menu(usize, (i32, i32)),
    Rename(usize),
    Split(Direction),
    ClosePane { index: usize, pid: u32, asked: bool },
    Focus(Side),
    FocusPane(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    tab: usize,
    at: (i32, i32),
    grab: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Grip {
    tab: TabId,
    panes: usize,
    split: usize,
    direction: Direction,
    grab: (i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ending {
    Exit,
    Restart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterExit {
    Quit,
    GiveUp,
    Respawn,
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().collect();
    if let [_, command, file] = args.as_slice()
        && command == resume::SUBCOMMAND
    {
        return exit_code(resume::run(Path::new(file)));
    }
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => return report(&e),
    };
    let done = match &cli.command {
        Command::Run(options) => return stay(options),
        Command::Show => ask(Request::Show),
        Command::Toggle => ask(Request::Toggle),
        Command::Quit => end(Request::Quit),
        Command::Restart => end(Request::Restart(None)),
        Command::Info => print_info(),
        Command::Version => print_version(),
        Command::Report { short: true, .. } => report::short(),
        Command::Report { file, message, .. } => report::run(file.as_deref(), message.as_deref()),
        Command::Terminfo { command: None } => print_terminfo(),
        Command::Terminfo {
            command: Some(TerminfoCommand::Install { dir }),
        } => terminfo::install(dir),
        Command::Config {
            command: ConfigCommand::Defaults,
        } => print_defaults(),
        Command::Config {
            command: ConfigCommand::Theme { name },
        } => print_theme(name),
        Command::Config {
            command: ConfigCommand::Themes,
        } => print_themes(),
        Command::Claude { command: None } => claude::settings::print(),
        Command::Claude {
            command: Some(ClaudeCommand::Install),
        } => claude::settings::install(),
        Command::Claude {
            command: Some(ClaudeCommand::Uninstall),
        } => claude::settings::uninstall(),
        Command::Claude {
            command: Some(ClaudeCommand::Report),
        } => claude::report::run(),
        Command::Completions { shell } => print(&args::completions(*shell)),
        Command::ShellIntegration { shell } => print(shell::script(*shell)),
        Command::Install {
            allow_downgrade,
            unattended,
            desktop,
        } => install::install(*allow_downgrade, *unattended, *desktop),
        Command::Uninstall { purge, dry_run } => install::uninstall(*purge, *dry_run),
    };
    exit_code(done)
}

fn exit_code(done: Result<(), CommandError<'_>>) -> ExitCode {
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rappel: {}", plain(&e.to_string()));
            ExitCode::FAILURE
        }
    }
}

fn plain(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    for c in text.chars() {
        match c.is_control() {
            true => line.extend(c.escape_default()),
            false => line.push(c),
        }
    }
    line
}

fn stay(options: &Options) -> ExitCode {
    let logging = Logging::start();
    match start(options, &logging) {
        Ok(Ending::Exit) => ExitCode::SUCCESS,
        Ok(Ending::Restart) => {
            tracing::info!(
                status = RESTART_STATUS,
                "rappel exits with the status that has its systemd unit start it again"
            );
            ExitCode::from(RESTART_STATUS)
        }
        Err(e) => match &options.config {
            Some(path) if e.kind() == NO_SUCH_FILE => missing(path),
            _ => {
                eprintln!("rappel: {e}");
                ExitCode::FAILURE
            }
        },
    }
}

fn missing(path: &Path) -> ExitCode {
    let message = format!(
        "invalid value '{}' for '--config <PATH>': no such file",
        path.display()
    );
    let kind = clap::error::ErrorKind::ValueValidation;
    let mut cli = Cli::command();
    cli.build();
    let error = match cli.find_subcommand_mut("run") {
        Some(run) => run.error(kind, message),
        None => cli.error(kind, message),
    };
    report(&error)
}

fn report(e: &clap::Error) -> ExitCode {
    let printed = e.print();
    match (e.use_stderr(), printed) {
        (true, _) => ExitCode::from(MISTAKE_STATUS),
        (false, Ok(())) => ExitCode::SUCCESS,
        (false, Err(error)) => {
            eprintln!("rappel: {}", CommandError::WriteFailed { error });
            ExitCode::FAILURE
        }
    }
}

fn print(text: &str) -> Result<(), CommandError<'static>> {
    std::io::stdout()
        .write_all(text.as_bytes())
        .map_err(|error| CommandError::WriteFailed { error })
}

fn print_defaults() -> Result<(), CommandError<'static>> {
    print(DEFAULTS)
}

fn print_theme(name: &str) -> Result<(), CommandError<'_>> {
    print(&themes::text(rappel_config::path().as_deref(), name)?)
}

fn print_themes() -> Result<(), CommandError<'static>> {
    print(&themes::list(rappel_config::path().as_deref())?)
}

fn print_info() -> Result<(), CommandError<'static>> {
    let text: String = version::info(TITLE)
        .iter()
        .map(|line| version::text(line) + "\n")
        .collect();
    print(&text)
}

fn print_version() -> Result<(), CommandError<'static>> {
    print(&format!("{}\n", version::VERSION))
}

fn print_terminfo() -> Result<(), CommandError<'static>> {
    print(&rappel_vt::terminfo())
}

fn start(options: &Options, logging: &Logging) -> Result<Ending, Error> {
    let config = options.config.as_deref();
    let follow = |level: &str| logging.set_level(level);
    let resident = match options.window {
        true => None,
        false => match rappel_linux::claim(APP_ID)? {
            Claim::Owner(requests, name) => Some((requests, name)),
            Claim::Taken => {
                match config {
                    Some(path) => tracing::warn!(
                        path = %path.display(),
                        "another rappel runs with the file it started with, so this one exits and ignores --config"
                    ),
                    None => tracing::info!("another rappel runs, so this one exits"),
                }
                return Ok(Ending::Exit);
            }
        },
    };
    let watch = settings::path(config).and_then(|path| Watch::new(&path));
    let settings = Settings::load(config, follow)?;
    run(options, logging, settings, watch, resident)
}

fn ask(request: Request) -> Result<(), CommandError<'static>> {
    let token = args::token(|name| std::env::var_os(name));
    match forward(request, token)? {
        Forwarded::Done => Ok(()),
        Forwarded::NoResident => CommandError::NotStarted.into(),
    }
}

fn end(request: Request) -> Result<(), CommandError<'static>> {
    let token = args::token(|name| std::env::var_os(name));
    if forward(request, token)? == Forwarded::Done || request == Request::Quit {
        return Ok(());
    }
    match forward(Request::Hide, None)? {
        Forwarded::Done => Ok(()),
        Forwarded::NoResident => CommandError::NotStarted.into(),
    }
}

fn forward(request: Request, token: Option<String>) -> Result<Forwarded, CommandError<'static>> {
    rappel_linux::forward(APP_ID, request, token).map_err(|error| CommandError::BusFailed { error })
}

fn run(
    options: &Options,
    logging: &Logging,
    mut settings: Settings,
    watch: Option<Watch>,
    resident: Option<(Requests, Name)>,
) -> Result<Ending, Error> {
    let window = options.window;
    let hidden = !window;
    let instance = Instance::default();
    let mut platform = Platform::connect(&PlatformOptions {
        app_id: APP_ID.to_owned(),
        title: TITLE.to_owned(),
        placement: settings.placement.clone(),
        window,
        hidden,
    })?;
    let asked = Instant::now();
    let scopes = platform.follow_desktop()?;
    if let Some(watch) = watch {
        platform.watch(watch);
    }
    let waker = platform.waker()?;
    let mut renderer = WindowRenderer::new(
        &instance,
        RendererOptions::default(),
        platform.surface_handle()?,
        {
            let waker = waker.clone();
            move || waker.wake()
        },
    )?;
    renderer.set_damage_regions(settings.damage_regions);
    tracing::info!(
        adapter = renderer.adapter_name(),
        software = renderer.is_software(),
        "the band is drawn by this GPU"
    );
    let mut alpha = background_alpha(&renderer, settings.opacity);
    let mut opaque = alpha == u8::MAX;
    platform.set_opaque(opaque);
    let mut blurred = false;
    let subpixel = renderer.draws_subpixel();
    let raster = args::raster(std::env::var_os(RASTER).as_deref());
    tracing::info!(?raster, "the text is drawn by this rasterizer");
    let mut desktop = match platform.first_desktop(asked + DESKTOP_WAIT)? {
        Some(desktop) => desktop,
        None => {
            tracing::info!(
                "the desktop's settings did not come within half a second, so rappel starts with the defaults"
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
        font::interface(&desktop, subpixel),
        &font::interface(&font::fallback(&desktop), subpixel),
        raster,
    )?;
    log_font(
        ui_fonts.spec(),
        "the tabs and the About window draw this font",
    );
    let mut theme = settings.themes.pick(&desktop);
    let mut focused = false;
    let mut controls = window.then(|| window_controls(&theme, &desktop, focused));
    let mut titlebar = Strip::new(desktop.double_click);
    titlebar.set_drag_threshold(desktop.drag_threshold);
    let mut gestures = Gestures::of(&desktop);
    let mut high_contrast = desktop.high_contrast;
    let mut filled = false;
    let mut styled: Option<(Styled, Option<FrameStyle>)> = None;
    let mut under: Option<Control> = None;
    let mut controls_pressed: Option<Control> = None;
    let mut monitor = SystemMonitor::new(
        &settings.system_monitor,
        theme.monitor,
        LinuxSampler::system,
        {
            let waker = waker.clone();
            move || waker.wake()
        },
    );
    if window {
        let cell = fonts.cell(1.0)?;
        let panel = monitor.panel(window, settings.placement.edge);
        let (width, height) = padded((WINDOW_COLS * cell.width, WINDOW_ROWS * cell.height));
        let (wide, high) = panel_size(panel);
        platform.set_window_size(wide + width, TabBarView::height(1.0) + high + height);
        limit_size(&platform, &mut fonts, controls.as_ref(), panel);
        if renderer.draws_translucent() {
            platform.set_margin(WINDOW_MARGIN, REACH);
            platform.set_corner_radius(WINDOW_RADIUS);
        }
    }
    let mut chrome: Option<PointerShape> = None;
    let mut colors = terminal_colors(&theme);
    let mut background = theme.palette.background;
    let mut about = (!window).then(|| {
        About::new(
            version::about(TITLE),
            &theme,
            desktop.high_contrast,
            desktop.double_click,
        )
    });
    if let Some(about) = &mut about {
        about.set_drag_threshold(desktop.drag_threshold);
    }
    let links = (&waker, &scopes);
    let mut lined = Lined::of(window, settings.placement.edge, settings.placement.gap);
    let mut lines: Vec<Rect> = Vec::new();
    let mut side = bar_side(window, settings.placement.edge);
    let mut bar = TabBarView::new(theme.tab_bar);
    bar.set_below(side == Bar::Below);
    bar.set_focus(focused);
    let mut list = TabListView::new(theme.tab_list);
    let mut listing = false;
    let mut menu = TabMenuView::new(theme.tab_list);
    let mut menu_tab: Option<TabId> = None;
    let mut field = TabNameView::new(theme.tab_list);
    let mut naming: Option<TabId> = None;
    let mut closer = Closer::new(theme.question);
    let mut finder = Finder::new(theme.search);
    let mut picker = Picker::default();
    let mut copier = Copier::new(theme.copy_label);
    let mut linker = Linker::default();
    let mut tips = TabTips::default();
    let mut notices = Notices::default();
    let mut rung = None;
    let mut dropped = None;
    let mut keyed = false;
    let mut preedit: Option<Preedit> = None;
    let mut tab_clicks = TabClicks::new(desktop.double_click);
    let mut hovered: Option<TabHit> = None;
    let mut press: Option<Press> = None;
    let mut grip: Option<Grip> = None;
    let mut closed_by: Option<Key> = None;
    let mut taken_button: Option<MouseButton> = None;
    let mut configured = false;
    let mut actions: Vec<TabAction> = Vec::new();
    let mut events: VecDeque<Event> = VecDeque::new();
    let hostname = tab::hostname();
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
    let mut moves = Moves::default();
    moves.set_motion(Motion::of(&desktop));
    let mut drag_threshold = desktop.drag_threshold;
    let mut blink = Blink::new(&desktop);
    let mut blinked = true;
    let mut spin = Spin::new(Instant::now());
    spin.set_motion(Motion::of(&desktop));
    let mut spun = 0;
    let mut frame: Option<Frame> = None;
    let mut resized = false;
    let mut cells = None;
    let mut tabs: Vec<Tab> = Vec::new();
    let mut active = 0;
    let mut respawn = false;
    let mut keeper: Option<Keeper> = None;
    let mut saved = None;
    if !window
        && settings.restore_tabs
        && let Some(store) = open_store()
    {
        let session = read_session(&store);
        keeper = Keeper::start(store, Some(session.clone()));
        saved = Some(session);
    }
    if let (true, Some((width, height, scale))) = (hidden, platform.band_size()) {
        let estimate = Frame {
            width,
            height,
            scale,
            margin: 0,
            resizable: false,
            tiled: false,
            controls: (0, 0),
            bar: side,
            lined,
            panel: monitor.panel(window, settings.placement.edge),
        };
        let cell = fonts.cell(estimate.scale)?;
        cells = Some(grid_in(estimate.grid(), cell));
        let started = first_tabs(
            (
                saved.take(),
                settings.resume_claude_sessions_on_start,
                settings.resume_claude_sessions_prompt.as_deref(),
            ),
            (estimate, cell, launch(&settings, keeper.as_ref())),
            (colors, &theme, focused),
            links,
        )?;
        (tabs, active) = started;
        if let Some(tab) = tabs.get(active) {
            for pane in &tab.panes {
                pane.io.set_visible(false);
            }
        }
        moves.reset(tabs.len(), Instant::now());
    }
    let mut pointer = Pointer::new(desktop.double_click, desktop.primary_paste);
    let mut bindings = Bindings::new(settings.keys.clone());
    let mut areas: Vec<Area> = Vec::new();
    let mut cuts: Vec<Area> = Vec::new();
    let mut drawn: Vec<Rect> = Vec::new();
    let mut fills: Vec<(u64, Rect)> = Vec::new();
    let mut kept_fills: Vec<(u64, Rect)> = Vec::new();
    let mut visible = !toggle.is_hidden();
    let mut shown_before = visible;
    let mut pending = false;
    let mut awaited: Option<Instant> = None;
    let name = match resident {
        Some((requests, name)) => {
            platform.serve(requests)?;
            Some(name)
        }
        None => None,
    };
    let mut slowness = Slowness::default();
    loop {
        slowness.end_turn(Clock::now());
        let started = Instant::now();
        slowness.report(started);
        for notice in notices.due(started) {
            platform.notify(notice);
        }
        for pane in tabs.iter_mut().flat_map(|tab| &mut tab.panes) {
            pending |= pane.marks.expire(started) && visible;
        }
        let shown_panes = tabs.get(active).map_or(&[][..], |tab| &tab.panes);
        let deadline = shown_panes
            .iter()
            .filter_map(|pane| pane.sync.deadline())
            .chain(notices.deadline())
            .chain(
                tabs.iter()
                    .flat_map(|tab| &tab.panes)
                    .filter_map(|pane| pane.marks.deadline()),
            )
            .chain(blink.deadline(started))
            .chain(
                spin.deadline(started)
                    .filter(|_| visible && stepping(&tabs)),
            )
            .chain(about.as_ref().and_then(About::deadline))
            .chain(tips.deadline())
            .chain(finder.running().then_some(started))
            .chain(slowness.deadline());
        let timeout = timeout(
            started,
            pending && awaited.is_none(),
            awaited,
            deadline.min(),
        );
        if events.is_empty() {
            events.extend(platform.dispatch(timeout)?);
        }
        slowness.start_turn(Clock::now(), platform.take_input_delay());
        if let Some(frame) = frame {
            pointer.set_origin(frame.origin(place_of(&tabs, active, frame, pointer.pane())));
        }
        while actions.is_empty()
            && let Some(event) = events.pop_front()
        {
            match event {
                Event::Configure {
                    width,
                    height,
                    scale,
                    margin,
                    resizable,
                    maximized,
                    fullscreen,
                    tiled,
                    decorated,
                } => {
                    filled = maximized || fullscreen;
                    if window && decorated == controls.is_some() {
                        tracing::info!(decorated, "the compositor says whether it draws the frame");
                        controls = (!decorated).then(|| window_controls(&theme, &desktop, focused));
                        let panel = monitor.panel(window, settings.placement.edge);
                        limit_size(&platform, &mut fonts, controls.as_ref(), panel);
                    }
                    frame = Some(Frame {
                        width,
                        height,
                        scale,
                        margin,
                        resizable,
                        tiled,
                        controls: controls
                            .as_ref()
                            .map_or((0, 0), |controls| controls.widths(scale)),
                        bar: side,
                        lined,
                        panel: monitor.panel(window, settings.placement.edge),
                    });
                    if let Some(controls) = &mut controls {
                        controls.set_maximized(maximized);
                    }
                    resized = true;
                    pending = true;
                    configured = true;
                }
                Event::Frame => {
                    awaited = None;
                    slowness.answer_frame(Instant::now());
                }
                Event::Focus(has) => {
                    let lost = focused && !has && frame.is_some();
                    focused = has;
                    if let Some(controls) = &mut controls {
                        controls.set_focus(has);
                    }
                    blink.set_focus(has, Instant::now());
                    bar.set_focus(has);
                    if !has {
                        slowness.forget_input();
                        linker.set_ctrl(false);
                    }
                    if let Some(tab) = tabs.get_mut(active) {
                        tab.pane_mut().view.set_focus(has);
                        tab.pane().io.set_focus(has);
                    }
                    pending = true;
                    if lost && settings.hide_on_focus_loss && !window {
                        let effect = toggle.request(Instant::now(), Request::Hide, focused, false);
                        if effect == Effect::Fade {
                            tracing::info!("the band lost the focus, so it hides");
                        }
                    }
                }
                Event::Close if window => {
                    let busy = busy_panes(&tabs, |_, _| settings.confirm_close);
                    if !closer.ask(Closing::Window, busy, false) {
                        return Ok(Ending::Exit);
                    }
                    tracing::info!("a program runs in a tab, so rappel asks before it closes");
                    pending = true;
                }
                Event::Close => {
                    tracing::info!("the window of the band was asked to close, so the band hides");
                    if frame.is_none() {
                        platform.unmap();
                        slowness.forget_input();
                        toggle.hide_at_once();
                        continue;
                    }
                    let effect = toggle.request(Instant::now(), Request::Hide, focused, false);
                    pending |= effect == Effect::Fade;
                    if platform.is_above_windows() {
                        toggle.lose_window();
                    }
                }
                Event::OpenAbout { token } => {
                    let opened = about
                        .as_mut()
                        .map(|about| about.open(&mut platform, &mut ui_fonts, token));
                    if let Some(Err(error)) = opened {
                        tracing::warn!(%error, "the About window cannot be laid out");
                    }
                    if platform.is_above_windows() {
                        tracing::info!("the band would cover the About window, so it hides");
                        let effect = toggle.request(Instant::now(), Request::Hide, focused, false);
                        pending |= effect == Effect::Fade;
                    }
                }
                Event::Desktop(changed) => {
                    if changed.input_methods != desktop.input_methods {
                        pending = true;
                    }
                    desktop = changed;
                    toggle.set_motion(Motion::of(&desktop));
                    moves.set_motion(Motion::of(&desktop));
                    spin.set_motion(Motion::of(&desktop));
                    drag_threshold = desktop.drag_threshold;
                    blink.set_desktop(&desktop, Instant::now());
                    pointer.set_clicks(desktop.double_click, desktop.primary_paste);
                    titlebar.set_double_click(desktop.double_click);
                    titlebar.set_drag_threshold(desktop.drag_threshold);
                    tab_clicks.set_double_click(desktop.double_click);
                    gestures = Gestures::of(&desktop);
                    high_contrast = desktop.high_contrast;
                    if let Some(controls) = &mut controls {
                        controls.set_layout(&desktop.button_layout);
                        if let Some(frame) = &mut frame {
                            frame.controls = controls.widths(frame.scale);
                        }
                        pending = true;
                    }
                    if window {
                        let panel = monitor.panel(window, settings.placement.edge);
                        limit_size(&platform, &mut fonts, controls.as_ref(), panel);
                    }
                    if let Some(about) = &mut about {
                        about.set_double_click(desktop.double_click);
                        about.set_drag_threshold(desktop.drag_threshold);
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
                        if let Some(controls) = &mut controls {
                            controls.set_colors(theme.tab_bar);
                        }
                        for pane in tabs.iter_mut().flat_map(|tab| &mut tab.panes) {
                            pane.view.set_theme(theme.clone());
                            pane.io.set_colors(colors);
                        }
                        bar.set_colors(theme.tab_bar);
                        list.set_colors(theme.tab_list);
                        menu.set_colors(theme.tab_list);
                        field.set_colors(theme.tab_list);
                        closer.view.set_colors(theme.question);
                        finder.view.set_colors(theme.search);
                        copier.label.set_colors(theme.copy_label);
                        monitor.set_colors(theme.monitor);
                        let recolored = about.as_mut().map(|about| {
                            about.set_theme(&mut platform, &mut ui_fonts, &theme, high_contrast)
                        });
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
                        if window {
                            let panel = monitor.panel(window, settings.placement.edge);
                            limit_size(&platform, &mut fonts, controls.as_ref(), panel);
                        }
                    }
                    let wanted = font::interface(&desktop, subpixel);
                    if font::change(&mut ui_fonts, &mut ui_refused, wanted, raster, scale) {
                        log_font(
                            ui_fonts.spec(),
                            "the tabs and the About window take the desktop's new font",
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
                Event::Preedit(shown) => {
                    preedit = shown;
                    pending = true;
                }
                Event::Committed(text) => {
                    blink.key(Instant::now());
                    keyed = true;
                    pending = true;
                    if closer.is_asking()
                        || menu_tab.is_some()
                        || monitor.lists()
                        || picker.is_open()
                        || copier.is_open()
                    {
                        continue;
                    }
                    if finder.is_open() {
                        finder.type_text(&text, &tabs);
                    } else if naming.is_some() {
                        field.push(&text);
                    } else if listing {
                        list.push(&text);
                    } else if let Some(pane) = tabs.get(active).filter(|_| !respawn).map(Tab::pane)
                    {
                        pane.io.send_text(&text);
                    }
                }
                Event::NoticeClicked(id) => {
                    let (tab, pane) = notices::clicked(&id);
                    if let Some(index) = tabs.iter().position(|each| each.id.to_string() == tab) {
                        tracing::info!(tab = index, "a click on a notification shows its tab");
                        actions.push(TabAction::Switch(index));
                        actions.extend(pane.map(TabAction::FocusPane));
                    }
                }
                Event::FileChanged => {
                    let follow = |level: &str| logging.set_level(level);
                    let Some(read) = Settings::reload(options.config.as_deref(), follow) else {
                        continue;
                    };
                    if read.opacity != settings.opacity {
                        alpha = background_alpha(&renderer, read.opacity);
                        pending = true;
                    }
                    if read.blur != settings.blur {
                        pending = true;
                    }
                    if read.damage_regions != settings.damage_regions {
                        renderer.set_damage_regions(read.damage_regions);
                        pending = true;
                    }
                    if !window && read.placement != settings.placement {
                        lined = Lined::of(window, read.placement.edge, read.placement.gap);
                        side = bar_side(window, read.placement.edge);
                        bar.set_below(side == Bar::Below);
                        if let Some(frame) = &mut frame {
                            frame.bar = side;
                            frame.lined = lined;
                        }
                        platform.set_placement(read.placement.clone());
                        events.extend(platform.dispatch(Some(Duration::ZERO))?);
                        resized = true;
                        pending = true;
                    }
                    bindings.set_map(read.keys.clone());
                    if read.input_method != settings.input_method
                        || read.mark_claude_tabs != settings.mark_claude_tabs
                    {
                        pending = true;
                    }
                    if !window && read.restore_tabs != settings.restore_tabs {
                        keeper = match read.restore_tabs {
                            true => open_store().and_then(|store| Keeper::start(store, None)),
                            false => None,
                        };
                    }
                    if !programs(&read, keeper.as_ref()) {
                        tabs.iter_mut()
                            .flat_map(|tab| &mut tab.panes)
                            .for_each(Pane::stop_keeping_resume);
                    }
                    if read.system_monitor != settings.system_monitor {
                        monitor.set_settings(&read.system_monitor);
                        pending = true;
                    }
                    let panel = monitor.panel(window, read.placement.edge);
                    if let Some(frame) = &mut frame
                        && frame.panel != panel
                    {
                        frame.panel = panel;
                        resized = true;
                        pending = true;
                        if window {
                            limit_size(&platform, &mut fonts, controls.as_ref(), panel);
                        }
                    }
                    let restyled = read.themes != settings.themes || read.font != settings.font;
                    settings = read;
                    if restyled {
                        events.push_front(Event::Desktop(desktop.clone()));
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
                Event::Quit { token, reply } => {
                    let busy = busy_panes(&tabs, |_, _| settings.confirm_close);
                    if !closer.ask(Closing::Quit, busy, false) {
                        tracing::info!("rappel quits, as asked");
                        keep_tabs(
                            &mut keeper,
                            &mut tabs,
                            active,
                            settings.resume_claude_sessions_on_start,
                        );
                        if let Some(reply) = reply {
                            reply.quit();
                        }
                        return Ok(Ending::Exit);
                    }
                    tracing::info!("a program runs in a tab, so rappel asks before it quits");
                    if let Some(reply) = reply {
                        reply.stay();
                    }
                    events.push_front(Event::Request {
                        request: Request::Show,
                        token,
                    });
                    pending = true;
                }
                Event::Restart {
                    token,
                    reply,
                    caller,
                } => {
                    let own = caller.and_then(|caller| own_pane(&tabs, caller));
                    let busy = busy_panes(&tabs, |_, pane| {
                        settings.confirm_close && Some(pane.pid) != own
                    });
                    if !closer.ask(Closing::Restart, busy, false) {
                        tracing::info!(own = own.is_some(), "rappel restarts, as asked");
                        keep_tabs(
                            &mut keeper,
                            &mut tabs,
                            active,
                            settings.resume_claude_sessions_on_start,
                        );
                        if let Some(reply) = reply {
                            reply.quit();
                        }
                        return Ok(finish(Ending::Restart, name));
                    }
                    tracing::info!(
                        "a program runs in another pane, so rappel asks before it restarts"
                    );
                    if let Some(reply) = reply {
                        reply.stay();
                    }
                    events.push_front(Event::Request {
                        request: Request::Show,
                        token,
                    });
                    pending = true;
                }
                Event::Request { request, token } => {
                    if request == Request::NewTab && configured {
                        actions.push(TabAction::New);
                    }
                    slowness.count_input(Instant::now());
                    let activates = token.is_some() && !platform.is_covered();
                    let effect = toggle.request(Instant::now(), request, focused, activates);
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
                            slowness.forget_input();
                            frame = None;
                            platform.map();
                        }
                        Effect::Fade => pending = true,
                        Effect::Nothing => {}
                    }
                }
                Event::Key(event) => {
                    if event.action == KeyAction::Press {
                        pending |= tips.press(Instant::now());
                    }
                    let Some(Pane { io, .. }) =
                        tabs.get(active).filter(|_| !respawn).map(Tab::pane)
                    else {
                        continue;
                    };
                    if matches!(event.action, KeyAction::Press | KeyAction::Repeat) {
                        blink.key(Instant::now());
                        keyed = true;
                    }
                    if let Key::Modifier(ModifierKey::LeftControl | ModifierKey::RightControl) =
                        event.key
                        && linker.set_ctrl(event.action != KeyAction::Release)
                    {
                        pending |= hover_link(&mut linker, &tabs, active, (&pointer, &hostname));
                        let shape = pointer_shape(chrome, &pointer);
                        platform.set_pointer_shape(linker.shape(shape));
                    }
                    if closed_by == Some(event.key) && event.action != KeyAction::Press {
                        if event.action == KeyAction::Release {
                            closed_by = None;
                        }
                        continue;
                    }
                    let normal = || {
                        io.update(|terminal, _| !terminal.alternate_screen())
                            .unwrap_or(false)
                    };
                    let taken = bindings.take(&event, normal);
                    if closer.is_asking() {
                        pending = true;
                        match (taken, question_key(&event)) {
                            (Some(Taken::Held), _) => {}
                            (_, Some(QuestionKey::Cancel)) => {
                                closer.cancel();
                                closed_by = Some(event.key);
                            }
                            (_, Some(QuestionKey::Choose)) => {
                                let response = closer.view.focused().unwrap_or(Response::Cancel);
                                if let Some(ending) =
                                    answer(&mut closer, response, &tabs, &mut actions)
                                {
                                    keep_tabs(
                                        &mut keeper,
                                        &mut tabs,
                                        active,
                                        settings.resume_claude_sessions_on_start,
                                    );
                                    return Ok(finish(ending, name));
                                }
                                closed_by = Some(event.key);
                            }
                            (_, Some(QuestionKey::Focus)) => closer.view.move_focus(),
                            (_, None) => {}
                        }
                        continue;
                    }
                    if finder.is_open() {
                        pending = true;
                        match (taken, search_key(&event)) {
                            (Some(Taken::Held), _) => {}
                            (Some(Taken::Bound(Binding::Paste)), _) => {
                                platform.paste(Selection::Clipboard);
                            }
                            (Some(Taken::Bound(Binding::PasteSelection)), _) => {
                                platform.paste(Selection::Primary);
                            }
                            (_, Some(key)) => {
                                finder.key(key, &event.text, &tabs);
                                if !finder.is_open() {
                                    closed_by = Some(event.key);
                                }
                            }
                            (_, None) => {}
                        }
                        continue;
                    }
                    if copier.is_open() {
                        pending = true;
                        if matches!(taken, Some(Taken::Bound(Binding::CopyMode))) {
                            copier.close(&tabs);
                            closed_by = Some(event.key);
                            continue;
                        }
                        let outcome = match (taken, tabs.get(active)) {
                            (Some(Taken::Held), _) | (_, None) => None,
                            (_, Some(tab)) => copier.key(&event, tab),
                        };
                        match outcome {
                            Some(copying::Outcome::Changed) | None => {}
                            Some(copying::Outcome::Closed) => closed_by = Some(event.key),
                            Some(copying::Outcome::Copied(text)) => {
                                closed_by = Some(event.key);
                                platform.copy(Selection::Clipboard, text);
                            }
                            Some(copying::Outcome::Search) => finder.open(&tabs[active]),
                        }
                        continue;
                    }
                    if picker.is_open() {
                        pending = true;
                        if matches!(taken, Some(Taken::Bound(Binding::Pick))) {
                            picker.close();
                            closed_by = Some(event.key);
                            continue;
                        }
                        let outcome = match taken {
                            Some(Taken::Held) => None,
                            _ => picker.key(&event, &hostname),
                        };
                        match outcome {
                            Some(Outcome::Changed) | None => {}
                            Some(Outcome::Closed) => closed_by = Some(event.key),
                            Some(Outcome::Picked(picked)) => {
                                closed_by = Some(event.key);
                                match picked {
                                    Picked::Copy(text) => platform.copy(Selection::Clipboard, text),
                                    Picked::Type(text) => {
                                        io.paste(&text);
                                    }
                                    Picked::Open(target) => platform.open(target),
                                }
                            }
                        }
                        continue;
                    }
                    if let Some(id) = naming {
                        pending = true;
                        match (taken, list_key(&event)) {
                            (Some(Taken::Held), _) => {}
                            (_, Some(ListKey::Close)) => {
                                naming = None;
                                closed_by = Some(event.key);
                            }
                            (_, Some(ListKey::Choose)) => {
                                let at = tabs.iter().position(|tab| tab.id == id);
                                if let (Some(name), Some(at)) = (field.edited(), at) {
                                    tabs[at].rename(name);
                                    if window && at == active {
                                        platform.set_title(window_title(&tabs[at]));
                                    }
                                }
                                naming = None;
                                closed_by = Some(event.key);
                            }
                            (_, Some(ListKey::Erase)) => field.pop(),
                            (_, Some(ListKey::Type)) => field.push(&event.text),
                            (_, Some(ListKey::Up | ListKey::Down) | None) => {}
                        }
                        continue;
                    }
                    if menu_tab.is_some() {
                        pending = true;
                        match (taken, list_key(&event)) {
                            (Some(Taken::Held), _) => {}
                            (_, Some(ListKey::Close)) => {
                                menu_tab = None;
                                closed_by = Some(event.key);
                            }
                            (_, Some(ListKey::Choose)) => {
                                if let Some(item) = menu.chosen() {
                                    actions.extend(menu_action(item, menu_tab, &tabs));
                                    menu_tab = None;
                                    closed_by = Some(event.key);
                                }
                            }
                            (_, Some(ListKey::Up)) => menu.move_selection(-1),
                            (_, Some(ListKey::Down)) => menu.move_selection(1),
                            (_, Some(ListKey::Erase | ListKey::Type) | None) => {}
                        }
                        continue;
                    }
                    if listing {
                        pending = true;
                        match (taken, list_key(&event)) {
                            (Some(Taken::Held), _) => {}
                            (_, Some(ListKey::Close)) => {
                                listing = false;
                                closed_by = Some(event.key);
                            }
                            (_, Some(ListKey::Choose)) => {
                                if let Some(chosen) = list.chosen() {
                                    actions.push(TabAction::Switch(chosen));
                                }
                                listing = false;
                                closed_by = Some(event.key);
                            }
                            (_, Some(ListKey::Up)) => list.move_selection(-1),
                            (_, Some(ListKey::Down)) => list.move_selection(1),
                            (_, Some(ListKey::Erase)) => list.pop(),
                            (_, Some(ListKey::Type)) => list.push(&event.text),
                            (Some(Taken::Bound(Binding::TabList)), None) => listing = false,
                            (_, None) => {}
                        }
                        continue;
                    }
                    if monitor.lists() && taken != Some(Taken::Bound(Binding::ToggleSystemMonitor))
                    {
                        pending = true;
                        match (taken, list_key(&event)) {
                            (Some(Taken::Held), _) => {}
                            (_, Some(ListKey::Close)) => {
                                monitor.close_list();
                                closed_by = Some(event.key);
                            }
                            _ => {}
                        }
                        continue;
                    }
                    match taken {
                        Some(Taken::Bound(binding)) => match binding {
                            Binding::Copy => {
                                let text =
                                    io.update(|terminal, _| terminal.selection_text()).flatten();
                                if let Some(text) = text.filter(|text| !text.is_empty()) {
                                    platform.copy(Selection::Clipboard, text);
                                }
                            }
                            Binding::CopyLastOutput => {
                                let text =
                                    io.update(|terminal, _| terminal.last_output()).flatten();
                                if let Some(text) = text {
                                    platform.copy(Selection::Clipboard, text);
                                }
                            }
                            Binding::Paste => platform.paste(Selection::Clipboard),
                            Binding::PasteSelection => platform.paste(Selection::Primary),
                            Binding::NewTab => actions.push(TabAction::New),
                            Binding::CloseTab => actions.push(TabAction::Close {
                                index: active,
                                asked: false,
                            }),
                            Binding::PreviousTab => actions.push(TabAction::Previous),
                            Binding::NextTab => actions.push(TabAction::Next),
                            Binding::MoveTabLeft => actions.push(TabAction::MoveLeft),
                            Binding::MoveTabRight => actions.push(TabAction::MoveRight),
                            Binding::Tab(place) => actions.push(TabAction::Switch(place)),
                            Binding::TabList => actions.push(TabAction::List),
                            Binding::RenameTab => actions.push(TabAction::Rename(active)),
                            Binding::SplitRight => {
                                actions.push(TabAction::Split(Direction::Right));
                            }
                            Binding::SplitDown => actions.push(TabAction::Split(Direction::Down)),
                            Binding::ClosePane => actions.push(TabAction::ClosePane {
                                index: active,
                                pid: tabs[active].pane().pid,
                                asked: false,
                            }),
                            Binding::FocusPaneLeft => actions.push(TabAction::Focus(Side::Left)),
                            Binding::FocusPaneRight => actions.push(TabAction::Focus(Side::Right)),
                            Binding::FocusPaneUp => actions.push(TabAction::Focus(Side::Up)),
                            Binding::FocusPaneDown => actions.push(TabAction::Focus(Side::Down)),
                            Binding::Search => {
                                finder.open(&tabs[active]);
                                pending = true;
                            }
                            Binding::Pick => pending |= picker.open(&mut tabs[active], event.mods),
                            Binding::CopyMode => pending |= copier.open(&tabs[active]),
                            Binding::NextTabThatNeedsYou => {
                                let urgencies: Vec<u8> =
                                    tabs.iter().map(|tab| tab.mark().urgency()).collect();
                                if let Some(index) = tab::next_needing(&urgencies, active) {
                                    actions.push(TabAction::Switch(index));
                                    actions.extend(
                                        tabs[index].neediest_pane().map(TabAction::FocusPane),
                                    );
                                }
                            }
                            Binding::ToggleSystemMonitor => {
                                monitor.toggle();
                                let panel = monitor.panel(window, settings.placement.edge);
                                if let Some(frame) = &mut frame {
                                    frame.panel = panel;
                                }
                                if window {
                                    limit_size(&platform, &mut fonts, controls.as_ref(), panel);
                                }
                                resized = true;
                                pending = true;
                            }
                            Binding::ScrollPageUp
                            | Binding::ScrollPageDown
                            | Binding::ScrollLineUp
                            | Binding::ScrollLineDown
                            | Binding::ScrollToTop
                            | Binding::ScrollToBottom
                            | Binding::ScrollToPreviousPrompt
                            | Binding::ScrollToNextPrompt => {
                                pending |= io
                                    .update(|terminal, _| scroll(binding, terminal))
                                    .unwrap_or(false);
                            }
                        },
                        Some(Taken::Held) => {}
                        None => pending |= io.send_key(&event),
                    }
                }
                Event::Pointer(event) => {
                    let on_label = copier.is_open()
                        && frame.is_some_and(|frame| {
                            copier.label.contains(frame.device_point(event.x, event.y))
                        });
                    if matches!(
                        event.kind,
                        PointerKind::Press(_)
                            | PointerKind::Wheel { .. }
                            | PointerKind::Scroll { .. }
                    ) {
                        pending |= picker.close();
                        if matches!(event.kind, PointerKind::Press(_)) {
                            pending |= copier.close(&tabs);
                        }
                    }
                    let leave = event.kind == PointerKind::Leave;
                    let held = titlebar.holds() || pointer.holds() || press.is_some();
                    let device = frame.map(|frame| frame.device_point(event.x, event.y));
                    if leave {
                        taken_button = None;
                    }
                    if let Some(held) = grip {
                        let tab = tabs
                            .get_mut(active)
                            .filter(|tab| tab.id == held.tab && tab.panes.len() == held.panes);
                        match (event.kind, tab, frame, device) {
                            (PointerKind::Motion, Some(tab), Some(frame), Some((x, y))) => {
                                let to =
                                    (x.saturating_sub(held.grab.0), y.saturating_sub(held.grab.1));
                                let cell = fonts.cell(frame.scale)?;
                                let size = (cell.width, cell.height);
                                if tab
                                    .layout
                                    .drag(held.split, frame.grid(), frame.line(), to, size)
                                {
                                    fit(tab, frame, cell);
                                    let place = place_of(&tabs, active, frame, pointer.pane());
                                    pointer.set_origin(frame.origin(place));
                                    pending = true;
                                }
                            }
                            (PointerKind::Release(MouseButton::Left) | PointerKind::Leave, ..)
                            | (_, None, ..) => grip = None,
                            _ => {}
                        }
                        chrome = Some(grip_shape(held.direction));
                        platform.set_pointer_shape(pointer_shape(chrome, &pointer));
                        continue;
                    }
                    let overlaid = closer.is_asking()
                        || finder.is_open()
                        || picker.is_open()
                        || copier.is_open()
                        || naming.is_some()
                        || menu_tab.is_some()
                        || listing
                        || monitor.lists();
                    let on_pane = frame.zip(device).and_then(|(frame, at)| {
                        let tab = tabs.get(active)?;
                        tab.areas(frame.grid(), frame.line(), &mut areas, &mut cuts);
                        areas.iter().position(|&area| crate::inside(area, at))
                    });
                    if let (Some(tab), Some(at), false) = (tabs.get(active), on_pane, leave)
                        && !pointer.holds()
                        && pointer.pane() != Some(tab.panes[at].pid)
                    {
                        aim(&mut pointer, &tab.panes[at]);
                        if let Some(frame) = frame {
                            pointer.set_origin(frame.origin(areas[at]));
                        }
                    }
                    let place = frame.map(|frame| place_of(&tabs, active, frame, pointer.pane()));
                    let on_grid = frame.zip(device).filter(|&(_, at)| {
                        !leave && !overlaid && place.is_some_and(|place| inside(place, at))
                    });
                    linker.set_ctrl(event.mods.contains(Mods::CTRL));
                    linker.set_at(on_grid.map(|(_, at)| ((event.x, event.y), at)));
                    let free = !leave && !pointer.holds();
                    let control = match (&controls, device) {
                        (Some(controls), Some(at)) if free => controls.hit(at),
                        _ => None,
                    };
                    let hit = frame.map_or(
                        Hit {
                            content: true,
                            ..Hit::default()
                        },
                        |frame| frame.hit(&event, held, control.is_some()),
                    );
                    if let (Some(edge), true) = (hit.edge, hit.resize) {
                        platform.start_resize(edge);
                    }
                    let edge = hit.edge.map(PointerShape::Resize);
                    if leave || !hit.content {
                        pending |= tips.leave(Instant::now());
                    }
                    if !hit.content {
                        chrome = Some(edge.unwrap_or(PointerShape::Arrow));
                        platform.set_pointer_shape(pointer_shape(chrome, &pointer));
                        continue;
                    }
                    if closer.is_asking() {
                        let over = match device.and_then(|at| closer.view.hit(at)) {
                            Some(QuestionHit::Response(response)) => Some(response),
                            Some(QuestionHit::Inside) | None => None,
                        };
                        match event.kind {
                            PointerKind::Press(button) => {
                                keyed = false;
                                taken_button = Some(button);
                                closer.view.set_keyed(false);
                                if button == MouseButton::Left {
                                    closer.view.set_pressed(over);
                                }
                            }
                            PointerKind::Release(button) => {
                                if taken_button == Some(button) {
                                    taken_button = None;
                                }
                                let pressed = closer.view.pressed();
                                closer.view.set_pressed(None);
                                if let (MouseButton::Left, Some(response)) = (button, pressed)
                                    && over == Some(response)
                                    && let Some(ending) =
                                        answer(&mut closer, response, &tabs, &mut actions)
                                {
                                    keep_tabs(
                                        &mut keeper,
                                        &mut tabs,
                                        active,
                                        settings.resume_claude_sessions_on_start,
                                    );
                                    return Ok(finish(ending, name));
                                }
                            }
                            _ => {}
                        }
                        closer.view.set_hover(over.filter(|_| !leave));
                        pending = true;
                        chrome = Some(edge.unwrap_or(PointerShape::Arrow));
                        platform.set_pointer_shape(pointer_shape(chrome, &pointer));
                        continue;
                    }
                    let wheel = matches!(
                        event.kind,
                        PointerKind::Wheel { .. } | PointerKind::Scroll { .. }
                    );
                    if finder.is_open() && !wheel {
                        let hit = device.and_then(|at| finder.view.hit(at));
                        let over = match hit {
                            Some(SearchHit::Button(button)) => Some(button),
                            Some(SearchHit::Inside) | None => None,
                        };
                        match event.kind {
                            PointerKind::Press(button) => {
                                keyed = false;
                                taken_button = Some(button);
                                match hit {
                                    None => {
                                        finder.close(&tabs);
                                    }
                                    Some(_) if button == MouseButton::Left => {
                                        finder.view.set_pressed(over);
                                    }
                                    Some(_) => {}
                                }
                            }
                            PointerKind::Release(button) => {
                                if taken_button == Some(button) {
                                    taken_button = None;
                                }
                                let pressed = finder.view.pressed();
                                finder.view.set_pressed(None);
                                if let (MouseButton::Left, Some(pressed)) = (button, pressed)
                                    && over == Some(pressed)
                                {
                                    finder.press(pressed, &tabs);
                                }
                            }
                            _ => {}
                        }
                        finder.view.set_hover(over.filter(|_| !leave));
                        pending = true;
                        chrome = Some(edge.unwrap_or(PointerShape::Arrow));
                        platform.set_pointer_shape(pointer_shape(chrome, &pointer));
                        continue;
                    }
                    if let PointerKind::Press(_) = event.kind {
                        keyed = false;
                    }
                    if let PointerKind::Release(button) = event.kind
                        && taken_button == Some(button)
                    {
                        taken_button = None;
                        continue;
                    }
                    if let (true, PointerKind::Press(button)) = (on_label, event.kind) {
                        taken_button = Some(button);
                        continue;
                    }
                    if naming.is_some() {
                        if let PointerKind::Press(button) = event.kind {
                            taken_button = Some(button);
                            if !device.is_some_and(|at| field.contains(at)) {
                                naming = None;
                                pending = true;
                            }
                        }
                        chrome = Some(edge.unwrap_or(PointerShape::Arrow));
                        platform.set_pointer_shape(pointer_shape(chrome, &pointer));
                        continue;
                    }
                    if menu_tab.is_some() {
                        if let PointerKind::Press(button) = event.kind {
                            taken_button = Some(button);
                        }
                        match (event.kind, device.and_then(|at| menu.hit(at))) {
                            (PointerKind::Press(MouseButton::Left), Some(MenuHit::Item(item))) => {
                                actions.extend(menu_action(item, menu_tab, &tabs));
                                menu_tab = None;
                            }
                            (PointerKind::Press(_), None) => menu_tab = None,
                            (PointerKind::Motion, Some(MenuHit::Item(item))) => menu.select(item),
                            _ => {}
                        }
                        pending = true;
                        chrome = Some(edge.unwrap_or(PointerShape::Arrow));
                        platform.set_pointer_shape(pointer_shape(chrome, &pointer));
                        continue;
                    }
                    if listing {
                        if let PointerKind::Press(button) = event.kind {
                            taken_button = Some(button);
                        }
                        match (event.kind, device.and_then(|at| list.hit(at))) {
                            (PointerKind::Press(MouseButton::Left), Some(ListHit::Row(chosen))) => {
                                actions.push(TabAction::Switch(chosen));
                                listing = false;
                            }
                            (PointerKind::Press(_), None) => listing = false,
                            (PointerKind::Motion, Some(ListHit::Row(under))) => {
                                list.select_tab(under);
                            }
                            _ => {}
                        }
                        pending = true;
                        chrome = Some(edge.unwrap_or(PointerShape::Arrow));
                        platform.set_pointer_shape(pointer_shape(chrome, &pointer));
                        continue;
                    }
                    if monitor.lists() {
                        if let PointerKind::Press(button) = event.kind {
                            taken_button = Some(button);
                            monitor.press_list(device, button);
                            pending = true;
                        }
                        chrome = Some(edge.unwrap_or(PointerShape::Arrow));
                        platform.set_pointer_shape(pointer_shape(chrome, &pointer));
                        continue;
                    }
                    if let (Some(held), Some(at)) = (&mut press, device) {
                        match event.kind {
                            PointerKind::Motion => {
                                let scale = frame.map_or(1.0, |frame| frame.scale);
                                let threshold = f64::from(drag_threshold) * scale;
                                if drag(&bar, &mut moves, held, at, threshold) {
                                    pending = true;
                                }
                                if held.grab.is_some() {
                                    continue;
                                }
                            }
                            PointerKind::Release(MouseButton::Left) | PointerKind::Leave => {
                                let dragged = held.grab.is_some();
                                press = None;
                                if let Some((from, to)) = moves.end_drag(Instant::now()) {
                                    let tab = tabs.remove(from);
                                    tabs.insert(to, tab);
                                    active = tab::reordered(active, from, to);
                                }
                                if dragged {
                                    hovered = None;
                                    bar.set_hover(None);
                                    pending = true;
                                    continue;
                                }
                            }
                            _ => {}
                        }
                    }
                    let inside = |test: fn(&Frame, f64, f64) -> bool| {
                        frame.is_some_and(|frame| test(&frame, event.x, event.y))
                    };
                    let on_bar = free && inside(Frame::in_bar);
                    let on_panel = free && inside(Frame::in_panel);
                    let hover = device.filter(|_| on_bar).and_then(|at| bar.hit(at));
                    let down = matches!(event.kind, PointerKind::Press(_));
                    let on_title = controls.is_some()
                        && (titlebar.holds()
                            || control.is_some()
                            || on_bar && down && hover.is_none() && press.is_none());
                    if on_title || leave && titlebar.holds() {
                        match titlebar.handle(&event, Instant::now(), control) {
                            Some(Action::Move) => platform.start_move(),
                            Some(Action::DoubleClick { x, y }) => {
                                titlebar_action(&platform, gestures.double, (x, y));
                            }
                            Some(Action::MiddleClick { x, y }) => {
                                titlebar_action(&platform, gestures.middle, (x, y));
                            }
                            Some(Action::RightClick { x, y }) => {
                                titlebar_action(&platform, gestures.right, (x, y));
                            }
                            Some(Action::Click(Control::Minimize)) => platform.minimize(),
                            Some(Action::Click(Control::Maximize)) => platform.toggle_maximized(),
                            Some(Action::Click(Control::Close)) => {
                                let busy = busy_panes(&tabs, |_, _| settings.confirm_close);
                                if !closer.ask(Closing::Window, busy, false) {
                                    return Ok(Ending::Exit);
                                }
                                tracing::info!(
                                    "a program runs in a tab, so rappel asks before it closes"
                                );
                                pending = true;
                            }
                            None => {}
                        }
                    }
                    if let Some(controls) = &mut controls {
                        let shown = titlebar
                            .pressed()
                            .filter(|&pressed| Some(pressed) == control);
                        if (control, shown) != (under, controls_pressed) {
                            under = control;
                            controls_pressed = shown;
                            controls.set_hover(control);
                            controls.set_pressed(shown);
                            pending = true;
                        }
                    }
                    let hover = hover.filter(|_| !on_title && !on_label);
                    if hover != hovered {
                        hovered = hover;
                        bar.set_hover(hover);
                        pending = true;
                    }
                    let tipped = match hover {
                        Some(TabHit::Tab(index)) if press.is_none() => device.map(|at| (index, at)),
                        _ => None,
                    };
                    pending |= match event.kind {
                        PointerKind::Enter | PointerKind::Motion => {
                            tips.pointer(tipped, Instant::now())
                        }
                        PointerKind::Press(_)
                        | PointerKind::Wheel { .. }
                        | PointerKind::Scroll { .. } => tips.press(Instant::now()),
                        PointerKind::Release(_) | PointerKind::Leave => false,
                    };
                    chrome =
                        edge.or((on_title || on_bar || on_panel).then_some(PointerShape::Arrow));
                    platform.set_pointer_shape(pointer_shape(chrome, &pointer));
                    if on_title {
                        continue;
                    }
                    if on_bar {
                        if let PointerKind::Press(button) = event.kind {
                            let tab = match (button, hover) {
                                (MouseButton::Left, Some(TabHit::Tab(tab))) => Some(tab),
                                _ => None,
                            };
                            let id = tab.and_then(|tab| tabs.get(tab)).map(|tab| tab.id);
                            let count = tab_clicks.press(id, (event.x, event.y), Instant::now());
                            if let (Some(tab), 2) = (tab, count) {
                                actions.push(TabAction::Rename(tab));
                                continue;
                            }
                        }
                        if let (
                            PointerKind::Press(MouseButton::Left),
                            Some(TabHit::Tab(tab)),
                            Some(at),
                        ) = (event.kind, hover, device)
                        {
                            press = Some(Press {
                                tab,
                                at,
                                grab: None,
                            });
                        }
                        actions.extend(bar_action(event.kind, hover, device));
                        continue;
                    }
                    if on_panel {
                        if let (PointerKind::Press(MouseButton::Left), Some(at)) =
                            (event.kind, device)
                            && monitor.click(at)
                        {
                            taken_button = Some(MouseButton::Left);
                            pending = true;
                        }
                        continue;
                    }
                    let gripped = frame.zip(device).filter(|_| free).and_then(|(frame, at)| {
                        let tab = tabs.get(active)?;
                        let found =
                            tab.layout
                                .line_at(frame.grid(), frame.line(), at, frame.grip())?;
                        Some((tab, found, at))
                    });
                    if let Some((tab, (split, direction, cut), (x, y))) = gripped {
                        match event.kind {
                            PointerKind::Press(MouseButton::Left) => {
                                grip = Some(Grip {
                                    tab: tab.id,
                                    panes: tab.panes.len(),
                                    split,
                                    direction,
                                    grab: (x.saturating_sub(cut.x), y.saturating_sub(cut.y)),
                                });
                            }
                            PointerKind::Press(button) => taken_button = Some(button),
                            _ => {}
                        }
                        linker.set_at(None);
                        chrome = Some(grip_shape(direction));
                        platform.set_pointer_shape(pointer_shape(chrome, &pointer));
                        continue;
                    }
                    let shown = linker.hovered().cloned();
                    pending |= hover_link(&mut linker, &tabs, active, (&pointer, &hostname));
                    if let PointerKind::Press(button @ (MouseButton::Left | MouseButton::Middle)) =
                        event.kind
                        && linker.ctrl()
                        && let Some(link) = linker.hovered()
                    {
                        match links::target(&link.uri, &hostname) {
                            Some(target) if shown.as_ref() == Some(link) => platform.open(target),
                            _ => tracing::info!(
                                "the link under the pointer changed before the click, so it stays closed"
                            ),
                        }
                        taken_button = Some(button);
                        continue;
                    }
                    let shape = pointer_shape(chrome, &pointer);
                    platform.set_pointer_shape(linker.shape(shape));
                    if pointer.without_terminal(&event) {
                        continue;
                    }
                    let split = tabs.get(active).is_some_and(|tab| tab.panes.len() > 1);
                    if split
                        && on_pane.is_none()
                        && !pointer.holds()
                        && !matches!(
                            event.kind,
                            PointerKind::Motion
                                | PointerKind::Release(_)
                                | PointerKind::Enter
                                | PointerKind::Leave
                        )
                    {
                        if let PointerKind::Press(button) = event.kind {
                            taken_button = Some(button);
                        }
                        continue;
                    }
                    let pointed = tabs.get(active).map(|tab| tab.pointed(pointer.pane()));
                    if let (PointerKind::Press(_), Some(to)) = (event.kind, pointed)
                        && focus_pane(&mut tabs, active, to, (focused, visible), &mut finder)
                    {
                        if window {
                            platform.set_title(window_title(&tabs[active]));
                        }
                        pending = true;
                    }
                    if let Some(Pane { io, snapshot, .. }) = tabs
                        .get(active)
                        .zip(pointed)
                        .map(|(tab, at)| &tab.panes[at])
                    {
                        let handled = io.update(|terminal, input| {
                            pointer.handle(&event, Instant::now(), terminal, snapshot, input)
                        });
                        let Some(outcome) = handled else {
                            continue;
                        };
                        pending |= outcome.redraw;
                        platform.set_pointer_shape(linker.shape(pointer_shape(chrome, &pointer)));
                        if let Some(text) = outcome.copy {
                            platform.copy(Selection::Primary, text);
                        }
                        if outcome.paste {
                            platform.paste(Selection::Primary);
                        }
                    }
                }
                Event::Paste(text) => {
                    if finder.is_open() {
                        finder.type_text(&text, &tabs);
                        pending = true;
                    } else if let Some(pane) = tabs.get(active).map(Tab::pane) {
                        pending |= pane.io.paste(&text);
                    }
                }
                Event::Drop { x, y, dropped } => {
                    if closer.is_asking()
                        || menu_tab.is_some()
                        || monitor.lists()
                        || naming.is_some()
                        || listing
                    {
                        tracing::info!(
                            "a question, a menu, a list or the name of a tab is open, so rappel ignores the drop"
                        );
                        continue;
                    }
                    let text = drops::text(dropped, &hostname);
                    if text.is_empty() {
                        continue;
                    }
                    pending |= picker.close();
                    pending |= copier.close(&tabs);
                    if finder.is_open() {
                        finder.type_text(text.trim_end(), &tabs);
                        pending = true;
                        continue;
                    }
                    let to = frame.and_then(|frame| {
                        let tab = tabs.get(active)?;
                        tab.areas(frame.grid(), frame.line(), &mut areas, &mut cuts);
                        let at = frame.device_point(x, y);
                        areas.iter().position(|&area| inside(area, at))
                    });
                    if let Some(to) = to
                        && focus_pane(&mut tabs, active, to, (focused, visible), &mut finder)
                    {
                        if window {
                            platform.set_title(window_title(&tabs[active]));
                        }
                        pending = true;
                    }
                    if let Some(pane) = tabs.get(active).map(Tab::pane) {
                        pending |= pane.io.paste(&text);
                    }
                }
                Event::Wake => {
                    let mut ended = Vec::new();
                    let resume = settings.resume_claude_sessions_on_start && keeper.is_some();
                    for (index, tab) in tabs.iter_mut().enumerate() {
                        let pointed = tab.pointed(pointer.pane());
                        for at in 0..tab.panes.len() {
                            let state = match tab.panes[at].io.state() {
                                Ok(state) => state,
                                Err(error) => {
                                    ended.push((index, at, Err(error)));
                                    continue;
                                }
                            };
                            let shown = index == active;
                            let aimed = shown && at == tab.focused;
                            let under_pointer = shown && at == pointed;
                            if let Some(status) = state.exited {
                                ended.push((index, at, Ok(status)));
                            }
                            if let Some(pid) = state.gone {
                                tab.panes[at].resume_owner_gone(pid);
                            }
                            if shown {
                                pending |= state.damaged;
                            }
                            if under_pointer {
                                pointer.set_terminal(state.tracking, state.pointer);
                                let shape = pointer_shape(chrome, &pointer);
                                platform.set_pointer_shape(linker.shape(shape));
                            }
                            if let Some(finished) = state.finished
                                && settings
                                    .notify_on_command_done
                                    .is_some_and(|after| finished.took.as_secs_f64() >= after)
                                && !(shown && focused && visible)
                            {
                                pending |= tab.panes[at].marks.call() && visible;
                                let body = notices::command_body(finished);
                                let text = (tab.label(), body.as_str());
                                if let Some(notice) =
                                    notices.post(tab.owner(at), text, Instant::now())
                                {
                                    platform.notify(notice);
                                }
                            }
                            for event in state.events {
                                match event {
                                    rappel_vt::Event::Copy { target, text } if shown => {
                                        copy(&mut platform, focused, target, text);
                                    }
                                    rappel_vt::Event::Copy { .. } => tracing::info!(
                                        "a program in a hidden tab wrote the clipboard, so rappel drops it"
                                    ),
                                    rappel_vt::Event::Title(title) => {
                                        if window && aimed && tab.name.is_none() {
                                            platform.set_title(&title);
                                        }
                                        if tab.panes[at].title.as_deref() != Some(&title) {
                                            tab.panes[at].title = Some(title);
                                            pending = true;
                                        }
                                    }
                                    rappel_vt::Event::WorkingDirectory { host, path } => {
                                        if tab::is_local(&host, &hostname) {
                                            tab.panes[at].known_directory = Some(path.clone());
                                            tab.panes[at].directory = Some(path);
                                        }
                                    }
                                    rappel_vt::Event::Bell if visible => {
                                        if !shown && tab.panes[at].marks.call() {
                                            pending = true;
                                        }
                                        if notices::take_turn(&mut rung, Instant::now(), BELL_GAP) {
                                            platform.ring_bell();
                                        }
                                    }
                                    rappel_vt::Event::Bell => {
                                        tab.panes[at].marks.call();
                                        if settings.notify_on_bell {
                                            let ringer = tab.panes[at].ringer();
                                            let body = notices::bell_body(ringer.as_ref());
                                            let text = (tab.label(), body.as_str());
                                            let now = Instant::now();
                                            if let Some(notice) =
                                                notices.post(tab.owner(at), text, now)
                                            {
                                                platform.notify(notice);
                                            }
                                        }
                                    }
                                    rappel_vt::Event::Notify { .. }
                                        if shown && focused && visible =>
                                    {
                                        if notices::take_turn(
                                            &mut dropped,
                                            Instant::now(),
                                            DROP_LOG_GAP,
                                        ) {
                                            tracing::info!(
                                                "the shown tab posted a notification while rappel has the focus, so rappel drops it"
                                            );
                                        }
                                    }
                                    rappel_vt::Event::Notify { title, body } => {
                                        let title = match title.is_empty() {
                                            true => tab.label(),
                                            false => &title,
                                        };
                                        let text = (title, body.as_str());
                                        if let Some(notice) =
                                            notices.post(tab.owner(at), text, Instant::now())
                                        {
                                            platform.notify(notice);
                                        }
                                    }
                                    rappel_vt::Event::Progress(progress) => {
                                        let changed = tab.panes[at]
                                            .marks
                                            .set_progress(progress, Instant::now());
                                        pending |= changed && visible;
                                    }
                                    rappel_vt::Event::Status(status) => {
                                        let seen = shown && visible;
                                        let (changed, turned) =
                                            tab.panes[at].marks.set_status(status.as_ref(), seen);
                                        pending |= changed && visible;
                                        tab.panes[at].refresh_claude_session(resume);
                                        if let Some(status) = status
                                            && turned
                                            && !(seen && focused)
                                            && settings.notifies_on(status.state)
                                        {
                                            let body = notices::status_body(&status);
                                            let text = (tab.label(), body.as_str());
                                            let now = Instant::now();
                                            if let Some(notice) =
                                                notices.post(tab.owner(at), text, now)
                                            {
                                                platform.notify(notice);
                                            }
                                        }
                                    }
                                    rappel_vt::Event::Program(program) => {
                                        let changed =
                                            tab.panes[at].marks.set_program(program.as_deref());
                                        pending |= changed && visible && settings.mark_claude_tabs;
                                        match program {
                                            Some(_) => tab.panes[at].refresh_claude_session(resume),
                                            None => tab.panes[at].claude_session = None,
                                        }
                                    }
                                    rappel_vt::Event::Resume(body) => {
                                        tab.panes[at].take_resume_report(&body)
                                    }
                                }
                            }
                        }
                    }
                    for (index, at, end) in ended.into_iter().rev() {
                        if tabs[index].panes.len() > 1 {
                            match &end {
                                Ok(status) => tracing::info!(
                                    %status,
                                    "the shell of a pane exited, so the pane closes"
                                ),
                                Err(error) => tracing::error!(
                                    %error,
                                    "the IO thread of a pane failed, so the pane closes"
                                ),
                            }
                            let tab = &mut tabs[index];
                            if end.is_err()
                                && let Some(notice) = notices.post(
                                    tab.owner(at),
                                    (tab.label(), PANE_FAILED),
                                    Instant::now(),
                                )
                            {
                                platform.notify(notice);
                            }
                            let moved = at == tab.focused;
                            let pointed = pointer.pane() == Some(tab.panes[at].pid);
                            tab.remove(at);
                            if index == active {
                                tab.show(focused, visible);
                                if moved || pointed {
                                    shown_tab(
                                        tab,
                                        window,
                                        &mut platform,
                                        (&mut pointer, chrome, &linker),
                                    );
                                }
                                if moved {
                                    finder.close(&tabs);
                                }
                            }
                            resized = true;
                            pending = true;
                            continue;
                        }
                        if end.is_err() && (tabs.len() > 1 || !window) {
                            let tab = &tabs[index];
                            let text = (tab.label(), FAILED);
                            if let Some(notice) = notices.post(tab.owner(at), text, Instant::now())
                            {
                                platform.notify(notice);
                            }
                        }
                        if tabs.len() > 1 {
                            match end {
                                Ok(status) => tracing::info!(
                                    %status,
                                    "the shell of a tab exited, so the tab closes"
                                ),
                                Err(error) => tracing::error!(
                                    %error,
                                    "the IO thread of a tab failed, so the tab closes"
                                ),
                            }
                            let shown = (focused, visible);
                            let closed = close_tab(&mut tabs, &mut active, index, shown);
                            if closed.is_some() {
                                moves.closed(index, Instant::now());
                                press = None;
                            }
                            if closed == Some(true) {
                                shown_tab(
                                    &tabs[active],
                                    window,
                                    &mut platform,
                                    (&mut pointer, chrome, &linker),
                                );
                            }
                            pending = true;
                            continue;
                        }
                        if respawn {
                            continue;
                        }
                        let status = match end {
                            Ok(status) => status,
                            Err(error) if window => return Err(error),
                            Err(error) => {
                                tracing::error!(
                                    %error,
                                    "the IO thread of the last tab failed, so the band hides and a new tab starts"
                                );
                                let effect =
                                    toggle.request(Instant::now(), Request::Hide, focused, false);
                                pending |= effect == Effect::Fade;
                                respawn = true;
                                continue;
                            }
                        };
                        match after_exit(window, tabs[index].panes[at].spawned.elapsed()) {
                            AfterExit::Quit => {
                                tracing::info!(%status, "the shell exited, so rappel exits");
                                return Ok(Ending::Exit);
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
                                let effect =
                                    toggle.request(Instant::now(), Request::Hide, focused, false);
                                pending |= effect == Effect::Fade;
                                respawn = true;
                            }
                        }
                    }
                }
            }
        }
        if let (true, Some(frame)) = (std::mem::take(&mut resized), frame) {
            let cell = fonts.cell(frame.scale)?;
            pointer.set_cell((cell.width, cell.height), frame.scale);
            let grid = grid_size(&mut fonts, frame)?;
            let changed = cells.replace(grid) != Some(grid);
            if tabs.is_empty() {
                if changed {
                    let started = first_tabs(
                        (
                            saved.take(),
                            settings.resume_claude_sessions_on_start,
                            settings.resume_claude_sessions_prompt.as_deref(),
                        ),
                        (frame, cell, launch(&settings, keeper.as_ref())),
                        (colors, &theme, focused),
                        links,
                    )?;
                    (tabs, active) = started;
                    moves.reset(tabs.len(), Instant::now());
                }
            } else {
                let mut fitted = false;
                for tab in &mut tabs {
                    fitted |= fit(tab, frame, cell);
                }
                if fitted {
                    tracing::info!(
                        cols = grid.cols,
                        rows = grid.rows,
                        "the panes take the grids of their areas in a new grid"
                    );
                }
            }
            pointer.set_origin(frame.origin(place_of(&tabs, active, frame, pointer.pane())));
        }
        for action in std::mem::take(&mut actions) {
            if press.is_some_and(|held| action != TabAction::Switch(held.tab)) {
                press = None;
                moves.cancel_drag(Instant::now());
            }
            let count = tabs.len();
            let shown = (focused, visible);
            let to = match action {
                _ if count == 0 || respawn => None,
                TabAction::New => {
                    let Some(grid) = cells else {
                        continue;
                    };
                    let dir = tabs
                        .get(active)
                        .and_then(|tab| tab.pane().working_directory());
                    let launch = launch(&settings, keeper.as_ref());
                    let started = start_tab(
                        (grid, dir.as_deref(), launch),
                        colors,
                        &theme,
                        focused,
                        links,
                    )
                        .or_else(|error| {
                            tracing::info!(
                                %error,
                                "the new tab cannot start in the directory of the current one, so it starts in rappel's"
                            );
                            let start = (grid, None, launch);
                            start_tab(start, colors, &theme, focused, links)
                        });
                    match started {
                        Ok(started) => {
                            tabs.push(started);
                            moves.opened(tabs.len() - 1, Instant::now());
                            Some(tabs.len() - 1)
                        }
                        Err(error) => {
                            tracing::warn!(%error, "the new tab cannot start");
                            None
                        }
                    }
                }
                TabAction::Close { index, asked } if index < count => {
                    let busy = match asked || !settings.confirm_close {
                        true => Vec::new(),
                        false => busy_panes(&tabs, |place, _| place == index),
                    };
                    if closer.ask(Closing::Tab(tabs[index].id), busy, keyed) {
                        tracing::info!(
                            "a program runs in the tab, so rappel asks before it closes the tab"
                        );
                        pending = true;
                        continue;
                    }
                    match close_tab(&mut tabs, &mut active, index, shown) {
                        Some(switched) => {
                            moves.closed(index, Instant::now());
                            if switched {
                                shown_tab(
                                    &tabs[active],
                                    window,
                                    &mut platform,
                                    (&mut pointer, chrome, &linker),
                                );
                            }
                            pending = true;
                        }
                        None if window => {
                            tracing::info!("the last tab closed, so rappel exits");
                            return Ok(Ending::Exit);
                        }
                        None => {
                            tracing::info!(
                                "the last tab closed, so the band hides and a new tab starts"
                            );
                            let effect =
                                toggle.request(Instant::now(), Request::Hide, focused, false);
                            pending |= effect == Effect::Fade;
                            respawn = true;
                        }
                    }
                    None
                }
                TabAction::Close { .. } => None,
                TabAction::Switch(index) => Some(index),
                TabAction::Previous => Some(tab::neighbor(active, count, false)),
                TabAction::Next => Some(tab::neighbor(active, count, true)),
                TabAction::Scroll(forward) => tab::moved(active, count, forward),
                TabAction::MoveLeft | TabAction::MoveRight => {
                    let right = action == TabAction::MoveRight;
                    if let Some(place) = tab::moved(active, count, right) {
                        moves.moved(active, place, Instant::now());
                        tabs.swap(active, place);
                        active = place;
                        pending = true;
                    }
                    None
                }
                TabAction::List => {
                    listing = !listing;
                    if listing {
                        let marks = tabs.iter().map(|tab| mark(tab, &settings));
                        list.open(tabs.iter().map(Tab::label), marks, active);
                    }
                    pending = true;
                    None
                }
                TabAction::Rename(index) => {
                    if let Some(tab) = tabs.get(index) {
                        naming = Some(tab.id);
                        menu_tab = None;
                        listing = false;
                        field.open(tab.label());
                        if let Some(frame) = frame {
                            let anchor = name_anchor(frame, side, &bar, index);
                            field.lay_out(frame.scale, anchor);
                        }
                        pending = true;
                    }
                    None
                }
                TabAction::Split(direction) => {
                    let Some(frame) = frame else {
                        continue;
                    };
                    let cell = fonts.cell(frame.scale)?;
                    let line = frame.line();
                    let place = tabs[active].place(frame.grid(), line);
                    if !layout::splits(place, direction, line, (cell.width, cell.height)) {
                        tracing::info!("the pane is too small to split, so it stays as it is");
                        continue;
                    }
                    let (_, _, half) = layout::divide(place, direction, 0.5, line);
                    let grid = grid_in(half, cell);
                    let dir = tabs[active].pane().working_directory();
                    let launch = launch(&settings, keeper.as_ref());
                    let started = start_pane(
                        (grid, dir.as_deref(), launch),
                        colors,
                        &theme,
                        focused,
                        links,
                    )
                    .or_else(|error| {
                        tracing::info!(
                            %error,
                            "the new pane cannot start in the directory of the current one, so it starts in rappel's"
                        );
                        let start = (grid, None, launch);
                        start_pane(start, colors, &theme, focused, links)
                    });
                    match started {
                        Ok(pane) => {
                            finder.close(&tabs);
                            let tab = &mut tabs[active];
                            tab.split(direction, pane);
                            tab.show(focused, visible);
                            fit(tab, frame, cell);
                            shown_tab(tab, window, &mut platform, (&mut pointer, chrome, &linker));
                            pending = true;
                        }
                        Err(error) => tracing::warn!(%error, "the new pane cannot start"),
                    }
                    None
                }
                TabAction::ClosePane { index, pid, asked } => {
                    let Some(at) = tabs
                        .get(index)
                        .and_then(|tab| tab.panes.iter().position(|pane| pane.pid == pid))
                    else {
                        continue;
                    };
                    if tabs[index].panes.len() < 2 {
                        actions.push(TabAction::Close { index, asked });
                        pending = true;
                        continue;
                    }
                    let busy = match asked || !settings.confirm_close {
                        true => Vec::new(),
                        false => busy_panes(&tabs, |place, pane| place == index && pane.pid == pid),
                    };
                    let owner = Owner {
                        tab: tabs[index].id,
                        pane: pid,
                    };
                    if closer.ask(Closing::Pane(owner), busy, keyed) {
                        tracing::info!(
                            "a program runs in the pane, so rappel asks before it closes the pane"
                        );
                        pending = true;
                        continue;
                    }
                    let moved = at == tabs[index].focused;
                    if index == active && moved {
                        finder.close(&tabs);
                    }
                    let tab = &mut tabs[index];
                    let pointed = pointer.pane() == Some(pid);
                    tab.remove(at);
                    if let Some(frame) = frame {
                        fit(tab, frame, fonts.cell(frame.scale)?);
                    }
                    if index == active {
                        tab.show(focused, visible);
                        if moved || pointed {
                            shown_tab(tab, window, &mut platform, (&mut pointer, chrome, &linker));
                        }
                    }
                    pending = true;
                    None
                }
                TabAction::Focus(side) => {
                    let Some(frame) = frame else {
                        continue;
                    };
                    let tab = &tabs[active];
                    tab.areas(frame.grid(), frame.line(), &mut areas, &mut cuts);
                    if let Some(to) = layout::neighbor(&areas, tab.focused, side)
                        && focus_pane(&mut tabs, active, to, shown, &mut finder)
                    {
                        if window {
                            platform.set_title(window_title(&tabs[active]));
                        }
                        pending = true;
                    }
                    None
                }
                TabAction::FocusPane(pid) => {
                    let to = tabs[active].panes.iter().position(|pane| pane.pid == pid);
                    if let Some(to) = to
                        && focus_pane(&mut tabs, active, to, shown, &mut finder)
                    {
                        if window {
                            platform.set_title(window_title(&tabs[active]));
                        }
                        pending = true;
                    }
                    None
                }
                TabAction::Menu(index, at) => {
                    if let Some(tab) = tabs.get(index) {
                        menu_tab = Some(tab.id);
                        menu.open(at);
                        if let Some(frame) = frame {
                            menu.lay_out(&mut ui_fonts, frame.scale, menu_anchor(frame, side));
                        }
                        pending = true;
                    }
                    None
                }
            };
            if let Some(to) = to
                && switch_tab(&mut tabs, &mut active, to, shown)
            {
                shown_tab(
                    &tabs[active],
                    window,
                    &mut platform,
                    (&mut pointer, chrome, &linker),
                );
                pending = true;
            }
        }
        let now = Instant::now();
        if awaited.is_some_and(|at| now >= at + FRAME_WAIT) {
            awaited = None;
        }
        if toggle.step(now) {
            pending = true;
        }
        if moves.count() != tabs.len() {
            moves.reset(tabs.len(), now);
        }
        if moves.step(now) {
            pending = true;
        }
        let shown = !toggle.is_hidden();
        if shown != visible {
            visible = shown;
            if !visible {
                let resume = settings.resume_claude_sessions_on_start && keeper.is_some();
                for pane in tabs.iter_mut().flat_map(|tab| &mut tab.panes) {
                    pane.refresh_directory();
                    pane.refresh_claude_session(resume);
                }
            }
            for (index, tab) in tabs.iter_mut().enumerate() {
                for pane in &mut tab.panes {
                    if pane.io.take_printed() && visible && shown_before && index != active {
                        pane.marks.call();
                    }
                }
            }
            shown_before |= visible;
            bar.reset_widths();
            if let Some(tab) = tabs.get(active) {
                for pane in &tab.panes {
                    pane.io.set_visible(visible);
                }
            }
            if let Some(icon) = &icon {
                icon.set_shown(visible);
            }
        }
        blink.set_shown(visible, now);
        if toggle.is_hiding() {
            closer.cancel();
        }
        if toggle.is_hiding() || !visible || closer.is_asking() {
            listing = false;
            monitor.close_list();
            menu_tab = None;
            naming = None;
            pending |= finder.close(&tabs);
            pending |= picker.close();
            pending |= copier.close(&tabs);
        }
        if finder.is_open() && finder.tab() != tabs.get(active).map(|tab| tab.id) {
            pending |= finder.close(&tabs);
        }
        pending |= picker.check(tabs.get(active));
        pending |= copier.check(&tabs, active);
        pending |= finder.step(&tabs);
        pending |= monitor.step(visible) && monitor.shows() && visible;
        let overlaid = closer.is_asking()
            || finder.is_open()
            || picker.is_open()
            || copier.is_open()
            || naming.is_some();
        if overlaid || menu_tab.is_some() || listing || monitor.lists() || !visible {
            linker.set_at(None);
            pending |= tips.leave(now);
        }
        if toggle.is_hiding() {
            pending |= tips.leave(now);
        }
        pending |= tips.step(now, |at| match bar.hit(at) {
            Some(TabHit::Tab(index)) => bar.cut_title(index).map(|title| (index, title)),
            _ => None,
        });
        if hover_link(&mut linker, &tabs, active, (&pointer, &hostname)) {
            pending = true;
            let shape = pointer_shape(chrome, &pointer);
            platform.set_pointer_shape(linker.shape(shape));
        }
        pending |= moves.turn_to(listing, now);
        let gone = |id: TabId| !tabs.iter().any(|tab| tab.id == id);
        pending |= closer.forget(|owner| {
            tabs.iter().any(|tab| {
                tab.id == owner.tab && tab.panes.iter().any(|pane| pane.pid == owner.pane)
            })
        });
        if menu_tab.is_some_and(gone) || naming.is_some_and(gone) {
            menu_tab = None;
            naming = None;
            pending = true;
        }
        if blink.cursor_shown(now) != blinked {
            pending = true;
        }
        let turn = spin.turn(now);
        if turn != spun && stepping(&tabs) {
            pending = true;
        }
        spun = turn;
        let shown_panes = tabs.get(active).map_or(&[][..], |tab| &tab.panes);
        if shown_panes
            .iter()
            .any(|pane| pane.sync.deadline().is_some_and(|until| now >= until))
        {
            pending = true;
        }
        if let Some(about) = &mut about
            && let Err(error) = about.tick(&mut platform, &mut ui_fonts, now)
        {
            tracing::warn!(%error, "the About window cannot be drawn");
        }
        if !visible {
            pending = false;
        }
        if toggle.is_cleared() && awaited.is_none() {
            platform.unmap();
            slowness.forget_input();
            frame = None;
            toggle.unmapped();
        }
        if let (true, false, Some(grid)) = (respawn, toggle.is_hiding(), cells) {
            let shown = !toggle.is_hidden();
            let started = start_tab(
                (grid, None, launch(&settings, keeper.as_ref())),
                colors,
                &theme,
                focused,
                links,
            )?;
            started.pane().io.set_visible(shown);
            tabs.clear();
            tabs.push(started);
            moves.reset(tabs.len(), now);
            active = 0;
            respawn = false;
            pending |= shown;
        }
        if let Some(keeper) = &mut keeper {
            keeper.keep(&tabs, active);
        }
        if let (true, Some(drawn), true, None) = (toggle.faded_out(now), frame, pending, awaited) {
            let (width, height) = drawn.device();
            let acquired = renderer.acquire(width, height)?;
            slowness.wait_for_image(now, renderer.last_wait(), acquired);
            if acquired == Acquired::Waiting {
                continue;
            }
            if opaque {
                platform.set_opaque(false);
                opaque = false;
            }
            if blurred {
                platform.set_blur(false);
                blurred = false;
            }
            if acquired == Acquired::Ready {
                platform.request_frame();
                renderer.present(&cleared(drawn, background))?;
            } else {
                tracing::info!(
                    "the empty frame of the hide was skipped, so the next show may start with the band as it was"
                );
            }
            pending = false;
            awaited = Some(now);
            toggle.cleared();
            continue;
        }
        if let (true, Some(tab)) = (visible, tabs.get_mut(active)) {
            for pane in &mut tab.panes {
                pane.marks.seen();
            }
        }
        bar.set_titles(tabs.iter().map(Tab::label));
        bar.set_active(active);
        bar.set_marks(tabs.iter().map(|tab| mark(tab, &settings)));
        bar.set_spin(turn);
        if let (true, Some(frame)) = (visible, frame) {
            bar.set_reserve(match copier.is_open() {
                true => copier.label.reserve(&mut ui_fonts, frame.scale),
                false => 0,
            });
            let (widths, animate) = bar.widths(&mut ui_fonts, frame.scale, frame.tab_bar().width);
            pending |= moves.set_widths(widths, animate, now);
        }
        bar.set_slots(&moves.slots(now));
        bar.set_dragged(moves.dragged());
        bar.set_turn(moves.turn(now));
        if listing {
            list.set_titles(tabs.iter().map(Tab::label));
            list.set_marks(tabs.iter().map(|tab| mark(tab, &settings)));
            list.set_spin(turn);
        }
        let named = naming.and_then(|id| tabs.iter().position(|tab| tab.id == id));
        let (Some(tab), Some(frame), true, None) = (tabs.get_mut(active), frame, pending, awaited)
        else {
            continue;
        };
        let (width, height) = frame.device();
        let acquired = renderer.acquire(width, height)?;
        slowness.wait_for_image(now, renderer.last_wait(), acquired);
        if acquired != Acquired::Ready {
            continue;
        }
        let line = frame.line();
        tab.areas(frame.grid(), line, &mut areas, &mut cuts);
        let aimed = tab.focused;
        let fields =
            finder.is_open() || picker.is_open() || copier.is_open() || naming.is_some() || listing;
        let typing = !closer.is_asking() && menu_tab.is_none() && !monitor.lists() && !fields;
        let mut taken = false;
        let mut forgotten = false;
        let shown_tab = tab.id;
        for (index, pane) in tab.panes.iter_mut().enumerate() {
            if picker.holds(shown_tab, pane.pid) {
                taken = true;
                continue;
            }
            let Pane {
                io, snapshot, sync, ..
            } = pane;
            if !io.snapshot(snapshot, |synchronized| sync.allows(synchronized, now)) {
                continue;
            }
            taken = true;
            if copier.holds(shown_tab, pane.pid) && !snapshot.in_copy_mode() {
                forgotten = copier.forget();
            }
            if let (true, Some(preedit)) = (typing && index == aimed, &preedit) {
                snapshot.show_preedit(&preedit.text, preedit.caret.clone());
            }
            snapshot.reorder();
        }
        if !taken {
            pending = false;
            continue;
        }
        let shown = &tab.panes[aimed].snapshot;
        blink.set_cursor(blink::Cursor::of(shown), now);
        blinked = blink.cursor_shown(now);
        let cell = fonts.cell(frame.scale)?;
        let caret_at = cursor_cell(shown, cell, areas[aimed]);
        let level = toggle.level(now);
        let wanted = alpha == u8::MAX && level == 1.0;
        if wanted != opaque {
            platform.set_opaque(wanted);
            opaque = wanted;
        }
        let blur = settings.blur && alpha < u8::MAX && level == 1.0;
        if blur != blurred {
            platform.set_blur(blur);
            blurred = blur;
        }
        let scale = frame.scale;
        let mut parts = Vec::with_capacity(tab.panes.len());
        for (pane, &place) in tab.panes.iter_mut().zip(&areas) {
            pane.view.set_cursor_shown(blinked);
            pane.view.set_labels(picker.labels(shown_tab, pane.pid));
            parts.push(pane.view.scene(
                &pane.snapshot,
                &mut fonts,
                scale,
                frame.device(),
                place,
            )?);
        }
        fills_of(&parts, (background, alpha), &mut fills);
        let Some(mut scene) = join(parts, background, &fills, &kept_fills) else {
            continue;
        };
        kept_fills.clone_from(&fills);
        let area = frame.tab_bar();
        let place = (area.x, area.y);
        let button = bar.list_button(scale, place, area.width);
        let name_at = named.map(|index| name_anchor(frame, side, &bar, index));
        scene
            .strips
            .extend(bar.rows(&mut ui_fonts, scale, place, area.width)?);
        let framed = controls.is_some();
        if let Some(controls) = &mut controls {
            let header = frame.bar();
            let rows = controls.rows(scale, (header.x, header.y), header.width);
            scene.strips.extend(rows);
        }
        let panel = frame.panel.zip(frame.panel());
        if let Some((panel, area)) = panel {
            monitor.view.set_side(panel.side);
            let place = (area.x, area.y);
            let size = (area.width, area.height);
            let fonts = (&mut ui_fonts, &mut fonts);
            monitor.view.lay_out(fonts, scale, place, size)?;
        }
        let listed = panel.and_then(|(panel, _)| monitor.list_place(panel.side, frame.body()));
        if listed.is_none() {
            monitor.close_list();
        }
        if panel.is_some() {
            scene.strips.push(monitor.view.row());
        }
        let border = theme.tab_bar.line;
        let rect = |area: Area| Rect {
            x: area.x,
            y: area.y,
            width: area.width,
            height: area.height,
            color: border,
        };
        drawn.clear();
        drawn.extend(frame.lines().into_iter().flatten().map(rect));
        drawn.extend(cuts.iter().copied().map(rect));
        let moved = drawn != lines;
        if moved {
            std::mem::swap(&mut lines, &mut drawn);
        }
        if let Some(place) = listed {
            let fonts = (&mut ui_fonts, &mut fonts);
            scene.popup = Some(monitor.list.popup(fonts, scale, place)?);
        }
        if listing {
            let (edge, limit) = bar_edges(frame, side);
            let anchor = ListAnchor {
                right: button.x + button.width as i32,
                edge,
                limit,
            };
            scene.popup = Some(list.popup(&mut ui_fonts, scale, anchor)?);
        }
        if menu_tab.is_some() {
            let anchor = menu_anchor(frame, side);
            scene.popup = Some(menu.popup(&mut ui_fonts, scale, anchor)?);
        }
        if let Some(anchor) = name_at {
            scene.popup = Some(field.popup(&mut ui_fonts, scale, anchor)?);
        }
        if finder.is_open() {
            scene.popup = Some(finder.view.popup(&mut ui_fonts, scale, areas[aimed])?);
        }
        if scene.popup.is_none() {
            let cell = (cell.width, cell.height);
            scene.popup = picker.popup(&mut ui_fonts, scale, (areas[aimed], cell))?;
        }
        if scene.popup.is_none() {
            scene.popup = linker.popup(&mut ui_fonts, scale, frame.body())?;
        }
        if scene.popup.is_none() {
            scene.popup = tips.popup(&mut ui_fonts, scale, frame.body())?;
        }
        if closer.is_asking() {
            closer.view.lay_out(&mut ui_fonts, scale, frame.body())?;
            scene.strips.push(closer.view.dimming());
            scene.popup = Some(closer.view.popup());
        }
        let state = match (filled, frame.tiled) {
            (true, _) => WindowState::Filled,
            (false, true) => WindowState::Tiled,
            (false, false) => WindowState::Free,
        };
        let wanted = Styled {
            state,
            framed,
            margin: frame.margin,
            focused,
            high_contrast,
            border: theme.tab_bar.line,
            scale,
        };
        if styled.as_ref().is_none_or(|(kept, _)| *kept != wanted) {
            styled = Some((wanted, wanted.style()));
        }
        let style = styled.as_ref().and_then(|(_, style)| style.as_ref());
        scene.frame = style.map(|style| style.frame(frame.body()));
        scene.strips.push(Row {
            id: 7,
            y: 0,
            damaged: moved,
            backgrounds: &lines,
            corners: &[],
            rings: &[],
            glyphs: &[],
            decorations: &[],
            graphs: &[],
            samples: &[],
        });
        scene.body = (frame.margin > 0).then(|| frame.body());
        scene.background.a = alpha;
        scene.opacity = toggle.opacity(now) as f32;
        scene.zoom = toggle.zoom(now) as f32;
        let input = match (typing, fields, &scene.popup) {
            _ if !settings.input_method.takes_text(&desktop) => None,
            (true, _, _) => Some(TextInput {
                purpose: InputPurpose::Terminal,
                caret: caret(caret_at, scale),
            }),
            (false, true, Some(popup)) => Some(TextInput {
                purpose: InputPurpose::Field,
                caret: caret(popup.frame.area, scale),
            }),
            (false, _, _) => None,
        };
        platform.set_text_input(input);
        if scene.popup.is_none() && copier.is_open() {
            scene.popup = Some(copier.label.popup(&mut ui_fonts, scale, area.x, button)?);
        }
        platform.request_frame();
        renderer.present(&scene)?;
        slowness.ask_frame(Instant::now());
        awaited = Some(now);
        pending = forgotten;
    }
}

fn programs(settings: &Settings, keeper: Option<&Keeper>) -> bool {
    settings.resume_programs_on_start && keeper.is_some()
}

fn launch<'a>(settings: &'a Settings, keeper: Option<&Keeper>) -> Launch<'a> {
    Launch {
        term: settings.term(),
        programs: programs(settings, keeper),
        integration: settings.shell_integration,
    }
}

fn start_tab(
    start: (Grid, Option<&Path>, Launch<'_>),
    colors: Colors,
    theme: &Theme,
    focused: bool,
    (waker, scopes): (&Waker, &Scopes),
) -> Result<Tab, Error> {
    let waker = waker.clone();
    Tab::start(start, colors, theme, focused, scopes, move || waker.wake())
}

fn start_pane(
    start: (Grid, Option<&Path>, Launch<'_>),
    colors: Colors,
    theme: &Theme,
    focused: bool,
    (waker, scopes): (&Waker, &Scopes),
) -> Result<Pane, Error> {
    let waker = waker.clone();
    Pane::start(start, colors, theme, focused, scopes, move || waker.wake())
}

fn fit(tab: &mut Tab, frame: Frame, cell: CellMetrics) -> bool {
    let (mut places, mut lines) = (Vec::new(), Vec::new());
    tab.areas(frame.grid(), frame.line(), &mut places, &mut lines);
    let mut changed = false;
    for (pane, place) in tab.panes.iter_mut().zip(places) {
        changed |= pane.resize(grid_in(place, cell));
    }
    changed
}

fn place_of(tabs: &[Tab], active: usize, frame: Frame, pane: Option<u32>) -> Area {
    let grid = frame.grid();
    tabs.get(active)
        .map_or(grid, |tab| tab.area(tab.pointed(pane), grid, frame.line()))
}

fn fills_of(parts: &[Scene], (band, alpha): (Rgba, u8), fills: &mut Vec<(u64, Rect)>) {
    fills.clear();
    if parts.len() < 2 {
        return;
    }
    for part in parts.iter().filter(|part| part.background != band) {
        let color = Rgba {
            a: alpha,
            ..part.background
        };
        fills.extend(part.terminals.iter().map(|terminal| {
            let area = terminal.area;
            let fill = Rect {
                x: area.x,
                y: 0,
                width: area.width,
                height: area.height,
                color,
            };
            (terminal.key, fill)
        }));
    }
}

fn join<'a>(
    parts: Vec<Scene<'a>>,
    band: Rgba,
    fills: &'a [(u64, Rect)],
    kept: &[(u64, Rect)],
) -> Option<Scene<'a>> {
    let mut parts = parts.into_iter();
    let mut scene = parts.next()?;
    for part in parts {
        scene.background = band;
        scene.terminals.extend(part.terminals);
    }
    for terminal in &mut scene.terminals {
        let Some(fill) = fills.iter().find(|(key, _)| *key == terminal.key) else {
            continue;
        };
        let offset = i32::try_from(terminal.offset).unwrap_or(0);
        let row = Row {
            id: FILL_ROW,
            y: terminal.area.y.saturating_add(offset),
            damaged: !kept.contains(fill),
            backgrounds: std::slice::from_ref(&fill.1),
            corners: &[],
            rings: &[],
            glyphs: &[],
            decorations: &[],
            graphs: &[],
            samples: &[],
        };
        terminal.rows.insert(0, row);
    }
    Some(scene)
}

fn open_store() -> Option<Store> {
    let Some(path) = rappel_store::path() else {
        tracing::warn!("neither XDG_STATE_HOME nor HOME is set, so rappel keeps no tabs");
        return None;
    };
    Store::open(&path)
        .inspect_err(|error| {
            tracing::warn!(path = %path.display(), %error, "rappel keeps no tabs");
        })
        .ok()
}

fn read_session(store: &Store) -> Session {
    store.session().unwrap_or_else(|error| {
        tracing::warn!(%error, "rappel cannot read the tabs of its last run, so it starts with one");
        Session::default()
    })
}

fn first_tabs(
    (saved, resume, prompt): (Option<Session>, bool, Option<&str>),
    (frame, cell, launch): (Frame, CellMetrics, Launch<'_>),
    (colors, theme, focused): (Colors, &Theme, bool),
    links: (&Waker, &Scopes),
) -> Result<(Vec<Tab>, usize), Error> {
    let saved = saved.unwrap_or_default();
    if launch.programs {
        resume::remove_files();
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut tabs = Vec::new();
    for kept in saved.tabs {
        let mut tab = Tab {
            id: kept.id,
            name: kept.name,
            panes: Vec::new(),
            layout: session::layout(&kept.layout),
            focused: kept.focused,
        };
        let mut places = vec![frame.grid(); kept.panes.len()];
        tab.layout
            .areas(frame.grid(), frame.line(), &mut places, &mut Vec::new());
        for (mut pane, place) in kept.panes.into_iter().zip(places) {
            let dir = session::restore_directory(pane.directory.take(), home.clone());
            let start = |dir| {
                let start = (grid_in(place, cell), dir, launch);
                start_pane(start, colors, theme, focused, links)
            };
            let started = start(dir.as_deref()).or_else(|error| {
                tracing::info!(
                    %error,
                    "a pane of a restored tab cannot start in its directory, so it starts in rappel's"
                );
                start(None)
            });
            match started {
                Ok(mut started) => {
                    let at = (tabs.len() + 1, tab.panes.len() + 1);
                    restore_pane(&mut started, pane, (resume, prompt, launch.programs), at);
                    tab.panes.push(started);
                }
                Err(error) => {
                    let session = pane.claude_session.as_deref().filter(|_| resume);
                    tracing::warn!(
                        %error,
                        session = session.map(tracing::field::display),
                        "a pane of a restored tab cannot start"
                    );
                    tab.cut(tab.panes.len());
                }
            }
        }
        if tab.panes.is_empty() {
            continue;
        }
        fit(&mut tab, frame, cell);
        tabs.push(tab);
    }
    if tabs.is_empty() {
        let start = (grid_in(frame.grid(), cell), None, launch);
        let tab = start_tab(start, colors, theme, focused, links)?;
        return Ok((vec![tab], 0));
    }
    tracing::info!(
        count = tabs.len(),
        "rappel restores the tabs of its last run"
    );
    let active = saved
        .active
        .and_then(|id| tabs.iter().position(|tab| tab.id == id))
        .unwrap_or(0);
    for (index, tab) in tabs.iter_mut().enumerate() {
        if index == active {
            tab.show(focused, true);
        } else {
            tab.hide();
        }
    }
    Ok((tabs, active))
}

fn restore_pane(
    pane: &mut Pane,
    kept: SavedPane,
    (resume, prompt, programs): (bool, Option<&str>, bool),
    (tab, at): (usize, usize),
) {
    let program = kept.resume.as_ref().filter(|_| programs);
    if let Some((command, file)) = program.and_then(resume::prepare) {
        let until = Instant::now() + claude::RESUME_WAIT;
        let restored = Restored {
            tab,
            pane: at,
            session: None,
        };
        pane.io
            .type_at_prompt(&command, until, Some(file), restored);
        return;
    }
    pane.claude_session = kept
        .claude_session
        .filter(|id| resume && claude::is_uuid(id) && claude::has_conversation(id));
    if let Some(id) = pane.claude_session.as_deref()
        && let Some(command) = claude::resume_command(id, prompt)
    {
        tracing::info!(
            tab,
            pane = at,
            session = %id,
            "rappel resumes the Claude Code session of a restored pane once its shell waits for input"
        );
        let now = Instant::now();
        let restored = Restored {
            tab,
            pane: at,
            session: Some(id.to_owned()),
        };
        pane.io
            .type_at_prompt(&command, now + claude::RESUME_WAIT, None, restored);
        pane.resumes_until = Some(now + claude::RESUME_HOLD);
    }
}

fn keep_tabs(keeper: &mut Option<Keeper>, tabs: &mut [Tab], active: usize, resume: bool) {
    let Some(keeper) = keeper else {
        return;
    };
    for (tab, panes) in tabs.iter_mut().map(|tab| &mut tab.panes).enumerate() {
        for (at, pane) in panes.iter_mut().enumerate() {
            pane.refresh_directory();
            pane.refresh_claude_session(resume);
            let record = pane.records.as_ref().and_then(Records::record);
            if resume
                && pane.marks.runs_claude()
                && pane.claude_session.is_none()
                && record.is_none()
            {
                tracing::warn!(
                    tab = tab + 1,
                    pane = at + 1,
                    "rappel finds no session to resume of the Claude Code in a pane"
                );
            }
        }
    }
    keeper.keep_now(tabs, active);
}

fn switch_tab(tabs: &mut [Tab], active: &mut usize, to: usize, shown: (bool, bool)) -> bool {
    if to == *active || to >= tabs.len() {
        return false;
    }
    tabs[*active].hide();
    *active = to;
    tabs[to].show(shown.0, shown.1);
    true
}

fn close_tab(
    tabs: &mut Vec<Tab>,
    active: &mut usize,
    index: usize,
    shown: (bool, bool),
) -> Option<bool> {
    if tabs.len() <= 1 {
        return None;
    }
    let was_active = index == *active;
    drop(tabs.remove(index));
    *active = tab::after_removal(*active, index, tabs.len());
    if was_active {
        tabs[*active].show(shown.0, shown.1);
    }
    Some(was_active)
}

fn shown_tab(
    tab: &Tab,
    window: bool,
    platform: &mut Platform,
    (pointer, chrome, linker): (&mut Pointer, Option<PointerShape>, &Linker),
) {
    aim(pointer, tab.pane());
    if window {
        platform.set_title(window_title(tab));
    }
    platform.set_pointer_shape(linker.shape(pointer_shape(chrome, pointer)));
}

fn aim(pointer: &mut Pointer, pane: &Pane) {
    let state = pane
        .io
        .update(|terminal, _| (terminal.mouse_tracking(), terminal.pointer_shape()));
    pointer.aim(pane.pid, state.unwrap_or((false, None)));
}

fn focus_pane(
    tabs: &mut [Tab],
    active: usize,
    to: usize,
    (focused, visible): (bool, bool),
    finder: &mut Finder,
) -> bool {
    if tabs.get(active).is_none_or(|tab| tab.focused == to) {
        return false;
    }
    finder.close(tabs);
    tabs[active].focus(to, focused, visible)
}

fn drag(
    bar: &TabBarView,
    moves: &mut Moves,
    press: &mut Press,
    (x, y): (i32, i32),
    threshold: f64,
) -> bool {
    let now = Instant::now();
    if press.grab.is_none() {
        let (from_x, from_y) = press.at;
        let far = |a: i32, b: i32| f64::from(a - b).abs() > threshold;
        if !far(x, from_x) && !far(y, from_y) {
            return false;
        }
        let (Some(start), Some(left)) = (bar.slot_at(from_x), bar.tab_slot(press.tab)) else {
            return false;
        };
        press.grab = Some(start - left);
        moves.start_drag(press.tab, left);
    }
    let (Some(grab), Some(at), Some((low, high))) =
        (press.grab, bar.slot_at(x), bar.drag_range(press.tab))
    else {
        return false;
    };
    moves.drag_to((at - grab).clamp(low, high), now);
    true
}

fn bar_action(kind: PointerKind, hit: Option<TabHit>, at: Option<(i32, i32)>) -> Option<TabAction> {
    let left = PointerKind::Press(MouseButton::Left);
    let middle = PointerKind::Press(MouseButton::Middle);
    let right = PointerKind::Press(MouseButton::Right);
    match (kind, hit) {
        (PointerKind::Wheel { x, y }, _) if y > 0 || x > 0 => Some(TabAction::Scroll(true)),
        (PointerKind::Wheel { x, y }, _) if y < 0 || x < 0 => Some(TabAction::Scroll(false)),
        (_, Some(TabHit::Tab(index))) if kind == left => Some(TabAction::Switch(index)),
        (_, Some(TabHit::Tab(index))) if kind == middle => Some(TabAction::Close {
            index,
            asked: false,
        }),
        (_, Some(TabHit::Tab(index))) if kind == right => at.map(|at| TabAction::Menu(index, at)),
        (_, Some(TabHit::NewTab)) if kind == left => Some(TabAction::New),
        (_, Some(TabHit::List)) if kind == left => Some(TabAction::List),
        _ => None,
    }
}

fn answer(
    closer: &mut Closer,
    response: Response,
    tabs: &[Tab],
    actions: &mut Vec<TabAction>,
) -> Option<Ending> {
    let place = |id: TabId| tabs.iter().position(|tab| tab.id == id);
    match closer.answer(response) {
        Answer::Close(id) => {
            if let Some(index) = place(id) {
                actions.push(TabAction::Close { index, asked: true });
            }
        }
        Answer::ClosePane(owner) => {
            if let Some(index) = place(owner.tab) {
                actions.push(TabAction::ClosePane {
                    index,
                    pid: owner.pane,
                    asked: true,
                });
            }
        }
        Answer::Quit => {
            tracing::info!("rappel quits, as the user confirmed");
            return Some(Ending::Exit);
        }
        Answer::Restart => {
            tracing::info!("rappel restarts, as the user confirmed");
            return Some(Ending::Restart);
        }
        Answer::Nothing => {}
    }
    None
}

fn finish(ending: Ending, name: Option<Name>) -> Ending {
    if let (Ending::Restart, Some(name)) = (ending, name) {
        name.keep();
    }
    ending
}

fn mark(tab: &Tab, settings: &Settings) -> Mark {
    let mark = tab.mark();
    Mark {
        agent: mark.agent && settings.mark_claude_tabs,
        ..mark
    }
}

fn stepping(tabs: &[Tab]) -> bool {
    tabs.iter().any(|tab| tab.mark().steps())
}

fn own_pane(tabs: &[Tab], caller: u32) -> Option<u32> {
    let terminal = busy::terminal(caller)?;
    tabs.iter()
        .flat_map(|tab| &tab.panes)
        .find(|pane| busy::terminal(pane.pid) == Some(terminal))
        .map(|pane| pane.pid)
}

fn window_title(tab: &Tab) -> &str {
    tab.name
        .as_deref()
        .or(tab.pane().title.as_deref())
        .unwrap_or(TITLE)
}

fn bar_edges(frame: Frame, side: Bar) -> (i32, i32) {
    let (area, room) = (frame.tab_bar(), frame.below_bar());
    match side {
        Bar::Below => (area.y, room.y),
        Bar::Above => (area.y + area.height as i32, room.y + room.height as i32),
    }
}

fn name_anchor(frame: Frame, side: Bar, bar: &TabBarView, tab: usize) -> NameAnchor {
    let (edge, limit) = bar_edges(frame, side);
    NameAnchor {
        left: bar.tab_left(tab).unwrap_or(frame.tab_bar().x),
        edge,
        limit,
        bounds: frame.inner(),
    }
}

fn menu_anchor(frame: Frame, side: Bar) -> MenuAnchor {
    MenuAnchor {
        up: side == Bar::Below,
        bounds: frame.inner(),
    }
}

fn menu_action(item: MenuItem, tab: Option<TabId>, tabs: &[Tab]) -> Option<TabAction> {
    let index = tabs.iter().position(|kept| Some(kept.id) == tab);
    match item {
        MenuItem::NewTab => Some(TabAction::New),
        MenuItem::Rename => index.map(TabAction::Rename),
        MenuItem::Close => index.map(|index| TabAction::Close {
            index,
            asked: false,
        }),
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Styled {
    state: WindowState,
    framed: bool,
    margin: u32,
    focused: bool,
    high_contrast: bool,
    border: Rgba,
    scale: f64,
}

impl Styled {
    fn style(&self) -> Option<FrameStyle> {
        let (state, border, scale) = (self.state, self.border, self.scale);
        match (self.framed, state, self.margin) {
            (false, _, _) | (_, WindowState::Filled, _) => None,
            (true, _, 0) => Some(FrameStyle::line(border, scale)),
            (true, _, _) => {
                FrameStyle::libadwaita(state, self.focused, self.high_contrast, border, scale)
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Gestures {
    double: TitlebarAction,
    middle: TitlebarAction,
    right: TitlebarAction,
}

impl Gestures {
    fn of(desktop: &Desktop) -> Gestures {
        Gestures {
            double: desktop.double_click_titlebar,
            middle: desktop.middle_click_titlebar,
            right: desktop.right_click_titlebar,
        }
    }
}

fn titlebar_action(platform: &Platform, action: TitlebarAction, (x, y): (f64, f64)) {
    match action {
        TitlebarAction::ToggleMaximize
        | TitlebarAction::ToggleMaximizeHorizontally
        | TitlebarAction::ToggleMaximizeVertically => platform.toggle_maximized(),
        TitlebarAction::Minimize => platform.minimize(),
        TitlebarAction::Menu => platform.show_window_menu(x, y),
        TitlebarAction::Lower | TitlebarAction::ToggleShade | TitlebarAction::None => {}
    }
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
        palette: theme.palette.colors.map(rgb),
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

fn window_controls(theme: &Theme, desktop: &Desktop, focused: bool) -> ControlsView {
    let mut controls = ControlsView::new(theme.tab_bar);
    controls.set_layout(&desktop.button_layout);
    controls.set_focus(focused);
    controls
}

fn limit_size(
    platform: &Platform,
    fonts: &mut Fonts,
    controls: Option<&ControlsView>,
    panel: Option<Panel>,
) {
    if let Ok(cell) = fonts.cell(1.0) {
        let controls = controls.map_or((0, 0), |controls| controls.widths(1.0));
        let (width, height) = min_size(cell, controls, panel);
        platform.set_min_size(width, height);
    }
}

fn min_size(cell: CellMetrics, (start, end): (u32, u32), panel: Option<Panel>) -> (u32, u32) {
    let (width, height) = padded((MIN_COLS * cell.width, cell.height));
    let (wide, high) = panel_size(panel);
    (
        (wide + width).max(start + TabBarView::min_width(1.0) + end),
        TabBarView::height(1.0) + high + height,
    )
}

fn panel_size(panel: Option<Panel>) -> (u32, u32) {
    match panel {
        Some(Panel {
            side: MonitorSide::Left | MonitorSide::Right,
            ..
        }) => (MonitorView::width(1.0), 0),
        Some(Panel { compact, .. }) => (0, MonitorView::height(1.0, compact)),
        None => (0, 0),
    }
}

fn grid_size(fonts: &mut Fonts, frame: Frame) -> Result<Grid, Error> {
    Ok(grid_in(frame.grid(), fonts.cell(frame.scale)?))
}

fn grid_in(area: Area, cell: CellMetrics) -> Grid {
    let count = |pixels: u32, cell: u32| u16::try_from(pixels / cell.max(1)).unwrap_or(u16::MAX);
    let side = |pixels: u32| u16::try_from(pixels).unwrap_or(u16::MAX);
    Grid {
        cols: count(area.width, cell.width),
        rows: count(area.height, cell.height),
        cell: (side(cell.width), side(cell.height)),
    }
}

fn cursor_cell(snapshot: &Snapshot, cell: CellMetrics, grid: Area) -> Area {
    let cursor = snapshot.cursor();
    let col = usize::from(cursor.col);
    let col = snapshot
        .rows()
        .get(usize::from(cursor.row))
        .map_or(col, |row| row.screen_col(col));
    Area {
        x: grid.x + col as i32 * cell.width as i32,
        y: grid.y + i32::from(cursor.row) * cell.height as i32,
        width: cell.width,
        height: cell.height,
    }
}

fn caret(area: Area, scale: f64) -> Caret {
    let logical = |device: i32| f64::from(device) / scale;
    let (left, top) = (logical(area.x).floor(), logical(area.y).floor());
    let right = logical(area.x + area.width as i32).ceil();
    let bottom = logical(area.y + area.height as i32).ceil();
    Caret {
        x: left as i32,
        y: top as i32,
        width: (right - left) as i32,
        height: (bottom - top) as i32,
    }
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

fn hover_link(
    linker: &mut Linker,
    tabs: &[Tab],
    active: usize,
    (pointer, hostname): (&Pointer, &str),
) -> bool {
    let Some(at) = linker.wanted() else {
        return false;
    };
    let pane = tabs
        .get(active)
        .map(|tab| &tab.panes[tab.pointed(pointer.pane())]);
    if let Some(left) = linker
        .pane()
        .filter(|&left| Some(left) != pane.map(|pane| pane.pid))
        && let Some(left) = tabs
            .iter()
            .flat_map(|tab| &tab.panes)
            .find(|pane| pane.pid == left)
    {
        left.io.update(|terminal, _| terminal.hover_link(None));
    }
    let (Some(at), Some(pane)) = (at, pane) else {
        if let Some(pane) = pane {
            pane.io.update(|terminal, _| terminal.hover_link(None));
        }
        return linker.set_hovered(None, None, None);
    };
    let found = pane.io.update(|terminal, _| {
        let (row, col) = pointer.cell(at, terminal, &pane.snapshot);
        let link = terminal
            .link_at(row, col)
            .filter(|link| links::target(&link.uri, hostname).is_some());
        terminal.hover_link(link.as_ref().map(|_| (row, col)));
        ((row, col), link)
    });
    match found {
        Some((cell, link)) => linker.set_hovered(Some(pane.pid), Some(cell), link),
        None => linker.set_hovered(None, None, None),
    }
}

fn inside(area: Area, (x, y): (i32, i32)) -> bool {
    x >= area.x && y >= area.y && x < area.x + area.width as i32 && y < area.y + area.height as i32
}

fn grip_shape(direction: Direction) -> PointerShape {
    PointerShape::Named(match direction {
        Direction::Right => PointerName::ColResize,
        Direction::Down => PointerName::RowResize,
    })
}

fn pointer_shape(chrome: Option<PointerShape>, pointer: &Pointer) -> PointerShape {
    chrome.unwrap_or_else(|| pointer.shape())
}

fn background_alpha(renderer: &WindowRenderer, opacity: f64) -> u8 {
    if renderer.draws_translucent() {
        return alpha(opacity);
    }
    if opacity < 1.0 {
        tracing::warn!(
            adapter = renderer.adapter_name(),
            "the GPU cannot draw a translucent background, so it stays opaque"
        );
    }
    u8::MAX
}

fn bar_side(window: bool, edge: Anchor) -> Bar {
    match (window, edge) {
        (true, _) | (false, Anchor::Bottom) => Bar::Above,
        (false, Anchor::Top) => Bar::Below,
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

    // Exercises the scene of a tab split in two panes.
    // Simulates a left pane in the colors of the band and a right one in
    // reverse video scrolled by 4 px, first alone and then both, in two
    // frames that fill it alike.
    #[test]
    fn fills_the_area_of_a_pane_whose_background_differs() {
        let band = Rgba::opaque(0x1d, 0x1d, 0x20);
        let reversed = Rgba::opaque(0xff, 0xff, 0xff);
        let part = |key: u64, background: Rgba, x: i32, offset: u32| Scene {
            background,
            terminals: vec![rappel_ui::Terminal {
                key,
                area: Area {
                    x,
                    y: 0,
                    width: 50,
                    height: 40,
                },
                offset,
                rows: Vec::new(),
                images: &[],
                cursor: &[],
            }],
            ..Scene::default()
        };
        let mut fills = Vec::new();
        // A pane alone gives the whole band its background, and fills
        // nothing.
        let alone = vec![part(2, reversed, 0, 0)];
        fills_of(&alone, (band, 0xcc), &mut fills);
        assert!(fills.is_empty());
        let scene = join(alone, band, &fills, &[]).unwrap();
        assert_eq!(scene.background, reversed);
        assert!(scene.terminals[0].rows.is_empty());
        // With two panes the band keeps its background, and the reversed
        // pane fills its own area, at the opacity of the band, under its
        // rows and moved down by its scroll, which moves it back up.
        let both = vec![part(1, band, 0, 0), part(2, reversed, 51, 4)];
        fills_of(&both, (band, 0xcc), &mut fills);
        let fill = Rect {
            x: 51,
            y: 0,
            width: 50,
            height: 40,
            color: Rgba {
                a: 0xcc,
                ..reversed
            },
        };
        assert_eq!(fills, [(2, fill)]);
        let scene = join(both, band, &fills, &[]).unwrap();
        assert_eq!(scene.background, band);
        assert!(scene.terminals[0].rows.is_empty());
        let row = &scene.terminals[1].rows[0];
        assert_eq!((row.id, row.y, row.damaged), (FILL_ROW, 4, true));
        assert_eq!(row.backgrounds, [fill]);
        // The next frame with the same fill leaves it as it was drawn.
        let kept = fills.clone();
        let both = vec![part(1, band, 0, 0), part(2, reversed, 51, 4)];
        let scene = join(both, band, &fills, &kept).unwrap();
        assert!(!scene.terminals[1].rows[0].damaged);
    }

    // Exercises the least size of a window with the system monitor panel.
    // Simulates a cell of 10x22 px and controls 121 px wide, without the
    // panel, with it along the top, compact, and on the left.
    #[test]
    fn grows_the_least_window_by_the_panel() {
        let cell = CellMetrics {
            width: 10,
            height: 22,
            ascent: 17,
        };
        let panel = |side, compact| Some(Panel { side, compact });
        let ends = (0, 121);
        let bare = min_size(cell, ends, None);
        // Along the top the panel adds its height, 64 px or 32 compact.
        let top = min_size(cell, ends, panel(MonitorSide::Top, false));
        assert_eq!(top, (bare.0, bare.1 + 64));
        let compact = min_size(cell, ends, panel(MonitorSide::Top, true));
        assert_eq!(compact, (bare.0, bare.1 + 32));
        // On the left the window is at least as wide as the column of
        // 240 px and the least terminal, and keeps its height.
        let left = min_size(cell, ends, panel(MonitorSide::Left, false));
        assert!(left.0 >= 240 + MIN_COLS * cell.width, "{left:?}");
        assert_eq!(left.1, bare.1);
    }

    // Exercises the line that a failed command prints.
    // Simulates the text of a D-Bus error that the owner of rappel's name
    // chose, with an escape sequence and a line break: they print as
    // escapes, so the line can neither drive the terminal nor become two.
    #[test]
    fn prints_control_characters_as_escapes() {
        assert_eq!(
            plain("refused: \u{1b}[2Jgone\nnow"),
            "refused: \\u{1b}[2Jgone\\nnow"
        );
        // Other text, such as a path in quotes, prints as it is.
        let path = "\"/x\u{e9}\" is not a directory";
        assert_eq!(plain(path), path);
    }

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
        // It describes an application that shows the band of the rappel
        // binary.
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "[Desktop Entry]");
        assert!(lines.contains(&"Type=Application"));
        assert!(lines.contains(&"Exec=rappel show"));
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

    // Exercises the colors of the symbolic icon.
    // Simulates Plasma, which replaces the style element of that id by one
    // with the colors of the panel, and leaves alone a shape that names a
    // color of its own.
    #[test]
    fn leaves_the_color_of_the_symbolic_icon_to_plasma() {
        let icon = data(&format!("icons/{APP_ID}-symbolic.svg"));
        assert!(icon.contains(r#"<style type="text/css" id="current-color-scheme">"#));
        // Every shape takes the color of the text from that element.
        let shapes: Vec<&str> = icon
            .lines()
            .filter(|line| line.contains("<path") || line.contains("<rect"))
            .collect();
        assert_eq!(shapes.len(), 1);
        for shape in shapes {
            assert!(
                shape.contains(r#"class="ColorScheme-Text" fill="currentColor""#),
                "{shape}"
            );
        }
    }

    // Exercises the D-Bus service file and the user unit that come with
    // rappel.
    // Simulates the session bus starting rappel for a call to its name,
    // through systemd where the bus can, systemd starting rappel with the
    // session, and rappel restart.
    #[test]
    fn starts_hidden_from_the_bus_and_the_unit() {
        // The service file names the app ID, starts rappel hidden, and
        // names the unit.
        let service = data(&format!("dbus-1/{APP_ID}.service"));
        let lines: Vec<&str> = service.lines().collect();
        assert_eq!(lines[0], "[D-BUS Service]");
        assert!(lines.contains(&format!("Name={APP_ID}").as_str()));
        assert!(lines.contains(&"Exec=/usr/bin/rappel run"));
        let unit = format!("app-{APP_ID}.service");
        assert!(lines.contains(&format!("SystemdService={unit}").as_str()));
        // The unit of that name starts rappel hidden, counts it started
        // once it owns the name, and comes and goes with the session.
        let text = data(&format!("systemd/{unit}"));
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.contains(&"Type=dbus"));
        assert!(lines.contains(&format!("BusName={APP_ID}").as_str()));
        assert!(lines.contains(&"ExecStart=/usr/bin/rappel run"));
        assert!(lines.contains(&"PartOf=graphical-session.target"));
        assert!(lines.contains(&"After=graphical-session.target"));
        assert!(lines.contains(&"AssertEnvironment=WAYLAND_DISPLAY"));
        assert!(lines.contains(&"WantedBy=graphical-session.target"));
        // The status of rappel restart counts as a success, after which
        // systemd starts rappel again.
        let status = RESTART_STATUS.to_string();
        assert!(lines.contains(&format!("SuccessExitStatus={status}").as_str()));
        assert!(lines.contains(&format!("RestartForceExitStatus={status}").as_str()));
    }

    // Exercises the cell that rappel gives the input method: the cell where
    // the cursor shows, which on a row with right-to-left text is not the
    // column of the text.
    // Simulates the cursor on the second row of a grid placed at 25, 43 in
    // cells of 10 by 21 px, after a Latin word, then on alef, the first of
    // three Hebrew letters, which shows in the third column.
    #[test]
    fn gives_the_input_method_the_cell_where_the_cursor_shows() {
        let cell = CellMetrics {
            width: 10,
            height: 21,
            ascent: 16,
        };
        let grid = Area {
            x: 25,
            y: 43,
            width: 100,
            height: 63,
        };
        let at = |input: &str| {
            let mut term = rappel_vt::Terminal::new(10, 3);
            term.advance(input.as_bytes());
            let mut snapshot = Snapshot::default();
            term.snapshot(&mut snapshot);
            snapshot.reorder();
            let area = cursor_cell(&snapshot, cell, grid);
            (area.x, area.y, area.width, area.height)
        };
        // After the word the cursor lies in the third column.
        assert_eq!(at("\r\nab"), (45, 64, 10, 21));
        // On alef it lies in the third column too, where alef shows.
        assert_eq!(at("\r\n\u{5d0}\u{5d1}\u{5d2}\x1b[1G"), (45, 64, 10, 21));
        // On gimel it lies in the first column.
        assert_eq!(at("\r\n\u{5d0}\u{5d1}\u{5d2}\x1b[3G"), (25, 64, 10, 21));
    }

    // Exercises the cursor rectangle that rappel gives the input method:
    // the device pixels of a cell turn into the logical pixels that cover
    // it whole, so the window of candidates opens next to the cell.
    // Simulates a cell of 10 by 21 px at the scales 1, 1.25 and 1.5.
    #[test]
    fn covers_the_cell_with_the_caret_in_logical_pixels() {
        let cell = Area {
            x: 25,
            y: 43,
            width: 10,
            height: 21,
        };
        let caret_at = |x, y, width, height| Caret {
            x,
            y,
            width,
            height,
        };
        // At scale 1 the rectangle is the cell.
        assert_eq!(caret(cell, 1.0), caret_at(25, 43, 10, 21));
        // At 1.25 the top edge at 34.4 and the bottom one at 51.2 round
        // outward, to 34 and 52.
        assert_eq!(caret(cell, 1.25), caret_at(20, 34, 8, 18));
        // At 1.5 every edge falls between two pixels and rounds outward.
        assert_eq!(caret(cell, 1.5), caret_at(16, 28, 8, 15));
    }
}
