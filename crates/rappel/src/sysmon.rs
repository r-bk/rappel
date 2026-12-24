use std::{
    ops::RangeInclusive,
    time::{SystemTime, UNIX_EPOCH},
};

use jiff::{Timestamp, tz::TimeZone};
use rappel_config::Group;
use rappel_linux::Anchor;
use rappel_sysmon::{Card, History, Options, Program, Sampler};
use rappel_ui::{
    Area, ListPlace, MonitorClaude, MonitorColors, MonitorDay, MonitorLimit, MonitorListHit,
    MonitorListView, MonitorLook, MonitorRank, MonitorSession, MonitorSide, MonitorTheme,
    MonitorView, MonitorWindow,
};
use rappel_vt::MouseButton;

use crate::{
    claude::activity::{Activity, Limit, Watch},
    frame::Panel,
    sampling::{Sampling, Wanted},
};

const ENABLED: bool = false;
const SHOW: bool = false;
const COMPACT: bool = false;
const WARNING: i64 = 70;
const CRITICAL: i64 = 90;
const LEVELS: RangeInclusive<i64> = 1..=100;
const FIVE_HOURS: f64 = 5.0 * 3600.0;
const SEVEN_DAYS: f64 = 7.0 * 24.0 * 3600.0;
const THEMES: &[(&str, MonitorTheme)] = &[
    ("glow", MonitorTheme::Glow),
    ("led", MonitorTheme::Led),
    ("fill", MonitorTheme::Fill),
];
const SIDES: &[(&str, Option<MonitorSide>)] = &[
    ("auto", None),
    ("top", Some(MonitorSide::Top)),
    ("bottom", Some(MonitorSide::Bottom)),
    ("left", Some(MonitorSide::Left)),
    ("right", Some(MonitorSide::Right)),
];

#[derive(Clone, Debug, PartialEq)]
pub struct MonitorSettings {
    pub enabled: bool,
    pub show: bool,
    pub options: Options,
    pub look: MonitorLook,
    pub side: Option<MonitorSide>,
}

impl Default for MonitorSettings {
    fn default() -> Self {
        MonitorSettings {
            enabled: ENABLED,
            show: SHOW,
            options: Options::default(),
            look: MonitorLook {
                theme: MonitorTheme::default(),
                compact: COMPACT,
                warning: share(WARNING),
                critical: share(CRITICAL),
            },
            side: None,
        }
    }
}

impl MonitorSettings {
    pub fn read(root: &Group<'_>) -> MonitorSettings {
        let options = Options::read(root);
        let group = root.group("system-monitor");
        let flag = |key: &str, default: bool| {
            group
                .setting(key)
                .and_then(|value| value.boolean())
                .unwrap_or(default)
        };
        let level = |key: &str| {
            let value = group.setting(key)?;
            value.integer(LEVELS).map(|level| (value, level))
        };
        let (warning, critical) = (level("warning"), level("critical"));
        let mut levels = (
            warning.map_or(WARNING, |(_, level)| level),
            critical.map_or(CRITICAL, |(_, level)| level),
        );
        if levels.1 <= levels.0 {
            match (critical, warning) {
                (Some((value, _)), _) => value.report(format!(
                    "critical takes a percent above warning ({})",
                    levels.0
                )),
                (None, Some((value, _))) => value.report(format!(
                    "warning takes a percent below critical ({})",
                    levels.1
                )),
                (None, None) => {}
            }
            levels = (WARNING, CRITICAL);
        }
        MonitorSettings {
            enabled: flag("enabled", ENABLED),
            show: flag("show", SHOW),
            options,
            look: MonitorLook {
                theme: group
                    .setting("theme")
                    .and_then(|value| value.choice(THEMES))
                    .unwrap_or_default(),
                compact: flag("compact", COMPACT),
                warning: share(levels.0),
                critical: share(levels.1),
            },
            side: group
                .setting("side")
                .and_then(|value| value.choice(SIDES))
                .flatten(),
        }
    }
}

