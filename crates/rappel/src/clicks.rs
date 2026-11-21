use std::time::{Duration, Instant};

const DISTANCE: f64 = 5.0;

#[derive(Clone, Copy)]
struct Last {
    count: u8,
    at: Instant,
    x: f64,
    y: f64,
}

pub struct Clicks {
    last: Option<Last>,
    double_click: Duration,
}

impl Clicks {
    pub fn new(double_click: Duration) -> Clicks {
        Clicks {
            last: None,
            double_click,
        }
    }

    pub fn set_double_click(&mut self, double_click: Duration) {
        self.double_click = double_click;
    }

    pub fn press(&mut self, (x, y): (f64, f64), now: Instant) -> u8 {
        let last = match self.last {
            Some(last)
                if now.saturating_duration_since(last.at) < self.double_click
                    && (x - last.x).abs() < DISTANCE
                    && (y - last.y).abs() < DISTANCE =>
            {
                Last {
                    count: last.count.saturating_add(1),
                    at: now,
                    ..last
                }
            }
            _ => Last {
                count: 1,
                at: now,
                x,
                y,
            },
        };
        self.last = Some(last);
        last.count
    }

    pub fn forget(&mut self) {
        self.last = None;
    }
}
