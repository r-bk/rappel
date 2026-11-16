use crate::wayland::SCALE_DENOMINATOR;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    #[default]
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub edge: Anchor,
    pub monitor: Option<String>,
    pub width: f64,
    pub height: f64,
    pub align: Align,
    pub gap: u32,
}

impl Default for Placement {
    fn default() -> Self {
        Placement {
            edge: Anchor::default(),
            monitor: None,
            width: 0.8,
            height: 0.8,
            align: Align::default(),
            gap: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Placement {
    pub(crate) fn layout(&self, (area_width, area_height): (u32, u32), scale: f64) -> Rect {
        let step = step(scale);
        let snap = |value: u32| value - value % step;
        let size = |area: u32, part: f64| {
            let wanted = (f64::from(area) * part.clamp(0.0, 1.0)).round() as u32;
            snap(wanted.min(area)).max(step).min(area)
        };
        let width = size(area_width, self.width);
        let height = size(area_height, self.height);
        let x = match self.align {
            Align::Left => 0,
            Align::Center => snap((area_width - width) / 2),
            Align::Right => snap(area_width - width),
        };
        let gap = self.gap.min(area_height - height);
        let y = match self.edge {
            Anchor::Top => snap(gap),
            Anchor::Bottom => snap(area_height - height - gap),
        };
        Rect {
            x: x as i32,
            y: y as i32,
            width,
            height,
        }
    }
}

fn step(scale: f64) -> u32 {
    let denominator = SCALE_DENOMINATOR as u32;
    let numerator = (scale * SCALE_DENOMINATOR).round() as u32;
    if numerator == 0 {
        return 1;
    }
    denominator / gcd(numerator, denominator)
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: (u32, u32) = (1280, 768);

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    // Exercises the band's place with the default placement.
    // Simulates a work area of 1280 by 768 logical pixels at scale 1.
    #[test]
    fn centers_the_band_at_the_top_by_default() {
        let placed = Placement::default().layout(AREA, 1.0);
        // 80% of each side, rounded, in the middle of the top edge.
        assert_eq!(placed, rect(128, 0, 1024, 614));
    }

    // Exercises the edge, the alignment and the gap.
    // Simulates a half-wide, half-high band at each alignment, at the top
    // and at the bottom, with a gap of 20 logical pixels.
    #[test]
    fn places_the_band_by_edge_alignment_and_gap() {
        let placement = |edge, align| Placement {
            edge,
            align,
            width: 0.5,
            height: 0.5,
            gap: 20,
            ..Placement::default()
        };
        // At the top the gap is above the band.
        let top = placement(Anchor::Top, Align::Left).layout(AREA, 1.0);
        assert_eq!(top, rect(0, 20, 640, 384));
        // At the bottom the gap is below it.
        let bottom = placement(Anchor::Bottom, Align::Right).layout(AREA, 1.0);
        assert_eq!(bottom, rect(640, 364, 640, 384));
        let center = placement(Anchor::Bottom, Align::Center).layout(AREA, 1.0);
        assert_eq!(center, rect(320, 364, 640, 384));
    }

    // Exercises a gap larger than the room that the band leaves.
    // Simulates a gap of 1000 logical pixels beside a band of 80%: the band
    // keeps its size and touches the far edge.
    #[test]
    fn cuts_the_gap_to_the_room_left() {
        let placement = |edge| Placement {
            edge,
            gap: 1000,
            ..Placement::default()
        };
        // At the top the band touches the bottom of the area.
        assert_eq!(
            placement(Anchor::Top).layout(AREA, 1.0),
            rect(128, 154, 1024, 614)
        );
        // At the bottom it touches the top.
        assert_eq!(
            placement(Anchor::Bottom).layout(AREA, 1.0),
            rect(128, 0, 1024, 614)
        );
    }

    // Exercises the step in logical pixels that lands on whole device
    // pixels at a scale.
    // Simulates the scales of the fractional scale protocol, which gives
    // them in 120ths.
    #[test]
    fn steps_by_the_denominator_of_the_scale() {
        // Whole scales step by one logical pixel.
        assert_eq!(step(1.0), 1);
        assert_eq!(step(2.0), 1);
        // A scale of k/d steps by d.
        assert_eq!(step(1.25), 4);
        assert_eq!(step(1.5), 2);
        assert_eq!(step(160.0 / 120.0), 3);
        assert_eq!(step(1.75), 4);
        assert_eq!(step(2.5), 2);
        // A scale of 0 steps by one pixel rather than divide by zero.
        assert_eq!(step(0.0), 1);
    }

    // Exercises the band at a fractional scale.
    // Simulates a 1920 by 1080 monitor at 125%, whose work area below the
    // top bar is 1536 by 838 logical pixels.
    #[test]
    fn rounds_the_band_down_to_whole_device_pixels() {
        let placed = Placement::default().layout((1536, 838), 1.25);
        // 1228.8 and 670.4 round to 1229 and 670, then down to multiples
        // of 4, and the middle 154 down to 152.
        assert_eq!(placed, rect(152, 0, 1228, 668));
    }

    // Exercises every scale that Mutter offers: k/d up to 4, with d up to
    // 4 (meta-monitor.c, MAX_DENOMINATOR).
    // Simulates odd work areas and every edge, alignment and gap, and
    // checks that the band lands on whole device pixels inside the area.
    #[test]
    fn keeps_the_band_on_device_pixels_inside_the_area() {
        let areas = [(1280, 768), (1537, 839), (1001, 999), (3, 3)];
        for d in 1..=4u32 {
            for k in d..=4 * d {
                let scale = f64::from(k) / f64::from(d);
                for area in areas {
                    for edge in [Anchor::Top, Anchor::Bottom] {
                        for align in [Align::Left, Align::Center, Align::Right] {
                            for gap in [0, 7, 5000] {
                                let placement = Placement {
                                    edge,
                                    align,
                                    gap,
                                    width: 0.63,
                                    height: 0.37,
                                    monitor: None,
                                };
                                let placed = placement.layout(area, scale);
                                let whole = |logical: u32| (logical * k).is_multiple_of(d);
                                // Inside the area, and not empty.
                                assert!(placed.width >= 1 && placed.height >= 1);
                                assert!(placed.x as u32 + placed.width <= area.0);
                                assert!(placed.y as u32 + placed.height <= area.1);
                                // On whole device pixels, unless the area
                                // is smaller than the step.
                                if area.0 >= d && area.1 >= d {
                                    assert!(whole(placed.x as u32), "{placed:?} at {scale}");
                                    assert!(whole(placed.y as u32), "{placed:?} at {scale}");
                                    assert!(whole(placed.width), "{placed:?} at {scale}");
                                    assert!(whole(placed.height), "{placed:?} at {scale}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
