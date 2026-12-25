use std::time::{Duration, Instant};

use rappel_linux::{Desktop, Request};

pub const FADE: Duration = Duration::from_millis(150);
pub const SHRINK: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Shown,
    FadingOut { since: Instant, from: f64 },
    FadingIn { since: Instant, from: f64 },
    Cleared,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    #[default]
    Full,
    Reduced,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Map,
    Activate,
    Remap,
    Fade,
    Nothing,
}

pub struct Toggle {
    phase: Phase,
    motion: Motion,
    lost: bool,
}

impl Motion {
    pub fn of(desktop: &Desktop) -> Motion {
        match (desktop.animations, desktop.reduced_motion) {
            (false, _) => Motion::Off,
            (true, true) => Motion::Reduced,
            (true, false) => Motion::Full,
        }
    }
}

impl Toggle {
    pub fn new() -> Toggle {
        Toggle {
            phase: Phase::Shown,
            motion: Motion::default(),
            lost: false,
        }
    }

    pub fn hidden() -> Toggle {
        Toggle {
            phase: Phase::Hidden,
            motion: Motion::default(),
            lost: false,
        }
    }

    pub fn set_motion(&mut self, motion: Motion) {
        self.motion = motion;
    }

    pub fn request(
        &mut self,
        now: Instant,
        request: Request,
        focused: bool,
        token: bool,
    ) -> Effect {
        let (focused, token) = (focused && !self.lost, token && !self.lost);
        let shown = matches!(self.phase, Phase::Shown | Phase::FadingIn { .. });
        let hide = match request {
            Request::Show | Request::NewTab => false,
            Request::Hide => true,
            Request::Toggle => shown && focused,
            Request::Quit | Request::Restart(_) => return Effect::Nothing,
        };
        let level = self.level(now);
        let (phase, action) = match self.phase {
            Phase::Shown | Phase::FadingIn { .. } if hide => (
                Phase::FadingOut {
                    since: now,
                    from: level,
                },
                Effect::Fade,
            ),
            _ if hide => (self.phase, Effect::Nothing),
            Phase::Hidden => (Phase::Shown, Effect::Map),
            Phase::Shown | Phase::FadingIn { .. } if focused => (self.phase, Effect::Nothing),
            Phase::Shown | Phase::FadingIn { .. } if token => (self.phase, Effect::Activate),
            Phase::FadingOut { .. } | Phase::Cleared if focused || token => (
                Phase::FadingIn {
                    since: now,
                    from: level,
                },
                if focused {
                    Effect::Fade
                } else {
                    Effect::Activate
                },
            ),
            Phase::Shown | Phase::FadingIn { .. } | Phase::FadingOut { .. } | Phase::Cleared => {
                (Phase::Shown, Effect::Remap)
            }
        };
        self.phase = phase;
        if matches!(action, Effect::Map | Effect::Remap) {
            self.lost = false;
        }
        action
    }

    pub fn lose_window(&mut self) {
        self.lost = true;
    }

    pub fn hide_at_once(&mut self) {
        self.phase = Phase::Hidden;
        self.lost = false;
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

    pub fn is_hiding(&self) -> bool {
        matches!(self.phase, Phase::FadingOut { .. } | Phase::Cleared)
    }

    pub fn is_hidden(&self) -> bool {
        self.phase == Phase::Hidden
    }

    pub fn level(&self, now: Instant) -> f64 {
        match self.phase {
            Phase::Shown => 1.0,
            Phase::FadingOut { since, from } => (from - self.progress(since, now)).max(0.0),
            Phase::FadingIn { since, from } => (from + self.progress(since, now)).min(1.0),
            Phase::Cleared | Phase::Hidden => 0.0,
        }
    }

    pub fn opacity(&self, now: Instant) -> f64 {
        self.level(now).powi(2)
    }

    pub fn zoom(&self, now: Instant) -> f64 {
        match self.motion {
            Motion::Full => SHRINK + (1.0 - SHRINK) * self.opacity(now),
            Motion::Reduced | Motion::Off => 1.0,
        }
    }

    fn progress(&self, since: Instant, now: Instant) -> f64 {
        match self.motion {
            Motion::Full | Motion::Reduced => {
                now.saturating_duration_since(since).as_secs_f64() / FADE.as_secs_f64()
            }
            Motion::Off => 1.0,
        }
    }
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
        assert!(!toggle.is_hiding());
        assert_eq!(
            toggle.request(start, Request::Toggle, true, true),
            Effect::Fade
        );
        assert!(toggle.is_hiding());
        assert_level(&toggle, start, 1.0);
        // Halfway through, the fade is at half its level.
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
        assert!(toggle.is_hiding());
        assert!(!toggle.step(start + FADE + ms(16)));
        assert!(!toggle.is_hidden());
        // Once it has gone, the band is hidden.
        toggle.unmapped();
        assert!(toggle.is_hidden());
        assert!(!toggle.is_hiding());
        assert!(!toggle.step(start + ms(500)));
        assert_level(&toggle, start + ms(500), 0.0);
    }

