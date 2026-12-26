use smithay_client_toolkit::{
    reexports::protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::State,
    shell::wlr_layer::Layer,
};

pub(crate) struct Cover<H> {
    windows: Vec<(H, bool)>,
    unfocused: bool,
}

impl<H: PartialEq> Cover<H> {
    pub(crate) fn new() -> Cover<H> {
        Cover {
            windows: Vec::new(),
            unfocused: false,
        }
    }

    pub(crate) fn windows(&self) -> impl Iterator<Item = &H> {
        self.windows.iter().map(|(window, _)| window)
    }

    pub(crate) fn add(&mut self, window: H) {
        self.windows.push((window, false));
    }

    pub(crate) fn set_states(&mut self, window: &H, states: &[u8]) {
        if let Some((_, fullscreen)) = self.windows.iter_mut().find(|(known, _)| known == window) {
            *fullscreen = shows_fullscreen(states);
        }
    }

    pub(crate) fn remove(&mut self, window: &H) {
        self.windows.retain(|(known, _)| known != window);
    }

    pub(crate) fn set_focused(&mut self, focused: bool) {
        self.unfocused = !focused;
    }

    pub(crate) fn layer(&self) -> Layer {
        match self.has_fullscreen() && !self.unfocused {
            true => Layer::Overlay,
            false => Layer::Top,
        }
    }

    pub(crate) fn hides_band(&self) -> bool {
        self.has_fullscreen() && self.unfocused
    }

    fn has_fullscreen(&self) -> bool {
        self.windows.iter().any(|(_, fullscreen)| *fullscreen)
    }
}

fn shows_fullscreen(states: &[u8]) -> bool {
    let (states, _) = states.as_chunks();
    let has = |state: State| states.contains(&u32::from(state).to_ne_bytes());
    has(State::Fullscreen) && !has(State::Minimized)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states(states: &[State]) -> Vec<u8> {
        states
            .iter()
            .flat_map(|state| u32::from(*state).to_ne_bytes())
            .collect()
    }

    // Exercises how rappel reads whether a window covers the screen.
    // Simulates the states that a compositor sends for a window: arrays of
    // 32-bit numbers in the byte order of the machine.
    #[test]
    fn finds_a_window_that_shows_fullscreen() {
        use State::{Activated, Fullscreen, Maximized, Minimized};

        // A fullscreen window counts with the focus and without it.
        assert!(shows_fullscreen(&states(&[Activated, Fullscreen])));
        assert!(shows_fullscreen(&states(&[Fullscreen])));
        // One that is minimized covers nothing.
        assert!(!shows_fullscreen(&states(&[Fullscreen, Minimized])));
        // Neither do windows of other states, or of none.
        assert!(!shows_fullscreen(&states(&[Activated, Maximized])));
        assert!(!shows_fullscreen(&[]));
        // A state that rappel does not know, and one that is cut off,
        // change nothing.
        let mut odd = states(&[Fullscreen]);
        odd.extend(99_u32.to_ne_bytes());
        assert!(shows_fullscreen(&odd));
        assert!(!shows_fullscreen(&states(&[Fullscreen])[..3]));
    }

    // Exercises the layer of the band as windows and the focus change.
    // Simulates a user who shows the band over a fullscreen window, clicks
    // that window and comes back, while a second window is open.
    #[test]
    fn goes_to_the_overlay_layer_over_a_fullscreen_window() {
        // Two windows that rappel knows no states of leave the band on the
        // top layer.
        let mut cover = Cover::new();
        cover.add("video");
        cover.add("editor");
        assert_eq!(cover.layer(), Layer::Top);
        // One of them is fullscreen, which rappel learns before the band
        // gets the focus.
        cover.set_states(&"video", &states(&[State::Fullscreen]));
        cover.set_states(&"editor", &states(&[State::Maximized]));
        assert_eq!(cover.layer(), Layer::Overlay);
        cover.set_focused(true);
        assert_eq!(cover.layer(), Layer::Overlay);
        assert!(!cover.hides_band());
        // The user clicks the fullscreen window, which then covers the band.
        cover.set_focused(false);
        assert_eq!(cover.layer(), Layer::Top);
        assert!(cover.hides_band());
        // The focus comes back.
        cover.set_focused(true);
        assert_eq!(cover.layer(), Layer::Overlay);
        assert!(!cover.hides_band());
    }

    // Exercises the ways in which a fullscreen window stops covering the
    // band.
    // Simulates a video that is minimized, leaves fullscreen and closes.
    #[test]
    fn goes_back_to_the_top_layer_without_a_fullscreen_window() {
        let fullscreen = states(&[State::Fullscreen]);
        let mut cover = Cover::new();
        cover.add("video");
        // The video is minimized, and then shows again.
        cover.set_states(&"video", &fullscreen);
        cover.set_states(&"video", &states(&[State::Fullscreen, State::Minimized]));
        assert_eq!(cover.layer(), Layer::Top);
        cover.set_states(&"video", &fullscreen);
        assert_eq!(cover.layer(), Layer::Overlay);
        // It leaves fullscreen, and then goes back to it.
        cover.set_states(&"video", &states(&[State::Activated]));
        assert_eq!(cover.layer(), Layer::Top);
        cover.set_states(&"video", &fullscreen);
        // The states of a window that rappel does not know change nothing.
        cover.set_states(&"gone", &states(&[State::Activated]));
        assert_eq!(cover.layer(), Layer::Overlay);
        // It closes, and hides an unfocused band no longer.
        cover.set_focused(false);
        assert!(cover.hides_band());
        cover.remove(&"video");
        assert!(!cover.hides_band());
        assert_eq!(cover.layer(), Layer::Top);
        assert_eq!(cover.windows().count(), 0);
    }
}
