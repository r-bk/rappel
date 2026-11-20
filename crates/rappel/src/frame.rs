use rappel_linux::{Edge, PointerEvent, PointerKind};
use rappel_ui::{Area, StripView, TabBarView};
use rappel_vt::MouseButton;

use crate::strip::Button;

pub const MARGIN: u32 = 12;
const CORNER: f64 = 24.0;
const INSIDE: f64 = 5.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hit {
    pub edge: Option<Edge>,
    pub resize: bool,
    pub content: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    Above,
    Below,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub margin: u32,
    pub resizable: bool,
    pub strip: bool,
    pub bar: Bar,
}

impl Frame {
    pub fn device(&self) -> (u32, u32) {
        (
            device(self.width, self.scale),
            device(self.height, self.scale),
        )
    }

    pub fn body(&self) -> Area {
        let (width, height) = self.device();
        let margin = device(self.margin, self.scale);
        Area {
            x: margin as i32,
            y: margin as i32,
            width: width.saturating_sub(2 * margin),
            height: height.saturating_sub(2 * margin),
        }
    }

    pub fn strip(&self) -> Option<Area> {
        let body = self.body();
        self.strip.then(|| Area {
            height: StripView::height(self.scale).min(body.height),
            ..body
        })
    }

    pub fn tab_bar(&self) -> Area {
        let body = self.body();
        let strip = self.strip().map_or(0, |strip| strip.height);
        let height = TabBarView::height(self.scale).min(body.height - strip);
        let y = match self.bar {
            Bar::Above => body.y + strip as i32,
            Bar::Below => body.y + (body.height - height) as i32,
        };
        Area { y, height, ..body }
    }

    pub fn terminal(&self) -> Area {
        let body = self.body();
        let strip = self.strip().map_or(0, |strip| strip.height);
        let bar = self.tab_bar().height;
        let above = match self.bar {
            Bar::Above => bar,
            Bar::Below => 0,
        };
        Area {
            y: body.y + (strip + above) as i32,
            height: body.height - strip - bar,
            ..body
        }
    }

    pub fn in_strip(&self, x: f64, y: f64) -> bool {
        self.strip().is_some_and(|strip| self.inside(strip, x, y))
    }

    pub fn in_tab_bar(&self, x: f64, y: f64) -> bool {
        self.inside(self.tab_bar(), x, y)
    }

    pub fn device_point(&self, x: f64, y: f64) -> (i32, i32) {
        let device = |at: f64| (at * self.scale).floor() as i32;
        (device(x), device(y))
    }

    fn inside(&self, area: Area, x: f64, y: f64) -> bool {
        let (left, top) = (self.logical(area.x), self.logical(area.y));
        let right = left + self.logical(area.width as i32);
        let bottom = top + self.logical(area.height as i32);
        (left..right).contains(&x) && (top..bottom).contains(&y)
    }

    pub fn terminal_origin(&self) -> (f64, f64) {
        let terminal = self.terminal();
        (self.logical(terminal.x), self.logical(terminal.y))
    }

    pub fn strip_origin(&self) -> (f64, f64) {
        let body = self.body();
        (self.logical(body.x), self.logical(body.y))
    }

    pub fn close_button(&self) -> Button {
        let Some(strip) = self.strip() else {
            return Button::default();
        };
        let area = StripView::close_button(self.scale, strip.width);
        Button {
            x: self.logical(area.x),
            y: self.logical(area.y),
            width: self.logical(area.width as i32),
            height: self.logical(area.height as i32),
        }
    }

    pub fn hit(&self, event: &PointerEvent, held: bool) -> Hit {
        let (x, y) = (event.x, event.y);
        let leave = event.kind == PointerKind::Leave;
        let edge = self
            .edge(x, y)
            .filter(|_| !held && !leave && !self.on_close_button(x, y));
        let resize = edge.is_some() && event.kind == PointerKind::Press(MouseButton::Left);
        Hit {
            edge,
            resize,
            content: !resize && (held || leave || self.in_body(x, y)),
        }
    }