fn share(percent: i64) -> f32 {
    percent as f32 / 100.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ask {
    programs: bool,
    memory: bool,
    cpu: bool,
    claude: bool,
}

pub struct SystemMonitor {
    settings: MonitorSettings,
    shown: bool,
    sampling: Option<Sampling>,
    start: Box<dyn Fn() -> Option<Sampling>>,
    asked: Option<Ask>,
    reloaded: bool,
    history: History,
    programs: Vec<Program>,
    open: Option<Card>,
    rank: MonitorRank,
    claude: Option<Activity>,
    pub view: MonitorView,
    pub list: MonitorListView,
}

impl SystemMonitor {
    pub fn new<S: Sampler + Send + 'static>(
        settings: &MonitorSettings,
        colors: MonitorColors,
        sampler: impl Fn() -> S + 'static,
        wake: impl Fn() + Clone + Send + 'static,
    ) -> Self {
        let mut view = MonitorView::new(settings.look, colors);
        let history = History::new(settings.options.history);
        view.set_history(&history, &settings.options);
        let start = move || Sampling::start(sampler(), Watch::new(), wake.clone());
        SystemMonitor {
            settings: settings.clone(),
            shown: settings.enabled && settings.show,
            sampling: settings.enabled.then(&start).flatten(),
            start: Box::new(start),
            asked: None,
            reloaded: false,
            history,
            programs: Vec::new(),
            open: None,
            rank: MonitorRank::default(),
            claude: None,
            view,
            list: MonitorListView::new(settings.look, colors),
        }
    }

    pub fn shows(&self) -> bool {
        self.shown
    }

    pub fn toggle(&mut self) {
        self.shown = self.settings.enabled && !self.shown;
        if !self.shown {
            self.close_list();
        }
    }

    pub fn panel(&self, window: bool, edge: Anchor) -> Option<Panel> {
        let side = self.settings.side.unwrap_or(match (window, edge) {
            (true, _) | (false, Anchor::Top) => MonitorSide::Top,
            (false, Anchor::Bottom) => MonitorSide::Bottom,
        });
        self.shown.then_some(Panel {
            side,
            compact: self.settings.look.compact,
        })
    }

    pub fn set_settings(&mut self, read: &MonitorSettings) {
        let switched = read.enabled != self.settings.enabled;
        if switched {
            self.sampling = read.enabled.then(&*self.start).flatten();
            self.asked = None;
        }
        if switched || read.show != self.settings.show {
            self.shown = read.enabled && read.show;
        }
        let (old, new) = (self.settings.look, read.look);
        let refit = (old.theme, old.compact) != (new.theme, new.compact)
            || read.options.history != self.settings.options.history;
        self.reloaded |= read.options != self.settings.options;
        self.settings = read.clone();
        self.view.set_look(read.look);
        self.list.set_look(read.look);
        if refit {
            let wanted = self.view.samples_wanted();
            self.history.resize(read.options.history.max(wanted));
        }
        self.view.set_history(&self.history, &self.settings.options);
        let gone = self.open.is_some_and(|card| !read.options.shows(card));
        if !self.shown || gone {
            self.close_list();
        }
    }

    pub fn set_colors(&mut self, colors: MonitorColors) {
        self.view.set_colors(colors);
        self.list.set_colors(colors);
    }

    pub fn lists(&self) -> bool {
        self.open.is_some()
    }

    pub fn click(&mut self, at: (i32, i32)) -> bool {
        let Some((card, _)) = self.view.card_at(at) else {
            return false;
        };
        let tab = match card {
            Card::Memory => MonitorRank::Memory,
            Card::Disk => MonitorRank::Disk,
            Card::Top => self.rank,
            Card::Cpu | Card::Network | Card::ClaudeUsage | Card::ClaudeSessions => {
                MonitorRank::Cpu
            }
        };
        self.open = Some(card);
        self.list.open(card, tab);
        let latest = &self.history.latest;
        self.list.set_reading(
            latest.memory,
            latest.load,
            &self.programs,
            &latest.interfaces,
        );
        self.list_claude();
        self.view.set_open(Some((card, tab)));
        true
    }

    fn list_claude(&mut self) {
        let activity = self.claude.as_ref();
        let (windows, sessions) = activity.map_or_else(Default::default, |activity| {
            claude_list(activity, SystemTime::now(), &TimeZone::system())
        });
        self.list.set_claude(windows, &sessions);
    }

    pub fn press_list(&mut self, at: Option<(i32, i32)>, button: MouseButton) {
        match (button, at.and_then(|at| self.list.hit(at))) {
            (MouseButton::Left, Some(MonitorListHit::Tab(tab))) => self.pick(tab),
            (_, Some(_)) => {}
            (_, None) => {
                self.close_list();
            }
        }
    }

    fn pick(&mut self, tab: MonitorRank) {
        let Some(card) = self.open else {
            return;
        };
        self.list.set_tab(tab);
        self.view.set_open(Some((card, tab)));
        if card == Card::Top {
            self.rank = tab;
            self.view.set_top(tab, &self.programs);
        }
    }

    pub fn close_list(&mut self) -> bool {
        let open = self.open.take().is_some();
        if open {
            self.view.set_open(None);
        }
        open
    }

    pub fn list_place(&self, side: MonitorSide, bounds: Area) -> Option<ListPlace> {
        let card = self.view.card_area(self.open?)?;
        Some(ListPlace { card, side, bounds })
    }

    fn ask(&self, visible: bool) -> Option<Ask> {
        let options = &self.settings.options;
        let showing = self.shown && visible;
        let listed = self.open.is_some_and(|card| {
            showing && matches!(card, Card::Cpu | Card::Memory | Card::Disk | Card::Top)
        });
        let memory = listed && self.list.tab() == MonitorRank::Memory;
        let cpu = listed && self.list.tab() == MonitorRank::Cpu;
        let sampled = options.sample_while_hidden || showing;
        (self.settings.enabled && sampled).then_some(Ask {
            programs: listed || (showing && options.shows(Card::Top)),
            memory: memory && !options.shows(Card::Memory),
            cpu: cpu && !options.shows(Card::Cpu),
            claude: showing
                && (options.shows(Card::ClaudeUsage) || options.shows(Card::ClaudeSessions)),
        })
    }

    fn wanted(&self, ask: Ask) -> Wanted {
        let mut options = self.settings.options.clone();
        if ask.memory {
            options.cards.push(Card::Memory);
        }
        if ask.cpu {
            options.cards.push(Card::Cpu);
            options.per_core = false;
        }
        Wanted {
            options,
            programs: ask.programs,
            claude: ask.claude,
        }
    }

    fn fit_history(&mut self) {
        let wanted = self.view.samples_wanted();
        if wanted > self.history.capacity() {
            self.history.resize(wanted);
        }
    }

    pub fn step(&mut self, visible: bool) -> bool {
        self.fit_history();
        let ask = self.ask(visible);
        let again = ask.is_some() && self.asked.is_none();
        if ask != self.asked || self.reloaded {
            if again {
                self.history.clear();
                self.programs.clear();
                self.view.set_history(&self.history, &self.settings.options);
                self.view.set_top(self.rank, &self.programs);
                self.view.set_claude(None);
                self.claude = None;
            }
            if let Some(sampling) = &self.sampling {
                if again {
                    sampling.start_over();
                }
                sampling.want(ask.map(|ask| self.wanted(ask)).as_ref());
            }
            self.asked = ask;
            self.reloaded = false;
        }
        self.take() || again
    }

    fn take(&mut self) -> bool {
        let Some(sampling) = &self.sampling else {
            return false;
        };
        let mut taken = false;
        let mut claude = None;
        while let Some(mut sample) = sampling.take() {
            self.history.push(&sample.reading);
            claude = sample.claude.take();
            if sample.scanned {
                std::mem::swap(&mut self.programs, &mut sample.programs);
            } else {
                self.programs.clear();
            }
            sampling.give_back(sample);
            taken = true;
        }
        if taken {
            self.view.set_history(&self.history, &self.settings.options);
            self.view.set_top(self.rank, &self.programs);
            let now = SystemTime::now();
            self.view
                .set_claude(claude.as_ref().map(|claude| claude_reading(claude, now)));
            self.claude = claude;
            if self.open.is_some() {
                let latest = &self.history.latest;
                self.list.set_reading(
                    latest.memory,
                    latest.load,
                    &self.programs,
                    &latest.interfaces,
                );
                self.list_claude();
            }
        }
        taken
    }
}

