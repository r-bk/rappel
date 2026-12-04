use std::{ops::RangeInclusive, time::Instant};

use rappel_config::Group;
use rappel_linux::Anchor;
use rappel_sysmon::{History, LinuxSampler, Options, Reading, Sampler};
use rappel_ui::{MonitorColors, MonitorLook, MonitorSide, MonitorTheme, MonitorView};

use crate::frame::Panel;

const SHOW: bool = false;
const COMPACT: bool = false;
const WARNING: i64 = 70;
const CRITICAL: i64 = 90;
const LEVELS: RangeInclusive<i64> = 1..=100;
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
    pub show: bool,
    pub options: Options,
    pub look: MonitorLook,
    pub side: Option<MonitorSide>,
}

impl Default for MonitorSettings {
    fn default() -> Self {
        MonitorSettings {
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

pub struct SystemMonitor<S = LinuxSampler> {
    settings: MonitorSettings,
    shown: bool,
    sampler: S,
    history: History,
    reading: Reading,
    next: Option<Instant>,
    pub view: MonitorView,
}

impl<S: Sampler> SystemMonitor<S> {
    pub fn new(settings: &MonitorSettings, colors: MonitorColors, sampler: S) -> Self {
        let mut view = MonitorView::new(settings.look, colors);
        let history = History::new(settings.options.history);
        view.set_history(&history, &settings.options);
        SystemMonitor {
            settings: settings.clone(),
            shown: settings.show,
            sampler,
            history,
            reading: Reading::default(),
            next: None,
            view,
        }
    }

    pub fn shows(&self) -> bool {
        self.shown
    }

    pub fn toggle(&mut self) {
        self.shown = !self.shown;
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
        if read.show != self.settings.show {
            self.shown = read.show;
        }
        if read.options.history != self.settings.options.history {
            self.history.resize(read.options.history);
        }
        let (old, new) = (self.settings.options.interval, read.options.interval);
        self.next = self.next.map(|next| next - old + new);
        self.settings = read.clone();
        self.view.set_look(read.look);
        self.view.set_history(&self.history, &self.settings.options);
    }

    fn sampling(&self, visible: bool) -> bool {
        self.settings.options.sample_while_hidden || (self.shown && visible)
    }

    pub fn deadline(&self, visible: bool) -> Option<Instant> {
        self.next.filter(|_| self.sampling(visible))
    }

    pub fn step(&mut self, now: Instant, visible: bool) -> bool {
        if !self.sampling(visible) {
            self.next = None;
            return false;
        }
        match self.next {
            Some(next) if now < next => return false,
            Some(_) => {}
            None => {
                self.history.clear();
                self.sampler.reset();
            }
        }
        let options = &self.settings.options;
        self.sampler.read(options, now, &mut self.reading);
        self.history.push(&self.reading);
        self.view.set_history(&self.history, options);
        self.next = Some(now + options.interval);
        true
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rappel_config::Config;
    use rappel_sysmon::Card;
    use rappel_ui::Theme;
    use rappel_vt::ColorScheme;

    use super::*;

    fn read(text: &str) -> (MonitorSettings, Vec<String>) {
        let config = Config::parse(text.as_bytes());
        let settings = MonitorSettings::read(&config.root());
        let problems = config.problems().iter().map(ToString::to_string).collect();
        (settings, problems)
    }

    #[derive(Default)]
    struct Counter {
        reads: usize,
        resets: usize,
    }

    impl Sampler for Counter {
        fn read(&mut self, _: &Options, _: Instant, reading: &mut Reading) {
            self.reads += 1;
            reading.cpu = Some(0.5);
        }

        fn reset(&mut self) {
            self.resets += 1;
        }
    }

    fn monitor(settings: &MonitorSettings) -> SystemMonitor<Counter> {
        let colors = Theme::gnome(ColorScheme::Dark, None, false).monitor;
        SystemMonitor::new(settings, colors, Counter::default())
    }

    // Exercises the settings of the panel that the binary reads.
    // Simulates a file that sets each of them, and an empty one.
    #[test]
    fn reads_the_look_and_the_side_of_the_panel() {
        // An empty file keeps the defaults.
        assert_eq!(read(""), (MonitorSettings::default(), vec![]));
        // Each setting reads, beside those of the sampler.
        let (settings, problems) = read(
            "system-monitor {\n    show #true\n    compact #true\n    theme \"fill\"\n    \
             warning 50\n    critical 80\n    side \"left\"\n    per-core #true\n    \
             cards \"cpu\"\n}\n",
        );
        assert_eq!(problems, Vec::<String>::new());
        assert!(settings.show && settings.options.per_core);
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

    // Exercises the toggle of the panel and its place.
    // Simulates the action, a reload that keeps show, and one that
    // changes it, with side auto and right, in the band at both edges and
    // in a window.
    #[test]
    fn toggles_the_panel_until_show_changes() {
        let settings = MonitorSettings::default();
        let mut monitor = monitor(&settings);
        // Hidden by default, then shown by the action.
        assert_eq!(monitor.panel(false, Anchor::Top), None);
        monitor.toggle();
        assert!(monitor.shows());
        // With side auto the panel takes the anchored edge of the band,
        // and the top of a window.
        let side = |monitor: &SystemMonitor<Counter>, window, edge| {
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
    // Simulates a panel shown in a visible rappel, steps before and after
    // the interval, a hidden rappel, a return that starts the history
    // over, and a reload with a shorter interval.
    #[test]
    fn samples_while_the_panel_and_rappel_show() {
        let settings = MonitorSettings {
            show: true,
            ..MonitorSettings::default()
        };
        let mut monitor = monitor(&settings);
        let start = Instant::now();
        let second = Duration::from_secs(1);
        // The first step samples at once, after a reset, and sets the
        // next deadline an interval later.
        assert!(monitor.step(start, true));
        assert_eq!((monitor.sampler.reads, monitor.sampler.resets), (1, 1));
        assert_eq!(monitor.deadline(true), Some(start + second));
        // A step before the deadline does not sample; one at it does.
        assert!(!monitor.step(start + second / 2, true));
        assert!(monitor.step(start + second, true));
        assert_eq!(monitor.history.cpu.len(), 2);
        // A hidden rappel neither samples nor waits.
        assert_eq!(monitor.deadline(false), None);
        assert!(!monitor.step(start + 3 * second, false));
        // Back in view, the history starts over.
        assert!(monitor.step(start + 4 * second, true));
        assert_eq!(monitor.sampler.resets, 2);
        assert_eq!(monitor.history.cpu.len(), 1);
        // With sample-while-hidden the samples go on while hidden.
        let mut settings = settings.clone();
        settings.options.sample_while_hidden = true;
        settings.show = false;
        monitor.set_settings(&settings);
        assert!(!monitor.shows());
        assert!(monitor.step(start + 5 * second, false));
        assert_eq!(monitor.history.cpu.len(), 2);
        // A reload that shortens the interval counts it from the last
        // sample rather than waiting for the old deadline.
        settings.options.interval = second / 4;
        monitor.set_settings(&settings);
        let next = start + 5 * second + second / 4;
        assert_eq!(monitor.deadline(false), Some(next));
    }
}
