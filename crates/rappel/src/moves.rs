use std::time::{Duration, Instant};

use rappel_ui::Slot;

use crate::toggle::Motion;

pub const OPEN: Duration = Duration::from_millis(200);
pub const CLOSE: Duration = Duration::from_millis(200);
pub const REORDER: Duration = Duration::from_millis(250);
pub const TURN: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Curve {
    Ease,
    EaseOut,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Tween {
    from: f64,
    to: f64,
    since: Instant,
    length: Duration,
    curve: Curve,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    live: bool,
    weight: Tween,
    advance: Option<Tween>,
    shift: Tween,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    tab: usize,
    at: f64,
    drop: usize,
}

#[derive(Debug, Default)]
pub struct Moves {
    motion: Motion,
    places: Vec<Place>,
    drag: Option<Drag>,
    turn: Option<Tween>,
}

impl Curve {
    fn at(self, progress: f64) -> f64 {
        match self {
            Curve::Ease => ease(progress),
            Curve::EaseOut => 1.0 - (1.0 - progress).powi(2),
        }
    }
}

impl Tween {
    fn fixed(value: f64, now: Instant) -> Tween {
        Tween {
            from: value,
            to: value,
            since: now,
            length: Duration::ZERO,
            curve: Curve::Ease,
        }
    }

    fn value(&self, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(self.since);
        if self.length.is_zero() || elapsed >= self.length {
            return self.to;
        }
        let progress = elapsed.as_secs_f64() / self.length.as_secs_f64();
        self.from + (self.to - self.from) * self.curve.at(progress)
    }

    fn running(&self, now: Instant) -> bool {
        self.from != self.to && now.saturating_duration_since(self.since) < self.length
    }

    fn settle(&mut self, now: Instant) -> bool {
        let moving = self.from != self.to;
        if moving && !self.running(now) {
            self.from = self.to;
        }
        moving
    }

    fn start(&mut self, from: f64, to: f64, now: Instant, length: Duration) {
        *self = Tween {
            from,
            to,
            since: now,
            length,
            curve: self.curve,
        };
    }

    fn aim(&mut self, to: f64, now: Instant, length: Duration) {
        if self.to != to {
            self.start(self.value(now), to, now, length);
        }
    }
}

impl Place {
    fn width(&self, now: Instant) -> f64 {
        let advance = self.advance.map_or(0.0, |advance| advance.value(now));
        self.weight.value(now) * advance
    }
}

impl Moves {
    pub fn reset(&mut self, count: usize, now: Instant) {
        self.drag = None;
        self.places = (0..count)
            .map(|_| Place {
                live: true,
                weight: Tween::fixed(1.0, now),
                advance: None,
                shift: Tween::fixed(0.0, now),
            })
            .collect();
    }

    pub fn set_motion(&mut self, motion: Motion) {
        self.motion = motion;
    }

    pub fn opened(&mut self, tab: usize, now: Instant) {
        self.cancel_drag(now);
        let at = self.live_place(tab).unwrap_or(self.places.len());
        let mut weight = Tween::fixed(0.0, now);
        weight.aim(1.0, now, self.length(OPEN));
        self.places.insert(
            at,
            Place {
                live: true,
                weight,
                advance: None,
                shift: Tween::fixed(0.0, now),
            },
        );
    }

    pub fn closed(&mut self, tab: usize, now: Instant) {
        self.cancel_drag(now);
        let Some(at) = self.live_place(tab) else {
            return;
        };
        let length = self.length(CLOSE);
        let place = &mut self.places[at];
        place.live = false;
        place.weight.aim(0.0, now, length);
    }

    pub fn set_widths(&mut self, advances: &[i32], animate: bool, now: Instant) -> bool {
        let length = if animate {
            self.length(OPEN)
        } else {
            Duration::ZERO
        };
        let dragging = self.drag.is_some();
        let mut changed = false;
        let live = self.places.iter_mut().filter(|place| place.live);
        for (place, &to) in live.zip(advances) {
            let to = f64::from(to);
            match &mut place.advance {
                Some(tween) if tween.to == to => {}
                Some(_) if dragging => {}
                Some(tween) => {
                    tween.aim(to, now, length);
                    changed = true;
                }
                advance @ None => {
                    *advance = Some(Tween::fixed(to, now));
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn moved(&mut self, from: usize, to: usize, now: Instant) {
        self.relocate(from, to, None, now);
    }

    pub fn start_drag(&mut self, tab: usize, at: f64) {
        if self.live_place(tab).is_some() {
            self.drag = Some(Drag { tab, at, drop: tab });
        }
    }

    pub fn drag_to(&mut self, at: f64, now: Instant) {
        let Some(drag) = self.drag else {
            return;
        };
        let Some(dragged) = self.live_place(drag.tab) else {
            return;
        };
        let lefts = self.lefts(now);
        let width = self.places[dragged].width(now);
        let live: Vec<(usize, usize)> = self.live_places().collect();
        let covered = live.iter().find(|&&(_, place)| {
            let center = lefts[place] + self.places[place].width(now) / 2.0;
            center >= at && center < at + width
        });
        let drop = covered.map_or(drag.drop, |&(tab, _)| tab);
        let length = self.length(REORDER);
        for (tab, place) in live {
            let shift = if tab > drag.tab && tab <= drop {
                -width
            } else if tab < drag.tab && tab >= drop {
                width
            } else {
                0.0
            };
            if place != dragged {
                self.places[place].shift.aim(shift, now, length);
            }
        }
        self.drag = Some(Drag { at, drop, ..drag });
    }

    pub fn end_drag(&mut self, now: Instant) -> Option<(usize, usize)> {
        let drag = self.drag.take()?;
        self.relocate(drag.tab, drag.drop, Some(drag.at), now);
        (drag.tab != drag.drop).then_some((drag.tab, drag.drop))
    }

    pub fn dragged(&self) -> Option<(usize, f64)> {
        self.drag.map(|drag| (drag.tab, drag.at))
    }

    pub fn count(&self) -> usize {
        self.places.iter().filter(|place| place.live).count()
    }

    pub fn slots(&self, now: Instant) -> Vec<Slot> {
        let mut tab = 0;
        self.places
            .iter()
            .map(|place| {
                let slot = Slot {
                    tab: place.live.then_some(tab),
                    weight: place.weight.value(now),
                    advance: place.advance.map_or(0.0, |advance| advance.value(now)),
                    shift: place.shift.value(now),
                };
                tab += usize::from(place.live);
                slot
            })
            .collect()
    }

    pub fn turn_to(&mut self, turned: bool, now: Instant) -> bool {
        let to = if turned { 1.0 } else { 0.0 };
        let length = self.length(TURN);
        let turn = self.turn.get_or_insert_with(|| Tween {
            curve: Curve::EaseOut,
            ..Tween::fixed(0.0, now)
        });
        let changed = turn.to != to;
        turn.aim(to, now, length);
        changed
    }

    pub fn turn(&self, now: Instant) -> f64 {
        self.turn.map_or(0.0, |turn| turn.value(now))
    }

    pub fn step(&mut self, now: Instant) -> bool {
        let mut moving = false;
        if let Some(turn) = &mut self.turn {
            moving |= turn.settle(now);
        }
        for place in &mut self.places {
            moving |= place.weight.settle(now);
            moving |= place.shift.settle(now);
            if let Some(advance) = &mut place.advance {
                moving |= advance.settle(now);
            }
        }
        self.places
            .retain(|place| place.live || place.weight.from != place.weight.to);
        moving
    }

    pub fn cancel_drag(&mut self, now: Instant) {
        if self.drag.take().is_some() {
            let length = self.length(REORDER);
            for place in &mut self.places {
                place.shift.aim(0.0, now, length);
            }
        }
    }

    fn relocate(&mut self, from: usize, to: usize, at: Option<f64>, now: Instant) {
        let Some(place) = self.live_place(from) else {
            return;
        };
        let mut drawn = self.drawn(now);
        if let Some(at) = at {
            drawn[place] = at;
        }
        let moved = self.places.remove(place);
        let left = drawn.remove(place);
        let index = match self.live_places().nth(to) {
            Some((_, index)) => index,
            None => self
                .live_places()
                .last()
                .map_or(self.places.len(), |(_, index)| index + 1),
        };
        self.places.insert(index, moved);
        drawn.insert(index, left);
        self.rebase(&drawn, now);
    }

    fn length(&self, length: Duration) -> Duration {
        match self.motion {
            Motion::Full => length,
            Motion::Reduced | Motion::Off => Duration::ZERO,
        }
    }

    fn live_places(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.places
            .iter()
            .enumerate()
            .filter(|(_, place)| place.live)
            .enumerate()
            .map(|(live, (place, _))| (live, place))
    }

    fn live_place(&self, tab: usize) -> Option<usize> {
        self.live_places()
            .find(|&(live, _)| live == tab)
            .map(|(_, place)| place)
    }

    fn lefts(&self, now: Instant) -> Vec<f64> {
        let mut at = 0.0;
        self.places
            .iter()
            .map(|place| {
                let left = at;
                at += place.width(now);
                left
            })
            .collect()
    }

    fn drawn(&self, now: Instant) -> Vec<f64> {
        self.lefts(now)
            .into_iter()
            .zip(&self.places)
            .map(|(left, place)| left + place.shift.value(now))
            .collect()
    }

    fn rebase(&mut self, drawn: &[f64], now: Instant) {
        let lefts = self.lefts(now);
        let length = self.length(REORDER);
        for ((place, left), drawn) in self.places.iter_mut().zip(lefts).zip(drawn) {
            place.shift.start(drawn - left, 0.0, now, length);
        }
    }
}

fn ease(progress: f64) -> f64 {
    let (x1, y1, x2, y2) = (0.25, 0.1, 0.25, 1.0);
    let curve = |t: f64, a: f64, b: f64| {
        3.0 * (1.0 - t).powi(2) * t * a + 3.0 * (1.0 - t) * t * t * b + t.powi(3)
    };
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..32 {
        let mid = (low + high) / 2.0;
        if curve(mid, x1, x2) < progress {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve((low + high) / 2.0, y1, y2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn near(value: f64, expected: f64) -> bool {
        (value - expected).abs() < 1e-6
    }

    fn weights(moves: &Moves, now: Instant) -> Vec<(Option<usize>, f64)> {
        moves
            .slots(now)
            .iter()
            .map(|slot| (slot.tab, (slot.weight * 100.0).round() / 100.0))
            .collect()
    }

    fn sized(count: usize, now: Instant) -> Moves {
        let mut moves = Moves::default();
        moves.reset(count, now);
        moves.set_widths(&vec![100; count], false, now);
        moves
    }

    fn advances(moves: &Moves, now: Instant) -> Vec<f64> {
        moves
            .slots(now)
            .iter()
            .map(|slot| (slot.advance * 100.0).round() / 100.0)
            .collect()
    }

    fn shifts(moves: &Moves, now: Instant) -> Vec<f64> {
        moves
            .slots(now)
            .iter()
            .map(|slot| (slot.shift * 100.0).round() / 100.0)
            .collect()
    }

    // Exercises the curves of the motions.
    // Simulates the start, the middle and the end of a motion.
    #[test]
    fn eases_as_css_and_chrome() {
        // The curve of the tabs starts at 0 and ends at 1, and is past 80%
        // halfway, as cubic-bezier(0.25, 0.1, 0.25, 1.0) is.
        assert!(near(Curve::Ease.at(0.0), 0.0));
        assert!(near(Curve::Ease.at(1.0), 1.0));
        assert!((Curve::Ease.at(0.5) - 0.8024).abs() < 1e-3);
        // The curve of the turn is Chrome's ease-out, 1 - (1 - t)^2.
        assert!(near(Curve::EaseOut.at(0.0), 0.0));
        assert!(near(Curve::EaseOut.at(0.5), 0.75));
        assert!(near(Curve::EaseOut.at(1.0), 1.0));
    }

    // Exercises a tab that opens.
    // Simulates a second tab opened next to the first, and the frames of
    // its 200 ms.
    #[test]
    fn grows_a_new_tab_in_200_ms() {
        let start = Instant::now();
        let mut moves = Moves::default();
        moves.reset(1, start);
        moves.opened(1, start);
        // The new tab starts with no width and has all of it at the end.
        assert_eq!(weights(&moves, start), [(Some(0), 1.0), (Some(1), 0.0)]);
        assert!(moves.step(start + ms(100)));
        let half = weights(&moves, start + ms(100))[1].1;
        assert!(half > 0.5 && half < 1.0);
        // The step at the end still reports the motion, so that the loop
        // draws its last frame, and the next one does not.
        assert!(moves.step(start + OPEN));
        assert!(!moves.step(start + OPEN));
        assert_eq!(
            weights(&moves, start + OPEN),
            [(Some(0), 1.0), (Some(1), 1.0)]
        );
    }

    // Exercises a tab that closes.
    // Simulates the second of three tabs closed, and the frames of its
    // 200 ms.
    #[test]
    fn closes_the_gap_of_a_closed_tab_in_200_ms() {
        let start = Instant::now();
        let mut moves = Moves::default();
        moves.reset(3, start);
        moves.closed(1, start);
        // The closed tab leaves a gap of its width, and the third tab is
        // the second one now.
        assert_eq!(
            weights(&moves, start),
            [(Some(0), 1.0), (None, 1.0), (Some(1), 1.0)]
        );
        // The gap closes, and goes once it has.
        assert!(moves.step(start + ms(100)));
        assert!(moves.step(start + CLOSE));
        assert!(!moves.step(start + CLOSE));
        assert_eq!(
            weights(&moves, start + CLOSE),
            [(Some(0), 1.0), (Some(1), 1.0)]
        );
    }

    // Exercises the tabs without motion.
    // Simulates reduced motion and animations turned off while tabs open,
    // close and move.
    #[test]
    fn moves_at_once_without_motion() {
        let start = Instant::now();
        for motion in [Motion::Reduced, Motion::Off] {
            let mut moves = Moves::default();
            moves.set_motion(motion);
            moves.reset(2, start);
            // Every change takes its end at once.
            moves.opened(2, start);
            moves.closed(0, start);
            moves.moved(0, 1, start);
            // The first step reports the ends, so that the loop draws them.
            assert!(moves.step(start));
            assert!(!moves.step(start));
            assert_eq!(weights(&moves, start), [(Some(0), 1.0), (Some(1), 1.0)]);
            assert_eq!(shifts(&moves, start), [0.0, 0.0]);
        }
    }

    // Exercises the turn of the descender of the tab-list button.
    // Simulates the tab list opened, the frames of the 300 ms of its turn,
    // and the list closed a second later.
    #[test]
    fn turns_the_descender_in_300_ms() {
        let start = Instant::now();
        let mut moves = Moves::default();
        // At rest the descender has not turned, and a closed list starts
        // nothing.
        assert!(!moves.turn_to(false, start));
        assert_eq!(moves.turn(start), 0.0);
        // Opening the list turns it, and saying so again changes nothing;
        // halfway it is three quarters of the way.
        assert!(moves.turn_to(true, start));
        assert!(!moves.turn_to(true, start + ms(10)));
        assert!(moves.step(start + ms(150)));
        assert!(near(moves.turn(start + ms(150)), 0.75));
        // The step at the end still reports the turn, so that the loop
        // draws its last frame, and the next one does not.
        assert!(moves.step(start + TURN));
        assert!(!moves.step(start + TURN));
        assert_eq!(moves.turn(start + TURN), 1.0);
        // Closing the list turns it back the same way.
        let closed = start + ms(1000);
        assert!(moves.turn_to(false, closed));
        assert!(near(moves.turn(closed + ms(150)), 0.25));
        assert_eq!(moves.turn(closed + TURN), 0.0);
    }

    // Exercises a turn that reverses.
    // Simulates the tab list closed 150 ms after it opened.
    #[test]
    fn turns_the_descender_back_from_where_it_is() {
        let start = Instant::now();
        let mut moves = Moves::default();
        moves.turn_to(true, start);
        let closed = start + ms(150);
        moves.turn_to(false, closed);
        // The turn back starts at three quarters of the way and takes
        // 300 ms on the same curve.
        assert!(near(moves.turn(closed), 0.75));
        assert!(near(moves.turn(closed + ms(150)), 0.75 * 0.25));
        assert_eq!(moves.turn(closed + TURN), 0.0);
    }

    // Exercises the turn without motion.
    // Simulates reduced motion and animations turned off while the tab
    // list opens.
    #[test]
    fn turns_the_descender_at_once_without_motion() {
        let start = Instant::now();
        for motion in [Motion::Reduced, Motion::Off] {
            let mut moves = Moves::default();
            moves.set_motion(motion);
            assert!(moves.turn_to(true, start));
            assert_eq!(moves.turn(start), 1.0);
            // The first step reports the end, so that the loop draws it.
            assert!(moves.step(start));
            assert!(!moves.step(start));
        }
    }

    // Exercises the widths that the tab bar gives.
    // Simulates the widths of two tabs, the same widths again, a new width
    // for the second, and a third tab that opens.
    #[test]
    fn sets_the_widths_of_the_tabs() {
        let start = Instant::now();
        let mut moves = Moves::default();
        moves.reset(2, start);
        // Tabs have no width until the bar gives theirs, which they take at
        // once; the same widths change nothing.
        assert_eq!(advances(&moves, start), [0.0, 0.0]);
        assert!(moves.set_widths(&[46, 238], false, start));
        assert_eq!(advances(&moves, start), [46.0, 238.0]);
        assert!(!moves.set_widths(&[46, 238], false, start));
        assert!(moves.set_widths(&[46, 100], false, start));
        assert_eq!(advances(&moves, start), [46.0, 100.0]);
        // A new tab takes its width at once and grows into it.
        moves.opened(2, start);
        assert!(moves.set_widths(&[46, 100, 60], true, start));
        assert_eq!(advances(&moves, start), [46.0, 100.0, 60.0]);
        assert_eq!(weights(&moves, start)[2], (Some(2), 0.0));
    }

    // Exercises a tab whose title changes its width.
    // Simulates the second of two tabs widened by its new title, and the
    // frames of its 200 ms.
    #[test]
    fn moves_a_tab_to_a_new_width_in_200_ms() {
        let start = Instant::now();
        let mut moves = sized(2, start);
        assert!(moves.set_widths(&[100, 150], true, start));
        // The tab starts at its old width and has the new one at the end,
        // on the curve of a tab that opens.
        assert_eq!(advances(&moves, start), [100.0, 100.0]);
        assert!(moves.step(start + ms(100)));
        let half = advances(&moves, start + ms(100))[1];
        assert!(half > 125.0 && half < 150.0);
        // The step at the end still reports the motion, and the next one
        // does not.
        assert!(moves.step(start + OPEN));
        assert!(!moves.step(start + OPEN));
        assert_eq!(advances(&moves, start + OPEN), [100.0, 150.0]);
    }

    // Exercises widths that change at once.
    // Simulates widths that a change of the scale, the fonts or the bar
    // gives, then a new title with reduced motion.
    #[test]
    fn sets_widths_at_once_without_animation_or_motion() {
        let start = Instant::now();
        let mut moves = sized(2, start);
        // Widths that the bar gives without animation come at once, and
        // the first step reports them, so that the loop draws them.
        assert!(moves.set_widths(&[100, 150], false, start));
        assert_eq!(advances(&moves, start), [100.0, 150.0]);
        assert!(moves.step(start));
        assert!(!moves.step(start));
        // With reduced motion a new title sets the width at once too.
        moves.set_motion(Motion::Reduced);
        assert!(moves.set_widths(&[60, 150], true, start));
        assert_eq!(advances(&moves, start), [60.0, 150.0]);
    }

    // Exercises a title that changes during a drag.
    // Simulates a new width for the second of three tabs while the first
    // is dragged, then the drop.
    #[test]
    fn holds_the_widths_during_a_drag() {
        let start = Instant::now();
        let mut moves = sized(3, start);
        moves.start_drag(0, 0.0);
        // The width waits while the drag lasts.
        assert!(!moves.set_widths(&[100, 150, 100], true, start));
        assert_eq!(advances(&moves, start + OPEN), [100.0, 100.0, 100.0]);
        // After the drop it moves to the new width.
        assert_eq!(moves.end_drag(start), None);
        assert!(moves.set_widths(&[100, 150, 100], true, start));
        assert_eq!(advances(&moves, start + OPEN), [100.0, 150.0, 100.0]);
    }

    // Exercises a tab that the keys move.
    // Simulates the second of three tabs moved to the right.
    #[test]
    fn slides_a_moved_tab_into_its_place() {
        let start = Instant::now();
        let mut moves = sized(3, start);
        moves.moved(1, 2, start);
        // The moved tab starts where it was, a tab left of its new place,
        // and the tab it passed a tab right of its own; both slide in.
        assert_eq!(shifts(&moves, start), [0.0, 100.0, -100.0]);
        assert!(moves.step(start + ms(125)));
        assert!(moves.step(start + REORDER));
        assert!(!moves.step(start + REORDER));
        assert_eq!(shifts(&moves, start + REORDER), [0.0, 0.0, 0.0]);
    }

    // Exercises a drag of a tab.
    // Simulates the first of three tabs 100 px wide dragged right, a
    // little, half a tab, past the middle of the second, then to the end,
    // and dropped back over the second.
    #[test]
    fn reorders_the_tabs_as_a_drag_covers_their_middles() {
        let start = Instant::now();
        let mut moves = sized(3, start);
        moves.start_drag(0, 0.0);
        // A little to the right, the dragged tab still covers its own
        // middle first, and nothing moves.
        moves.drag_to(40.0, start);
        assert_eq!(shifts(&moves, start + REORDER), [0.0, 0.0, 0.0]);
        // Half a tab to the right, it covers its own middle still.
        moves.drag_to(50.0, start);
        assert_eq!(shifts(&moves, start + REORDER), [0.0, 0.0, 0.0]);
        // Past the middle of the second tab, the second slides left into
        // its place, and the drop goes there.
        moves.drag_to(60.0, start);
        assert_eq!(shifts(&moves, start + REORDER), [0.0, -100.0, 0.0]);
        // At the end the third slides too.
        moves.drag_to(200.0, start + REORDER);
        assert_eq!(shifts(&moves, start + 2 * REORDER), [0.0, -100.0, -100.0]);
        assert_eq!(moves.dragged(), Some((0, 200.0)));
        // Back over the second, the third slides back, and the release
        // drops the tab second: the tabs swap, and the dropped tab slides
        // from where the pointer left it into its place.
        let back = start + 2 * REORDER;
        moves.drag_to(60.0, back);
        let end = back + REORDER;
        assert_eq!(moves.end_drag(end), Some((0, 1)));
        assert_eq!(moves.dragged(), None);
        assert_eq!(shifts(&moves, end), [0.0, -40.0, 0.0]);
        assert!(moves.step(end + REORDER));
        assert!(!moves.step(end + REORDER));
        // A drag that drops a tab where it was reorders nothing.
        moves.start_drag(1, 100.0);
        moves.drag_to(110.0, end + REORDER);
        assert_eq!(moves.end_drag(end + REORDER), None);
    }

    // Exercises a drag over tabs of different widths.
    // Simulates tabs of 50, 200 and 100 px, the narrow first one dragged
    // right over the middles of the other two and dropped last, then the
    // wide one, now first, dragged right over the middle of the next.
    #[test]
    fn reorders_tabs_of_different_widths() {
        let start = Instant::now();
        let mut moves = Moves::default();
        moves.reset(3, start);
        moves.set_widths(&[50, 200, 100], false, start);
        moves.start_drag(0, 0.0);
        // The middle of the second tab lies at 150 px: the dragged tab
        // covers it from 101 px on, and the second slides left by the
        // width of the dragged one.
        moves.drag_to(100.0, start);
        assert_eq!(shifts(&moves, start + REORDER), [0.0, 0.0, 0.0]);
        moves.drag_to(101.0, start);
        assert_eq!(shifts(&moves, start + REORDER), [0.0, -50.0, 0.0]);
        // The middle of the third lies at 300 px.
        moves.drag_to(260.0, start);
        assert_eq!(shifts(&moves, start + REORDER), [0.0, -50.0, -50.0]);
        assert_eq!(moves.end_drag(start + REORDER), Some((0, 2)));
        assert!(moves.step(start + 2 * REORDER));
        // The wide tab, now the first, covers its own middle, at 100 px,
        // until it passes it; then it covers the middle of the second, at
        // 250 px, which slides left by the 200 px of the wide tab.
        let later = start + 2 * REORDER;
        moves.start_drag(0, 0.0);
        moves.drag_to(100.0, later);
        assert_eq!(shifts(&moves, later + REORDER), [0.0, 0.0, 0.0]);
        moves.drag_to(101.0, later);
        assert_eq!(shifts(&moves, later + REORDER), [0.0, -200.0, 0.0]);
    }

    // Exercises a drag over the gap of a closed tab.
    // Simulates the first of three tabs dragged over the gap that the
    // second leaves while it closes.
    #[test]
    fn keeps_the_drop_while_a_drag_covers_no_middle() {
        let start = Instant::now();
        let mut moves = sized(3, start);
        moves.closed(1, start);
        moves.start_drag(0, 0.0);
        // Over the gap the dragged tab covers no middle, so the drop stays
        // where it was, and nothing moves.
        moves.drag_to(100.0, start);
        assert_eq!(shifts(&moves, start + REORDER), [0.0, 0.0, 0.0]);
        assert_eq!(moves.end_drag(start), None);
    }

    // Exercises a tab that opens or closes during a drag.
    // Simulates the shell of another tab exiting while a tab is dragged.
    #[test]
    fn ends_a_drag_when_a_tab_closes() {
        let start = Instant::now();
        let mut moves = sized(3, start);
        moves.start_drag(0, 0.0);
        moves.drag_to(60.0, start);
        // The drag ends without a drop, and the tabs slide back.
        moves.closed(2, start + ms(50));
        assert_eq!(moves.dragged(), None);
        assert_eq!(moves.end_drag(start + ms(50)), None);
        assert!(moves.step(start + ms(50) + REORDER));
        assert!(!moves.step(start + ms(50) + REORDER));
        assert_eq!(shifts(&moves, start + ms(50) + REORDER), [0.0, 0.0]);
    }
}
