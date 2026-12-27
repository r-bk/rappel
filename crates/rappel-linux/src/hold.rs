use std::time::{Duration, Instant};

const MIN_WAIT: Duration = Duration::from_millis(100);
const MAX_WAIT: Duration = Duration::from_millis(250);
const QUICK: Duration = Duration::from_millis(80);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Hold {
    #[default]
    Released,
    Pressed(Instant),
    Unsure(Instant),
    Held(Instant),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Toggle,
    Wait(Duration),
    Skip,
}

impl Hold {
    pub(crate) fn toggle(&mut self, at: Instant, repeat: Option<(Duration, Duration)>) -> Step {
        let Some((delay, interval)) = repeat else {
            *self = Hold::Pressed(at);
            return Step::Toggle;
        };
        let wait = (interval * 5 / 2).clamp(MIN_WAIT, MAX_WAIT);
        let since = |last| at.saturating_duration_since(last);
        let held = match *self {
            Hold::Released | Hold::Pressed(_) => false,
            Hold::Unsure(_) => true,
            Hold::Held(last) => since(last) < wait * 2,
        };
        if held {
            if !matches!(self, Hold::Held(_)) {
                tracing::info!("a held key repeats the toggle, so rappel takes it as one press");
            }
            *self = Hold::Held(at);
            return Step::Skip;
        }
        let first_repeat = delay * 2 / 3..=delay * 4 / 3;
        if let Hold::Pressed(last) = *self
            && (since(last) < QUICK || first_repeat.contains(&since(last)))
        {
            *self = Hold::Unsure(at);
            return Step::Wait(wait);
        }
        *self = Hold::Pressed(at);
        Step::Toggle
    }

    pub(crate) fn waited(&mut self) -> bool {
        let Hold::Unsure(at) = *self else {
            return false;
        };
        *self = Hold::Pressed(at);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABWC: Option<(Duration, Duration)> = Some((ms(600), ms(40)));

    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    // Takes the toggles at the given times, lets each wait end where no
    // other toggle came in time, and gives the times that count.
    fn counted(repeat: Option<(Duration, Duration)>, toggles: &[u64]) -> Vec<u64> {
        let start = Instant::now();
        let mut hold = Hold::default();
        let mut counted = Vec::new();
        for (index, &at) in toggles.iter().enumerate() {
            match hold.toggle(start + ms(at), repeat) {
                Step::Toggle => counted.push(at),
                Step::Wait(wait) => {
                    let next = toggles.get(index + 1);
                    if next.is_none_or(|&next| ms(next - at) > wait) {
                        assert!(hold.waited());
                        counted.push(at);
                    }
                }
                Step::Skip => assert!(!hold.waited()),
            }
        }
        counted
    }

    fn held(from: u64, count: u64) -> Vec<u64> {
        let repeats = (0..count).map(|repeat| from + 600 + repeat * 40);
        [from].into_iter().chain(repeats).collect()
    }

    // Exercises a held key whose compositor repeats the shortcut.
    // Simulates labwc, which starts rappel toggle again 600 ms after the
    // press and then every 40 ms: exactly in time, with the uneven delays of
    // starting a process, and with a first press that came late.
    #[test]
    fn takes_a_held_key_as_one_press() {
        assert_eq!(counted(LABWC, &held(0, 35)), [0]);
        let uneven = [0, 640, 655, 730, 748, 830, 842, 905];
        assert_eq!(counted(LABWC, &uneven), [0]);
        assert_eq!(counted(LABWC, &[0, 450, 490, 530, 570]), [0]);
        // At a rate of 100 a second the repeats come as uneven.
        let fast = Some((ms(600), ms(10)));
        assert_eq!(counted(fast, &[0, 610, 670, 675, 740]), [0]);
        // The next press after the release counts, and so does a second
        // hold.
        let mut twice = held(0, 5);
        twice.extend(held(1200, 5));
        assert_eq!(counted(LABWC, &twice), [0, 1200]);
        // A pause between the repeats that is too long for a held key costs
        // one toggle, and not one for every repeat after it.
        let paused = [0, 600, 640, 900, 940, 980, 1020];
        assert_eq!(counted(LABWC, &paused), [0, 900]);
    }

    // Exercises presses of the key one after the other.
    // Simulates a user who shows the band and hides it soon after, a program
    // that does so at once, a user whose second press comes when the first
    // repeat of a held key would, and a slow one.
    #[test]
    fn takes_every_press_of_a_key_that_is_not_held() {
        for toggles in [
            vec![0, 120, 240, 360],
            vec![0, 79],
            vec![0, 5],
            vec![0, 600],
            vec![0, 600, 1200, 1800],
            vec![0, 5000],
        ] {
            assert_eq!(counted(LABWC, &toggles), toggles);
        }
        // Only a press that may be a repeat waits, for less than the time
        // that a user notices.
        let start = Instant::now();
        let mut hold = Hold::default();
        assert_eq!(hold.toggle(start, LABWC), Step::Toggle);
        assert_eq!(hold.toggle(start + ms(600), LABWC), Step::Wait(ms(100)));
        assert!(hold.waited());
        // The wait ends once.
        assert!(!hold.waited());
    }

    // Exercises a compositor that gives a repeat rate of 0.
    // Simulates GNOME Shell and KWin, which repeat the keys for rappel, and
    // toggles that come as those of a held key do.
    #[test]
    fn takes_every_toggle_without_a_repeat_rate() {
        let toggles = held(0, 5);
        assert_eq!(counted(None, &toggles), toggles);
    }
}
