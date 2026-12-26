use std::time::{Duration, Instant};

use rappel_linux::{AboutEvent, Platform, PointerEvent, PointerKind, Selection};
use rappel_render::Painter;
use rappel_ui::{
    AboutLine, AboutView, Area, Control, Fonts, FrameStyle, Rgba, StripView, Theme, WINDOW_MARGIN,
    WindowState,
};
use rappel_vt::{Key, KeyAction, MouseButton};

use crate::{
    strip::{Action, Button, Strip},
    version,
};

const TITLE: &str = "About rappel";
pub const TOAST_TIME: Duration = Duration::from_secs(5);

pub struct About {
    lines: Vec<String>,
    view: AboutView,
    painter: Painter,
    background: Rgba,
    focused: bool,
    high_contrast: bool,
    strip: Strip,
    double_click: Duration,
    drag_threshold: u32,
    size: (u32, u32),
    scale: f64,
    decorated: bool,
    configured: bool,
    buttons: Buttons,
    close: (bool, bool),
}

#[derive(Debug, Default)]
struct Buttons {
    hover: Option<usize>,
    pressed: Option<usize>,
    toast: Option<Instant>,
}

impl Buttons {
    fn pointer(&mut self, kind: PointerKind, hit: Option<usize>) -> Option<usize> {
        let mut clicked = None;
        match kind {
            PointerKind::Press(MouseButton::Left) => self.pressed = hit,
            PointerKind::Release(MouseButton::Left) => {
                clicked = self.pressed.take().filter(|&line| hit == Some(line));
            }
            PointerKind::Leave => self.pressed = None,
            _ => {}
        }
        self.hover = hit;
        clicked
    }

    fn pressed(&self) -> Option<usize> {
        self.pressed.filter(|&line| self.hover == Some(line))
    }

    fn copied(&mut self, now: Instant) {
        self.toast = Some(now + TOAST_TIME);
    }

    fn expire(&mut self, now: Instant) -> bool {
        if self.toast.is_none_or(|until| now < until) {
            return false;
        }
        self.toast = None;
        true
    }
}

