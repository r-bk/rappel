use rappel_linux::{Anchor, Edge, PointerEvent, PointerKind};
use rappel_ui::{Area, MonitorSide, MonitorView, TabBarView};
use rappel_vt::MouseButton;

pub const REACH: u32 = 12;
const CORNER: f64 = 24.0;
const INSIDE: f64 = 5.0;
const LINE: f64 = 1.0;
const GRIP: f64 = 3.0;
const PADDING: u32 = 1;
const PADDING_BOTTOM: u32 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hit {
    pub edge: Option<Edge>,
    pub resize: bool,
    pub content: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lined {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
}

impl Lined {
    pub fn of(window: bool, edge: Anchor, gap: u32) -> Lined {
        if window {
            return Lined::default();
        }
        let flush = gap == 0;
        Lined {
            top: !(flush && edge == Anchor::Top),
            bottom: !(flush && edge == Anchor::Bottom),
            left: true,
            right: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    Above,
    Below,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panel {
    pub side: MonitorSide,
    pub compact: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub margin: u32,
    pub resizable: bool,
    pub tiled: bool,
    pub controls: (u32, u32),
    pub bar: Bar,
    pub lined: Lined,
    pub panel: Option<Panel>,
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

    pub fn line(&self) -> u32 {
        (LINE * self.scale).round().max(1.0) as u32
    }

    pub fn grip(&self) -> u32 {
        (GRIP * self.scale).round() as u32
    }

    pub fn inner(&self) -> Area {
        let body = self.body();
        let line = self.line();
        let lined = self.lined;
        let left = if lined.left { line } else { 0 };
        let right = if lined.right { line } else { 0 };
        let top = if lined.top { line } else { 0 };
        let bottom = if lined.bottom { line } else { 0 };
        Area {
            x: body.x + left as i32,
            y: body.y + top as i32,
            width: body.width.saturating_sub(left + right),
            height: body.height.saturating_sub(top + bottom),
        }
    }

    pub fn lines(&self) -> [Option<Area>; 4] {
        let body = self.body();
        let inner = self.inner();
        let line = self.line();
        let lined = self.lined;
        let side = |x: i32| Area {
            x,
            y: inner.y,
            width: line.min(body.width),
            height: inner.height,
        };
        let across = |y: i32| Area {
            y,
            height: line.min(body.height),
            ..body
        };
        let bottom = body.y + body.height as i32 - line.min(body.height) as i32;
        let right = body.x + body.width as i32 - line.min(body.width) as i32;
        [
            lined.top.then(|| across(body.y)),
            lined.bottom.then(|| across(bottom)),
            lined.left.then(|| side(body.x)),
            lined.right.then(|| side(right)),
        ]
    }

    pub fn bar(&self) -> Area {
        let body = self.inner();
        let height = TabBarView::height(self.scale).min(body.height);
        let y = match self.bar {
            Bar::Above => body.y,
            Bar::Below => body.y + (body.height - height) as i32,
        };
        Area { y, height, ..body }
    }

    pub fn tab_bar(&self) -> Area {
        let bar = self.bar();
        let (start, end) = self.controls;
        let start = start.min(bar.width);
        Area {
            x: bar.x + start as i32,
            width: bar.width - start - end.min(bar.width - start),
            ..bar
        }
    }

    pub fn below_bar(&self) -> Area {
        let body = self.inner();
        let bar = self.bar().height;
        let above = match self.bar {
            Bar::Above => bar,
            Bar::Below => 0,
        };
        Area {
            y: body.y + above as i32,
            height: body.height - bar,
            ..body
        }
    }

    pub fn panel(&self) -> Option<Area> {
        let panel = self.panel?;
        let room = self.below_bar();
        let height = MonitorView::height(self.scale, panel.compact).min(room.height);
        let width = MonitorView::width(self.scale).min(room.width);
        Some(match panel.side {
            MonitorSide::Top => Area { height, ..room },
            MonitorSide::Bottom => Area {
                y: room.y + (room.height - height) as i32,
                height,
                ..room
            },
            MonitorSide::Left => Area { width, ..room },
            MonitorSide::Right => Area {
                x: room.x + (room.width - width) as i32,
                width,
                ..room
            },
        })
    }

    pub fn terminal(&self) -> Area {
        let room = self.below_bar();
        let (Some(panel), Some(area)) = (self.panel, self.panel()) else {
            return room;
        };
        match panel.side {
            MonitorSide::Top => Area {
                y: room.y + area.height as i32,
                height: room.height - area.height,
                ..room
            },
            MonitorSide::Bottom => Area {
                height: room.height - area.height,
                ..room
            },
            MonitorSide::Left => Area {
                x: room.x + area.width as i32,
                width: room.width - area.width,
                ..room
            },
            MonitorSide::Right => Area {
                width: room.width - area.width,
                ..room
            },
        }
    }

    pub fn grid(&self) -> Area {
        let terminal = self.terminal();
        let padding = device(PADDING, self.scale);
        let bottom = device(PADDING_BOTTOM, self.scale);
        Area {
            x: terminal.x + padding as i32,
            y: terminal.y + padding as i32,
            width: terminal.width.saturating_sub(2 * padding),
            height: terminal.height.saturating_sub(padding + bottom),
        }
    }

    pub fn in_bar(&self, x: f64, y: f64) -> bool {
        self.inside(self.bar(), x, y)
    }

    pub fn in_panel(&self, x: f64, y: f64) -> bool {
        self.panel().is_some_and(|area| self.inside(area, x, y))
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

    pub fn origin(&self, area: Area) -> (f64, f64) {
        (self.logical(area.x), self.logical(area.y))
    }

    pub fn hit(&self, event: &PointerEvent, held: bool, button: bool) -> Hit {
        let (x, y) = (event.x, event.y);
        let leave = event.kind == PointerKind::Leave;
        let edge = self.edge(x, y).filter(|_| !held && !leave && !button);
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

    pub fn edge(&self, x: f64, y: f64) -> Option<Edge> {
        if !self.resizable {
            return None;
        }
        let margin = f64::from(self.margin);
        let outside = f64::from(REACH.min(self.margin));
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

pub fn padded((width, height): (u32, u32)) -> (u32, u32) {
    (width + 2 * PADDING, height + PADDING + PADDING_BOTTOM)
}

fn device(logical: u32, scale: f64) -> u32 {
    (f64::from(logical) * scale).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARGIN: u32 = 25;

    fn window(margin: u32, resizable: bool) -> Frame {
        Frame {
            width: 400 + 2 * margin,
            height: 300 + 2 * margin,
            scale: 1.0,
            margin,
            resizable,
            tiled: false,
            controls: (0, 121),
            bar: Bar::Above,
            lined: Lined::default(),
            panel: None,
        }
    }

    // Exercises the room that the system monitor panel takes.
    // Simulates the panel in a band hanging from the top, compact too, in
    // a band rising from the bottom, at the bottom and on the left of a
    // band hanging from the top, and on the left and the right of a
    // window.
    #[test]
    fn makes_room_for_the_system_monitor_panel() {
        let panel = |side, compact| Some(Panel { side, compact });
        let area = |x, y, width, height| Area {
            x,
            y,
            width,
            height,
        };
        let band = Frame {
            bar: Bar::Below,
            lined: Lined::of(false, Anchor::Top, 0),
            panel: panel(MonitorSide::Top, false),
            ..window(0, false)
        };
        // In a band from the top the panel lies on the anchored edge, above
        // the terminal, and the tab bar stays at the bottom.
        assert_eq!(band.panel(), Some(area(1, 0, 398, 64)));
        assert_eq!(band.terminal(), area(1, 64, 398, 194));
        assert_eq!(band.bar().y, 258);
        assert!(band.in_panel(10.0, 10.0) && !band.in_panel(10.0, 100.0));
        // The popups of the tab bar keep the room of the panel too.
        assert_eq!(band.below_bar(), area(1, 0, 398, 258));
        // A compact panel is 32 px tall.
        let compact = Frame {
            panel: panel(MonitorSide::Top, true),
            ..band
        };
        assert_eq!(compact.terminal(), area(1, 32, 398, 226));
        // In a band from the bottom it lies at the bottom, under the
        // terminal, with the tab bar above both.
        let rising = Frame {
            bar: Bar::Above,
            lined: Lined::of(false, Anchor::Bottom, 0),
            panel: panel(MonitorSide::Bottom, false),
            ..band
        };
        assert_eq!(rising.panel(), Some(area(1, 236, 398, 64)));
        assert_eq!(rising.terminal(), area(1, 42, 398, 194));
        // A band from the top with the panel at the bottom puts it between
        // the terminal and the tab bar.
        let far = Frame {
            panel: panel(MonitorSide::Bottom, false),
            ..band
        };
        assert_eq!(far.panel(), Some(area(1, 194, 398, 64)));
        assert_eq!(far.terminal(), area(1, 0, 398, 194));
        assert_eq!(far.bar().y, 258);
        // On the left of a band it is a column as tall as the terminal.
        let beside = Frame {
            panel: panel(MonitorSide::Left, false),
            ..band
        };
        assert_eq!(beside.panel(), Some(area(1, 0, 240, 258)));
        assert_eq!(beside.terminal(), area(241, 0, 158, 258));
        // In a window it is a column on either side, under the tab bar.
        let left = Frame {
            panel: panel(MonitorSide::Left, false),
            ..window(0, false)
        };
        assert_eq!(left.panel(), Some(area(0, 41, 240, 259)));
        assert_eq!(left.terminal(), area(240, 41, 160, 259));
        let right = Frame {
            panel: panel(MonitorSide::Right, false),
            ..left
        };
        assert_eq!(right.panel(), Some(area(160, 41, 240, 259)));
        assert_eq!(right.terminal(), area(0, 41, 160, 259));
        // Without the panel the terminal takes the room back.
        assert_eq!(
            Frame {
                panel: None,
                ..band
            }
            .terminal(),
            area(1, 0, 398, 258)
        );
    }

    // Exercises the padding around the grid of the terminal.
    // Simulates window mode at scales 1, 2 and 1.25, and the band that
    // drops from the top of the screen with its tab bar under the
    // terminal.
    #[test]
    fn pads_the_grid_inside_the_terminal() {
        let frame = window(MARGIN, true);
        // The grid starts 1 px inside the terminal and ends 2 px above
        // its bottom.
        let terminal = Area {
            x: 25,
            y: 66,
            width: 400,
            height: 259,
        };
        assert_eq!(frame.terminal(), terminal);
        assert_eq!(
            frame.grid(),
            Area {
                x: 26,
                y: 67,
                width: 398,
                height: 256,
            }
        );
        // At scale 2 the padding takes twice as many device pixels.
        let double = Frame {
            scale: 2.0,
            ..frame
        };
        assert_eq!(
            double.grid(),
            Area {
                x: 52,
                y: 134,
                width: 796,
                height: 512,
            }
        );
        // At scale 1.25 the padding rounds to 1 px, and to 3 px at the
        // bottom.
        let fractional = Frame {
            scale: 1.25,
            ..frame
        };
        let (outer, inner) = (fractional.terminal(), fractional.grid());
        assert_eq!((inner.x - outer.x, inner.y - outer.y), (1, 1));
        assert_eq!(outer.width - inner.width, 2);
        assert_eq!(outer.height - inner.height, 4);
        // A window made for a grid grows by the padding.
        assert_eq!(padded((640, 432)), (642, 435));
        // The band keeps the bottom padding above its tab bar.
        let band = Frame {
            margin: 0,
            resizable: false,
            controls: (0, 0),
            bar: Bar::Below,
            ..frame
        };
        assert_eq!(
            band.grid(),
            Area {
                x: 1,
                y: 1,
                width: 448,
                height: 306,
            }
        );
    }

    // Exercises the layout of window mode.
    // Simulates a window of 400 by 300 inside a margin of 25 px, with
    // Ubuntu's three window buttons at the end of its header bar, at scale
    // 1 and at scale 2, and the band, which has neither margin nor window
    // buttons, dropping from the top of the screen and rising from the
    // bottom.
    #[test]
    fn lays_out_the_header_bar_and_the_terminal_inside_the_margin() {
        let frame = window(MARGIN, true);
        // The body leaves out the margin, the bar lies at its top, the tab
        // bar in it before the window buttons, and the terminal below.
        let body = Area {
            x: 25,
            y: 25,
            width: 400,
            height: 300,
        };
        assert_eq!(frame.body(), body);
        assert_eq!(frame.bar(), Area { height: 41, ..body });
        assert_eq!(
            frame.tab_bar(),
            Area {
                width: 279,
                height: 41,
                ..body
            }
        );
        assert_eq!(
            frame.terminal(),
            Area {
                y: 66,
                height: 259,
                ..body
            }
        );
        assert_eq!(frame.origin(frame.grid()), (26.0, 67.0));
        // Buttons at the start push the tab bar right.
        let start = Frame {
            controls: (47, 0),
            ..frame
        };
        assert_eq!((start.tab_bar().x, start.tab_bar().width), (72, 353));
        // At scale 2 the device pixels double, and the logical places stay.
        let double = Frame {
            scale: 2.0,
            ..frame
        };
        assert_eq!(double.device(), (900, 700));
        assert_eq!(double.terminal().y, 132);
        assert_eq!(double.origin(double.grid()), (26.0, 67.0));
        // The band that drops from the top holds the terminal and the tab
        // bar under it, on its free edge.
        let band = Frame {
            margin: 0,
            resizable: false,
            controls: (0, 0),
            bar: Bar::Below,
            ..frame
        };
        let whole = Area {
            x: 0,
            y: 0,
            width: 450,
            height: 350,
        };
        assert_eq!(band.body(), whole);
        assert_eq!(
            band.terminal(),
            Area {
                height: 309,
                ..whole
            }
        );
        assert_eq!(
            band.tab_bar(),
            Area {
                y: 309,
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
                height: 309,
                ..whole
            }
        );
    }

    // Exercises the line along the edges of the band.
    // Simulates the band dropping from the top of the screen, with a line on
    // every edge but the top one, at scales 1, 1.25, 1.5 and 2, with a line
    // on every edge, and a band rising from the bottom of the screen.
    #[test]
    fn lays_out_the_band_inside_its_line() {
        let band = Frame {
            width: 400,
            height: 300,
            margin: 0,
            resizable: false,
            controls: (0, 0),
            bar: Bar::Below,
            lined: Lined {
                top: false,
                bottom: true,
                left: true,
                right: true,
            },
            ..window(0, false)
        };
        // The terminal and the tab bar lie inside the line, which takes
        // 1 px of the bottom, the left and the right edge.
        assert_eq!(
            band.inner(),
            Area {
                x: 1,
                y: 0,
                width: 398,
                height: 299,
            }
        );
        assert_eq!(
            band.terminal(),
            Area {
                x: 1,
                y: 0,
                width: 398,
                height: 258,
            }
        );
        assert_eq!(band.bar().y, 258);
        let area = |x, y, width, height| Area {
            x,
            y,
            width,
            height,
        };
        let lines: Vec<Area> = band.lines().into_iter().flatten().collect();
        assert_eq!(
            lines,
            [
                area(0, 299, 400, 1),
                area(0, 0, 1, 299),
                area(399, 0, 1, 299)
            ]
        );
        // At scale 2 the line is 2 px thick, and the grip of a line
        // between panes reaches 6 px on each side of it.
        let double = Frame { scale: 2.0, ..band };
        assert_eq!(double.line(), 2);
        assert_eq!(double.grip(), 6);
        assert_eq!(double.inner().x, 2);
        assert_eq!(double.lines()[1], Some(area(0, 598, 800, 2)));
        // At scale 1.25 it rounds to 1 px, and at 1.5 to 2 px.
        assert_eq!(
            Frame {
                scale: 1.25,
                ..band
            }
            .line(),
            1
        );
        assert_eq!(Frame { scale: 1.5, ..band }.line(), 2);
        // A band away from the edge of the screen has a line at the top too,
        // and the side lines run between the top and the bottom one.
        let away = Frame {
            lined: Lined {
                top: true,
                ..band.lined
            },
            ..band
        };
        assert_eq!(away.inner().y, 1);
        let lines: Vec<Area> = away.lines().into_iter().flatten().collect();
        assert_eq!(lines[0], area(0, 0, 400, 1));
        assert_eq!(lines[2], area(0, 1, 1, 298));
        // A band rising from the bottom has a line at the top and none at
        // the bottom, and its tab bar lies inside the top line, above the
        // terminal.
        let rising = Frame {
            bar: Bar::Above,
            lined: Lined::of(false, Anchor::Bottom, 0),
            ..band
        };
        assert_eq!(rising.bar().y, 1);
        assert_eq!(rising.terminal(), area(1, 42, 398, 258));
        let lines: Vec<Area> = rising.lines().into_iter().flatten().collect();
        assert_eq!(
            lines,
            [area(0, 0, 400, 1), area(0, 1, 1, 299), area(399, 1, 1, 299)]
        );
    }

    // Exercises the edges of the band that take a line.
    // Simulates a band dropping from the top and one rising from the bottom,
    // flush with the edge of the screen and 20 px away from it, and a
    // window.
    #[test]
    fn lines_every_edge_off_the_edge_of_the_screen() {
        let all = Lined {
            top: true,
            bottom: true,
            left: true,
            right: true,
        };
        // A band flush with the top or the bottom of the screen has no line
        // along that edge.
        assert_eq!(
            Lined::of(false, Anchor::Top, 0),
            Lined { top: false, ..all }
        );
        assert_eq!(
            Lined::of(false, Anchor::Bottom, 0),
            Lined {
                bottom: false,
                ..all
            }
        );
        // Away from the edge of the screen every edge has a line.
        assert_eq!(Lined::of(false, Anchor::Top, 20), all);
        assert_eq!(Lined::of(false, Anchor::Bottom, 20), all);
        // A window has its frame and no line.
        assert_eq!(Lined::of(true, Anchor::Top, 0), Lined::default());
        assert_eq!(Lined::of(true, Anchor::Bottom, 20), Lined::default());
    }

    // Exercises where the pointer is in the frame.
    // Simulates the pointer over the header bar and the terminal of a
    // window at scale 2.
    #[test]
    fn finds_the_header_bar_under_the_pointer() {
        let frame = Frame {
            scale: 2.0,
            ..window(MARGIN, true)
        };
        // The bar covers 41 px under the margin, 82 device pixels.
        assert!(frame.in_bar(100.0, 25.0));
        assert!(frame.in_bar(100.0, 65.9));
        assert!(!frame.in_bar(100.0, 66.0));
        assert!(!frame.in_bar(20.0, 30.0));
        // The views take the place of the pointer in device pixels.
        assert_eq!(frame.device_point(12.0, 49.0), (24, 98));
        assert_eq!(frame.device_point(100.25, 60.0), (200, 120));
    }

    // Exercises where a press resizes the window.
    // Simulates the pointer in the margin along each edge and near each
    // corner, farther out than the reach of the resize, in the header bar
    // and in the terminal, and the same window maximized, which takes no
    // resize.
    #[test]
    fn resizes_from_12_px_of_the_margin_with_corners_24_px_long() {
        let frame = window(MARGIN, true);
        // The edges, in the middle of each side, within 12 px of the
        // window.
        assert_eq!(frame.edge(20.0, 175.0), Some(Edge::Left));
        assert_eq!(frame.edge(430.0, 175.0), Some(Edge::Right));
        assert_eq!(frame.edge(225.0, 20.0), Some(Edge::Top));
        assert_eq!(frame.edge(225.0, 330.0), Some(Edge::Bottom));
        // The corners reach 24 px along each side of the window.
        assert_eq!(frame.edge(15.0, 15.0), Some(Edge::TopLeft));
        assert_eq!(frame.edge(45.0, 20.0), Some(Edge::TopLeft));
        assert_eq!(frame.edge(20.0, 48.0), Some(Edge::TopLeft));
        assert_eq!(frame.edge(20.0, 49.0), Some(Edge::Left));
        assert_eq!(frame.edge(410.0, 20.0), Some(Edge::TopRight));
        assert_eq!(frame.edge(430.0, 320.0), Some(Edge::BottomRight));
        assert_eq!(frame.edge(40.0, 330.0), Some(Edge::BottomLeft));
        // Farther out the margin only holds the shadow.
        assert_eq!(frame.edge(12.9, 175.0), None);
        assert_eq!(frame.edge(5.0, 175.0), None);
        assert_eq!(frame.edge(225.0, 340.0), None);
        // Inside the window the pointer is the bar's or the terminal's.
        assert_eq!(frame.edge(25.0, 25.0), None);
        assert_eq!(frame.edge(225.0, 100.0), None);
        assert_eq!(frame.edge(424.9, 324.9), None);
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
        let hit = frame.hit(&event(left, 20.0, 175.0), false, false);
        assert_eq!(
            (hit.edge, hit.resize, hit.content),
            (Some(Edge::Left), true, false)
        );
        // A wheel or a motion there shows the edge and goes nowhere.
        let hit = frame.hit(&event(wheel, 20.0, 175.0), false, false);
        assert_eq!(
            (hit.edge, hit.resize, hit.content),
            (Some(Edge::Left), false, false)
        );
        let hit = frame.hit(&event(PointerKind::Motion, 20.0, 175.0), false, false);
        assert_eq!((hit.resize, hit.content), (false, false));
        // While a press is held, the margin is the content's, as a drag
        // that selects goes past the window.
        let hit = frame.hit(&event(PointerKind::Motion, 20.0, 175.0), true, false);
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
        let hit = frame.hit(&event(PointerKind::Leave, 20.0, 175.0), false, false);
        assert!(hit.content && hit.edge.is_none());
        let hit = frame.hit(&event(left, 200.0, 100.0), false, false);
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
    // edge, and a click on a window button, whose top lies in that band.
    #[test]
    fn leaves_the_content_and_the_window_buttons_their_events_without_a_margin() {
        let frame = Frame {
            width: 400,
            height: 300,
            ..window(0, true)
        };
        let left = PointerKind::Press(MouseButton::Left);
        // A left press within 5 px of an edge resizes.
        let hit = frame.hit(&event(left, 2.0, 150.0), false, false);
        assert_eq!((hit.resize, hit.content), (true, false));
        // A wheel and a middle click there reach the terminal, with the
        // shape of the edge.
        for kind in [
            PointerKind::Wheel { x: 0, y: 1 },
            PointerKind::Press(MouseButton::Middle),
        ] {
            let hit = frame.hit(&event(kind, 2.0, 150.0), false, false);
            assert_eq!(
                hit,
                Hit {
                    edge: Some(Edge::Left),
                    resize: false,
                    content: true
                }
            );
        }
        // A window button keeps its clicks, also in the band at the top.
        let hit = frame.hit(&event(left, 380.0, 4.0), false, true);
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
