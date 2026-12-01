use std::{
    ffi::OsString,
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use rustix::time::{ClockId, clock_gettime};

use crate::{Area, Client, Error, Frame, Session, Window, errors::kind::*};

const KEYS: [u32; 2] = [30, 48];
const KEY_LEFTCTRL: u32 = 29;
const KEY_D: u32 = 32;
const SETTLE: Duration = Duration::from_secs(1);
const QUIET: Duration = Duration::from_millis(300);
const STRIP: i32 = 32;
const POLL: Duration = Duration::from_millis(100);
const LOG_POLL: Duration = Duration::from_millis(1);
const READY: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subject {
    pub name: String,
    pub program: PathBuf,
    pub cat: Workload,
    pub flood: Workload,
    pub app_id: String,
    pub typed: Typed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workload {
    pub args: Vec<OsString>,
    pub env: Vec<(&'static str, OsString)>,
    pub then: Option<Then>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Then {
    pub args: Vec<OsString>,
    pub after: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    Middle,
    TopHalf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Runs {
    pub starts: usize,
    pub keys: usize,
    pub exits: usize,
    pub gap: Duration,
    pub pause: Duration,
    pub flood: Duration,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub starts: Vec<i64>,
    pub latencies: Vec<i64>,
    pub exits: Vec<i64>,
    pub intervals: Vec<i64>,
    pub missed: usize,
    pub idle: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub min: i64,
    pub median: i64,
    pub p95: i64,
    pub max: i64,
}

pub fn measure(session: &mut Session, subject: &Subject, runs: &Runs) -> Result<Report, Error> {
    let mut report = Report::default();
    let screen = session.frame()?;
    let bounds = (screen.width, screen.height);
    let mut client = spawn(session, subject, &subject.cat)?;
    let window = focused(session, &mut client, subject)?;
    thread::sleep(SETTLE);
    close(session, client, subject)?;
    for _ in 0..runs.starts {
        thread::sleep(runs.pause);
        let area = window_area(&window, bounds);
        report.starts.push(start(session, subject, area)?);
    }
    let mut client = spawn(session, subject, &subject.cat)?;
    let window = focused(session, &mut client, subject)?;
    thread::sleep(SETTLE);
    let recording = session.record(typed_area(&window, subject.typed, bounds))?;
    thread::sleep(QUIET);
    let mut stamps = Vec::with_capacity(runs.keys);
    for &key in KEYS.iter().cycle().take(runs.keys) {
        stamps.push(monotonic());
        session.press_key(key)?;
        thread::sleep(runs.gap);
    }
    let frames = recording.stop()?;
    close(session, client, subject)?;
    let mut late = false;
    for (index, &sent) in stamps.iter().enumerate() {
        let next = stamps.get(index + 1).copied().unwrap_or(i64::MAX);
        let shown = first_change(&frames, sent).filter(|frame| frame.pts < next);
        match shown {
            Some(frame) if !late => report.latencies.push(frame.pts - sent),
            _ => report.missed += 1,
        }
        late = shown.is_none();
    }
    let before = stamps.first().copied().unwrap_or(i64::MAX);
    report.idle = frames
        .windows(2)
        .filter(|pair| pair[1].pts < before && pair[0].pixels != pair[1].pixels)
        .count();
    if !runs.flood.is_zero() {
        report.intervals = pacing(session, subject, runs.flood, bounds)?;
    }
    for _ in 0..runs.exits {
        report
            .exits
            .push(exit(session, subject, runs.pause, bounds)?);
    }
    Ok(report)
}

pub fn run_to_end(
    session: &mut Session,
    subject: &Subject,
    workload: &Workload,
    timeout: Duration,
) -> Result<(), Error> {
    let mut client = spawn(session, subject, workload)?;
    let deadline = Instant::now() + timeout;
    while !client.has_exited() {
        if Instant::now() >= deadline {
            tracing::warn!(
                name = subject.name,
                ?timeout,
                "the client did not end in time"
            );
            close(session, client, subject)?;
            return NOT_ENDED.into();
        }
        thread::sleep(POLL);
    }
    gone(session, subject)
}

pub fn summary(values: &[i64]) -> Option<Summary> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let last = sorted.len().checked_sub(1)?;
    let at = |quantile: f64| sorted[(last as f64 * quantile).round() as usize];
    Some(Summary {
        min: sorted[0],
        median: at(0.5),
        p95: at(0.95),
        max: sorted[last],
    })
}

fn start(session: &mut Session, subject: &Subject, area: Area) -> Result<i64, Error> {
    let recording = session.record(area)?;
    thread::sleep(QUIET);
    let mut first = None;
    let sent = monotonic();
    let mut client = spawn(session, subject, &subject.cat)?;
    recording.wait_for("the window to show", |frame| {
        frame.pixels != *first.get_or_insert_with(|| frame.pixels.clone())
    })?;
    let frames = recording.stop()?;
    let shown = first_change(&frames, sent).map(|frame| frame.pts - sent);
    focused(session, &mut client, subject)?;
    close(session, client, subject)?;
    shown.ok_or_else(|| {
        tracing::warn!(
            name = subject.name,
            "no frame after the spawn shows the window"
        );
        NO_FRAME.into()
    })
}

fn pacing(
    session: &mut Session,
    subject: &Subject,
    time: Duration,
    bounds: (u32, u32),
) -> Result<Vec<i64>, Error> {
    let mut client = spawn(session, subject, &subject.flood)?;
    let window = focused(session, &mut client, subject)?;
    thread::sleep(SETTLE);
    let recording = session.record(strip_area(&window, bounds))?;
    thread::sleep(time);
    let frames = recording.stop()?;
    close(session, client, subject)?;
    Ok(intervals(&frames))
}

fn exit(
    session: &mut Session,
    subject: &Subject,
    pause: Duration,
    bounds: (u32, u32),
) -> Result<i64, Error> {
    let mut client = spawn(session, subject, &subject.cat)?;
    let window = focused(session, &mut client, subject)?;
    thread::sleep(SETTLE.max(pause));
    let recording = session.record(window_area(&window, bounds))?;
    thread::sleep(QUIET);
    session.hold_key(KEY_LEFTCTRL)?;
    let sent = monotonic();
    session.press_key(KEY_D)?;
    session.release_key(KEY_LEFTCTRL)?;
    gone(session, subject)?;
    thread::sleep(QUIET);
    let frames = recording.stop()?;
    close(session, client, subject)?;
    left(&frames, sent)
        .map(|frame| frame.pts - sent)
        .ok_or_else(|| {
            tracing::warn!(
                name = subject.name,
                "no frame after the key shows the window gone"
            );
            NO_FRAME.into()
        })
}

fn spawn(session: &Session, subject: &Subject, workload: &Workload) -> Result<Client, Error> {
    let mut client = session.spawn_with_env(
        &subject.name,
        &subject.program,
        &workload.args,
        workload.env.clone(),
    )?;
    let Some(then) = &workload.then else {
        return Ok(client);
    };
    let log = session.dir().join("log").join(&subject.name);
    let deadline = Instant::now() + READY;
    while !fs::read_to_string(&log).is_ok_and(|text| text.contains(then.after)) {
        if client.has_exited() {
            tracing::warn!(name = subject.name, "the client exited");
            return EXITED.into();
        }
        if Instant::now() >= deadline {
            tracing::warn!(
                name = subject.name,
                after = then.after,
                "the client did not log the line in time"
            );
            return NOT_READY.into();
        }
        thread::sleep(LOG_POLL);
    }
    let name = format!("{}-then", subject.name);
    let mut next =
        session.spawn_with_env(&name, &subject.program, &then.args, workload.env.clone())?;
    while !next.has_exited() {
        if Instant::now() >= deadline {
            tracing::warn!(name, "the command after the client did not end in time");
            return THEN_FAILED.into();
        }
        thread::sleep(LOG_POLL);
    }
    match next.exit_status() {
        Some(status) if status.success() => Ok(client),
        status => {
            tracing::warn!(name, ?status, "the command after the client failed");
            THEN_FAILED.into()
        }
    }
}

fn focused(session: &mut Session, client: &mut Client, subject: &Subject) -> Result<Window, Error> {
    session.wait_for("the client to get the focus", |session| {
        if client.has_exited() {
            tracing::warn!(name = subject.name, "the client exited");
            return EXITED.into();
        }
        Ok(session
            .windows()?
            .into_iter()
            .find(|window| window.app_id == subject.app_id && window.focused))
    })
}

fn close(session: &mut Session, client: Client, subject: &Subject) -> Result<(), Error> {
    drop(client);
    gone(session, subject)
}

fn gone(session: &mut Session, subject: &Subject) -> Result<(), Error> {
    session.wait_for("the client to close", |session| {
        let windows = session.windows()?;
        Ok((!windows.iter().any(|window| window.app_id == subject.app_id)).then_some(()))
    })
}

fn window_area(window: &Window, bounds: (u32, u32)) -> Area {
    area((window.x, window.y, window.width, window.height), bounds)
}

fn typed_area(window: &Window, typed: Typed, bounds: (u32, u32)) -> Area {
    let (x, y, width, height) = (window.x, window.y, window.width, window.height);
    let rect = match typed {
        Typed::Middle => (x + width / 2 - 8, y + height / 2 - 8, 16, 16),
        Typed::TopHalf => (x, y, width, height / 2),
    };
    area(rect, bounds)
}

fn strip_area(window: &Window, bounds: (u32, u32)) -> Area {
    let middle = window.y + window.height / 4;
    area((window.x, middle - STRIP / 2, window.width, STRIP), bounds)
}

fn area((x, y, width, height): (i32, i32, i32, i32), (right, bottom): (u32, u32)) -> Area {
    let clamp = |value: i32, limit: u32| value.clamp(0, limit as i32) as u32;
    let (left, top) = (clamp(x, right - 1), clamp(y, bottom - 1));
    Area {
        x: left,
        y: top,
        width: (clamp(x + width, right) - left).max(1),
        height: (clamp(y + height, bottom) - top).max(1),
    }
}

pub fn monotonic() -> i64 {
    let now = clock_gettime(ClockId::Monotonic);
    now.tv_sec * 1_000_000_000 + now.tv_nsec
}

fn left(frames: &[Frame], after: i64) -> Option<&Frame> {
    let last = frames.last()?;
    frames
        .iter()
        .find(|frame| frame.pts >= after && frame.pixels == last.pixels)
}

fn intervals(frames: &[Frame]) -> Vec<i64> {
    let changes: Vec<i64> = frames
        .windows(2)
        .filter(|pair| pair[0].pixels != pair[1].pixels)
        .map(|pair| pair[1].pts)
        .collect();
    changes.windows(2).map(|pair| pair[1] - pair[0]).collect()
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

    // Exercises finding the frame that shows a window gone.
    // Simulates a recording of a window that changes after a key, then
    // leaves, which shows the desktop of the first frame again.
    #[test]
    fn finds_the_first_frame_that_shows_the_window_gone() {
        let frames = [
            frame(10, 1),
            frame(20, 2),
            frame(30, 3),
            frame(40, 1),
            frame(50, 1),
        ];
        // A key sent at 15 shows the window gone at 40, the first frame
        // after it that matches the last one, which the desktop fills.
        assert_eq!(left(&frames, 15).map(|frame| frame.pts), Some(40));
        // A key sent at 5 compares the frame at 10 too, which held the
        // desktop before the window showed.
        assert_eq!(left(&frames, 5).map(|frame| frame.pts), Some(10));
        // A key sent after the last frame finds none.
        assert_eq!(left(&frames, 55), None);
        // A recording without frames finds none.
        assert_eq!(left(&[], 0), None);
    }

    // Exercises the intervals of frame pacing.
    // Simulates a recording of a flood whose frames change at 10, 30 and
    // 40 ns, with a frame at 20 that repeats the one before it.
    #[test]
    fn times_the_frames_that_changed() {
        let frames = [
            frame(0, 1),
            frame(10, 2),
            frame(20, 2),
            frame(30, 3),
            frame(40, 4),
        ];
        // The frame at 20 changed nothing, so the change at 30 comes 20 ns
        // after the one at 10.
        assert_eq!(intervals(&frames), [20, 10]);
        // A single change gives no interval, and nor do no frames.
        assert!(intervals(&frames[..2]).is_empty());
        assert!(intervals(&[]).is_empty());
    }

    // Exercises the summary of a measurement.
    // Simulates twenty latencies, from 1 to 20 ns, given out of order, and
    // a measurement without values.
    #[test]
    fn summarizes_values_by_their_rank() {
        // The values sort before they are summarized.
        let values: Vec<i64> = (1..=20).rev().collect();
        // The median and the 95th percentile are the values at those ranks,
        // rounded to the nearest one.
        assert_eq!(
            summary(&values),
            Some(Summary {
                min: 1,
                median: 11,
                p95: 19,
                max: 20,
            })
        );
        // No values give no summary.
        assert_eq!(summary(&[]), None);
    }

    // Exercises the areas that a measurement records.
    // Simulates a 320x240 window at (100, 50) on a 1280x800 monitor, and
    // windows that reach past its top-left and bottom-right corners.
    #[test]
    fn records_where_the_window_shows_a_key() {
        let window = |x, y| Window {
            id: 1,
            app_id: String::new(),
            title: String::new(),
            x,
            y,
            width: 320,
            height: 240,
            focused: true,
            minimized: false,
        };
        let bounds = (1280, 800);
        let rect = |area: Area| (area.x, area.y, area.width, area.height);
        // The window, its middle and its top half.
        let inside = window(100, 50);
        assert_eq!(rect(window_area(&inside, bounds)), (100, 50, 320, 240));
        let typed = |typed| rect(typed_area(&inside, typed, bounds));
        assert_eq!(typed(Typed::Middle), (252, 162, 16, 16));
        assert_eq!(typed(Typed::TopHalf), (100, 50, 320, 120));
        // A strip 32 pixels high across the middle of its top half.
        assert_eq!(rect(strip_area(&inside, bounds)), (100, 94, 320, 32));
        // The parts of a window beyond the monitor are left out.
        let corner = |x, y| rect(window_area(&window(x, y), bounds));
        assert_eq!(corner(-20, -10), (0, 0, 300, 230));
        assert_eq!(corner(1000, 700), (1000, 700, 280, 100));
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
