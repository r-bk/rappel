use std::time::{Duration, Instant};

use rappel_linux::{AboutEvent, Platform, PointerKind};
use rappel_ui::{AboutLine, AboutView, Control, Fonts, Rgba, StripView, Theme};
use rappel_vt::{Key, KeyAction};

use crate::{
    strip::{Action, Button, Strip},
    version,
};

const TITLE: &str = "About rappel";

pub struct About {
    lines: Vec<String>,
    view: AboutView,
    background: Rgba,
    strip: Strip,
    double_click: Duration,
    drag_threshold: u32,
    size: (u32, u32),
    scale: f64,
    configured: bool,
}

impl About {
    pub fn new(lines: Vec<AboutLine>, theme: &Theme, double_click: Duration) -> Self {
        About {
            lines: lines.iter().map(version::text).collect(),
            view: AboutView::new(TITLE, lines, theme),
            background: theme.palette.background,
            strip: Strip::new(double_click),
            double_click,
            drag_threshold: 8,
            size: (1, 1),
            scale: 1.0,
            configured: false,
        }
    }

    pub fn set_theme(
        &mut self,
        platform: &mut Platform,
        fonts: &mut Fonts,
        theme: &Theme,
    ) -> Result<(), rappel_text::Error> {
        self.view.set_theme(theme);
        self.background = theme.palette.background;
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
            self.size = self.view.size(fonts, 1.0)?;
            self.strip = Strip::new(self.double_click);
            self.strip.set_drag_threshold(self.drag_threshold);
            self.configured = false;
            self.view.set_focus(false);
            tracing::info!(lines = ?self.lines, "rappel opens its About window");
            platform.open_about(TITLE, self.size.0, self.size.1);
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
            AboutEvent::Configure { scale } => {
                self.scale = scale;
                self.configured = true;
                self.draw(platform, fonts)?;
            }
            AboutEvent::Focus(focused) => {
                self.view.set_focus(focused);
                self.draw(platform, fonts)?;
            }
            AboutEvent::Pointer(event) => {
                let strip = f64::from(StripView::height(1.0));
                let leave = event.kind == PointerKind::Leave;
                if !(leave || self.strip.holds() || event.y < strip) {
                    return Ok(());
                }
                let close = self.close_button().contains(event.x, event.y);
                let button = close.then_some(Control::Close);
                match self.strip.handle(&event, Instant::now(), button) {
                    Some(Action::Move) => platform.start_about_move(),
                    Some(Action::RightClick { x, y }) => platform.show_about_menu(x, y),
                    Some(Action::Click(_)) => self.close(platform),
                    Some(Action::DoubleClick { .. } | Action::MiddleClick { .. }) | None => {}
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

    fn close(&mut self, platform: &mut Platform) {
        tracing::info!("rappel closes its About window");
        platform.close_about();
    }

    fn close_button(&self) -> Button {
        let area = StripView::close_button(1.0, self.size.0);
        Button {
            x: f64::from(area.x),
            y: f64::from(area.y),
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
        let (width, height) = (device(self.size.0), device(self.size.1));
        let rows = self.view.rows(fonts, self.scale, (width, height))?;
        let background = self.background;
        platform.present_about(width, height, |canvas| {
            rappel_render::paint(canvas, width, height, background, &rows);
        });
        Ok(())
    }
}