fn claude_reading(activity: &Activity, now: SystemTime) -> MonitorClaude {
    let now = now
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64());
    let limit = |limit: Option<Limit>, window: f64| {
        limit.map(|limit| {
            let left = (limit.resets_at as f64 - now).clamp(0.0, window);
            MonitorLimit {
                used: (limit.used / 100.0) as f32,
                gone: (1.0 - left / window) as f32,
            }
        })
    };
    MonitorClaude {
        sessions: activity.sessions,
        busy: activity.busy,
        subagents: activity.subagents,
        limits: [
            limit(activity.five_hour, FIVE_HOURS),
            limit(activity.seven_day, SEVEN_DAYS),
        ],
    }
}

fn claude_list(
    activity: &Activity,
    now: SystemTime,
    zone: &TimeZone,
) -> ([Option<MonitorWindow>; 2], Vec<MonitorSession>) {
    let now = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let window = |limit: Option<Limit>| {
        let limit = limit?;
        let (resets, at) = reset_day(zone, now, limit.resets_at)?;
        Some(MonitorWindow {
            used: (limit.used / 100.0) as f32,
            resets,
            at,
            left: limit.resets_at.saturating_sub(now),
        })
    };
    let sessions = activity.live.iter().map(|live| MonitorSession {
        name: live.name.clone(),
        busy: live.busy,
        subagents: live.subagents,
    });
    (
        [window(activity.five_hour), window(activity.seven_day)],
        sessions.collect(),
    )
}

