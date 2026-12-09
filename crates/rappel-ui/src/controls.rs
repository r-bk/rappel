use std::rc::Rc;

use rappel_text::{GlyphKey, draw};

use crate::{
    Area, ButtonColors, Glyph, Rgba, Row, TabBarColors, TabBarView,
    shapes::{Layer, device, half},
    theme,
};

pub(crate) const BUTTON: f64 = 34.0;
const CIRCLE: f64 = 24.0;
const ICON: f64 = 16.0;
const CROSS: f64 = 8.0;
const SPACING: f64 = 3.0;
pub(crate) const EDGE: f64 = 7.0;
const GAP: f64 = 6.0;
const CENTER: f64 = 20.0;
const LINE: f64 = 1.0;
const STROKE: f64 = 2.0;
const CLOSE: char = '\u{2573}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Minimize,
    Maximize,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) hover: bool,
    pub(crate) pressed: bool,
    pub(crate) focused: bool,
}

pub struct ControlsView {
    start: Vec<Control>,
    end: Vec<Control>,
    maximized: bool,
    focused: bool,
    hover: Option<Control>,
    pressed: Option<Control>,
    colors: TabBarColors,
    shown: Option<(f64, (i32, i32), u32)>,
    damaged: bool,
    buttons: Vec<(Control, Area)>,
    bar: Layer,
    icons: Layer,
    glyphs: Vec<Glyph>,
}

impl ControlsView {
    pub fn new(colors: TabBarColors) -> Self {
        ControlsView {
            start: Vec::new(),
            end: Vec::new(),
            maximized: false,
            focused: true,
            hover: None,
            pressed: None,
            colors,
            shown: None,
            damaged: true,
            buttons: Vec::new(),
            bar: Layer::default(),
            icons: Layer::default(),
            glyphs: Vec::new(),
        }
    }

    pub fn set_layout(&mut self, layout: &str) {
        let (start, end) = layout.split_once(':').unwrap_or((layout, layout));
        let (start, end) = (controls(start), controls(end));
        self.damaged |= start != self.start || end != self.end;
        self.start = start;
        self.end = end;
    }

    pub fn set_maximized(&mut self, maximized: bool) {
        self.damaged |= self.maximized != maximized;
        self.maximized = maximized;
    }

    pub fn set_focus(&mut self, focused: bool) {
        self.damaged |= self.focused != focused;
        self.focused = focused;
    }

    pub fn set_hover(&mut self, hover: Option<Control>) {
        self.damaged |= self.hover != hover;
        self.hover = hover;
    }

    pub fn set_pressed(&mut self, pressed: Option<Control>) {
        self.damaged |= self.pressed != pressed;
        self.pressed = pressed;
    }

    pub fn set_colors(&mut self, colors: TabBarColors) {
        self.damaged |= self.colors != colors;
        self.colors = colors;
    }

    pub fn widths(&self, scale: f64) -> (u32, u32) {
        (width(self.start.len(), scale), width(self.end.len(), scale))
    }

    pub fn hit(&self, (x, y): (i32, i32)) -> Option<Control> {
        self.buttons
            .iter()
            .find(|(_, area)| {
                x >= area.x
                    && x < area.x + area.width as i32
                    && y >= area.y
                    && y < area.y + area.height as i32
            })
            .map(|&(control, _)| control)
    }

    pub fn rows(&mut self, scale: f64, (left, top): (i32, i32), width: u32) -> [Row<'_>; 2] {
        let shown = (scale, (left, top), width);
        let damaged = self.damaged || self.shown != Some(shown);
        if damaged {
            self.lay_out(scale, (left, top), width);
            self.shown = Some(shown);
            self.damaged = false;
        }
        [
            Row {
                id: 5,
                y: top,
                damaged,
                backgrounds: &self.bar.fills,
                corners: &self.bar.corners,
                rings: &self.bar.rings,
                glyphs: &[],
                decorations: &[],
                graphs: &[],
                samples: &[],
            },
            Row {
                id: 6,
                y: top,
                damaged,
                backgrounds: &self.icons.fills,
                corners: &[],
                rings: &[],
                glyphs: &self.glyphs,
                decorations: &[],
                graphs: &[],
                samples: &[],
            },
        ]
    }

