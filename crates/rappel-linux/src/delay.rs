use std::time::Duration;

use rustix::time::{ClockId, clock_gettime};

const LIMIT: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Delay {
    longest: Option<Duration>,
}

impl Delay {
    pub fn add(&mut self, time: u32) {
        self.longest = self.longest.max(Some(between(time, now())));
    }

    pub fn take(&mut self) -> Option<Duration> {
        self.longest.take()
    }
}

fn now() -> u32 {
    let now = clock_gettime(ClockId::Monotonic);
    (now.tv_sec * 1_000 + now.tv_nsec / 1_000_000) as u32
}

fn between(time: u32, now: u32) -> Duration {
    let delay = Duration::from_millis(now.wrapping_sub(time).into());
    if delay > LIMIT { Duration::ZERO } else { delay }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the delay of an event, from its time to the time it is read.
    // Simulates a late event, one on each side of the wrap of the 32 bits
    // that carry milliseconds, one from a moment after now, and one of a
    // compositor whose clock has another start.
    #[test]
    fn measures_the_delay_of_an_event() {
        let ms = Duration::from_millis;
        assert_eq!(between(1_000, 1_250), ms(250));
        // The clock wraps after 49.7 days.
        assert_eq!(between(u32::MAX - 99, 100), ms(200));
        // Neither a time to come nor one long past says how late it is.
        assert_eq!(between(1_001, 1_000), ms(0));
        assert_eq!(between(1_000, 5_000_000), ms(0));
    }

    // Exercises the longest delay, which goes once it is taken.
    // Simulates an event that has just come.
    #[test]
    fn keeps_the_longest_delay_until_it_is_taken() {
        let mut delay = Delay::default();
        delay.add(now().wrapping_sub(500));
        delay.add(now());
        assert!(delay.take() >= Some(Duration::from_millis(500)));
        assert_eq!(delay.take(), None);
    }
}
