use std::time::{Duration, Instant};

use rappel_linux::Desktop;
use rappel_vt::{CursorBlink, CursorShape, Snapshot};

const MIN_CYCLE: Duration = Duration::from_millis(50);
const MIN_TIMEOUT: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    line: u64,
    col: u16,
    shown: bool,
    shape: CursorShape,
    blink: CursorBlink,
}

impl Cursor {
    pub fn of(snapshot: &Snapshot) -> Cursor {
        let cursor = snapshot.cursor();
        Cursor {
            line: cursor.line,
            col: cursor.col,
            shown: cursor.shown,
            shape: cursor.shape,
            blink: cursor.blink,
        }
    }
}

pub struct Blink {
    enabled: bool,
    half: Duration,
    timeout: Duration,
    focused: bool,
    shown: bool,
    cursor: Option<Cursor>,
    since: Option<Instant>,
}

impl Blink {
    pub fn new(desktop: &Desktop) -> Blink {
        let mut blink = Blink {
            enabled: false,
            half: MIN_CYCLE,
            timeout: MIN_TIMEOUT,
            focused: false,
            shown: false,
            cursor: None,
            since: None,
        };
        blink.read(desktop);
        blink
    }

    pub fn set_desktop(&mut self, desktop: &Desktop, now: Instant) {
        let before = (self.enabled, self.half, self.timeout);
        self.read(desktop);
        if (self.enabled, self.half, self.timeout) != before {
            self.since = None;
            self.check(now);
        }
    }

    pub fn set_focus(&mut self, focused: bool, now: Instant) {
        if self.focused != focused {
            self.focused = focused;
            self.since = None;
            self.check(now);
        }
    }

    pub fn set_shown(&mut self, shown: bool, now: Instant) {
        if self.shown != shown {
            self.shown = shown;
            self.since = None;
            self.check(now);
        }
    }

    pub fn set_cursor(&mut self, cursor: Cursor, now: Instant) {
        if self.cursor != Some(cursor) {
            self.cursor = Some(cursor);
            self.check(now);
        }
    }

    pub fn key(&mut self, now: Instant) {
        if self.running(now) {
            self.since = Some(now);
        }
    }

    pub fn cursor_shown(&self, now: Instant) -> bool {
        match self.since {
            Some(since) if self.running(now) => self.toggles(since, now).is_multiple_of(2),
            _ => true,
        }
    }

    pub fn deadline(&self, now: Instant) -> Option<Instant> {
        let since = self.since.filter(|_| self.running(now))?;
        let next = self.toggles(since, now).saturating_add(1);
        Some(
            since
                + self
                    .half
                    .saturating_mul(u32::try_from(next).unwrap_or(u32::MAX)),
        )
    }

    fn read(&mut self, desktop: &Desktop) {
        self.enabled = desktop.cursor_blink;
        self.half = (desktop.cursor_blink_time / 2).max(MIN_CYCLE);
        self.timeout = desktop.cursor_blink_timeout.max(MIN_TIMEOUT);
    }

    fn blinks(&self) -> bool {
        let Some(cursor) = self.cursor else {
            return false;
        };
        let blinks = match cursor.blink {
            CursorBlink::Default => self.enabled,
            CursorBlink::On => true,
            CursorBlink::Off => false,
        };
        blinks && cursor.shown && self.focused && self.shown
    }

    fn check(&mut self, now: Instant) {
        if !self.blinks() {
            self.since = None;
        } else if !self.running(now) {
            self.since = Some(now);
        }
    }

    fn running(&self, now: Instant) -> bool {
        self.since
            .is_some_and(|since| self.toggles(since, now) < self.last_toggle())
    }

    fn toggles(&self, since: Instant, now: Instant) -> u128 {
        now.saturating_duration_since(since).as_nanos() / self.half.as_nanos().max(1)
    }