    fn lay_out(&mut self, scale: f64, (left, top): (i32, i32), width: u32) {
        self.bar.clear();
        self.icons.clear();
        self.glyphs.clear();
        self.buttons.clear();
        let colors = self.colors;
        let (background, ink) = if self.focused {
            (colors.background, colors.foreground)
        } else {
            (colors.backdrop, half(colors.foreground))
        };
        let height = TabBarView::height(scale) as i32;
        let line = device(LINE, scale).max(1);
        let (start, end) = self.widths(scale);
        let right = left + width as i32 - end as i32;
        for (x, size) in [(left, start), (right, end)] {
            self.bar.fill((x, 0), (size as i32, height), background);
            self.bar
                .fill((x, height - line), (size as i32, line), colors.line);
        }
        let button = device(BUTTON, scale);
        let step = button + device(SPACING, scale);
        let y = device(CENTER, scale) - button / 2;
        let groups = [
            (left + device(EDGE, scale), std::mem::take(&mut self.start)),
            (right + device(GAP, scale), std::mem::take(&mut self.end)),
        ];
        for (first, controls) in &groups {
            for (index, &control) in controls.iter().enumerate() {
                let x = *first + index as i32 * step;
                self.buttons.push((
                    control,
                    Area {
                        x,
                        y: top + y,
                        width: button as u32,
                        height: button as u32,
                    },
                ));
                self.button(control, (x, y), scale, (background, ink));
            }
        }
        let [(_, start), (_, end)] = groups;
        self.start = start;
        self.end = end;
    }

    fn button(
        &mut self,
        control: Control,
        (x, y): (i32, i32),
        scale: f64,
        (bg, ink): (Rgba, Rgba),
    ) {
        let look = Look {
            hover: self.hover == Some(control),
            pressed: self.pressed == Some(control),
            focused: self.focused,
        };
        disc(&mut self.bar, (x, y), scale, self.colors.buttons, look, bg);
        let button = device(BUTTON, scale);
        let icon = device(ICON, scale);
        let (ix, iy) = (x + (button - icon) / 2, y + (button - icon) / 2);
        let stroke = device(STROKE, scale).max(1);
        let px = |logical: f64| device(logical, scale);
        match control {
            Control::Minimize => {
                self.icons
                    .fill((ix + px(4.0), iy + px(10.0)), (px(8.0), stroke), ink);
            }
            Control::Maximize => {
                let (offset, size) = if self.maximized {
                    (px(5.0), px(6.0))
                } else {
                    (px(4.0), px(8.0))
                };
                let (sx, sy) = (ix + offset, iy + offset);
                self.icons.fill((sx, sy), (size, stroke), ink);
                self.icons
                    .fill((sx, sy + size - stroke), (size, stroke), ink);
                self.icons
                    .fill((sx, sy + stroke), (stroke, size - 2 * stroke), ink);
                self.icons.fill(
                    (sx + size - stroke, sy + stroke),
                    (stroke, size - 2 * stroke),
                    ink,
                );
            }
            Control::Close => cross(&mut self.glyphs, (x, y), scale, ink),
        }
    }
}

pub(crate) fn disc(
    layer: &mut Layer,
    (x, y): (i32, i32),
    scale: f64,
    colors: ButtonColors,
    look: Look,
    background: Rgba,
) {
    let fill = if look.pressed {
        colors.active
    } else if look.hover {
        colors.hover
    } else {
        colors.rest
    };
    let (fill, ring) = if look.focused {
        (fill, colors.ring)
    } else {
        (half(fill), half(colors.ring))
    };
    let inner = theme::over(fill, background);
    let button = device(BUTTON, scale);
    let circle = device(CIRCLE, scale);
    let at = (x + (button - circle) / 2, y + (button - circle) / 2);
    if ring.a > 0 {
        let line = device(LINE, scale).max(1);
        layer.rounded(at, (circle, circle), circle / 2, theme::over(ring, inner));
        let inside = circle - 2 * line;
        layer.rounded(
            (at.0 + line, at.1 + line),
            (inside, inside),
            inside / 2,
            inner,
        );
    } else {
        layer.rounded(at, (circle, circle), circle / 2, inner);
    }
}

pub(crate) fn cross(glyphs: &mut Vec<Glyph>, (x, y): (i32, i32), scale: f64, ink: Rgba) {
    let button = device(BUTTON, scale);
    let icon = device(ICON, scale);
    let cross = device(CROSS, scale).max(1);
    let (ix, iy) = (x + (button - icon) / 2, y + (button - icon) / 2);
    let (cx, cy) = (ix + (icon - cross) / 2, iy + (icon - cross) / 2);
    let bitmap = Rc::new(draw(CLOSE, cross as u32, cross as u32));
    glyphs.push(Glyph {
        x: cx + bitmap.left,
        y: cy - bitmap.top,
        key: Some(GlyphKey::drawn(CLOSE, cross as u32, cross as u32)),
        bitmap,
        color: ink,
    });
}

fn controls(half: &str) -> Vec<Control> {
    half.split(',')
        .filter_map(|token| match token {
            "minimize" => Some(Control::Minimize),
            "maximize" => Some(Control::Maximize),
            "close" => Some(Control::Close),
            _ => None,
        })
        .collect()
}