impl About {
    pub fn new(
        lines: Vec<AboutLine>,
        theme: &Theme,
        high_contrast: bool,
        double_click: Duration,
    ) -> Self {
        About {
            lines: lines.iter().map(version::text).collect(),
            view: AboutView::new(TITLE, lines, theme),
            painter: Painter::default(),
            background: theme.about.background,
            focused: false,
            high_contrast,
            strip: Strip::new(double_click),
            double_click,
            drag_threshold: 8,
            size: (1, 1),
            scale: 1.0,
            decorated: false,
            configured: false,
            buttons: Buttons::default(),
            close: (false, false),
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.buttons.toast
    }

    pub fn tick(
        &mut self,
        platform: &mut Platform,
        fonts: &mut Fonts,
        now: Instant,
    ) -> Result<(), rappel_text::Error> {
        if !self.buttons.expire(now) {
            return Ok(());
        }
        if self.configured && platform.is_about_open() {
            self.draw(platform, fonts)?;
        }
        Ok(())
    }

    pub fn set_theme(
        &mut self,
        platform: &mut Platform,
        fonts: &mut Fonts,
        theme: &Theme,
        high_contrast: bool,
    ) -> Result<(), rappel_text::Error> {
        self.view.set_theme(theme);
        self.background = theme.about.background;
        self.high_contrast = high_contrast;
        if self.configured && platform.is_about_open() {
            self.draw(platform, fonts)?;
        }
        Ok(())
    }

    pub fn set_double_click(&mut self, double_click: Duration) {
        self.double_click = double_click;
        self.strip.set_double_click(double_click);
    }

    pub fn set_drag_threshold(&mut self, threshold: u32) {
        self.drag_threshold = threshold;
        self.strip.set_drag_threshold(threshold);
    }

    pub fn set_fonts(
        &mut self,
        platform: &mut Platform,
        fonts: &mut Fonts,
    ) -> Result<(), rappel_text::Error> {
        if !platform.is_about_open() {
            return Ok(());
        }
        let size = self.view.size(fonts, 1.0)?;
        if size != self.size {
            self.size = size;
            platform.resize_about(size.0, size.1);
        }
        if self.configured {
            self.draw(platform, fonts)?;
        }
        Ok(())
    }

    pub fn open(
        &mut self,
        platform: &mut Platform,
        fonts: &mut Fonts,
        token: Option<String>,
    ) -> Result<(), rappel_text::Error> {
        if !platform.is_about_open() {
            self.decorated = false;
            self.view.set_decorated(false);
            self.size = self.view.size(fonts, 1.0)?;
            self.strip = Strip::new(self.double_click);
            self.strip.set_drag_threshold(self.drag_threshold);
            self.configured = false;
            self.buttons = Buttons::default();
            self.close = (false, false);
            self.focused = false;
            self.view.set_focus(false);
            tracing::info!(lines = ?self.lines, "rappel opens its About window");
            platform.open_about(TITLE, self.size.0, self.size.1, WINDOW_MARGIN);
        }
        if let Some(token) = token {
            platform.activate_about(token);
        }
        Ok(())
    }

    pub fn handle(
        &mut self,
        platform: &mut Platform,
        fonts: &mut Fonts,
        event: AboutEvent,
    ) -> Result<(), rappel_text::Error> {
        match event {
            AboutEvent::Configure { scale, decorated } => {
                self.scale = scale;
                self.configured = true;
                if decorated != self.decorated {
                    self.decorated = decorated;
                    self.view.set_decorated(decorated);
                    self.size = self.view.size(fonts, 1.0)?;
                    platform.resize_about(self.size.0, self.size.1);
                }
                self.draw(platform, fonts)?;
            }
            AboutEvent::Focus(focused) => {
                self.focused = focused;
                self.view.set_focus(focused);
                self.draw(platform, fonts)?;
            }
            AboutEvent::Pointer(event) => {
                let strip = f64::from(WINDOW_MARGIN + StripView::height(1.0));
                let leave = event.kind == PointerKind::Leave;
                let own = !self.decorated;
                let over = own && !leave && self.close_button().contains(event.x, event.y);
                let on_strip = own
                    && (self.strip.holds() || self.buttons.pressed.is_none() && event.y < strip);
                if on_strip || leave {
                    let button = over.then_some(Control::Close);
                    match self.strip.handle(&event, Instant::now(), button) {
                        Some(Action::Move) => platform.start_about_move(),
                        Some(Action::RightClick { x, y }) => platform.show_about_menu(x, y),
                        Some(Action::Click(_)) => self.close(platform),
                        Some(Action::DoubleClick { .. } | Action::MiddleClick { .. }) | None => {}
                    }
                }
                let close = (over, over && self.strip.pressed() == Some(Control::Close));
                let lit = close != self.close;
                self.close = close;
                let event = if on_strip {
                    PointerEvent {
                        kind: PointerKind::Leave,
                        ..event
                    }
                } else {
                    event
                };
                if self.click(platform, &event) || lit {
                    self.draw(platform, fonts)?;
                }
            }
            AboutEvent::Key(key) if key.key == Key::Escape && key.action == KeyAction::Press => {
                self.close(platform);
            }
            AboutEvent::Key(_) => {}
            AboutEvent::Close => self.close(platform),
        }
        Ok(())
    }

    fn click(&mut self, platform: &mut Platform, event: &PointerEvent) -> bool {
        let leave = event.kind == PointerKind::Leave;
        let device = |at: f64| (at * self.scale).floor() as i32;
        let hit = match leave {
            true => None,
            false => self.view.hit((device(event.x), device(event.y))),
        };
        let moved = hit != self.buttons.hover;
        let clicked = self.buttons.pointer(event.kind, hit);
        let mut copied = false;
        if let Some(value) = clicked.and_then(|line| self.view.value(line)) {
            tracing::info!("the About window copies a value to the clipboard");
            platform.copy(Selection::Clipboard, value.to_owned());
            self.buttons.copied(Instant::now());
            copied = true;
        }
        moved || copied || matches!(event.kind, PointerKind::Press(_) | PointerKind::Release(_))
    }

    fn close(&mut self, platform: &mut Platform) {
        tracing::info!("rappel closes its About window");
        self.buttons.toast = None;
        self.painter = Painter::default();
        platform.close_about();
    }

    fn close_button(&self) -> Button {
        let area = StripView::close_button(1.0, self.size.0);
        let margin = f64::from(WINDOW_MARGIN);
        Button {
            x: margin + f64::from(area.x),
            y: margin + f64::from(area.y),
            width: f64::from(area.width),
            height: f64::from(area.height),
        }
    }

    fn draw(
        &mut self,
        platform: &mut Platform,
        fonts: &mut Fonts,
    ) -> Result<(), rappel_text::Error> {
        let device = |logical: u32| (f64::from(logical) * self.scale).round().max(1.0) as u32;
        let around = match self.decorated {
            true => 0,
            false => WINDOW_MARGIN,
        };
        let margin = (f64::from(around) * self.scale).round() as u32;
        let width = device(self.size.0 + 2 * around);
        let height = device(self.size.1 + 2 * around);
        self.view.set_hover(self.buttons.hover);
        self.view.set_pressed(self.buttons.pressed());
        self.view.set_toast(self.buttons.toast.is_some());
        self.view.set_close_hover(self.close.0);
        self.view.set_close_pressed(self.close.1);
        let area = Area {
            x: margin as i32,
            y: margin as i32,
            width: width.saturating_sub(2 * margin),
            height: height.saturating_sub(2 * margin),
        };
        let rows = self.view.rows(fonts, self.scale, area)?;
        let style = match self.decorated {
            true => None,
            false => FrameStyle::libadwaita(
                WindowState::Free,
                self.focused,
                self.high_contrast,
                Rgba::default(),
                self.scale,
            ),
        };
        let frame = style.as_ref().map(|style| style.frame(area));
        let (painter, background) = (&mut self.painter, self.background);
        platform.present_about(width, height, |canvas| {
            painter.paint(canvas, (width, height), background, frame.as_ref(), &rows);
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: MouseButton = MouseButton::Left;

    // Exercises the clicks on the values of the About window.
    // Simulates a press and a release on one value, presses moved off it,
    // onto another value or out of the window, a press off every value and
    // one with the right button.
    #[test]
    fn clicks_on_a_press_and_a_release_over_one_value() {
        let mut buttons = Buttons::default();
        // A press and a release over the same value click it, and the
        // value shows pressed in between.
        assert_eq!(buttons.pointer(PointerKind::Press(LEFT), Some(1)), None);
        assert_eq!(buttons.pressed(), Some(1));
        assert_eq!(
            buttons.pointer(PointerKind::Release(LEFT), Some(1)),
            Some(1)
        );
        assert_eq!(buttons.pressed(), None);
        // A press moved onto another value shows neither pressed, and its
        // release there clicks nothing.
        buttons.pointer(PointerKind::Press(LEFT), Some(1));
        buttons.pointer(PointerKind::Motion, Some(2));
        assert_eq!((buttons.hover, buttons.pressed()), (Some(2), None));
        assert_eq!(buttons.pointer(PointerKind::Release(LEFT), Some(2)), None);
        // A press released off every value clicks nothing.
        buttons.pointer(PointerKind::Press(LEFT), Some(1));
        assert_eq!(buttons.pointer(PointerKind::Release(LEFT), None), None);
        // A press moved off the value and back over it still clicks it.
        buttons.pointer(PointerKind::Press(LEFT), Some(1));
        buttons.pointer(PointerKind::Motion, None);
        buttons.pointer(PointerKind::Motion, Some(1));
        assert_eq!(
            buttons.pointer(PointerKind::Release(LEFT), Some(1)),
            Some(1)
        );
        // A press that leaves the window is dropped, so its release back
        // over the value clicks nothing.
        buttons.pointer(PointerKind::Press(LEFT), Some(1));
        buttons.pointer(PointerKind::Leave, None);
        assert_eq!(buttons.pointer(PointerKind::Release(LEFT), Some(1)), None);
        // A press off every value, or with the right button, clicks
        // nothing.
        buttons.pointer(PointerKind::Press(LEFT), None);
        assert_eq!(buttons.pointer(PointerKind::Release(LEFT), Some(1)), None);
        let right = MouseButton::Right;
        buttons.pointer(PointerKind::Press(right), Some(1));
        assert_eq!(buttons.pointer(PointerKind::Release(right), Some(1)), None);
    }

    // Exercises the time of the toast.
    // Simulates a copy, a second copy 3 s later, and the ticks of the main
    // loop.
    #[test]
    fn shows_the_toast_for_5_s_after_the_last_copy() {
        let start = Instant::now();
        let secs = |secs: u64| start + Duration::from_secs(secs);
        let mut buttons = Buttons::default();
        // Without a copy there is no toast to end.
        assert!(!buttons.expire(start));
        // A copy shows the toast for 5 s.
        buttons.copied(start);
        assert_eq!(buttons.toast, Some(secs(5)));
        // A second copy 3 s later starts the 5 s again, so the toast still
        // shows when the first 5 s are over.
        buttons.copied(secs(3));
        assert!(!buttons.expire(secs(5)));
        // It ends 5 s after the second copy, and only once.
        assert!(buttons.expire(secs(8)));
        assert_eq!(buttons.toast, None);
        assert!(!buttons.expire(secs(9)));
    }

    // Exercises where the About window looks for its close button.
    // Simulates a window 400 px wide inside the margin of its surface,
    // where the pointer events come in the coordinates of the surface.
    #[test]
    fn finds_the_close_button_inside_the_margin() {
        let theme = Theme::gnome(rappel_vt::ColorScheme::Dark, None, false);
        let mut about = About::new(Vec::new(), &theme, false, Duration::from_millis(400));
        about.size = (400, 200);
        // The button lies where the strip draws it, moved by the margin
        // from the corner of the surface.
        let drawn = StripView::close_button(1.0, 400);
        let middle = |start: i32, size: u32| f64::from(25 + start) + f64::from(size) / 2.0;
        let (x, y) = (middle(drawn.x, drawn.width), middle(drawn.y, drawn.height));
        let button = about.close_button();
        assert!(button.contains(x, y));
        assert!(!button.contains(x - 25.0, y - 25.0));
    }
}