    fn last_toggle(&self) -> u128 {
        let toggles = self
            .timeout
            .as_nanos()
            .div_ceil(self.half.as_nanos().max(1));
        (toggles + toggles % 2).max(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn cursor(line: u64, col: u16, blink: CursorBlink) -> Cursor {
        Cursor {
            line,
            col,
            shown: true,
            shape: CursorShape::Block,
            blink,
        }
    }

    fn blinking(start: Instant) -> Blink {
        let mut blink = Blink::new(&Desktop::default());
        blink.set_shown(true, start);
        blink.set_focus(true, start);
        blink.set_cursor(cursor(1, 0, CursorBlink::Default), start);
        blink
    }

    // Exercises the cycle and the timeout of the blinking.
    // Simulates GNOME's defaults from the moment the band takes the focus:
    // the cursor shows for half a cycle and goes for the other half, and
    // stops shown at the first shown phase once 10 s have passed, as VTE
    // stops it.
    #[test]
    fn blinks_until_the_timeout_as_vte_does() {
        let start = Instant::now();
        let blink = blinking(start);
        // Shown at first, gone after half a cycle, back after a cycle.
        assert!(blink.cursor_shown(start));
        assert_eq!(blink.deadline(start), Some(start + ms(600)));
        assert!(!blink.cursor_shown(start + ms(600)));
        assert!(blink.cursor_shown(start + ms(1200)));
        assert_eq!(blink.deadline(start + ms(1300)), Some(start + ms(1800)));
        // At 10.2 s the timeout has passed, but the cursor goes, so the
        // blinking goes on until it shows again at 10.8 s.
        assert!(!blink.cursor_shown(start + ms(10_300)));
        assert_eq!(blink.deadline(start + ms(10_300)), Some(start + ms(10_800)));
        // From then on it stays, and nothing is due.
        assert!(blink.cursor_shown(start + ms(10_800)));
        assert!(blink.cursor_shown(start + ms(11_400)));
        assert_eq!(blink.deadline(start + ms(10_800)), None);
    }

    // Exercises what starts the blinking again.
    // Simulates a key press while the cursor is gone, a move of the cursor
    // while it blinks, which changes nothing, a key press once the
    // blinking has stopped, which changes nothing either, a move then, and
    // once the blinking has stopped again, a change of the shape alone.
    #[test]
    fn starts_again_on_a_key_and_on_a_move() {
        let start = Instant::now();
        let mut blink = blinking(start);
        // A key press while the cursor is gone shows it, for a whole half
        // cycle.
        blink.key(start + ms(700));
        assert!(blink.cursor_shown(start + ms(700)));
        assert!(blink.cursor_shown(start + ms(1200)));
        assert!(!blink.cursor_shown(start + ms(1300)));
        // A move while it blinks keeps the phase.
        blink.set_cursor(cursor(1, 1, CursorBlink::Default), start + ms(1400));
        assert!(!blink.cursor_shown(start + ms(1400)));
        // Once it has stopped, a key press does not start it again.
        let stopped = start + ms(20_000);
        blink.key(stopped);
        assert_eq!(blink.deadline(stopped), None);
        // A move does, from the shown phase.
        blink.set_cursor(cursor(2, 0, CursorBlink::Default), stopped);
        assert_eq!(blink.deadline(stopped), Some(stopped + ms(600)));
        assert!(!blink.cursor_shown(stopped + ms(600)));
        // So does a bar in place of the block.
        let again = stopped + ms(20_000);
        let bar = Cursor {
            shape: CursorShape::Bar,
            ..cursor(2, 0, CursorBlink::Default)
        };
        blink.set_cursor(bar, again);
        assert_eq!(blink.deadline(again), Some(again + ms(600)));
    }

    // Exercises what counts as a move of the cursor in a terminal.
    // Simulates a shell with lines in the scrollback, a view scrolled back
    // past the cursor and down again, a line feed, and DECSCUSR.
    #[test]
    fn takes_the_moves_from_the_screen_not_the_view() {
        let mut terminal = rappel_vt::Terminal::new(5, 2);
        let mut snapshot = Snapshot::default();
        let mut cursor = |terminal: &mut rappel_vt::Terminal| {
            terminal.snapshot(&mut snapshot);
            Cursor::of(&snapshot)
        };
        terminal.advance(b"a\r\nb\r\nc\r\nd\r\ne");
        let before = cursor(&mut terminal);
        // A scroll of the view, past the cursor and back, is no move.
        terminal.scroll_view_up(3);
        assert_eq!(cursor(&mut terminal), before);
        terminal.scroll_view_to_bottom();
        assert_eq!(cursor(&mut terminal), before);
        // A line feed is, and so is a new shape.
        terminal.advance(b"\r\n");
        let fed = cursor(&mut terminal);
        assert_ne!(fed, before);
        terminal.advance(b"\x1b[5 q");
        assert_ne!(cursor(&mut terminal), fed);
    }

    // Exercises when the cursor blinks at all.
    // Simulates the focus going and coming back, the band hiding, a hidden
    // cursor, the blinking styles of DECSCUSR against the desktop's
    // setting, and a change of that setting.
    #[test]
    fn blinks_only_with_the_focus_and_as_the_styles_ask() {
        let start = Instant::now();
        let mut blink = blinking(start);
        // Without the focus the cursor stays, and the focus starts the
        // cycle over.
        blink.set_focus(false, start + ms(700));
        assert!(blink.cursor_shown(start + ms(700)));
        assert_eq!(blink.deadline(start + ms(700)), None);
        blink.set_focus(true, start + ms(1000));
        assert_eq!(blink.deadline(start + ms(1000)), Some(start + ms(1600)));
        // A band that hides stops it.
        blink.set_shown(false, start + ms(1100));
        assert_eq!(blink.deadline(start + ms(1100)), None);
        blink.set_shown(true, start + ms(1200));
        // A hidden cursor does not blink.
        let hidden = Cursor {
            shown: false,
            ..cursor(1, 0, CursorBlink::Default)
        };
        blink.set_cursor(hidden, start + ms(1300));
        assert_eq!(blink.deadline(start + ms(1300)), None);
        // Without the desktop's blinking, DECSCUSR 1, 3 and 5 still blink,
        // and the default style does not.
        let steady = Desktop {
            cursor_blink: false,
            ..Desktop::default()
        };
        blink.set_desktop(&steady, start + ms(1400));
        blink.set_cursor(cursor(1, 0, CursorBlink::Default), start + ms(1400));
        assert_eq!(blink.deadline(start + ms(1400)), None);
        blink.set_cursor(cursor(1, 0, CursorBlink::On), start + ms(1500));
        assert!(blink.deadline(start + ms(1500)).is_some());
        // With it, DECSCUSR 2, 4 and 6 never blink.
        blink.set_desktop(&Desktop::default(), start + ms(1600));
        blink.set_cursor(cursor(1, 0, CursorBlink::Off), start + ms(1600));
        assert_eq!(blink.deadline(start + ms(1600)), None);
        // A shorter cycle of the desktop starts over with its own length.
        let quick = Desktop {
            cursor_blink_time: ms(400),
            ..Desktop::default()
        };
        blink.set_cursor(cursor(1, 0, CursorBlink::Default), start + ms(1700));
        blink.set_desktop(&quick, start + ms(1800));
        assert_eq!(blink.deadline(start + ms(1800)), Some(start + ms(2000)));
    }

    // Exercises the shortest cycle and timeout, as VTE bounds them.
    // Simulates a cycle of 20 ms and a timeout of 0 s, both below the
    // 50 ms that VTE keeps at least.
    #[test]
    fn bounds_the_cycle_and_the_timeout() {
        let start = Instant::now();
        let mut blink = blinking(start);
        let short = Desktop {
            cursor_blink_time: ms(20),
            cursor_blink_timeout: Duration::ZERO,
            ..Desktop::default()
        };
        blink.set_desktop(&short, start);
        // Half a cycle takes 50 ms, and the blinking stops after one
        // whole cycle.
        assert_eq!(blink.deadline(start), Some(start + ms(50)));
        assert!(!blink.cursor_shown(start + ms(50)));
        assert_eq!(blink.deadline(start + ms(50)), Some(start + ms(100)));
        assert_eq!(blink.deadline(start + ms(100)), None);
    }
}