fn width(count: usize, scale: f64) -> u32 {
    if count == 0 {
        return 0;
    }
    let count = count as i32;
    let width = device(EDGE, scale)
        + count * device(BUTTON, scale)
        + (count - 1) * device(SPACING, scale)
        + device(GAP, scale);
    width as u32
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use rappel_vt::ColorScheme;

    use super::*;
    use crate::{Rect, Theme};

    fn view(layout: &str, high_contrast: bool) -> ControlsView {
        let mut view =
            ControlsView::new(Theme::gnome(ColorScheme::Dark, None, high_contrast).tab_bar);
        view.set_layout(layout);
        view
    }

    fn hex(color: Rgba) -> String {
        let mut out = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        if color.a != u8::MAX {
            write!(out, "/{:02x}", color.a).unwrap();
        }
        out
    }

    fn dump(view: &mut ControlsView, scale: f64, width: u32) -> String {
        let [bar, icons] = view.rows(scale, (0, 0), width);
        let mut out = String::new();
        for (name, row) in [("bar", bar), ("icons", icons)] {
            for rect in row.backgrounds {
                let Rect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } = *rect;
                writeln!(out, "{name} fill {x},{y} {width}x{height} {}", hex(color)).unwrap();
            }
            for corner in row.corners {
                writeln!(
                    out,
                    "{name} corner {},{} r{} {:?} {}",
                    corner.x,
                    corner.y,
                    corner.radius,
                    corner.center,
                    hex(corner.color)
                )
                .unwrap();
            }
            for glyph in row.glyphs {
                let size = (glyph.bitmap.width, glyph.bitmap.height);
                writeln!(
                    out,
                    "{name} glyph {},{} {}x{} {}",
                    glyph.x,
                    glyph.y,
                    size.0,
                    size.1,
                    hex(glyph.color)
                )
                .unwrap();
            }
        }
        out
    }

    // Exercises the reading of button-layout.
    // Simulates GNOME's default, Ubuntu's, the buttons at the start, a
    // layout without a colon, and layouts without a known button.
    #[test]
    fn follows_the_button_layout_of_the_desktop() {
        use Control::*;
        let groups = |layout: &str| {
            let view = view(layout, false);
            (view.start, view.end)
        };
        // GNOME's default has a close button at the end, and the app menu,
        // which GTK 4 no longer shows, is left out.
        assert_eq!(groups("appmenu:close"), (vec![], vec![Close]));
        assert_eq!(
            groups(":minimize,maximize,close"),
            (vec![], vec![Minimize, Maximize, Close])
        );
        assert_eq!(groups("close,minimize:"), (vec![Close, Minimize], vec![]));
        // Without a colon both ends take the whole layout, as in GTK.
        assert_eq!(groups("close"), (vec![Close], vec![Close]));
        assert_eq!(groups(""), (vec![], vec![]));
        assert_eq!(groups("icon:spacer,menu"), (vec![], vec![]));
        // Each group is 7 px from the edge of the window, 34 px for each
        // button, 3 px between buttons and 6 px before the tabs.
        assert_eq!(
            view(":minimize,maximize,close", false).widths(1.0),
            (0, 121)
        );
        assert_eq!(view("close:close", false).widths(1.0), (47, 47));
        assert_eq!(view("close:close", false).widths(2.0), (94, 94));
        assert_eq!(view("appmenu:", false).widths(1.0), (0, 0));
    }

    // Exercises the look of the window buttons.
    // Simulates Ubuntu's buttons at the end of a header bar 400 px wide
    // at scale 1.
    #[test]
    fn lays_out_the_buttons_of_libadwaita() {
        let mut view = view(":minimize,maximize,close", false);
        // The group takes the bar's color and line. Each button is a disc
        // of 24 px in the foreground at 10% over the bar, in the middle of
        // its 34 px, with an icon of 16 px in the foreground: a bar for
        // minimize, a square for maximize, and a cross for close.
        insta::assert_snapshot!(dump(&mut view, 1.0, 400), @r#"
        bar fill 279,0 121x41 #2e2e32
        bar fill 279,40 121x1 #ffffff/26
        bar corner 290,8 r12 BottomRight #434347
        bar corner 302,8 r12 BottomLeft #434347
        bar corner 290,20 r12 TopRight #434347
        bar corner 302,20 r12 TopLeft #434347
        bar corner 327,8 r12 BottomRight #434347
        bar corner 339,8 r12 BottomLeft #434347
        bar corner 327,20 r12 TopRight #434347
        bar corner 339,20 r12 TopLeft #434347
        bar corner 364,8 r12 BottomRight #434347
        bar corner 376,8 r12 BottomLeft #434347
        bar corner 364,20 r12 TopRight #434347
        bar corner 376,20 r12 TopLeft #434347
        icons fill 298,22 8x2 #ffffff
        icons fill 335,16 8x2 #ffffff
        icons fill 335,22 8x2 #ffffff
        icons fill 335,18 2x4 #ffffff
        icons fill 341,18 2x4 #ffffff
        icons glyph 371,15 10x10 #ffffff
        "#);
    }

    // Exercises the states of the window buttons.
    // Simulates the pointer over the minimize button, a press on the close
    // button, a maximized window, high contrast, and a window without the
    // focus.
    #[test]
    fn shows_the_hover_the_press_and_the_state_of_the_window() {
        let circles = |view: &mut ControlsView| -> Vec<String> {
            let [bar, _] = view.rows(1.0, (0, 0), 400);
            bar.corners
                .iter()
                .step_by(4)
                .map(|corner| format!("{} {}", corner.radius, hex(corner.color)))
                .collect()
        };
        let mut view = view(":minimize,maximize,close", false);
        // The hovered button takes the foreground at 15%, the pressed one
        // at 30%.
        view.set_hover(Some(Control::Minimize));
        view.set_pressed(Some(Control::Close));
        assert_eq!(
            circles(&mut view),
            ["12 #4d4d51", "12 #434347", "12 #6d6d70"]
        );
        // A maximized window shows the restore icon, a smaller square.
        view.set_maximized(true);
        let [_, icons] = view.rows(1.0, (0, 0), 400);
        assert_eq!(
            icons.backgrounds[1..5]
                .iter()
                .map(|fill| (fill.x, fill.y, fill.width, fill.height))
                .collect::<Vec<_>>(),
            [
                (336, 17, 6, 2),
                (336, 21, 6, 2),
                (336, 19, 2, 2),
                (340, 19, 2, 2)
            ]
        );
        // Without the focus the bar takes its backdrop color, and the
        // buttons and the icons half their opacity.
        view.set_hover(None);
        view.set_pressed(None);
        view.set_focus(false);
        assert_eq!(circles(&mut view), ["12 #333337"; 3]);
        let [bar, icons] = view.rows(1.0, (0, 0), 400);
        assert_eq!(hex(bar.backgrounds[0].color), "#28282c");
        assert_eq!(hex(icons.backgrounds[0].color), "#ffffff/80");
        // With high contrast each disc gets a ring of 1 px in the border
        // color.
        let mut high = super::tests::view(":close", true);
        assert_eq!(circles(&mut high), ["12 #a1a1a3", "11 #434347"]);
    }

    // Exercises what the pointer hits.
    // Simulates buttons at both ends of a header bar 400 px wide at
    // scale 1, placed 10 px right of and 20 px below the corner of the
    // frame, then at scale 2.
    #[test]
    fn finds_the_button_under_the_pointer() {
        let mut view = view("close:minimize,maximize", false);
        view.rows(1.0, (10, 20), 400);
        // Each button takes its 34 px from 3 px below the top of the bar,
        // and the gaps between buttons and the rest of the bar hit none.
        assert_eq!(view.hit((17, 23)), Some(Control::Close));
        assert_eq!(view.hit((50, 56)), Some(Control::Close));
        assert_eq!(view.hit((16, 23)), None);
        assert_eq!(view.hit((17, 22)), None);
        assert_eq!(view.hit((51, 23)), None);
        assert_eq!(view.hit((200, 30)), None);
        assert_eq!(view.hit((10 + 400 - 84 + 6, 30)), Some(Control::Minimize));
        assert_eq!(
            view.hit((10 + 400 - 84 + 6 + 37, 30)),
            Some(Control::Maximize)
        );
        assert_eq!(view.hit((10 + 400 - 1, 30)), None);
        // At scale 2 every size doubles.
        view.rows(2.0, (0, 0), 800);
        assert_eq!(view.hit((14, 6)), Some(Control::Close));
        assert_eq!(view.hit((14 + 67, 6 + 67)), Some(Control::Close));
        assert_eq!(view.hit((14 + 68, 6)), None);
    }

    // Exercises the cache of the layout.
    // Simulates the same frame twice, then a change of the hover.
    #[test]
    fn lays_out_again_only_when_it_changes() {
        let mut view = view(":close", false);
        assert!(view.rows(1.0, (0, 0), 400)[0].damaged);
        assert!(!view.rows(1.0, (0, 0), 400)[0].damaged);
        view.set_hover(Some(Control::Close));
        assert!(view.rows(1.0, (0, 0), 400)[1].damaged);
        assert!(!view.rows(1.0, (0, 0), 400)[1].damaged);
        view.set_layout(":minimize");
        assert!(view.rows(1.0, (0, 0), 400)[0].damaged);
    }
}
