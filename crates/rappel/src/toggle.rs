use std::time::{Duration, Instant};

pub const FADE: Duration = Duration::from_millis(150);
pub const UNMINIMIZE: Duration = Duration::from_millis(400);
pub const MAP: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Shown,
    FadingOut { since: Instant, from: f64 },
    Cleared,
    Hidden,
    Waiting { until: Instant },
    FadingIn { since: Instant, from: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Idle,
    Draw,
    Hide,
}

pub struct Toggle {
    phase: Phase,
    wait: Duration,
}

impl Toggle {
    pub fn new(wait: Duration) -> Toggle {
        Toggle {
            phase: Phase::Shown,
            wait,
        }
    }

    pub fn hotkey(&mut self, now: Instant, focused: bool) -> bool {
        let level = self.level(now);
        let (phase, activate) = match self.phase {
            Phase::Shown | Phase::FadingIn { .. } if !focused => (self.phase, true),
            Phase::Shown | Phase::FadingIn { .. } => (
                Phase::FadingOut {
                    since: now,
                    from: level,
                },
                false,
            ),
            Phase::FadingOut { .. } | Phase::Cleared => (
                Phase::FadingIn {
                    since: now,
                    from: level,
                },
                !focused,
            ),
            Phase::Hidden => (self.phase, true),
            Phase::Waiting { .. } => (Phase::Cleared, false),
        };
        self.phase = phase;
        activate
    }

    pub fn focus(&mut self, now: Instant, focused: bool) {
        if focused && self.phase == Phase::Hidden {
            self.phase = Phase::Waiting {
                until: now + self.wait,
            };
        }
    }

    pub fn step(&mut self, now: Instant) -> Step {
        let level = self.level(now);
        match self.phase {
            Phase::Shown | Phase::Hidden => Step::Idle,
            Phase::FadingOut { .. } => {
                if level == 0.0 {
                    self.phase = Phase::Cleared;
                }
                Step::Draw
            }
            Phase::Cleared => {
                self.phase = Phase::Hidden;
                Step::Hide
            }
            Phase::Waiting { until } if now < until => Step::Idle,
            Phase::Waiting { .. } => {
                self.phase = Phase::FadingIn {
                    since: now,
                    from: 0.0,
                };
                Step::Draw
            }
            Phase::FadingIn { .. } => {
                if level == 1.0 {
                    self.phase = Phase::Shown;
                }
                Step::Draw
            }
        }
    }