    // Exercises a window that the compositor closed.
    // Simulates a layer surface whose monitor goes: once while the band
    // shows, with the hotkey pressed again before the fade ends, and once
    // before the window had its size, when there is nothing to fade.
    #[test]
    fn shows_in_a_new_window_after_the_compositor_closed_the_old_one() {
        let start = Instant::now();
        for (focused, token) in [(true, false), (false, true), (true, true)] {
            let mut toggle = Toggle::new();
            assert_eq!(
                toggle.request(start, Request::Hide, true, false),
                Effect::Fade
            );
            toggle.lose_window();
            // The band takes a new window, though it has the focus or a
            // token for the old one.
            assert_eq!(
                toggle.request(start + ms(75), Request::Toggle, focused, token),
                Effect::Remap
            );
            // The new window gets the focus and hides as any other.
            assert_eq!(
                toggle.request(start + ms(500), Request::Toggle, true, false),
                Effect::Fade
            );
            assert_eq!(
                toggle.request(start + ms(575), Request::Toggle, true, false),
                Effect::Fade
            );
        }
        // Without a size the band hides at once, and the next show maps a
        // new window.
        let mut toggle = Toggle::new();
        toggle.hide_at_once();
        assert!(toggle.is_hidden());
        assert_eq!(
            toggle.request(start, Request::Toggle, false, false),
            Effect::Map
        );
    }

