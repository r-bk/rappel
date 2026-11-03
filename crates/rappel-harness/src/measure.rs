use rustix::time::{ClockId, clock_gettime};

use crate::Frame;

pub fn monotonic() -> i64 {
    let now = clock_gettime(ClockId::Monotonic);
    now.tv_sec * 1_000_000_000 + now.tv_nsec
}

pub fn first_change(frames: &[Frame], after: i64) -> Option<&Frame> {
    let split = frames.partition_point(|frame| frame.pts < after);
    let before = frames[..split].last()?;
    frames[split..]
        .iter()
        .find(|frame| frame.pixels != before.pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(pts: i64, value: u8) -> Frame {
        Frame {
            width: 1,
            height: 1,
            pts,
            pixels: vec![value; 4],
        }
    }

    // Exercises finding the first frame that shows a change.
    // Simulates a recording whose frames come every 10 ns, with a key sent
    // at different times among them.
    #[test]
    fn finds_the_first_frame_that_changed_after_a_time() {
        let frames = [
            frame(10, 1),
            frame(20, 1),
            frame(30, 1),
            frame(40, 2),
            frame(50, 3),
        ];
        // A key sent at 25 shows in the frame at 40, the first one that
        // differs from the frame at 20, the last one before the key.
        assert_eq!(first_change(&frames, 25).map(|frame| frame.pts), Some(40));
        // A key sent at 40 compares with the frame at 30, so the frame at
        // 40 shows it.
        assert_eq!(first_change(&frames, 40).map(|frame| frame.pts), Some(40));
        // A key sent at 45 shows in the frame at 50.
        assert_eq!(first_change(&frames, 45).map(|frame| frame.pts), Some(50));
        // A key sent before the first frame has nothing to compare with,
        // and one sent after the last frame shows in none.
        assert_eq!(first_change(&frames, 5), None);
        assert_eq!(first_change(&frames, 55), None);
    }

    // Exercises the clock of the stamps.
    // Simulates two stamps taken one after the other.
    #[test]
    fn stamps_with_a_clock_that_never_goes_back() {
        // Two stamps are positive and in order.
        let first = monotonic();
        let second = monotonic();
        assert!(0 < first && first <= second);
    }
}