    pub fn level(&self, now: Instant) -> f64 {
        match self.phase {
            Phase::Shown => 1.0,
            Phase::FadingOut { since, from } => (from - progress(since, now)).max(0.0),
            Phase::FadingIn { since, from } => (from + progress(since, now)).min(1.0),
            Phase::Cleared | Phase::Hidden | Phase::Waiting { .. } => 0.0,
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        match self.phase {
            Phase::Waiting { until } => Some(until),
            _ => None,
        }
    }

    pub fn is_hidden(&self) -> bool {
        self.phase == Phase::Hidden
    }
}

fn progress(since: Instant, now: Instant) -> f64 {
    now.saturating_duration_since(since).as_secs_f64() / FADE.as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn assert_level(toggle: &Toggle, now: Instant, expected: f64) {
        let level = toggle.level(now);
        assert!(
            (level - expected).abs() < 1e-9,
            "level {level}, expected {expected}"
        );
    }

    fn hidden(start: Instant) -> Toggle {
        let mut toggle = Toggle::new(UNMINIMIZE);
        toggle.hotkey(start, true);
        toggle.step(start + FADE);
        toggle.step(start + FADE);
        assert!(toggle.is_hidden());
        toggle
    }

    // Exercises hiding the band.
    // Simulates the hotkey pressed while rappel has the focus, then the
    // frame callbacks that pace the fade.
    #[test]
    fn fades_out_and_minimizes_when_focused() {
        let start = Instant::now();
        let mut toggle = Toggle::new(UNMINIMIZE);
        // The hotkey starts the fade without asking for the focus.
        assert!(!toggle.hotkey(start, true));
        assert_level(&toggle, start, 1.0);
        // Halfway through, the band is drawn at half its alpha.
        assert_eq!(toggle.step(start + ms(75)), Step::Draw);
        assert_level(&toggle, start + ms(75), 0.5);
        // At the end, a transparent frame is drawn first.
        assert_eq!(toggle.step(start + FADE), Step::Draw);
        assert_level(&toggle, start + FADE, 0.0);
        // The window is minimized only at the next step, after that frame.
        assert_eq!(toggle.step(start + FADE + ms(16)), Step::Hide);
        assert!(toggle.is_hidden());
        assert_eq!(toggle.step(start + ms(500)), Step::Idle);
        assert_level(&toggle, start + ms(500), 0.0);
    }

    // Exercises the hotkey while the band is shown behind another window.
    // Simulates rappel without the focus when the hotkey comes.
    #[test]
    fn asks_for_the_focus_when_not_focused() {
        let start = Instant::now();
        let mut toggle = Toggle::new(UNMINIMIZE);
        // The hotkey asks for the focus and the band stays as it is.
        assert!(toggle.hotkey(start, false));
        assert_eq!(toggle.step(start + ms(75)), Step::Idle);
        assert_level(&toggle, start + ms(75), 1.0);
    }

    // Exercises showing the band.
    // Simulates the hotkey pressed while rappel is minimized, the focus
    // that the activation brings, GNOME Shell's unminimize animation, and
    // the frames of the fade.
    #[test]
    fn waits_for_the_unminimize_animation_then_fades_in() {
        let start = Instant::now();
        let mut toggle = hidden(start);
        let pressed = start + ms(1000);
        // The hotkey asks for the activation that unminimizes the window,
        // and the band stays hidden until the focus comes.
        assert!(toggle.hotkey(pressed, false));
        assert!(toggle.is_hidden());
        assert_eq!(toggle.deadline(), None);
        assert_eq!(toggle.step(pressed + ms(10)), Step::Idle);
        // Nothing is drawn until the animation ends.
        let focused = pressed + ms(20);
        toggle.focus(focused, true);
        assert_eq!(toggle.deadline(), Some(focused + UNMINIMIZE));
        assert_eq!(toggle.step(focused + ms(100)), Step::Idle);
        assert_level(&toggle, focused + ms(100), 0.0);
        // Then the band fades in.
        let shown = focused + UNMINIMIZE;
        assert_eq!(toggle.step(shown), Step::Draw);
        assert_eq!(toggle.deadline(), None);
        assert_eq!(toggle.step(shown + ms(75)), Step::Draw);
        assert_level(&toggle, shown + ms(75), 0.5);
        // The last frame of the fade is opaque, and the band stays so.
        assert_eq!(toggle.step(shown + FADE), Step::Draw);
        assert_level(&toggle, shown + FADE, 1.0);
        assert_eq!(toggle.step(shown + FADE + ms(16)), Step::Idle);
    }

    // Exercises the wait before the fade in when rappel recreates its window.
    // Simulates the focus that the new window gets when it maps, and GNOME
    // Shell's map animation, which is shorter than the unminimize one.
    #[test]
    fn waits_for_the_map_animation_when_remapping() {
        let start = Instant::now();
        let mut toggle = Toggle::new(MAP);
        // The hotkey fades the band out, and the window goes.
        toggle.hotkey(start, true);
        assert_eq!(toggle.step(start + FADE), Step::Draw);
        assert_eq!(toggle.step(start + FADE), Step::Hide);
        // The focus of the new window starts the wait for the map
        // animation.
        let focused = start + ms(1000);
        toggle.focus(focused, true);
        assert_eq!(toggle.deadline(), Some(focused + MAP));
        assert_eq!(toggle.step(focused + MAP - ms(1)), Step::Idle);
        // Then the band fades in.
        assert_eq!(toggle.step(focused + MAP), Step::Draw);
        assert_level(&toggle, focused + MAP + ms(75), 0.5);
    }

    // Exercises the hotkey while hidden when the window does not come back.
    // Simulates an activation that the compositor refuses, or a hotkey
    // without a token, so no focus follows.
    #[test]
    fn stays_hidden_until_the_focus_comes() {
        let start = Instant::now();
        let mut toggle = hidden(start);
        // Every press asks for the activation again, and nothing is drawn.
        assert!(toggle.hotkey(start + ms(1000), false));
        assert!(toggle.hotkey(start + ms(2000), false));
        assert_eq!(toggle.step(start + ms(3000)), Step::Idle);
        assert!(toggle.is_hidden());
    }

    // Exercises showing the band from alt-tab or the overview.
    // Simulates the user picking the minimized window, which gives it the
    // focus without the hotkey.
    #[test]
    fn shows_itself_when_focused_while_hidden() {
        let start = Instant::now();
        let mut toggle = hidden(start);
        // The focus starts the wait for the unminimize animation.
        let picked = start + ms(1000);
        toggle.focus(picked, true);
        assert_eq!(toggle.deadline(), Some(picked + UNMINIMIZE));
        // A focus that comes during the wait changes nothing.
        toggle.focus(picked + ms(50), true);
        assert_eq!(toggle.deadline(), Some(picked + UNMINIMIZE));
    }

    // Exercises the hotkey during a fade or the wait.
    // Simulates a user who presses the hotkey again before the band has
    // finished hiding or showing.
    #[test]
    fn turns_back_when_the_hotkey_comes_again() {
        let start = Instant::now();
        let mut toggle = Toggle::new(UNMINIMIZE);
        // Pressed during the fade out, the hotkey fades the band back in
        // from where it is.
        toggle.hotkey(start, true);
        assert!(!toggle.hotkey(start + ms(60), true));
        assert_level(&toggle, start + ms(60), 0.6);
        assert_level(&toggle, start + ms(90), 0.8);
        // Pressed during the fade in, it fades the band out again.
        assert!(!toggle.hotkey(start + ms(90), true));
        assert_level(&toggle, start + ms(105), 0.7);
        // Pressed during the wait for the unminimize animation, it hides
        // the band at once.
        let mut toggle = hidden(start);
        toggle.hotkey(start + ms(1000), false);
        toggle.focus(start + ms(1010), true);
        assert!(!toggle.hotkey(start + ms(1100), true));
        assert_eq!(toggle.step(start + ms(1100)), Step::Hide);
        assert!(toggle.is_hidden());
    }
}