fn reset_day(zone: &TimeZone, now: u64, at: u64) -> Option<(MonitorDay, (u8, u8))> {
    let local = |seconds: u64| {
        let seconds = i64::try_from(seconds).ok()?;
        Some(zone.to_datetime(Timestamp::from_second(seconds).ok()?))
    };
    let today = local(now)?.date();
    let at = local(at)?;
    let date = at.date();
    let resets = if date == today {
        MonitorDay::Today
    } else if today.tomorrow().ok() == Some(date) {
        MonitorDay::Tomorrow
    } else {
        MonitorDay::On {
            weekday: u8::try_from(date.weekday().to_monday_zero_offset()).ok()?,
            day: u8::try_from(date.day()).ok()?,
            month: u8::try_from(date.month()).ok()?,
        }
    };
    let time = (
        u8::try_from(at.hour()).ok()?,
        u8::try_from(at.minute()).ok()?,
    );
    Some((resets, time))
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };

    use jiff::tz::Offset;
    use rappel_config::Config;
    use rappel_sysmon::Reading;
    use rappel_text::{Discovery, RasterKind};
    use rappel_ui::{FontSpec, Fonts, Theme};
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::{
        claude::activity::LiveSession,
        sampling::tests::{Counts, counted, woken},
    };

    const HOUR: Duration = Duration::from_secs(3600);

    const WAIT: Duration = Duration::from_secs(10);

    fn read(text: &str) -> (MonitorSettings, Vec<String>) {
        let config = Config::parse(text.as_bytes());
        let settings = MonitorSettings::read(&config.root());
        let problems = config.problems().iter().map(ToString::to_string).collect();
        (settings, problems)
    }

    fn colors() -> MonitorColors {
        Theme::gnome(ColorScheme::Dark, None, false).monitor
    }

    fn monitor(settings: &MonitorSettings) -> SystemMonitor {
        let (counter, _) = counted();
        SystemMonitor::new(settings, colors(), move || counter.clone(), || {})
    }

    fn fonts() -> Option<(Fonts, Fonts)> {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return None;
        }
        let raster = RasterKind::default();
        let fonts = Fonts::new(&FontSpec::new("sans", 11.0), raster).unwrap();
        let mono = Fonts::new(&FontSpec::new("monospace", 13.0), raster).unwrap();
        Some((fonts, mono))
    }

    fn shown(cards: &[Card]) -> Option<SystemMonitor> {
        let mut settings = MonitorSettings {
            enabled: true,
            show: true,
            ..MonitorSettings::default()
        };
        settings.options.cards = cards.to_vec();
        let mut monitor = monitor(&settings);
        let (mut fonts, mut mono) = fonts()?;
        let fonts = (&mut fonts, &mut mono);
        monitor
            .view
            .lay_out(fonts, 1.0, (0, 0), (1280, 64))
            .unwrap();
        Some(monitor)
    }

    fn click(monitor: &mut SystemMonitor, card: Card) -> bool {
        let area = monitor.view.card_area(card).unwrap();
        monitor.click((area.x + 4, area.y + 4))
    }

    fn reads(counted: &Mutex<Counts>) -> (usize, usize) {
        let counts = counted.lock().unwrap();
        (counts.reads, counts.resets)
    }

    // Exercises when the thread reads Claude Code.
    // Simulates a panel with either card of Claude Code that samples
    // while hidden, in a visible rappel and a hidden one, a hidden
    // panel, and a panel without the cards.
    #[test]
    fn reads_claude_code_while_its_cards_show() {
        for card in [Card::ClaudeUsage, Card::ClaudeSessions] {
            let mut settings = MonitorSettings {
                enabled: true,
                show: true,
                ..MonitorSettings::default()
            };
            settings.options.cards = vec![Card::Cpu, card];
            settings.options.sample_while_hidden = true;
            let mut monitor = monitor(&settings);
            let claude =
                |monitor: &SystemMonitor, visible| monitor.ask(visible).map(|ask| ask.claude);
            // The card in a visible rappel asks for Claude Code, and in a
            // hidden rappel the thread samples the rest alone.
            assert_eq!(claude(&monitor, true), Some(true));
            assert_eq!(claude(&monitor, false), Some(false));
            // So does a hidden panel.
            monitor.toggle();
            assert_eq!(claude(&monitor, true), Some(false));
            // Without the cards nothing asks for it.
            settings.options.cards = vec![Card::Cpu];
            monitor.set_settings(&settings);
            monitor.toggle();
            assert_eq!(claude(&monitor, true), Some(false));
        }
    }

    // Exercises the reading of Claude Code that the cards show.
    // Simulates the 5-hour limit at 42.5% with 90 minutes left, the
    // weekly limit at 80% with a day left, then the weekly limit that the
    // status line did not report, a reset time that has just passed, and
    // one further than a window away.
    #[test]
    fn hands_the_cards_the_shares_used_and_gone() {
        let now = UNIX_EPOCH + Duration::from_secs(1_765_000_000);
        let mut activity = Activity {
            sessions: 4,
            busy: 1,
            subagents: 2,
            five_hour: Some(Limit {
                used: 42.5,
                resets_at: 1_765_005_400,
            }),
            seven_day: Some(Limit {
                used: 80.0,
                resets_at: 1_765_086_400,
            }),
            live: Vec::new(),
        };
        let reading = claude_reading(&activity, now);
        assert_eq!(
            (reading.sessions, reading.busy, reading.subagents),
            (4, 1, 2)
        );
        // 90 minutes of 5 hours are left, and a day of 7.
        assert_eq!(
            reading.limits,
            [
                Some(MonitorLimit {
                    used: 0.425,
                    gone: 0.7,
                }),
                Some(MonitorLimit {
                    used: 0.8,
                    gone: 6.0 / 7.0,
                }),
            ]
        );
        // A limit that the status line did not report has no reading.
        activity.seven_day = None;
        assert_eq!(claude_reading(&activity, now).limits[1], None);
        // A reset time that has passed leaves the whole window gone.
        let later = now + Duration::from_secs(6000);
        let gone = claude_reading(&activity, later).limits[0].map(|limit| limit.gone);
        assert_eq!(gone, Some(1.0));
        // One further than a window away leaves nothing gone.
        let earlier = now - Duration::from_secs(20_000);
        let gone = claude_reading(&activity, earlier).limits[0].map(|limit| limit.gone);
        assert_eq!(gone, Some(0.0));
    }

    // Exercises what the lists of the Claude Code cards get: the day and
    // the time at which each limit resets, in a time zone, and the
    // sessions.
    // Simulates a 5-hour limit that resets in 90 minutes and a weekly one
    // in four days and an hour, in UTC and 18 hours east of it, where the
    // 90 minutes cross midnight, a busy session, and no reading.
    #[test]
    fn hands_the_lists_the_local_resets_and_the_sessions() {
        let now = UNIX_EPOCH + Duration::from_secs(1_765_000_000);
        let live = LiveSession {
            name: "rappel".to_owned(),
            busy: true,
            subagents: 3,
        };
        let activity = Activity {
            five_hour: Some(Limit {
                used: 42.5,
                resets_at: 1_765_005_400,
            }),
            seven_day: Some(Limit {
                used: 80.0,
                resets_at: 1_765_349_200,
            }),
            live: vec![live],
            ..Activity::default()
        };
        // In UTC, on Saturday 6 December at 05:46, the 5-hour limit resets
        // today, and the weekly one on Wednesday.
        let (windows, sessions) = claude_list(&activity, now, &TimeZone::UTC);
        assert_eq!(
            windows,
            [
                Some(MonitorWindow {
                    used: 0.425,
                    resets: MonitorDay::Today,
                    at: (7, 16),
                    left: 5400,
                }),
                Some(MonitorWindow {
                    used: 0.8,
                    resets: MonitorDay::On {
                        weekday: 2,
                        day: 10,
                        month: 12,
                    },
                    at: (6, 46),
                    left: 349_200,
                }),
            ]
        );
        assert_eq!(
            sessions,
            [MonitorSession {
                name: "rappel".to_owned(),
                busy: true,
                subagents: 3,
            }]
        );
        // 18 hours east it is 23:46, so the 5-hour limit resets tomorrow.
        let east = TimeZone::fixed(Offset::constant(18));
        let (windows, _) = claude_list(&activity, now, &east);
        let day = windows[0].map(|window| (window.resets, window.at));
        assert_eq!(day, Some((MonitorDay::Tomorrow, (1, 16))));
        // No reading gives no limits and no sessions.
        let (windows, sessions) = claude_list(&Activity::default(), now, &TimeZone::UTC);
        assert_eq!(windows, [None; 2]);
        assert!(sessions.is_empty());
    }

    // Exercises the settings of the panel that the binary reads.
    // Simulates a file that sets each of them, and an empty one.
    #[test]
    fn reads_the_look_and_the_side_of_the_panel() {
        // An empty file keeps the defaults, which turn the panel off.
        let defaults = MonitorSettings::default();
        assert!(!defaults.enabled && !defaults.show);
        assert_eq!(read(""), (defaults, vec![]));
        // Each setting reads, beside those of the sampler.
        let (settings, problems) = read(
            "system-monitor {\n    enabled #true\n    show #true\n    compact #true\n    \
             theme \"fill\"\n    warning 50\n    critical 80\n    side \"left\"\n    \
             per-core #true\n    cards \"cpu\"\n}\n",
        );
        assert_eq!(problems, Vec::<String>::new());
        assert!(settings.enabled && settings.show && settings.options.per_core);
        assert_eq!(settings.options.cards, [Card::Cpu]);
        assert_eq!(
            settings.look,
            MonitorLook {
                theme: MonitorTheme::Fill,
                compact: true,
                warning: 0.5,
                critical: 0.8,
            }
        );
        assert_eq!(settings.side, Some(MonitorSide::Left));
    }

    // Exercises levels that do not rise.
    // Simulates a critical level below the warning level, a warning level
    // above the default critical one, and a level out of range.
    #[test]
    fn keeps_the_default_levels_unless_critical_is_above_warning() {
        let defaults = MonitorSettings::default().look;
        let levels = |look: MonitorLook| (look.warning, look.critical);
        // A critical level not above the warning level is reported, and
        // both keep their defaults.
        let (settings, problems) = read("system-monitor warning=80 critical=80\n");
        assert_eq!(levels(settings.look), levels(defaults));
        assert_eq!(
            problems,
            ["1:27: critical takes a percent above warning (80)"]
        );
        // A warning level alone above the default critical one is reported
        // at its place, with the critical level it has to stay below.
        let (settings, problems) = read("system-monitor {\n    warning 95\n}\n");
        assert_eq!(levels(settings.look), levels(defaults));
        assert_eq!(
            problems,
            ["2:13: warning takes a percent below critical (90)"]
        );
        // A level out of range keeps its default.
        let (settings, problems) = read("system-monitor critical=101\n");
        assert_eq!(levels(settings.look), levels(defaults));
        assert_eq!(problems.len(), 1);
    }

    // Exercises the panel that no setting turned on.
    // Simulates a user without a system-monitor group who presses
    // Ctrl+Shift+M, then one who only sets show.
    #[test]
    fn stays_off_until_a_setting_turns_it_on() {
        let mut settings = MonitorSettings::default();
        let mut monitor = monitor(&settings);
        // The action shows nothing, and no thread samples.
        monitor.toggle();
        assert!(!monitor.shows());
        assert!(monitor.sampling.is_none());
        // Neither does show alone.
        settings.show = true;
        monitor.set_settings(&settings);
        assert!(!monitor.shows());
        // Once enabled, the panel shows as show says.
        settings.enabled = true;
        monitor.set_settings(&settings);
        assert!(monitor.shows());
        assert!(monitor.sampling.is_some());
    }

    // Exercises the toggle of the panel and its place.
    // Simulates a panel that is turned on, the action, a reload that keeps
    // show, and one that changes it, with side auto and right, in the band
    // at both edges and in a window.
    #[test]
    fn toggles_the_panel_until_show_changes() {
        let settings = MonitorSettings {
            enabled: true,
            ..MonitorSettings::default()
        };
        let mut monitor = monitor(&settings);
        // Hidden at start, then shown by the action.
        assert_eq!(monitor.panel(false, Anchor::Top), None);
        monitor.toggle();
        assert!(monitor.shows());
        // With side auto the panel takes the anchored edge of the band,
        // and the top of a window.
        let side = |monitor: &SystemMonitor, window, edge| {
            monitor.panel(window, edge).map(|panel| panel.side)
        };
        assert_eq!(side(&monitor, false, Anchor::Top), Some(MonitorSide::Top));
        assert_eq!(
            side(&monitor, false, Anchor::Bottom),
            Some(MonitorSide::Bottom)
        );
        assert_eq!(side(&monitor, true, Anchor::Bottom), Some(MonitorSide::Top));
        // A side of its own holds in both modes.
        let right = MonitorSettings {
            side: Some(MonitorSide::Right),
            ..settings.clone()
        };
        monitor.set_settings(&right);
        for (window, edge) in [
            (false, Anchor::Top),
            (false, Anchor::Bottom),
            (true, Anchor::Top),
        ] {
            assert_eq!(side(&monitor, window, edge), Some(MonitorSide::Right));
        }
        // A reload that keeps show keeps the toggle.
        monitor.set_settings(&settings);
        assert!(monitor.shows());
        // One that changes show takes it.
        let shown = MonitorSettings {
            show: true,
            ..settings.clone()
        };
        monitor.set_settings(&shown);
        monitor.toggle();
        monitor.set_settings(&settings);
        assert!(!monitor.shows());
    }

    // Exercises when the panel samples.
    // Simulates a panel without the top card shown in a visible rappel, a
    // hidden rappel, a return that starts the history over,
    // sample-while-hidden, and reloads that change the interval and the
    // cards, with a sample every hour, so that only the samples taken at
    // once come within the test.
    #[test]
    fn samples_while_the_panel_and_rappel_show() {
        let mut settings = MonitorSettings {
            enabled: true,
            show: true,
            ..MonitorSettings::default()
        };
        settings.options.interval = HOUR;
        settings.options.cards = vec![Card::Cpu, Card::Memory];
        let (counter, counted) = counted();
        let (wake, woken) = woken();
        let mut monitor = SystemMonitor::new(&settings, colors(), move || counter.clone(), wake);
        let sample = |monitor: &mut SystemMonitor, visible| {
            woken.recv_timeout(WAIT).unwrap();
            monitor.step(visible);
        };
        // The first step asks for a sample, which comes at once, after a
        // reset of the sampler.
        assert!(monitor.step(true));
        sample(&mut monitor, true);
        assert_eq!(monitor.history.cpu.len(), 1);
        assert_eq!(reads(&counted), (1, 1));
        // A hidden rappel asks for no more.
        assert!(!monitor.step(false));
        assert_eq!(monitor.asked, None);
        // Back in view, the history starts over after a reset.
        assert!(monitor.step(true));
        sample(&mut monitor, true);
        assert_eq!(monitor.history.cpu.len(), 1);
        assert_eq!(reads(&counted), (2, 2));
        // With sample-while-hidden the samples go on while the panel is
        // hidden, and a reload of the interval alone waits for it.
        settings.options.sample_while_hidden = true;
        settings.options.interval = Duration::from_secs(1800);
        settings.show = false;
        monitor.set_settings(&settings);
        assert!(!monitor.shows());
        assert!(!monitor.step(false));
        assert!(monitor.asked.is_some());
        // A reload of the cards samples at once, in the same history.
        settings.options.cards = vec![Card::Cpu];
        monitor.set_settings(&settings);
        monitor.step(false);
        sample(&mut monitor, false);
        assert_eq!(monitor.history.cpu.len(), 2);
        assert_eq!(reads(&counted), (3, 2));
    }

    // Exercises the length of the history under each look.
    // Simulates the four cards with graphs in a panel at scale 1 under the
    // default history of 60: led 1280 px wide, where the widest graph has
    // 68 columns and asks for a tail of 135 samples more, then 640 px
    // wide, where it has 31, a new level, reloads to a history of 300 and
    // back to 60, and glow; skipped when fontconfig is missing.
    #[test]
    fn keeps_a_sample_for_every_column_of_the_led_graphs() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let mut settings = MonitorSettings {
            enabled: true,
            show: true,
            ..MonitorSettings::default()
        };
        settings.look.theme = MonitorTheme::Led;
        settings.options.cards = vec![Card::Cpu, Card::Memory, Card::Network, Card::Disk];
        let mut monitor = monitor(&settings);
        let mut step = |monitor: &mut SystemMonitor, width: u32| {
            let fonts = (&mut fonts, &mut mono);
            let size = (width, 64);
            monitor.view.lay_out(fonts, 1.0, (0, 0), size).unwrap();
            monitor.step(false);
            monitor.history.capacity()
        };
        let cpu = |monitor: &SystemMonitor| -> Vec<f32> { monitor.history.cpu.iter().collect() };
        // Before the first layout the history keeps the setting.
        assert_eq!(monitor.history.capacity(), 60);
        // The first step after a layout grows it to the columns of the
        // widest graph and the tail.
        assert_eq!(step(&mut monitor, 1280), 203);
        // Fill it, the newest last.
        for index in 0..203 {
            monitor.history.push(&Reading {
                cpu: Some(index as f32 / 1000.0),
                ..Reading::default()
            });
        }
        // A narrower panel keeps every sample, and so does a new level.
        assert_eq!(step(&mut monitor, 640), 203);
        settings.look.warning = 0.5;
        monitor.set_settings(&settings);
        assert_eq!(step(&mut monitor, 640), 203);
        assert_eq!(cpu(&monitor).len(), 203);
        // A reload to a larger history keeps more, and one back to 60
        // keeps the larger of 60 and the 31 columns with the tail, the
        // newest samples.
        settings.options.history = 300;
        monitor.set_settings(&settings);
        assert_eq!(monitor.history.capacity(), 300);
        settings.options.history = 60;
        monitor.set_settings(&settings);
        let kept = cpu(&monitor);
        assert_eq!((kept.len(), kept[0], kept[165]), (166, 0.037, 0.202));
        // Glow keeps the setting alone, also after led grew the history.
        assert_eq!(step(&mut monitor, 1280), 203);
        settings.look.theme = MonitorTheme::Glow;
        monitor.set_settings(&settings);
        assert_eq!(monitor.history.capacity(), 60);
        assert_eq!(step(&mut monitor, 1280), 60);
    }

    // Exercises the switch of the panel and of its thread.
    // Simulates a panel turned off at start, though show and
    // sample-while-hidden are on, the action, a reload that turns it on,
    // one that turns it off while a list shows, one that turns it on with
    // show off, and two that turn it off and on again before the next
    // step, with a sample every hour, so that only the samples taken at
    // once come within the test.
    #[test]
    fn starts_no_thread_while_the_panel_is_off() {
        let mut settings = MonitorSettings {
            enabled: false,
            show: true,
            ..MonitorSettings::default()
        };
        settings.options.interval = HOUR;
        settings.options.sample_while_hidden = true;
        let (counter, counted) = counted();
        let (wake, woken) = woken();
        let starts = Arc::new(AtomicUsize::new(0));
        let sampler = {
            let starts = starts.clone();
            move || {
                starts.fetch_add(1, Ordering::Relaxed);
                counter.clone()
            }
        };
        let mut monitor = SystemMonitor::new(&settings, colors(), sampler, wake);
        let started = || starts.load(Ordering::Relaxed);
        // Off, the panel makes no sampler and does not show, though show
        // says so, nor after the action, and it asks for no sample.
        assert_eq!(started(), 0);
        assert!(monitor.sampling.is_none());
        assert_eq!(monitor.panel(false, Anchor::Top), None);
        monitor.toggle();
        assert!(!monitor.shows());
        assert!(!monitor.step(true));
        assert_eq!(monitor.asked, None);
        // A reload that turns it on starts the thread with a new sampler,
        // and shows the panel as show says. The first sample comes at
        // once.
        settings.enabled = true;
        monitor.set_settings(&settings);
        assert_eq!(started(), 1);
        assert!(monitor.shows());
        assert!(monitor.step(true));
        woken.recv_timeout(WAIT).unwrap();
        monitor.step(true);
        assert_eq!(reads(&counted), (1, 1));
        // A reload that turns it off hides the panel with the list that
        // shows, and ends the thread, which drops its sampler, though
        // sample-while-hidden is on.
        monitor.open = Some(Card::Cpu);
        settings.enabled = false;
        monitor.set_settings(&settings);
        assert!(!monitor.shows());
        assert!(!monitor.lists());
        assert!(monitor.sampling.is_none());
        assert_eq!(Arc::strong_count(&counted), 2);
        assert!(!monitor.step(true));
        assert_eq!(monitor.asked, None);
        // One that turns it on with show off starts a new thread, which
        // samples at once while the panel is hidden.
        settings.enabled = true;
        settings.show = false;
        monitor.set_settings(&settings);
        assert_eq!(started(), 2);
        assert!(!monitor.shows());
        assert!(monitor.step(false));
        woken.recv_timeout(WAIT).unwrap();
        monitor.step(false);
        assert_eq!(reads(&counted), (2, 2));
        // Two reloads that turn it off and on again before the next step
        // start a new thread, which the step asks for a sample at once.
        settings.enabled = false;
        monitor.set_settings(&settings);
        settings.enabled = true;
        monitor.set_settings(&settings);
        assert_eq!(started(), 3);
        assert!(monitor.step(false));
        woken.recv_timeout(WAIT).unwrap();
        monitor.step(false);
        assert_eq!(reads(&counted), (3, 3));
    }

    // Exercises the scan of the programs for the top card.
    // Simulates the top card, shown by default, in a panel that samples
    // while hidden, with a sample every hour: in a visible rappel, a
    // hidden one, a visible one again, and after a reload without the top
    // card.
    #[test]
    fn scans_the_programs_while_the_top_card_shows() {
        let mut settings = MonitorSettings {
            enabled: true,
            show: true,
            ..MonitorSettings::default()
        };
        settings.options.interval = HOUR;
        settings.options.sample_while_hidden = true;
        let (counter, counted) = counted();
        let (wake, woken) = woken();
        let mut monitor = SystemMonitor::new(&settings, colors(), move || counter.clone(), wake);
        let sample = |monitor: &mut SystemMonitor, visible| {
            monitor.step(visible);
            woken.recv_timeout(WAIT).unwrap();
            monitor.step(visible);
        };
        let scans = |counted: &Mutex<Counts>| {
            let counts = counted.lock().unwrap();
            (counts.scans, counts.forgets)
        };
        // The first sample scans the programs too.
        sample(&mut monitor, true);
        assert_eq!(monitor.programs.len(), 1);
        assert_eq!(scans(&counted), (1, 0));
        // A hidden rappel samples at once without a scan, and drops the
        // programs, which the sampler forgets too.
        sample(&mut monitor, false);
        assert!(monitor.programs.is_empty());
        assert_eq!(monitor.history.cpu.len(), 2);
        assert_eq!(scans(&counted), (1, 1));
        // Back in view the scan comes back at once.
        sample(&mut monitor, true);
        assert_eq!(monitor.programs.len(), 1);
        assert_eq!(scans(&counted), (2, 1));
        // Without the top card nothing scans.
        settings.options.cards = vec![Card::Cpu];
        monitor.set_settings(&settings);
        sample(&mut monitor, true);
        assert!(monitor.programs.is_empty());
        assert_eq!(scans(&counted), (2, 2));
    }

    // Exercises a click on the cards of Claude Code.
    // Simulates a left press on each card in a shown panel without other
    // cards, with three sessions read and with none; skipped when
    // fontconfig is missing.
    #[test]
    fn opens_the_lists_of_the_claude_code_cards() {
        let cards = [Card::ClaudeUsage, Card::ClaudeSessions];
        let Some(mut monitor) = shown(&cards) else {
            return;
        };
        let (mut fonts, mut mono) = fonts().unwrap();
        let bounds = Area {
            x: 0,
            y: 0,
            width: 1280,
            height: 800,
        };
        let live = |name: &str| LiveSession {
            name: name.to_owned(),
            busy: false,
            subagents: 0,
        };
        for card in cards {
            // A press opens the list of the card, which asks the thread for
            // neither the programs nor the CPU.
            monitor.claude = Some(Activity {
                live: vec![live("api"), live("rappel"), live("spire")],
                ..Activity::default()
            });
            assert!(click(&mut monitor, card));
            assert!(monitor.lists());
            assert_eq!(monitor.list.card(), card);
            let ask = monitor.ask(true).unwrap();
            assert!(!ask.programs && !ask.cpu && !ask.memory && ask.claude);
            let place = monitor.list_place(MonitorSide::Top, bounds).unwrap();
            let mut height = |monitor: &mut SystemMonitor| {
                let popup = monitor.list.popup((&mut fonts, &mut mono), 1.0, place);
                popup.unwrap().frame.area.height
            };
            let read = height(&mut monitor);
            // Without a reading the sessions list has no rows, and the
            // usage list keeps its two.
            monitor.close_list();
            monitor.claude = None;
            assert!(click(&mut monitor, card));
            let none = height(&mut monitor);
            match card {
                Card::ClaudeSessions => assert!(none < read),
                _ => assert_eq!(none, read),
            }
            monitor.close_list();
        }
    }

    // Exercises the list that a click on a card opens.
    // Simulates the five cards of a shown panel 1280 px wide: a click
    // between two cards, a click on each card, a tab picked in the list
    // of the top card, presses inside and outside the list, and the toggle
    // of the panel; skipped when fontconfig is missing.
    #[test]
    fn opens_the_list_of_the_card_under_a_click() {
        let cards = [
            Card::Cpu,
            Card::Memory,
            Card::Network,
            Card::Disk,
            Card::Top,
        ];
        let Some(mut monitor) = shown(&cards) else {
            return;
        };
        // A click between two cards opens nothing.
        let cpu = monitor.view.card_area(Card::Cpu).unwrap();
        let gap = (cpu.x + cpu.width as i32 + 1, cpu.y + 4);
        assert!(!monitor.click(gap));
        assert!(!monitor.lists());
        // A click on a card opens its list on the tab of its measure, and
        // CPU for the network card, which has no tabs.
        let tabs = [
            MonitorRank::Cpu,
            MonitorRank::Memory,
            MonitorRank::Cpu,
            MonitorRank::Disk,
            MonitorRank::Cpu,
        ];
        for (card, tab) in cards.into_iter().zip(tabs) {
            assert!(click(&mut monitor, card));
            assert_eq!((monitor.list.card(), monitor.list.tab()), (card, tab));
            assert!(monitor.close_list());
        }
        // Lay the list of the top card out, and find its disk tab.
        assert!(click(&mut monitor, Card::Top));
        let bounds = Area {
            x: 0,
            y: 0,
            width: 1280,
            height: 800,
        };
        let place = monitor.list_place(MonitorSide::Top, bounds).unwrap();
        let (mut fonts, mut mono) = fonts().unwrap();
        let fonts = (&mut fonts, &mut mono);
        let list = monitor.list.popup(fonts, 1.0, place).unwrap().frame.area;
        let row = list.y + 28;
        let disk = (list.x..list.x + list.width as i32)
            .map(|x| (x, row))
            .find(|&at| monitor.list.hit(at) == Some(MonitorListHit::Tab(MonitorRank::Disk)))
            .unwrap();
        // A right press on the tab picks nothing; a left one picks it, and
        // the top card ranks by it.
        monitor.press_list(Some(disk), MouseButton::Right);
        assert_eq!(monitor.list.tab(), MonitorRank::Cpu);
        monitor.press_list(Some(disk), MouseButton::Left);
        assert_eq!(
            (monitor.list.tab(), monitor.rank),
            (MonitorRank::Disk, MonitorRank::Disk)
        );
        // A press inside the list keeps it open, and one outside closes
        // it.
        monitor.press_list(
            Some((list.x + 20, list.y + list.height as i32 - 10)),
            MouseButton::Left,
        );
        assert!(monitor.lists());
        monitor.press_list(Some((list.x - 5, list.y)), MouseButton::Left);
        assert!(!monitor.lists());
        // The list of the top card opens again on the tab picked last,
        // while the CPU card keeps its own.
        assert!(click(&mut monitor, Card::Top));
        assert_eq!(monitor.list.tab(), MonitorRank::Disk);
        monitor.close_list();
        assert!(click(&mut monitor, Card::Cpu));
        assert_eq!(monitor.list.tab(), MonitorRank::Cpu);
        // Hiding the panel closes the list.
        monitor.toggle();
        assert!(!monitor.lists());
    }

    // Exercises what an open list asks the sampler for.
    // Simulates a shown panel with the CPU card alone, its list on the CPU
    // and memory tabs, a hidden rappel, a reload that drops the card, the
    // list of the network card, and the list of the memory card on its CPU
    // tab with the cores on; skipped when fontconfig is missing.
    #[test]
    fn samples_what_the_open_list_shows() {
        let Some(mut monitor) = shown(&[Card::Cpu]) else {
            return;
        };
        let ask = |programs, memory| {
            Some(Ask {
                programs,
                memory,
                cpu: false,
                claude: false,
            })
        };
        // Without a list, and without the top card, nothing scans.
        assert_eq!(monitor.ask(true), ask(false, false));
        // A list scans the programs.
        click(&mut monitor, Card::Cpu);
        assert_eq!(monitor.ask(true), ask(true, false));
        // On its memory tab it reads memory as well, which the panel does
        // not show.
        monitor.pick(MonitorRank::Memory);
        let wanted = monitor.ask(true).unwrap();
        assert_eq!(
            wanted,
            Ask {
                programs: true,
                memory: true,
                cpu: false,
                claude: false,
            }
        );
        assert_eq!(
            monitor.wanted(wanted).options.cards,
            [Card::Cpu, Card::Memory]
        );
        // A hidden rappel samples nothing.
        assert_eq!(monitor.ask(false), None);
        // A reload without the card closes its list.
        let mut settings = monitor.settings.clone();
        settings.options.cards = vec![Card::Network];
        monitor.set_settings(&settings);
        assert!(!monitor.lists());
        assert_eq!(monitor.ask(true), ask(false, false));
        // The list of the network card shows the interfaces, not the
        // programs.
        let mut monitor = shown(&[Card::Network]).unwrap();
        click(&mut monitor, Card::Network);
        assert_eq!(monitor.ask(true), ask(false, false));
        // On its CPU tab a list reads the CPU share, and with it the load,
        // which the panel does not show, and leaves the cores out.
        let mut monitor = shown(&[Card::Memory]).unwrap();
        let mut settings = monitor.settings.clone();
        settings.options.per_core = true;
        monitor.set_settings(&settings);
        click(&mut monitor, Card::Memory);
        monitor.pick(MonitorRank::Cpu);
        let wanted = monitor.ask(true).unwrap();
        assert_eq!(
            wanted,
            Ask {
                programs: true,
                memory: false,
                cpu: true,
                claude: false,
            }
        );
        let options = monitor.wanted(wanted).options;
        assert_eq!(options.cards, [Card::Memory, Card::Cpu]);
        assert!(!options.per_core);
    }
}