    fn in_body(&self, x: f64, y: f64) -> bool {
        let margin = f64::from(self.margin);
        let right = f64::from(self.width) - margin;
        let bottom = f64::from(self.height) - margin;
        (margin..right).contains(&x) && (margin..bottom).contains(&y)
    }

    fn on_close_button(&self, x: f64, y: f64) -> bool {
        let (left, top) = self.strip_origin();
        let button = self.close_button();
        self.strip && button.contains(x - left, y - top)
    }

    pub fn edge(&self, x: f64, y: f64) -> Option<Edge> {
        if !self.resizable {
            return None;
        }
        let margin = f64::from(self.margin);
        let outside = margin;
        let inside = if self.margin == 0 { INSIDE } else { 0.0 };
        let (left, top) = (margin, margin);
        let right = f64::from(self.width) - margin;
        let bottom = f64::from(self.height) - margin;
        let band = |at: f64, from: f64, to: f64| at >= from && at < to;
        let near_top = y < top + CORNER;
        let near_bottom = y >= bottom - CORNER;
        let near_left = x < left + CORNER;
        let near_right = x >= right - CORNER;
        if band(x, left - outside, left + inside) {
            Some(match (near_top, near_bottom) {
                (true, _) => Edge::TopLeft,
                (_, true) => Edge::BottomLeft,
                _ => Edge::Left,
            })
        } else if band(x, right - inside, right + outside) {
            Some(match (near_top, near_bottom) {
                (true, _) => Edge::TopRight,
                (_, true) => Edge::BottomRight,
                _ => Edge::Right,
            })
        } else if band(y, top - outside, top + inside) {
            Some(match (near_left, near_right) {
                (true, _) => Edge::TopLeft,
                (_, true) => Edge::TopRight,
                _ => Edge::Top,
            })
        } else if band(y, bottom - inside, bottom + outside) {
            Some(match (near_left, near_right) {
                (true, _) => Edge::BottomLeft,
                (_, true) => Edge::BottomRight,
                _ => Edge::Bottom,
            })
        } else {
            None
        }
    }

    fn logical(&self, pixels: i32) -> f64 {
        f64::from(pixels) / self.scale
    }
}

