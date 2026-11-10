use rappel_ui::{Area, StripView};

use crate::strip::Button;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub margin: u32,
    pub resizable: bool,
    pub strip: bool,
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

    pub fn terminal(&self) -> Area {
        let body = self.body();
        let top = self.strip().map_or(0, |strip| strip.height);
        Area {
            y: body.y + top as i32,
            height: body.height - top,
            ..body
        }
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
        }
    }

    // Exercises the layout of window mode.
    // Simulates a window of 400 by 300 inside a margin of 12 px, at scale
    // 1 and at scale 2, and the band, which has neither margin nor strip.
    #[test]
    fn lays_out_the_strip_and_the_terminal_inside_the_margin() {
        let frame = window(12, true);
        // The body leaves out the margin, the strip lies at its top, and
        // the terminal below it.
        let body = Area {
            x: 12,
            y: 12,
            width: 400,
            height: 300,
        };
        assert_eq!(frame.body(), body);
        assert_eq!(frame.strip(), Some(Area { height: 37, ..body }));
        assert_eq!(
            frame.terminal(),
            Area {
                y: 49,
                height: 263,
                ..body
            }
        );
        assert_eq!(frame.terminal_origin(), (12.0, 49.0));
        // The close button lies inside the strip.
        let button = frame.close_button();
        assert_eq!((button.x, button.y, button.width), (366.0, 3.0, 30.0));
        // At scale 2 the device pixels double, and the logical places stay.
        let double = Frame {
            scale: 2.0,
            ..frame
        };
        assert_eq!(double.device(), (848, 648));
        assert_eq!(double.terminal().y, 98);
        assert_eq!(double.terminal_origin(), (12.0, 49.0));
        // The band is all terminal.
        let band = Frame {
            margin: 0,
            resizable: false,
            strip: false,
            ..frame
        };
        let whole = Area {
            x: 0,
            y: 0,
            width: 424,
            height: 324,
        };
        assert_eq!(
            (band.body(), band.strip(), band.terminal()),
            (whole, None, whole)
        );
    }
}