    // Exercises how the band looks while it hides.
    // Simulates the frames of a hide at its start, its middle and its end,
    // which GNOME Shell's close animation of a window shows over 150 ms
    // with an ease-out-quad curve: at its middle 25% opaque and at 85% of
    // its size, at its end clear and at 80%. Then a show halfway through
    // another hide, which takes the band back on the same curve.
    #[test]
    fn shrinks_and_fades_out_as_gnome_shell_closes_a_window() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let start = Instant::now();
        let mut toggle = Toggle::new();
        toggle.request(start, Request::Hide, true, false);
        // At the start the band is opaque and at its full size.
        assert!(close(toggle.opacity(start), 1.0));
        assert!(close(toggle.zoom(start), 1.0));
        // At the middle it is a quarter opaque and 85% of its size.
        assert!(close(toggle.opacity(start + ms(75)), 0.25));
        assert!(close(toggle.zoom(start + ms(75)), 0.85));
        // At the end it is clear and 80% of its size.
        assert!(close(toggle.opacity(start + FADE), 0.0));
        assert!(close(toggle.zoom(start + FADE), SHRINK));
        // A show halfway through a hide starts where the hide was, and
        // ends opaque and at full size.
        let mut toggle = Toggle::new();
        toggle.request(start, Request::Hide, true, false);
        toggle.request(start + ms(75), Request::Show, false, true);
        assert!(close(toggle.opacity(start + ms(75)), 0.25));
        assert!(close(toggle.zoom(start + ms(75)), 0.85));
        assert!(close(toggle.opacity(start + FADE), 1.0));
        assert!(close(toggle.zoom(start + FADE), 1.0));
    }

    // Exercises the hotkey while the band is shown behind another window.
    // Simulates rappel without the focus when the hotkey comes.
    #[test]
    fn asks_for_the_focus_when_not_focused() {
        let start = Instant::now();
        let mut toggle = Toggle::new();
        // The hotkey asks for the focus and the band stays as it is.
        assert_eq!(
            toggle.request(start, Request::Toggle, false, true),
            Effect::Activate
        );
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
            toggle.request(start, Request::Toggle, true, true);
            toggle.step(start + FADE);
            toggle.cleared();
            toggle.unmapped();
            // The hotkey asks for a new window, whatever the focus was.
            let pressed = start + ms(1000);
            assert_eq!(
                toggle.request(pressed, Request::Toggle, focused, true),
                Effect::Map
            );
            assert!(!toggle.is_hidden());
            assert_level(&toggle, pressed, 1.0);
            assert!(!toggle.step(pressed));
        }
    }

    // Exercises a toggle without an activation token.
    // Simulates rappel toggle run from a custom shortcut of GNOME, which
    // passes no token, while the band shows behind another window, while it
    // fades out without the focus, and while it shows with the focus.
    #[test]
    fn remaps_a_band_without_the_focus_when_no_token_comes() {
        let start = Instant::now();
        // Shown without the focus: a new window, which takes the focus as
        // it maps, at full alpha.
        let mut toggle = Toggle::new();
        assert_eq!(
            toggle.request(start, Request::Toggle, false, false),
            Effect::Remap
        );
        assert_level(&toggle, start, 1.0);
        assert!(!toggle.step(start + ms(16)));
        // Fading out without the focus: a new window at full alpha too.
        let mut toggle = Toggle::new();
        toggle.request(start, Request::Toggle, true, false);
        assert_eq!(
            toggle.request(start + ms(60), Request::Toggle, false, false),
            Effect::Remap
        );
        assert_level(&toggle, start + ms(60), 1.0);
        // Shown with the focus: the toggle hides the band, as with a token.
        let mut toggle = Toggle::new();
        assert_eq!(
            toggle.request(start, Request::Toggle, true, false),
            Effect::Fade
        );
        assert!(toggle.step(start + FADE));
        assert!(toggle.faded_out(start + FADE));
    }

    // Exercises Show and Hide, which do one thing whatever the band does.
    // Simulates a launcher that shows rappel, with and without a token, and
    // a hide of a band that has no focus.
    #[test]
    fn shows_and_hides_on_request() {
        let start = Instant::now();
        let mut toggle = Toggle::new();
        // Show leaves a band with the focus as it is.
        assert_eq!(
            toggle.request(start, Request::Show, true, true),
            Effect::Nothing
        );
        // Show of a band without the focus asks for it with the token, and
        // remaps it without one.
        assert_eq!(
            toggle.request(start, Request::Show, false, true),
            Effect::Activate
        );
        assert_eq!(
            toggle.request(start, Request::Show, false, false),
            Effect::Remap
        );
        // Hide fades the band out, with the focus or without it.
        assert_eq!(
            toggle.request(start, Request::Hide, false, false),
            Effect::Fade
        );
        assert_level(&toggle, start + ms(75), 0.5);
        // A second Hide changes nothing, and Show fades the band back in.
        assert_eq!(
            toggle.request(start + ms(75), Request::Hide, true, false),
            Effect::Nothing
        );
        assert_eq!(
            toggle.request(start + ms(75), Request::Show, true, false),
            Effect::Fade
        );
        assert_level(&toggle, start + ms(150), 1.0);
        // Quit is not the toggle's to handle.
        assert_eq!(
            toggle.request(start, Request::Quit, true, true),
            Effect::Nothing
        );
    }

    // Exercises a band that starts hidden.
    // Simulates the user unit starting rappel with the session, then a
    // Hide, and the first toggle, with and without a token.
    #[test]
    fn starts_hidden_and_maps_on_the_first_show() {
        for token in [false, true] {
            let start = Instant::now();
            let mut toggle = Toggle::hidden();
            // Nothing is drawn.
            assert!(toggle.is_hidden());
            assert_level(&toggle, start, 0.0);
            // A hide changes nothing.
            assert_eq!(
                toggle.request(start, Request::Hide, false, token),
                Effect::Nothing
            );
            // The first toggle maps a window, at full alpha.
            assert_eq!(
                toggle.request(start, Request::Toggle, false, token),
                Effect::Map
            );
            assert!(!toggle.is_hidden());
            assert_level(&toggle, start, 1.0);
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
        toggle.request(start, Request::Toggle, true, true);
        assert_eq!(
            toggle.request(start + ms(60), Request::Toggle, true, true),
            Effect::Fade
        );
        assert_level(&toggle, start + ms(60), 0.6);
        assert_level(&toggle, start + ms(90), 0.8);
        assert!(!toggle.is_hiding());
        // Pressed during the fade in, it fades the band out again.
        assert_eq!(
            toggle.request(start + ms(90), Request::Toggle, true, true),
            Effect::Fade
        );
        assert_level(&toggle, start + ms(105), 0.7);
        // The fade in ends with the band shown.
        assert_eq!(
            toggle.request(start + ms(105), Request::Toggle, true, true),
            Effect::Fade
        );
        assert!(toggle.step(start + ms(300)));
        assert!(!toggle.step(start + ms(316)));
        assert_level(&toggle, start + ms(316), 1.0);
        // Pressed after the empty frame without the focus, it fades the
        // band back in from nothing and asks for the focus.
        let mut toggle = Toggle::new();
        toggle.request(start, Request::Toggle, true, true);
        toggle.step(start + FADE);
        toggle.cleared();
        assert_eq!(
            toggle.request(start + FADE, Request::Toggle, false, true),
            Effect::Activate
        );
        assert_level(&toggle, start + FADE, 0.0);
        assert!(toggle.step(start + FADE + ms(75)));
        assert_level(&toggle, start + FADE + ms(75), 0.5);
    }

    // Exercises a hide while the desktop's animations are off.
    // Simulates the hotkey with `enable-animations` off, which GNOME Shell
    // follows by leaving its own animations out: the band is clear at
    // once, at its full size, and a show during the empty frame brings it
    // back at once.
    #[test]
    fn hides_at_once_without_animations() {
        let start = Instant::now();
        let mut toggle = Toggle::new();
        toggle.set_motion(Motion::Off);
        // The hotkey hides the band in the same frame.
        assert_eq!(
            toggle.request(start, Request::Toggle, true, true),
            Effect::Fade
        );
        assert!(toggle.step(start));
        assert!(toggle.faded_out(start));
        assert_level(&toggle, start, 0.0);
        assert!((toggle.zoom(start) - 1.0).abs() < 1e-9);
        // A show before the window goes brings the band back opaque.
        toggle.cleared();
        toggle.request(start, Request::Show, true, false);
        assert_level(&toggle, start, 1.0);
        assert!(toggle.step(start));
        assert!(!toggle.step(start));
    }

    // Exercises a hide while the desktop asks for reduced motion.
    // Simulates the hotkey with `reduced-motion` on, for which GNOME Shell
    // 51 fades a closing window without shrinking it: the band fades over
    // the same time and keeps its size.
    #[test]
    fn fades_without_shrinking_with_reduced_motion() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let start = Instant::now();
        let mut toggle = Toggle::new();
        toggle.set_motion(Motion::Reduced);
        toggle.request(start, Request::Hide, true, false);
        // At the middle the band is a quarter opaque and at its full size.
        assert!(close(toggle.opacity(start + ms(75)), 0.25));
        assert!(close(toggle.zoom(start + ms(75)), 1.0));
        // At the end it is clear, still at its full size.
        assert!(toggle.faded_out(start + FADE));
        assert!(close(toggle.zoom(start + FADE), 1.0));
    }

    // Exercises the motion that the desktop's settings pick.
    // Simulates every pair of `enable-animations` and `reduced-motion`:
    // without animations nothing moves, whatever reduced motion says.
    #[test]
    fn picks_the_motion_from_the_desktop() {
        let motion = |animations, reduced_motion| {
            Motion::of(&Desktop {
                animations,
                reduced_motion,
                ..Desktop::default()
            })
        };
        assert_eq!(motion(true, false), Motion::Full);
        assert_eq!(motion(true, true), Motion::Reduced);
        assert_eq!(motion(false, false), Motion::Off);
        assert_eq!(motion(false, true), Motion::Off);
    }
}