fn device(logical: u32, scale: f64) -> u32 {
    (f64::from(logical) * scale).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(margin: u32, resizable: bool) -> Frame {
        Frame {
            width: 424,
            height: 324,
            scale: 1.0,
            margin,
            resizable,
            strip: true,
            bar: Bar::Above,
        }
    }

    // Exercises the layout of window mode.
    // Simulates a window of 400 by 300 inside a margin of 12 px, at scale
    // 1 and at scale 2, and the band, which has neither margin nor strip,
    // dropping from the top of the screen and rising from the bottom.
    #[test]
    fn lays_out_the_strip_the_tab_bar_and_the_terminal_inside_the_margin() {
        let frame = window(MARGIN, true);
        // The body leaves out the margin, the strip lies at its top, the
        // tab bar under it, and the terminal below both.
        let body = Area {
            x: 12,
            y: 12,
            width: 400,
            height: 300,
        };
        assert_eq!(frame.body(), body);
        assert_eq!(frame.strip(), Some(Area { height: 37, ..body }));
        assert_eq!(
            frame.tab_bar(),
            Area {
                y: 49,
                height: 41,
                ..body
            }
        );
        assert_eq!(
            frame.terminal(),
            Area {
                y: 90,
                height: 222,
                ..body
            }
        );
        assert_eq!(frame.terminal_origin(), (12.0, 90.0));
        // The close button lies inside the strip.
        let button = frame.close_button();
        assert_eq!((button.x, button.y, button.width), (366.0, 3.0, 30.0));
        // At scale 2 the device pixels double, and the logical places stay.
        let double = Frame {
            scale: 2.0,
            ..frame
        };
        assert_eq!(double.device(), (848, 648));
        assert_eq!(double.terminal().y, 180);
        assert_eq!(double.terminal_origin(), (12.0, 90.0));
        // The band that drops from the top holds the terminal and the tab
        // bar under it, on its free edge.
        let band = Frame {
            margin: 0,
            resizable: false,
            strip: false,
            bar: Bar::Below,
            ..frame
        };
        let whole = Area {
            x: 0,
            y: 0,
            width: 424,
            height: 324,
        };
        assert_eq!((band.body(), band.strip()), (whole, None));
        assert_eq!(
            band.terminal(),
            Area {
                height: 283,
                ..whole
            }
        );
        assert_eq!(
            band.tab_bar(),
            Area {
                y: 283,
                height: 41,
                ..whole
            }
        );
        // The band that rises from the bottom has the tab bar on top.
        let risen = Frame {
            bar: Bar::Above,
            ..band
        };
        assert_eq!(
            risen.tab_bar(),
            Area {
                height: 41,
                ..whole
            }
        );
        assert_eq!(
            risen.terminal(),
            Area {
                y: 41,
                height: 283,
                ..whole
            }
        );
    }

    // Exercises where the pointer is in the frame.
    // Simulates the pointer over the strip, the tab bar and the terminal of
    // a window at scale 2.
    #[test]
    fn finds_the_strip_and_the_tab_bar_under_the_pointer() {
        let frame = Frame {
            scale: 2.0,
            ..window(MARGIN, true)
        };
        // The strip covers 37 px under the margin, the tab bar the 41 px
        // below it.
        assert!(frame.in_strip(100.0, 12.0) && !frame.in_tab_bar(100.0, 12.0));
        assert!(frame.in_strip(100.0, 48.9));
        assert!(frame.in_tab_bar(100.0, 49.0) && !frame.in_strip(100.0, 49.0));
        assert!(frame.in_tab_bar(100.0, 89.9));
        assert!(!frame.in_tab_bar(100.0, 90.0) && !frame.in_strip(100.0, 90.0));
        assert!(!frame.in_tab_bar(5.0, 60.0));
        // The views take the place of the pointer in device pixels.
        assert_eq!(frame.device_point(12.0, 49.0), (24, 98));
        assert_eq!(frame.device_point(100.25, 60.0), (200, 120));
    }

    // Exercises where a press resizes the window.
    // Simulates the pointer in the margin along each edge and near each
    // corner, in the strip and in the terminal, and the same window
    // maximized, which takes no resize.
    #[test]
    fn resizes_from_the_margin_with_corners_24_px_long() {
        let frame = window(MARGIN, true);
        // The edges, in the middle of each side.
        assert_eq!(frame.edge(5.0, 160.0), Some(Edge::Left));
        assert_eq!(frame.edge(418.0, 160.0), Some(Edge::Right));
        assert_eq!(frame.edge(200.0, 2.0), Some(Edge::Top));
        assert_eq!(frame.edge(200.0, 320.0), Some(Edge::Bottom));
        // The corners reach 24 px along each side of the window.
        assert_eq!(frame.edge(2.0, 2.0), Some(Edge::TopLeft));
        assert_eq!(frame.edge(30.0, 5.0), Some(Edge::TopLeft));
        assert_eq!(frame.edge(5.0, 35.0), Some(Edge::TopLeft));
        assert_eq!(frame.edge(5.0, 36.0), Some(Edge::Left));
        assert_eq!(frame.edge(390.0, 5.0), Some(Edge::TopRight));
        assert_eq!(frame.edge(420.0, 300.0), Some(Edge::BottomRight));
        assert_eq!(frame.edge(20.0, 318.0), Some(Edge::BottomLeft));
        // Inside the window the pointer is the strip's or the terminal's.
        assert_eq!(frame.edge(12.0, 12.0), None);
        assert_eq!(frame.edge(200.0, 100.0), None);
        assert_eq!(frame.edge(411.9, 311.9), None);
        // A maximized window takes no resize.
        assert_eq!(window(0, false).edge(2.0, 2.0), None);
    }

    // Exercises the resize of an opaque window.
    // Simulates a GPU without premultiplied alpha, where the window has no
    // margin: a band of 5 px inside its edges takes the resize.
    #[test]
    fn resizes_from_inside_the_edge_without_a_margin() {
        let frame = Frame {
            width: 400,
            height: 300,
            ..window(0, true)
        };
        assert_eq!(frame.edge(4.9, 150.0), Some(Edge::Left));
        assert_eq!(frame.edge(5.0, 150.0), None);
        assert_eq!(frame.edge(396.0, 150.0), Some(Edge::Right));
        assert_eq!(frame.edge(200.0, 1.0), Some(Edge::Top));
        assert_eq!(frame.edge(200.0, 299.0), Some(Edge::Bottom));
        assert_eq!(frame.edge(1.0, 1.0), Some(Edge::TopLeft));
        assert_eq!(frame.edge(390.0, 298.0), Some(Edge::BottomRight));
    }

    fn event(kind: PointerKind, x: f64, y: f64) -> PointerEvent {
        PointerEvent {
            kind,
            x,
            y,
            mods: rappel_vt::Mods::default(),
        }
    }

    // Exercises what a pointer event over the frame does.
    // Simulates a press, a wheel and a motion in the margin, the same while
    // the terminal holds a press, a leave, and a press inside the window.
    #[test]
    fn takes_only_a_left_press_in_the_margin_for_a_resize() {
        let frame = window(MARGIN, true);
        let left = PointerKind::Press(MouseButton::Left);
        let wheel = PointerKind::Wheel { x: 0, y: 1 };
        // A left press in the margin resizes, and reaches nothing else.
        let hit = frame.hit(&event(left, 5.0, 160.0), false);
        assert_eq!(
            (hit.edge, hit.resize, hit.content),
            (Some(Edge::Left), true, false)
        );
        // A wheel or a motion there shows the edge and goes nowhere.
        let hit = frame.hit(&event(wheel, 5.0, 160.0), false);
        assert_eq!(
            (hit.edge, hit.resize, hit.content),
            (Some(Edge::Left), false, false)
        );
        let hit = frame.hit(&event(PointerKind::Motion, 5.0, 160.0), false);
        assert_eq!((hit.resize, hit.content), (false, false));
        // While a press is held, the margin is the content's, as a drag
        // that selects goes past the window.
        let hit = frame.hit(&event(PointerKind::Motion, 5.0, 160.0), true);
        assert_eq!(
            hit,
            Hit {
                edge: None,
                resize: false,
                content: true
            }
        );
        // A leave always reaches the content, and inside the window
        // everything does.
        let hit = frame.hit(&event(PointerKind::Leave, 5.0, 160.0), false);
        assert!(hit.content && hit.edge.is_none());
        let hit = frame.hit(&event(left, 200.0, 100.0), false);
        assert_eq!(
            hit,
            Hit {
                edge: None,
                resize: false,
                content: true
            }
        );
    }

    // Exercises the resize of an opaque window over its content.
    // Simulates a press, a wheel and a middle click within 5 px of an
    // edge, and a click on the close button, whose corner lies in that
    // band.
    #[test]
    fn leaves_the_content_and_the_close_button_their_events_without_a_margin() {
        let frame = Frame {
            width: 400,
            height: 300,
            ..window(0, true)
        };
        let left = PointerKind::Press(MouseButton::Left);
        // A left press within 5 px of an edge resizes.
        let hit = frame.hit(&event(left, 2.0, 150.0), false);
        assert_eq!((hit.resize, hit.content), (true, false));
        // A wheel and a middle click there reach the terminal, with the
        // shape of the edge.
        for kind in [
            PointerKind::Wheel { x: 0, y: 1 },
            PointerKind::Press(MouseButton::Middle),
        ] {
            let hit = frame.hit(&event(kind, 2.0, 150.0), false);
            assert_eq!(
                hit,
                Hit {
                    edge: Some(Edge::Left),
                    resize: false,
                    content: true
                }
            );
        }
        // The close button keeps its clicks, also in the band at the top.
        let hit = frame.hit(&event(left, 380.0, 4.0), false);
        assert_eq!(
            hit,
            Hit {
                edge: None,
                resize: false,
                content: true
            }
        );
    }
}
