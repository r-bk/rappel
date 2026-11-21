use crate::{Area, Rgba, Shadow, WindowFrame};

pub const WINDOW_MARGIN: u32 = 25;
pub const WINDOW_RADIUS: u32 = 15;
const OUTLINE: f64 = 1.0;
const BLACK: Rgba = Rgba::opaque(0, 0, 0);
const WHITE: Rgba = Rgba::opaque(255, 255, 255);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowState {
    Free,
    Tiled,
    Filled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameStyle {
    radius: u32,
    shadows: Vec<Shadow>,
    outline: Option<(u32, Rgba)>,
}

impl FrameStyle {
    pub fn libadwaita(
        state: WindowState,
        focused: bool,
        high_contrast: bool,
        border: Rgba,
        scale: f64,
    ) -> Option<FrameStyle> {
        let line = (OUTLINE * scale).round().max(1.0) as u32;
        let blurred = |blur: f64, spread: f64, alpha: f64| Shadow {
            down: 0.0,
            blur: (blur * scale) as f32,
            spread: (spread * scale) as f32,
            color: Rgba {
                a: (alpha * 255.0).round() as u8,
                ..BLACK
            },
        };
        let edge = |color: Rgba| Shadow {
            down: 0.0,
            blur: 0.0,
            spread: line as f32,
            color,
        };
        let dark = Rgba {
            a: if high_contrast { 204 } else { 13 },
            ..BLACK
        };
        match state {
            WindowState::Filled => None,
            WindowState::Tiled => Some(FrameStyle {
                radius: 0,
                shadows: vec![edge(border)],
                outline: None,
            }),
            WindowState::Free => {
                let shadows = if focused {
                    vec![blurred(14.0, 5.0, 0.15), blurred(5.0, 2.0, 0.1), edge(dark)]
                } else {
                    vec![blurred(10.0, 5.0, 0.08), edge(dark)]
                };
                let outline = Rgba {
                    a: if high_contrast { 77 } else { 18 },
                    ..WHITE
                };
                Some(FrameStyle {
                    radius: (f64::from(WINDOW_RADIUS) * scale).round() as u32,
                    shadows,
                    outline: Some((line, outline)),
                })
            }
        }
    }

    pub fn line(border: Rgba, scale: f64) -> FrameStyle {
        FrameStyle {
            radius: 0,
            shadows: Vec::new(),
            outline: Some(((OUTLINE * scale).round().max(1.0) as u32, border)),
        }
    }

    pub fn frame(&self, area: Area) -> WindowFrame<'_> {
        WindowFrame {
            area,
            radius: self.radius,
            shadows: &self.shadows,
            outline: self.outline,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extents(blur: f64, spread: f64) -> u32 {
        let scale = 3.0 * (2.0 * std::f64::consts::PI).sqrt() / 4.0;
        let clip = (blur / 2.0 * scale * 1.5 + 0.5).floor();
        (clip + spread).ceil() as u32
    }

    fn summary(style: &FrameStyle) -> Vec<(f32, f32, u8)> {
        style
            .shadows
            .iter()
            .map(|shadow| (shadow.blur, shadow.spread, shadow.color.a))
            .collect()
    }

    const BORDER: Rgba = Rgba {
        r: 255,
        g: 255,
        b: 255,
        a: 38,
    };

    // Exercises the margin of window mode.
    // Simulates GTK's extents of libadwaita's shadows, the largest of
    // those of each shadow, with and without the focus and for a tiled
    // window.
    #[test]
    fn holds_the_shadows_of_libadwaita_in_its_margin() {
        // The widest shadow, blurred by 14 px and spread by 5, reaches
        // 25 px, which also holds the transparent shadow that keeps the
        // extents of the backdrop, and the 20 px of a tiled window.
        assert_eq!(extents(14.0, 5.0), WINDOW_MARGIN);
        assert!(extents(5.0, 2.0) < WINDOW_MARGIN);
        assert!(extents(10.0, 5.0) < WINDOW_MARGIN);
        assert!(extents(0.0, 20.0) < WINDOW_MARGIN);
    }

    // Exercises the frame of each state of a window.
    // Simulates a free window with the focus, without it and with high
    // contrast, a tiled and a maximized one, at scale 1 and 2, and a window
    // without a margin.
    #[test]
    fn takes_the_frame_of_a_libadwaita_window() {
        let style =
            |state, focused, high| FrameStyle::libadwaita(state, focused, high, BORDER, 1.0);
        // A free window has corners of 15 px, two blurred black shadows
        // and a line of black at 5% outside its edge, and a line of white
        // at 7% inside it.
        let free = style(WindowState::Free, true, false).unwrap();
        assert_eq!(free.radius, 15);
        assert_eq!(
            summary(&free),
            [(14.0, 5.0, 38), (5.0, 2.0, 26), (0.0, 1.0, 13)]
        );
        assert_eq!(free.outline, Some((1, Rgba { a: 18, ..WHITE })));
        // Without the focus one lighter shadow is left.
        let backdrop = style(WindowState::Free, false, false).unwrap();
        assert_eq!(summary(&backdrop), [(10.0, 5.0, 20), (0.0, 1.0, 13)]);
        // High contrast darkens the outer line to 80% and lightens the
        // inner one to 30%.
        let high = style(WindowState::Free, true, true).unwrap();
        assert_eq!(high.shadows[2].color.a, 204);
        assert_eq!(high.outline, Some((1, Rgba { a: 77, ..WHITE })));
        // A tiled window keeps a line of 1 px in the border color outside
        // its square corners, and a maximized or fullscreen one no frame.
        let tiled = style(WindowState::Tiled, true, false).unwrap();
        assert_eq!((tiled.radius, tiled.outline), (0, None));
        assert_eq!(tiled.shadows[0].color, BORDER);
        assert_eq!(summary(&tiled), [(0.0, 1.0, 38)]);
        assert_eq!(style(WindowState::Filled, true, false), None);
        // At scale 2 every size doubles.
        let double = FrameStyle::libadwaita(WindowState::Free, true, false, BORDER, 2.0).unwrap();
        assert_eq!(double.radius, 30);
        assert_eq!(
            summary(&double),
            [(28.0, 10.0, 38), (10.0, 4.0, 26), (0.0, 2.0, 13)]
        );
        assert_eq!(double.outline, Some((2, Rgba { a: 18, ..WHITE })));
        // A window without a margin keeps only a line in the border color
        // inside its edge.
        let line = FrameStyle::line(BORDER, 1.0);
        let frame = line.frame(Area::default());
        assert_eq!(
            (frame.radius, frame.shadows, frame.outline),
            (0, &[][..], Some((1, BORDER)))
        );
    }
}
