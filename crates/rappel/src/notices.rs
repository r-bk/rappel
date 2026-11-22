use std::time::{Duration, Instant};

pub fn take_turn(last: &mut Option<Instant>, now: Instant, gap: Duration) -> bool {
    if last.is_some_and(|at| now.duration_since(at) < gap) {
        return false;
    }
    *last = Some(now);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the pace of the bell: it rings at once, then not again
    // until the gap has passed.
    // Simulates a program that rings the bell in a loop.
    #[test]
    fn rings_at_most_once_a_gap() {
        let mut rung = None;
        let start = Instant::now();
        let gap = Duration::from_millis(100);
        assert!(take_turn(&mut rung, start, gap));
        assert!(!take_turn(
            &mut rung,
            start + Duration::from_millis(99),
            gap
        ));
        assert!(take_turn(&mut rung, start + gap, gap));
    }
}
