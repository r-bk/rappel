use std::time::{Duration, Instant};

pub const FADE: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Shown,
    FadingOut { since: Instant, from: f64 },
    FadingIn { since: Instant, from: f64 },
    Cleared,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hotkey {
    Show,
    Activate,
    Fade,
}

pub struct Toggle {
    phase: Phase,
}

impl Toggle {
    pub fn new() -> Toggle {
        Toggle {
            phase: Phase::Shown,
        }
    }

    pub fn hotkey(&mut self, now: Instant, focused: bool) -> Hotkey {
        let level = self.level(now);
        let (phase, hotkey) = match self.phase {
            Phase::Hidden => (Phase::Shown, Hotkey::Show),
            Phase::Shown | Phase::FadingIn { .. } if !focused => (self.phase, Hotkey::Activate),
            Phase::Shown | Phase::FadingIn { .. } => (
                Phase::FadingOut {
                    since: now,
                    from: level,
                },
                Hotkey::Fade,
            ),
            Phase::FadingOut { .. } | Phase::Cleared => (
                Phase::FadingIn {
                    since: now,
                    from: level,
                },
                if focused {
                    Hotkey::Fade
                } else {
                    Hotkey::Activate
                },
            ),
        };
        self.phase = phase;
        hotkey
    }

    pub fn step(&mut self, now: Instant) -> bool {
        match self.phase {
            Phase::FadingOut { .. } => true,
            Phase::FadingIn { .. } => {
                if self.level(now) == 1.0 {
                    self.phase = Phase::Shown;
                }
                true
            }
            Phase::Shown | Phase::Cleared | Phase::Hidden => false,
        }
    }

    pub fn faded_out(&self, now: Instant) -> bool {
        matches!(self.phase, Phase::FadingOut { .. }) && self.level(now) == 0.0
    }

    pub fn cleared(&mut self) {
        if matches!(self.phase, Phase::FadingOut { .. }) {
            self.phase = Phase::Cleared;
        }
    }

    pub fn is_cleared(&self) -> bool {
        self.phase == Phase::Cleared
    }

    pub fn unmapped(&mut self) {
        if self.phase == Phase::Cleared {
            self.phase = Phase::Hidden;
        }
    }

    pub fn is_hidden(&self) -> bool {
        self.phase == Phase::Hidden
    }

    pub fn level(&self, now: Instant) -> f64 {
        match self.phase {
            Phase::Shown => 1.0,
            Phase::FadingOut { since, from } => (from - progress(since, now)).max(0.0),
            Phase::FadingIn { since, from } => (from + progress(since, now)).min(1.0),
            Phase::Cleared | Phase::Hidden => 0.0,
        }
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

    // Exercises hiding the band.
    // Simulates the hotkey pressed while rappel has the focus, the frames
    // of the fade, the empty frame that the binary presents at its end,
    // and the window that it destroys once GNOME Shell has shown that
    // frame.
    #[test]
    fn fades_out_then_hides_after_an_empty_frame() {
        let start = Instant::now();
        let mut toggle = Toggle::new();
        // The hotkey starts the fade without asking for the focus.
        assert_eq!(toggle.hotkey(start, true), Hotkey::Fade);
        assert_level(&toggle, start, 1.0);
        // Halfway through, the band is drawn at half its alpha.
        assert!(toggle.step(start + ms(75)));
        assert_level(&toggle, start + ms(75), 0.5);
        assert!(!toggle.faded_out(start + ms(75)));
        // At the end the band has faded out, and the empty frame is due.
        assert!(toggle.step(start + FADE));
        assert!(toggle.faded_out(start + FADE));
        // A destroyed window before the empty frame changes nothing.
        toggle.unmapped();
        assert!(!toggle.is_cleared());
        // Once the empty frame is presented, nothing is drawn, and the
        // window may go.
        toggle.cleared();
        assert!(toggle.is_cleared());
        assert!(!toggle.step(start + FADE + ms(16)));
        assert!(!toggle.is_hidden());
        // Once it has gone, the band is hidden.
        toggle.unmapped();
        assert!(toggle.is_hidden());
        assert!(!toggle.step(start + ms(500)));
        assert_level(&toggle, start + ms(500), 0.0);
    }

    // Exercises the hotkey while the band is shown behind another window.
    // Simulates rappel without the focus when the hotkey comes.
    #[test]
    fn asks_for_the_focus_when_not_focused() {
        let start = Instant::now();
        let mut toggle = Toggle::new();
        // The hotkey asks for the focus and the band stays as it is.
        assert_eq!(toggle.hotkey(start, false), Hotkey::Activate);
        assert!(!toggle.step(start + ms(75)));
        assert_level(&toggle, start + ms(75), 1.0);
    }

    // Exercises showing the band.
    // Simulates the hotkey pressed while rappel has no window, which it
    // creates and activates with the token of the hotkey: the band shows
    // at full alpha at once, without a fade.
    #[test]
    fn shows_at_once_in_a_new_window() {
        for focused in [false, true] {
            let start = Instant::now();
            let mut toggle = Toggle::new();
            toggle.hotkey(start, true);
            toggle.step(start + FADE);
            toggle.cleared();
            toggle.unmapped();
            // The hotkey asks for a new window, whatever the focus was.
            let pressed = start + ms(1000);
            assert_eq!(toggle.hotkey(pressed, focused), Hotkey::Show);
            assert!(!toggle.is_hidden());
            assert_level(&toggle, pressed, 1.0);
            assert!(!toggle.step(pressed));
        }
    }

    // Exercises the hotkey before the window goes.
    // Simulates a user who presses the hotkey again during the fade, after
    // the empty frame, and during the fade back, with the focus and
    // without it.
    #[test]
    fn turns_back_when_the_hotkey_comes_again() {
        let start = Instant::now();
        let mut toggle = Toggle::new();
        // Pressed during the fade out, the hotkey fades the band back in
        // from where it is.
        toggle.hotkey(start, true);
        assert_eq!(toggle.hotkey(start + ms(60), true), Hotkey::Fade);
        assert_level(&toggle, start + ms(60), 0.6);
        assert_level(&toggle, start + ms(90), 0.8);
        // Pressed during the fade in, it fades the band out again.
        assert_eq!(toggle.hotkey(start + ms(90), true), Hotkey::Fade);
        assert_level(&toggle, start + ms(105), 0.7);
        // The fade in ends with the band shown.
        assert_eq!(toggle.hotkey(start + ms(105), true), Hotkey::Fade);
        assert!(toggle.step(start + ms(300)));
        assert!(!toggle.step(start + ms(316)));
        assert_level(&toggle, start + ms(316), 1.0);
        // Pressed after the empty frame without the focus, it fades the
        // band back in from nothing and asks for the focus.
        let mut toggle = Toggle::new();
        toggle.hotkey(start, true);
        toggle.step(start + FADE);
        toggle.cleared();
        assert_eq!(toggle.hotkey(start + FADE, false), Hotkey::Activate);
        assert_level(&toggle, start + FADE, 0.0);
        assert!(toggle.step(start + FADE + ms(75)));
        assert_level(&toggle, start + FADE + ms(75), 0.5);
    }
}
