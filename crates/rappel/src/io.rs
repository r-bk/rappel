use std::{
    ops::{Deref, DerefMut},
    os::fd::{AsFd, OwnedFd},
    panic::{self, AssertUnwindSafe},
    path::PathBuf,
    process::ExitStatus,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use parking_lot::{FairMutex, FairMutexGuard};
use rappel_pty::{Output, Shell, Size};
use rappel_vt::{
    Colors, CommandEnd, CommandState, Event, KeyEvent, PendingImage, PointerName, Snapshot,
    Terminal,
};
use rustix::{
    buffer::spare_capacity,
    event::{
        EventfdFlags, Timespec,
        epoll::{self, CreateFlags, EventData, EventFlags},
        eventfd,
    },
    io::Errno,
    process::{Pid, PidfdFlags, pidfd_open},
};

use crate::{
    Error,
    errors::kind::*,
    resume::{self, Watch},
};

const READ_SIZE: usize = 64 << 10;
const SLICE: usize = 1 << 10;
const HOLD: Duration = Duration::from_millis(4);
const READS_PER_WAKE: usize = 4;
const QUEUE_LIMIT: usize = 64 << 10;
const WAKE: u64 = 0;
const EXIT: u64 = 1;
const MASTER: u64 = 2;
const OWNER: u64 = 3;
const OWNER_GRACE: Duration = Duration::from_secs(2);
const HANG_UP_WAIT: Duration = Duration::from_secs(1);
const PANIC_VARIABLE: &str = "RAPPEL_IO_PANIC";

pub struct Io {
    shared: Arc<FairMutex<Shared>>,
    wake: Arc<OwnedFd>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub cols: u16,
    pub rows: u16,
    pub cell: (u16, u16),
}

impl Grid {
    pub fn terminal(self) -> Terminal {
        let mut terminal = Terminal::new(self.cols, self.rows);
        terminal.set_cell_size(self.cell.0, self.cell.1);
        terminal
    }
}

pub struct State {
    pub damaged: bool,
    pub tracking: bool,
    pub pointer: Option<PointerName>,
    pub events: Vec<Event>,
    pub exited: Option<ExitStatus>,
    pub gone: Option<u32>,
    pub finished: Option<Finished>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finished {
    pub end: CommandEnd,
    pub took: Duration,
}

struct Shared {
    terminal: Terminal,
    input: Vec<u8>,
    typing: Option<Typing>,
    size: Option<Size>,
    damaged: bool,
    printed: bool,
    woken: bool,
    visible: bool,
    exited: Option<ExitStatus>,
    owner: Option<Option<Watch>>,
    gone: Option<u32>,
    command: CommandState,
    since: Option<Instant>,
    finished: Option<Finished>,
    failed: Option<Error>,
    dropping: bool,
    closing: bool,
}

struct Typing {
    text: Vec<u8>,
    until: Instant,
    file: Option<PathBuf>,
    restored: Restored,
}

#[derive(Debug, Default)]
pub struct Restored {
    pub tab: usize,
    pub pane: usize,
    pub session: Option<String>,
}

impl Typing {
    fn give_up(self, reason: &str) {
        let Restored { tab, pane, session } = &self.restored;
        tracing::warn!(
            tab,
            pane,
            session = session.as_deref().map(tracing::field::display),
            reason,
            "rappel resumes nothing in a restored pane"
        );
    }
}

impl Drop for Typing {
    fn drop(&mut self) {
        if let Some(file) = &self.file
            && let Err(error) = std::fs::remove_file(file)
        {
            tracing::warn!(path = %file.display(), %error, "cannot remove the command of a resume that rappel does not type");
        }
    }
}

enum Ended {
    Exited(ExitStatus),
    Closed,
}

struct Locked<'a>(FairMutexGuard<'a, Shared>);

impl Deref for Locked<'_> {
    type Target = Shared;

    fn deref(&self) -> &Shared {
        &self.0
    }
}

impl DerefMut for Locked<'_> {
    fn deref_mut(&mut self) -> &mut Shared {
        &mut self.0
    }
}

impl Locked<'_> {
    fn bump(&mut self) {
        FairMutexGuard::bump(&mut self.0);
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        if thread::panicking() && self.0.failed.is_none() {
            self.0.failed = Some(PANICKED.into());
        }
    }
}

impl Shared {
    fn new(terminal: Terminal) -> Shared {
        Shared {
            terminal,
            input: Vec::new(),
            typing: None,
            size: None,
            damaged: true,
            printed: false,
            woken: false,
            visible: true,
            exited: None,
            owner: None,
            gone: None,
            command: CommandState::default(),
            since: None,
            finished: None,
            failed: None,
            dropping: false,
            closing: false,
        }
    }

    fn time_command(&mut self, now: Instant) -> bool {
        let command = self.terminal.command();
        if command == self.command {
            return false;
        }
        if command.started != self.command.started {
            self.since = Some(now);
        }
        self.command = command;
        let Some(end) = command.end else {
            return false;
        };
        let Some(since) = self.since.take() else {
            return false;
        };
        self.finished = Some(Finished {
            end,
            took: now.saturating_duration_since(since),
        });
        true
    }

    fn queue_replies(&mut self) -> bool {
        let before = self.input.len();
        self.terminal.take_replies(&mut self.input);
        if self.input.len() <= QUEUE_LIMIT {
            self.dropping = false;
            return self.input.len() > before;
        }
        self.input.truncate(before);
        if !self.dropping {
            self.dropping = true;
            tracing::info!("the shell reads no input, so rappel drops the replies of the terminal");
        }
        false
    }
}

impl Io {
    pub fn start(
        shell: Shell,
        terminal: Terminal,
        waker: impl Fn() + Send + 'static,
    ) -> Result<Io, Error> {
        Io::spawn(shell, terminal, waker, panic_trigger())
    }

    fn spawn(
        shell: Shell,
        terminal: Terminal,
        waker: impl Fn() + Send + 'static,
        trigger: Option<Vec<u8>>,
    ) -> Result<Io, Error> {
        let wake = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).map_err(|error| {
            tracing::warn!(%error, "cannot make an eventfd for the IO thread");
            NO_EVENTFD
        })?;
        let wake = Arc::new(wake);
        let shared = Arc::new(FairMutex::new(Shared::new(terminal)));
        let io = Io {
            shared: shared.clone(),
            wake: wake.clone(),
        };
        thread::Builder::new()
            .name("io".to_owned())
            .spawn(move || run(shell, &shared, &wake, (&waker, trigger.as_deref())))
            .map_err(|error| {
                tracing::warn!(%error, "cannot start the IO thread");
                NO_THREAD
            })?;
        Ok(io)
    }

    pub fn state(&self) -> Result<State, Error> {
        let mut shared = self.shared.lock();
        if let Some(error) = &shared.failed {
            return Err(error.kind().into());
        }
        let mut events = Vec::new();
        shared.terminal.take_events(&mut events);
        Ok(State {
            damaged: shared.damaged,
            tracking: shared.terminal.mouse_tracking(),
            pointer: shared.terminal.pointer_shape(),
            events,
            exited: shared.exited,
            gone: shared.gone.take(),
            finished: shared.finished.take(),
        })
    }

    pub fn send_key(&self, event: &KeyEvent) -> bool {
        self.update(|terminal, input| encode_key(terminal, event, input))
            .unwrap_or(false)
    }

    pub fn send_text(&self, text: &str) -> bool {
        self.update(|terminal, input| encode_text(terminal, text, input))
            .unwrap_or(false)
    }

    pub fn paste(&self, text: &str) -> bool {
        self.update(|terminal, input| encode_paste(terminal, text, input))
            .unwrap_or(false)
    }

    pub fn watch_owner(&self, owner: Option<Watch>) {
        let Some(mut shared) = self.usable() else {
            return;
        };
        shared.owner = Some(owner);
        drop(shared);
        self.notify();
    }

    pub fn type_at_prompt(
        &self,
        text: &str,
        until: Instant,
        file: Option<PathBuf>,
        restored: Restored,
    ) {
        let Some(mut shared) = self.usable() else {
            return;
        };
        shared.typing = Some(Typing {
            text: text.as_bytes().to_vec(),
            until,
            file,
            restored,
        });
        drop(shared);
        self.notify();
    }

    pub fn update<T>(&self, change: impl FnOnce(&mut Terminal, &mut Vec<u8>) -> T) -> Option<T> {
        let mut shared = self.usable()?;
        let Shared {
            terminal, input, ..
        } = &mut *shared;
        let before = input.len();
        let result = change(terminal, input);
        let sent = input.len() > before;
        if sent && let Some(typing) = shared.typing.take() {
            typing.give_up("input came before its shell waited for any");
        }
        drop(shared);
        if sent {
            self.notify();
        }
        Some(result)
    }

    pub fn set_focus(&self, focused: bool) {
        let Some(mut shared) = self.usable() else {
            return;
        };
        shared.terminal.set_focus(focused);
        let sent = shared.queue_replies();
        drop(shared);
        if sent {
            self.notify();
        }
    }

    pub fn set_colors(&self, colors: Colors) {
        let Some(mut shared) = self.usable() else {
            return;
        };
        shared.terminal.set_colors(colors);
        let sent = shared.queue_replies();
        drop(shared);
        if sent {
            self.notify();
        }
    }

    pub fn take_printed(&self) -> bool {
        std::mem::take(&mut self.shared.lock().printed)
    }

    pub fn set_visible(&self, visible: bool) {
        self.shared.lock().visible = visible;
    }

    pub fn resize(&self, grid: Grid) {
        let Some(mut shared) = self.usable() else {
            return;
        };
        shared.terminal.resize(grid.cols, grid.rows);
        shared.terminal.set_cell_size(grid.cell.0, grid.cell.1);
        shared.size = Some(pty_size(&shared.terminal, grid.cell));
        drop(shared);
        self.notify();
    }

    pub fn snapshot(&self, snapshot: &mut Snapshot, take: impl FnOnce(bool) -> bool) -> bool {
        let Some(mut shared) = self.usable() else {
            return false;
        };
        shared.woken = false;
        if !take(shared.terminal.synchronized_output()) {
            return false;
        }
        shared.terminal.snapshot(snapshot);
        shared.damaged = false;
        true
    }

    pub fn snapshot_with<T>(
        &self,
        snapshot: &mut Snapshot,
        read: impl FnOnce(&mut Terminal) -> T,
    ) -> Option<T> {
        let mut shared = self.usable()?;
        shared.woken = false;
        shared.terminal.snapshot(snapshot);
        shared.damaged = false;
        Some(read(&mut shared.terminal))
    }

    fn usable(&self) -> Option<FairMutexGuard<'_, Shared>> {
        let shared = self.shared.lock();
        shared.failed.is_none().then_some(shared)
    }

    fn notify(&self) {
        match rustix::io::write(&*self.wake, &1u64.to_ne_bytes()) {
            Ok(_) | Err(Errno::AGAIN) => {}
            Err(error) => tracing::warn!(%error, "cannot wake the IO thread"),
        }
    }
}

impl Drop for Io {
    fn drop(&mut self) {
        self.shared.lock().closing = true;
        self.notify();
    }
}

pub fn pty_size(terminal: &Terminal, (width, height): (u16, u16)) -> Size {
    let (cols, rows) = (terminal.cols(), terminal.rows());
    Size {
        cols,
        rows,
        width: cols.saturating_mul(width),
        height: rows.saturating_mul(height),
    }
}

fn encode_key(terminal: &mut Terminal, event: &KeyEvent, input: &mut Vec<u8>) -> bool {
    let before = input.len();
    terminal.encode_key(event, input);
    let scrolled = input.len() > before && terminal.view_offset() > 0;
    if scrolled {
        terminal.scroll_view_to_bottom();
    }
    scrolled
}

fn encode_text(terminal: &mut Terminal, text: &str, input: &mut Vec<u8>) -> bool {
    input.extend_from_slice(text.as_bytes());
    let scrolled = !text.is_empty() && terminal.view_offset() > 0;
    if scrolled {
        terminal.scroll_view_to_bottom();
    }
    scrolled
}

fn encode_paste(terminal: &mut Terminal, text: &str, input: &mut Vec<u8>) -> bool {
    terminal.encode_paste(text, input);
    let scrolled = terminal.view_offset() > 0;
    terminal.scroll_view_to_bottom();
    scrolled
}

fn panic_trigger() -> Option<Vec<u8>> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let trigger = std::env::var_os(PANIC_VARIABLE)?.into_encoded_bytes();
    if trigger.is_empty() {
        return None;
    }
    tracing::warn!(
        "{PANIC_VARIABLE} is set, so the IO thread panics on output that holds its value"
    );
    Some(trigger)
}

fn lock(shared: &FairMutex<Shared>) -> Locked<'_> {
    Locked(shared.lock())
}

fn run(
    mut shell: Shell,
    shared: &FairMutex<Shared>,
    wake: &OwnedFd,
    (waker, trigger): (&impl Fn(), Option<&[u8]>),
) {
    let serving = AssertUnwindSafe(|| serve(&mut shell, shared, wake, (waker, trigger)));
    let end = panic::catch_unwind(serving).unwrap_or_else(|_| {
        tracing::warn!("the IO thread panicked");
        PANICKED.into()
    });
    match end {
        Ok(Ended::Exited(status)) => {
            let mut shared = shared.lock();
            shared.exited = Some(status);
            if let Some(typing) = shared.typing.take() {
                typing.give_up("its shell ended before it waited for input");
            }
            drop(shared);
            waker();
            return;
        }
        Ok(Ended::Closed) => {}
        Err(error) => {
            shared.lock().failed.get_or_insert(error);
            waker();
        }
    }
    match shell.hang_up(HANG_UP_WAIT) {
        Ok(status) => tracing::info!(%status, "the shell of a closed pane ended"),
        Err(error) => tracing::warn!(%error, "the shell of a closed pane cannot be reaped"),
    }
}

fn serve(
    shell: &mut Shell,
    shared: &FairMutex<Shared>,
    wake: &OwnedFd,
    (waker, trigger): (&impl Fn(), Option<&[u8]>),
) -> Result<Ended, Error> {
    let mut buf = vec![0; READ_SIZE];
    let mut output = Vec::new();
    let mut open = true;
    let mut writing = false;
    let mut events = Vec::with_capacity(4);
    let mut owner = None;
    let epoll = watch(wake, shell)?;
    loop {
        let (size, watched, until) = {
            let mut shared = lock(shared);
            if shared.closing {
                return Ok(Ended::Closed);
            }
            type_at_prompt(&mut shared, shell);
            if output.is_empty() {
                output.append(&mut shared.input);
            }
            let until = shared.typing.as_ref().map(|typing| typing.until);
            (shared.size.take(), shared.owner.take(), until)
        };
        if let Some(size) = size {
            shell.resize(size)?;
        }
        if let Some(watched) = watched {
            owner = watch_owner(&epoll, owner.take(), watched);
        }
        if let Some(owner) = &mut owner {
            owner.front(shell.foreground_group());
        }
        if !open {
            output.clear();
        } else if !output.is_empty() {
            let written = shell.write(&output)?;
            output.drain(..written);
        }
        if open && writing == output.is_empty() {
            writing = !output.is_empty();
            let flags = if writing {
                EventFlags::IN | EventFlags::OUT
            } else {
                EventFlags::IN
            };
            epoll::modify(&epoll, shell.master(), EventData::new_u64(MASTER), flags).map_err(
                |error| {
                    tracing::warn!(%error, "cannot change what the IO thread waits for");
                    POLL_FAILED
                },
            )?;
        }
        events.clear();
        let left = until.map(|until| until.saturating_duration_since(Instant::now()));
        let timeout = left
            .into_iter()
            .chain(owner.as_ref().and_then(Owner::left))
            .min()
            .and_then(|left| Timespec::try_from(left).ok());
        match epoll::wait(&epoll, spare_capacity(&mut events), timeout.as_ref()) {
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(error) => {
                tracing::warn!(%error, "cannot poll the shell");
                return POLL_FAILED.into();
            }
        }
        let (mut woken, mut exited, mut readable, mut ended) = (false, false, false, false);
        for event in &events {
            let (flags, data) = (event.flags, event.data);
            match data.u64() {
                WAKE => woken = flags.contains(EventFlags::IN),
                EXIT => exited = !flags.is_empty(),
                OWNER => ended = !flags.is_empty(),
                _ => {
                    readable = flags.intersects(EventFlags::IN | EventFlags::HUP | EventFlags::ERR)
                }
            }
        }
        if woken {
            let _ = rustix::io::read(wake, &mut [0u8; 8]);
        }
        if let Some(owner) = &mut owner {
            if ended {
                owner.end(&epoll);
            }
            owner.front(shell.foreground_group());
        }
        if let Some(pid) = owner.as_ref().and_then(Owner::gone) {
            owner = None;
            lock(shared).gone = Some(pid);
            waker();
        }
        if exited && let Some(status) = shell.try_wait()? {
            if open {
                let _ = read(shell, &mut buf, shared, (waker, trigger));
            }
            return Ok(Ended::Exited(status));
        }
        if open && readable {
            open = read(shell, &mut buf, shared, (waker, trigger))?;
            if !open {
                epoll::delete(&epoll, shell.master()).map_err(|error| {
                    tracing::warn!(%error, "cannot stop waiting for the PTY");
                    POLL_FAILED
                })?;
            }
        }
    }
}

fn type_at_prompt(shared: &mut Shared, shell: &Shell) {
    let now = Instant::now();
    if let Some(typing) = shared.typing.take_if(|typing| now >= typing.until) {
        typing.give_up("its shell did not wait for input in time");
        return;
    }
    if shared.terminal.bracketed_paste()
        && shell.in_foreground()
        && let Some(mut typing) = shared.typing.take()
    {
        shared.input.extend_from_slice(&typing.text);
        typing.file = None;
    }
}

struct Owner {
    pid: u32,
    group: u32,
    pidfd: Option<OwnedFd>,
    ended: Option<Instant>,
    away: Option<Instant>,
}

impl Owner {
    fn left(&self) -> Option<Duration> {
        let since = self.ended.into_iter().chain(self.away).min()?;
        Some((since + OWNER_GRACE).saturating_duration_since(Instant::now()))
    }

    fn gone(&self) -> Option<u32> {
        self.left()
            .is_some_and(|left| left.is_zero())
            .then_some(self.pid)
    }

    fn end(&mut self, epoll: &OwnedFd) {
        if let Some(pidfd) = self.pidfd.take() {
            stop_watching(epoll, &pidfd);
        }
        self.ended.get_or_insert_with(Instant::now);
    }

    fn front(&mut self, group: Option<u32>) {
        if group == Some(self.group) {
            self.away = None;
        } else {
            self.away.get_or_insert_with(Instant::now);
        }
    }
}

fn watch_owner(epoll: &OwnedFd, old: Option<Owner>, new: Option<Watch>) -> Option<Owner> {
    if let Some(pidfd) = old.and_then(|old| old.pidfd) {
        stop_watching(epoll, &pidfd);
    }
    let Watch {
        pid,
        started,
        group,
    } = new?;
    let mut owner = Owner {
        pid,
        group,
        pidfd: None,
        ended: Some(Instant::now()),
        away: None,
    };
    let opened = i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .map(|raw| pidfd_open(raw, PidfdFlags::empty()));
    match opened {
        Some(Ok(pidfd)) if resume::started(pid) == Some(started) => {
            match epoll::add(epoll, &pidfd, EventData::new_u64(OWNER), EventFlags::IN) {
                Ok(()) => {
                    owner.pidfd = Some(pidfd);
                    owner.ended = None;
                }
                Err(error) => {
                    tracing::warn!(%error, "cannot wait for the program that a pane would resume, so rappel forgets how to resume it");
                }
            }
        }
        None | Some(Ok(_) | Err(Errno::SRCH)) => {}
        Some(Err(error)) => {
            tracing::warn!(%error, "cannot watch the program that a pane would resume, so rappel forgets how to resume it");
        }
    }
    Some(owner)
}

fn stop_watching(epoll: &OwnedFd, pidfd: &OwnedFd) {
    if let Err(error) = epoll::delete(epoll, pidfd) {
        tracing::warn!(%error, "cannot stop waiting for the program that a pane would resume");
    }
}

fn watch(wake: &OwnedFd, shell: &Shell) -> Result<OwnedFd, Error> {
    let epoll = epoll::create(CreateFlags::CLOEXEC).map_err(|error| {
        tracing::warn!(%error, "cannot create the epoll of the IO thread");
        POLL_FAILED
    })?;
    let fds = [
        (wake.as_fd(), WAKE),
        (shell.pidfd(), EXIT),
        (shell.master(), MASTER),
    ];
    for (fd, data) in fds {
        epoll::add(&epoll, fd, EventData::new_u64(data), EventFlags::IN).map_err(|error| {
            tracing::warn!(%error, "cannot wait for the shell");
            POLL_FAILED
        })?;
    }
    Ok(epoll)
}

fn read(
    shell: &Shell,
    buf: &mut [u8],
    shared: &FairMutex<Shared>,
    (waker, trigger): (&impl Fn(), Option<&[u8]>),
) -> Result<bool, Error> {
    for _ in 0..READS_PER_WAKE {
        let count = match shell.read(buf)? {
            Output::Bytes(count) => count,
            Output::Empty => return Ok(true),
            Output::Closed => return Ok(false),
        };
        let mut state = lock(shared);
        let tracking = state.terminal.mouse_tracking();
        let pointer = state.terminal.pointer_shape();
        if state.terminal.has_running_status() && shell.in_foreground() {
            state.terminal.end_running_status();
        }
        parse(&mut state, &buf[..count], HOLD);
        let finished = state.time_command(Instant::now());
        if let Some(trigger) = trigger
            && buf[..count]
                .windows(trigger.len())
                .any(|bytes| bytes == trigger)
        {
            panic!("the output of the shell holds the value of {PANIC_VARIABLE}");
        }
        if state.terminal.has_pending_images() {
            let mut pending = Vec::new();
            state.terminal.take_pending_images(&mut pending);
            drop(state);
            let decoded: Vec<_> = pending.into_iter().map(PendingImage::decode).collect();
            state = lock(shared);
            for image in decoded {
                state.terminal.put_decoded_image(image);
            }
        }
        state.queue_replies();
        state.damaged = true;
        state.printed = true;
        let wake = (state.visible && !state.woken)
            || finished
            || state.terminal.has_events()
            || state.terminal.mouse_tracking() != tracking
            || state.terminal.pointer_shape() != pointer;
        state.woken |= wake;
        drop(state);
        if wake {
            waker();
        }
    }
    Ok(true)
}

fn parse(state: &mut Locked<'_>, bytes: &[u8], hold: Duration) {
    let mut since = Instant::now();
    for slice in bytes.chunks(SLICE) {
        if since.elapsed() >= hold {
            state.bump();
            since = Instant::now();
        }
        state.terminal.advance(slice);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsString,
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc::{self, Receiver},
        },
        time::{Duration, Instant},
    };

    use rappel_vt::{
        ColorScheme, CommandOutcome, CopyTarget, Key, KeyAction, ModifierKey, Mods, ProgramState,
    };

    use super::*;

    const WAIT: Duration = Duration::from_secs(10);
    const QUIET: Duration = Duration::from_millis(300);
    const DA1_REPLY: &[u8] = b"\x1b[?62;22;52c";

    struct Running {
        io: Io,
        pid: u32,
        woken: Receiver<()>,
        panic_next: Arc<AtomicBool>,
        snapshot: Snapshot,
    }

    impl Running {
        fn start() -> Running {
            Running::start_panicking_on(None)
        }

        fn start_panicking_on(trigger: Option<Vec<u8>>) -> Running {
            let env: [(OsString, OsString); 3] = [
                ("SHELL".into(), "/bin/sh".into()),
                ("PATH".into(), "/usr/bin:/bin".into()),
                ("LANG".into(), "C.UTF-8".into()),
            ];
            let size = Size {
                cols: 80,
                rows: 24,
                width: 0,
                height: 0,
            };
            let shell = Shell::spawn(env, size, None, "xterm-256color", None, &[]).unwrap();
            let pid = shell.pid();
            let (sender, woken) = mpsc::channel();
            let panic_next = Arc::new(AtomicBool::new(false));
            let panics = panic_next.clone();
            let terminal = Terminal::new(size.cols, size.rows);
            let waker = move || {
                assert!(!panics.swap(false, Ordering::Relaxed), "a wake that panics");
                let _ = sender.send(());
            };
            let io = Io::spawn(shell, terminal, waker, trigger).unwrap();
            Running {
                io,
                pid,
                woken,
                panic_next,
                snapshot: Snapshot::default(),
            }
        }

        fn type_text(&self, text: &str) {
            for ch in text.chars() {
                let key = if ch == '\r' {
                    Key::Enter
                } else {
                    Key::Char(ch)
                };
                let text = if ch == '\r' {
                    String::new()
                } else {
                    ch.to_string()
                };
                self.io.send_key(&KeyEvent {
                    key,
                    action: KeyAction::Press,
                    mods: Mods::default(),
                    consumed: Mods::default(),
                    text,
                    base: None,
                });
            }
        }

        fn wait_for(&mut self, what: &str, mut done: impl FnMut(&State, &Snapshot) -> bool) {
            let deadline = Instant::now() + WAIT;
            loop {
                let state = self.io.state().unwrap();
                assert!(self.io.snapshot(&mut self.snapshot, |_| true));
                if done(&state, &self.snapshot) {
                    return;
                }
                let left = deadline.saturating_duration_since(Instant::now());
                let woken = self.woken.recv_timeout(left).is_ok();
                if !woken {
                    self.io.snapshot(&mut self.snapshot, |_| true);
                }
                assert!(
                    woken,
                    "timed out waiting for {what} on {:?}",
                    lines(&self.snapshot)
                );
            }
        }

        fn wait_for_prompt(&mut self) {
            self.wait_for("the prompt", |_, snapshot| {
                lines(snapshot).iter().any(|line| line == "$")
            });
        }

        fn wait_until_quiet(&self) {
            while self.woken.recv_timeout(QUIET).is_ok() {}
        }
    }

    fn lines(snapshot: &Snapshot) -> Vec<String> {
        snapshot
            .rows()
            .iter()
            .map(|row| {
                let mut line = String::new();
                (0..row.cells().len()).for_each(|col| row.push_text(col, &mut line));
                line.trim_end().to_owned()
            })
            .collect()
    }

    fn command_file(case: &str) -> PathBuf {
        let file = std::env::temp_dir().join(format!("rappel-io-{}-{case}", std::process::id()));
        std::fs::write(&file, b"").unwrap();
        file
    }

    // Exercises the IO thread with a shell.
    // Simulates a user who types a command into /bin/sh and reads its
    // output, then types `exit 3`, which ends the shell.
    #[test]
    fn runs_typed_commands_and_reports_the_exit() {
        let mut running = Running::start();
        // Type only once the shell shows its first prompt.
        running.wait_for_prompt();
        // The output of a typed command reaches the terminal.
        running.type_text("echo $((6 * 7))\r");
        running.wait_for("the output of echo", |_, snapshot| {
            lines(snapshot).iter().any(|line| line == "42")
        });
        // The exit of the shell is reported with its status.
        running.type_text("exit 3\r");
        running.wait_for("the exit of the shell", |state, _| {
            state.exited.is_some_and(|status| status.code() == Some(3))
        });
    }

    // Exercises the command that a restored tab types.
    // Simulates a program in front of the shell that turns bracketed paste
    // on, as an editor does, and the shell that then waits for input with
    // the mode still on.
    #[test]
    fn types_once_the_shell_waits_for_input() {
        let mut running = Running::start();
        running.wait_for_prompt();
        let file = command_file("typed");
        // Turn bracketed paste on from a child shell, which holds the
        // foreground for half a second, and ask for the command meanwhile.
        running.type_text("sh -c \"printf '\\033[?2004h'; sleep 0.5\"\r");
        running.io.type_at_prompt(
            "echo resumed\r",
            Instant::now() + WAIT,
            Some(file.clone()),
            Restored::default(),
        );
        // The command comes only at the next prompt, where the shell holds
        // the foreground again, and runs.
        running.wait_for("the typed command", |_, snapshot| {
            let lines = lines(snapshot);
            lines.iter().any(|line| line == "$ echo resumed")
                && lines.iter().any(|line| line == "resumed")
        });
        // The file of the command stays for the command to read.
        assert!(file.exists());
        std::fs::remove_file(file).unwrap();
    }

    // Exercises the command that a restored tab types, when it must not,
    // and the file of the command, which goes with it.
    // Simulates a shell that never waits for input with bracketed paste on
    // and prints nothing more, a user who types into the tab before its
    // shell waits for input, and a shell that waits for input only after
    // the time given.
    #[test]
    fn types_nothing_after_the_user_or_too_late() {
        let mut running = Running::start();
        running.wait_for_prompt();
        // The time of a command ends while nothing else wakes the thread:
        // the command goes, and its file with it.
        let never = command_file("never");
        running.wait_until_quiet();
        let until = Instant::now() + Duration::from_millis(200);
        running.io.type_at_prompt(
            "echo never\r",
            until,
            Some(never.clone()),
            Restored::default(),
        );
        while never.exists() {
            assert!(until.elapsed() < WAIT, "the command stays");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(Instant::now() >= until);
        let (early, late) = (command_file("early"), command_file("late"));
        // A key of the user drops the command asked for before it.
        running.io.type_at_prompt(
            "echo early\r",
            Instant::now() + WAIT,
            Some(early.clone()),
            Restored::default(),
        );
        running.type_text("printf '\\033[?2004h'\r");
        running.wait_until_quiet();
        // A command whose time is over is dropped, though the shell waits
        // for input.
        running.io.type_at_prompt(
            "echo late\r",
            Instant::now(),
            Some(late.clone()),
            Restored::default(),
        );
        running.wait_until_quiet();
        // Both files of the commands are gone with them.
        assert!(!early.exists() && !late.exists());
        // Neither reached the shell.
        assert!(running.io.snapshot(&mut running.snapshot, |_| true));
        let lines = lines(&running.snapshot);
        assert!(
            !lines.iter().any(|line| ["never", "early", "late"]
                .iter()
                .any(|word| line.contains(word))),
            "{lines:?}"
        );
    }

    // Exercises the replies of the terminal.
    // Simulates a program that queries the device attributes: the reply
    // reaches the PTY, whose line discipline echoes it into the terminal
    // while the shell waits for a line.
    #[test]
    fn writes_the_replies_of_the_terminal_to_the_shell() {
        let mut running = Running::start();
        // Print the query of the primary device attributes, then wait in
        // `read`, since a prompt could land in the middle of the echo.
        running.type_text("printf '\\033[c'; read x\r");
        // The reply comes back as input, echoed with its escape as ^[.
        running.wait_for("the echoed reply", |_, snapshot| {
            lines(snapshot)
                .iter()
                .any(|line| line.contains("^[[?62;22;52c"))
        });
    }

    // Exercises the images of the kitty graphics protocol through the IO
    // thread: it decodes their pixels, so that the reply to an image and
    // the replies held back behind it reach the shell.
    // Simulates a program that sends a one-pixel RGB image with an id and
    // then queries the device attributes, as programs do to learn when the
    // terminal has read their images.
    #[test]
    fn decodes_images_and_writes_their_replies_in_order() {
        let mut running = Running::start();
        // Print the image and the query of the primary device attributes,
        // then wait in `read`, since a prompt could land in the middle of
        // the echo.
        running.type_text("printf '\\033_Ga=t,i=1,f=24,s=1,v=1;AAAA\\033\\\\\\033[c'; read x\r");
        // Both replies come back as input, the image's first.
        running.wait_for("the echoed replies", |_, snapshot| {
            lines(snapshot)
                .iter()
                .any(|line| line.contains("^[_Gi=1;OK^[\\^[[?62;22;52c"))
        });
    }

    // Exercises new colors of a running terminal.
    // Simulates a program that turns on the reports of the color scheme,
    // then the desktop switching to the light style: the report reaches the
    // PTY, whose line discipline echoes it while the shell waits.
    #[test]
    fn reports_new_colors_to_the_shell() {
        let mut running = Running::start();
        // Turn on mode 2031, then wait in `read`, since a prompt could land
        // in the middle of the echo.
        running.wait_for_prompt();
        running.type_text("printf '\\033[?2031h'; echo set; read x\r");
        running.wait_for("the mode to be set", |_, snapshot| {
            lines(snapshot).iter().any(|line| line == "set")
        });
        // New colors in the light scheme send the report.
        running.io.set_colors(Colors {
            foreground: [0x33, 0x33, 0x38],
            background: [0xff, 0xff, 0xff],
            palette: [[0x33, 0x33, 0x38]; 16],
            scheme: ColorScheme::Light,
        });
        running.wait_for("the echoed report", |_, snapshot| {
            lines(snapshot)
                .iter()
                .any(|line| line.contains("^[[?997;2n"))
        });
    }

    // Exercises the writes of the IO thread when the PTY takes less than
    // what waits for it.
    // Simulates a paste of 200,000 bytes into a program that reads them
    // all. A PTY holds 8 KiB, so the IO thread has to wait until it can
    // take more, many times over.
    #[test]
    fn writes_a_paste_larger_than_the_pty_holds() {
        let mut running = Running::start();
        // Start a program that reads the whole paste and counts it.
        running.wait_for_prompt();
        running.type_text("stty -echo; head -c 200000 | wc -c\r");
        running.wait_until_quiet();
        // Paste 2,000 lines of 100 bytes each.
        let line = format!("{}\n", "x".repeat(99));
        running.io.paste(&line.repeat(2000));
        // The count shows that every byte reached the program.
        running.wait_for("the count of the pasted bytes", |_, snapshot| {
            lines(snapshot).iter().any(|line| line == "200000")
        });
    }

    // Exercises a resize of the grid.
    // Simulates a band that grows: the shell reads the new size from the
    // PTY.
    #[test]
    fn resizes_the_pty_after_the_grid() {
        let mut running = Running::start();
        // Type only once the shell shows its first prompt.
        running.wait_for_prompt();
        // Resize the grid, then ask the shell for the size of its terminal.
        running.io.resize(Grid {
            cols: 100,
            rows: 30,
            cell: (10, 20),
        });
        running.type_text("stty size\r");
        running.wait_for("the new size", |_, snapshot| {
            snapshot.rows().len() == 30 && lines(snapshot).iter().any(|line| line == "30 100")
        });
    }

    // Exercises a resize that keeps the columns and the rows but changes
    // the size of a cell: the PTY takes the new size in pixels, so the
    // shell gets SIGWINCH.
    // Simulates a change of scale, such as a move of the window to a
    // monitor of another scale.
    #[test]
    fn resizes_the_pty_when_only_the_cell_changes() {
        let mut running = Running::start();
        // Type only once the shell shows its first prompt.
        running.wait_for_prompt();
        // Have the shell print a line at SIGWINCH while it waits.
        running.type_text("trap 'echo winch; kill $!' WINCH; echo set; sleep 5 & wait\r");
        running.wait_for("the trap", |_, snapshot| {
            lines(snapshot).iter().any(|line| line == "set")
        });
        // Keep the 80 columns and 24 rows, with cells of 10 by 20 pixels.
        running.io.resize(Grid {
            cols: 80,
            rows: 24,
            cell: (10, 20),
        });
        running.wait_for("SIGWINCH", |_, snapshot| {
            lines(snapshot).iter().any(|line| line == "winch")
        });
    }

    // Exercises the size of the PTY in pixels.
    // Simulates grids of cells 10 by 20 device pixels, one of them too
    // large for the 16 bits of the window size, and one narrower than the
    // terminal allows.
    #[test]
    fn sizes_the_pty_in_device_pixels() {
        // The text area is as large as its cells.
        let grid = Grid {
            cols: 80,
            rows: 24,
            cell: (10, 20),
        };
        let size = pty_size(&grid.terminal(), grid.cell);
        assert_eq!(
            (size.cols, size.rows, size.width, size.height),
            (80, 24, 800, 480)
        );
        // A side over 65535 pixels stops there.
        let grid = Grid {
            cols: 7000,
            rows: 24,
            cell: (10, 20),
        };
        let size = pty_size(&grid.terminal(), grid.cell);
        assert_eq!((size.width, size.height), (u16::MAX, 480));
        // The width follows the columns that the terminal keeps.
        let grid = Grid {
            cols: 0,
            rows: 0,
            cell: (10, 20),
        };
        let terminal = grid.terminal();
        let size = pty_size(&terminal, grid.cell);
        assert_eq!(size.width, terminal.cols() * 10);
        assert_eq!(size.height, 20);
    }

    // Exercises the images of the kitty graphics protocol through the IO
    // thread: it decodes their pixels, and the snapshot then shows them.
    // Simulates a program that prints a 10 by 40 pixel RGB image, silenced
    // with q=2, in a terminal of cells 10 by 20 pixels.
    #[test]
    fn decodes_the_images_that_programs_print() {
        let mut running = Running::start();
        running.io.resize(Grid {
            cols: 80,
            rows: 24,
            cell: (10, 20),
        });
        // Type only once the shell shows its first prompt.
        running.wait_for_prompt();
        // Print the image from the shell, its 1200 zero bytes in base64.
        running.type_text(
            "printf '\\033_Ga=T,q=2,f=24,s=10,v=40;%s\\033\\\\' \"$(head -c 1200 /dev/zero | base64 -w0)\"\r",
        );
        // The image shows once decoded, one column wide and two rows high.
        running.wait_for("the image", |_, snapshot| {
            snapshot
                .images()
                .first()
                .is_some_and(|image| (image.cells.width, image.cells.height) == (1.0, 2.0))
        });
    }

    // Exercises the wakes of a hidden band.
    // Simulates a shell that prints and then exits while the band is
    // hidden: its output wakes nothing, its exit wakes the main loop.
    #[test]
    fn wakes_a_hidden_band_only_for_the_exit() {
        let mut running = Running::start();
        // Hide the band once the shell is idle at its prompt.
        running.wait_for_prompt();
        running.wait_until_quiet();
        running.io.set_visible(false);
        // Print a word and exit.
        running.type_text("echo hidden; exit 5\r");
        // The first wake comes with the exit, and the output was parsed.
        running.woken.recv_timeout(WAIT).unwrap();
        let state = running.io.state().unwrap();
        assert_eq!(state.exited.and_then(|status| status.code()), Some(5));
        assert!(state.damaged);
        assert!(running.io.snapshot(&mut running.snapshot, |_| true));
        assert!(lines(&running.snapshot).iter().any(|line| line == "hidden"));
    }

    // Exercises the wakes of a visible band under output.
    // Simulates a command that prints a line every 50 ms for a second: the
    // output wakes the main loop once, and again only after it took a
    // snapshot.
    #[test]
    fn wakes_once_until_the_next_snapshot() {
        let mut running = Running::start();
        running.wait_for_prompt();
        running.wait_until_quiet();
        assert!(running.io.snapshot(&mut running.snapshot, |_| true));
        // Start the command; its echo wakes the main loop.
        running.type_text("for i in $(seq 20); do echo $i; sleep 0.05; done\r");
        assert!(running.woken.recv_timeout(WAIT).is_ok());
        // Without a snapshot, the lines that follow wake nothing.
        assert!(running.woken.recv_timeout(QUIET).is_err());
        // After a snapshot, the next line wakes it again.
        assert!(running.io.snapshot(&mut running.snapshot, |_| true));
        assert!(running.woken.recv_timeout(WAIT).is_ok());
    }

    // Exercises a snapshot taken together with a reading of the terminal,
    // as quick pick takes one: the snapshot shows the rows that the
    // reading saw, though output arrived after the last snapshot.
    // Simulates a command that prints a URL after the main loop took its
    // snapshot, and the texts of quick pick read before the next frame.
    #[test]
    fn snapshots_the_rows_that_a_reading_sees() {
        let mut running = Running::start();
        running.wait_for_prompt();
        running.wait_until_quiet();
        assert!(running.io.snapshot(&mut running.snapshot, |_| true));
        // The URL arrives after that snapshot.
        running.type_text("echo https://gnome.org\r");
        running.wait_until_quiet();
        let texts = running
            .io
            .snapshot_with(&mut running.snapshot, |terminal| terminal.pick_texts())
            .unwrap();
        // Every text that the reading found shows in the snapshot where the
        // reading found it: the URL of the command and that of its output.
        let lines = lines(&running.snapshot);
        assert_eq!(texts.len(), 2, "{texts:?}");
        for text in &texts {
            let line = &lines[usize::from(text.row)];
            assert_eq!(
                line.get(usize::from(text.col)..),
                Some(text.text.as_str()),
                "{line}"
            );
        }
    }

    // Exercises the wake for a program that asks for the pointer.
    // Simulates a program that turns on mouse reports after its output
    // woke the main loop, before the next snapshot: the main loop still
    // learns it at once, so that clicks reach the program.
    #[test]
    fn wakes_when_a_program_asks_for_the_pointer() {
        let mut running = Running::start();
        running.wait_for_prompt();
        running.wait_until_quiet();
        // Print a letter; its output wakes the main loop.
        assert!(running.io.snapshot(&mut running.snapshot, |_| true));
        running.type_text("printf x\r");
        assert!(running.woken.recv_timeout(WAIT).is_ok());
        // Turn on mouse reports without a snapshot in between.
        running.type_text("printf '\\033[?1000h'\r");
        assert!(running.woken.recv_timeout(WAIT).is_ok());
        // The state shows the tracking, at once or after the next wake.
        let deadline = Instant::now() + WAIT;
        while !running.io.state().unwrap().tracking {
            assert!(Instant::now() < deadline, "no mouse tracking");
            assert!(running.woken.recv_timeout(WAIT).is_ok());
        }
    }

    // Exercises the parse of a long read: a thread that waits for the lock
    // gets it between two slices once the parse has held the lock for the
    // time given, and at the end of the read before that.
    // Simulates output whose every sequence fills the screen, such as
    // REP, while the main loop waits to draw, with a parse that outlasts
    // the time and one that does not.
    #[test]
    fn lets_a_waiting_thread_in_between_the_slices_of_a_read() {
        // A read of 128 slices of REP that fill the screen, and a Z at the
        // top left at its end.
        let round = b"x\x1b[800b";
        let mut bytes = round.repeat(128 * SLICE / round.len());
        bytes.extend_from_slice(b"\x1b[HZ");
        for (hold, whole) in [(Duration::ZERO, false), (WAIT, true)] {
            let shared = FairMutex::new(Shared::new(Terminal::new(40, 20)));
            let (locked, held) = mpsc::channel();
            thread::scope(|scope| {
                // Parse the read under the lock, as the IO thread does.
                scope.spawn(|| {
                    let mut state = lock(&shared);
                    locked.send(()).unwrap();
                    parse(&mut state, &bytes, hold);
                });
                // Once the parse holds the lock, wait for it.
                held.recv().unwrap();
                let mut state = lock(&shared);
                // The Z is there only when the lock came at the end.
                let mut snapshot = Snapshot::default();
                state.terminal.snapshot(&mut snapshot);
                let mut first = String::new();
                snapshot.rows()[0].push_text(0, &mut first);
                assert_eq!(first == "Z", whole, "with a hold of {hold:?}");
            });
        }
    }

    // Exercises the watch of the program that a tab would resume: the main
    // loop hears of its exit 2 s after it, not of a program that it stopped
    // watching, and of a pid whose process has another start time as of
    // one that exited.
    // Simulates a program that reported its resume command and then exits,
    // one that a later report replaced before it exited, a pid that names
    // no process, and one that the kernel gave to a new process.
    #[test]
    fn tells_of_the_exit_of_the_owner_after_a_grace() {
        let mut running = Running::start();
        let start = |seconds: &str| {
            std::process::Command::new("sleep")
                .arg(seconds)
                .spawn()
                .unwrap()
        };
        let group = running.pid;
        let owner = |pid: u32| {
            Some(Watch {
                pid,
                started: resume::started(pid).unwrap(),
                group,
            })
        };
        // Watch a first program, then replace it with a second one, and
        // end the first.
        let mut first = start("30");
        running.io.watch_owner(owner(first.id()));
        let mut second = start("30");
        running.io.watch_owner(owner(second.id()));
        first.kill().unwrap();
        first.wait().unwrap();
        // End the second, which the main loop hears of no sooner than 2 s
        // after.
        let ended = Instant::now();
        second.kill().unwrap();
        second.wait().unwrap();
        let pid = second.id();
        let mut gone = Vec::new();
        running.wait_for("the exit of the owner", |state, _| {
            gone.extend(state.gone);
            !gone.is_empty()
        });
        assert_eq!(gone, [pid]);
        assert!(ended.elapsed() >= OWNER_GRACE);
        // A pid that names no process is gone at once, after the grace.
        running.io.watch_owner(Some(Watch {
            pid: u32::MAX,
            started: 1,
            group,
        }));
        running.wait_for("the exit of a process that never was", |state, _| {
            state.gone == Some(u32::MAX)
        });
        // A live process that started at another time than the owner is
        // gone too.
        let mut third = start("30");
        let Watch { pid, started, .. } = owner(third.id()).unwrap();
        running.io.watch_owner(Some(Watch {
            pid,
            started: started + 1,
            group,
        }));
        running.wait_for(
            "the exit of an owner whose pid was given again",
            |state, _| state.gone == Some(pid),
        );
        third.kill().unwrap();
        third.wait().unwrap();
    }

    // Exercises the watch of the foreground of the program that a tab would
    // resume: the main loop hears of it 2 s after it leaves the foreground,
    // and not when it comes back within them.
    // Simulates a program that reported its resume command, which the user
    // stops with Ctrl+Z and continues with fg at once, then stops again.
    #[test]
    fn tells_of_an_owner_out_of_the_foreground_after_a_grace() {
        let mut running = Running::start();
        running.wait_for_prompt();
        let front = |shell: u32| {
            let stat = std::fs::read_to_string(format!("/proc/{shell}/stat")).unwrap();
            let (_, fields) = stat.rsplit_once(')').unwrap();
            fields
                .split_whitespace()
                .nth(5)
                .unwrap()
                .parse::<u32>()
                .unwrap()
        };
        let until = |what: &str, done: &dyn Fn() -> bool| {
            let deadline = Instant::now() + WAIT;
            while !done() {
                assert!(Instant::now() < deadline, "timed out waiting for {what}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let shell = running.pid;
        // A job of the shell takes the foreground, and the main loop watches
        // it.
        running.type_text("sleep 30\r");
        until("the job in front", &|| front(shell) != shell);
        let job = front(shell);
        running.io.watch_owner(Some(Watch {
            pid: job,
            started: resume::started(job).unwrap(),
            group: job,
        }));
        // Stop the job and continue it at once.
        running.io.send_text("\x1a");
        until("the shell in front", &|| front(shell) == shell);
        running.type_text("fg\r");
        until("the job in front again", &|| front(shell) == job);
        // The main loop hears of no owner gone for longer than the grace.
        let until = Instant::now() + OWNER_GRACE + QUIET;
        while Instant::now() < until {
            assert_eq!(running.io.state().unwrap().gone, None);
            std::thread::sleep(Duration::from_millis(50));
        }
        // Stop the job again: the main loop hears of it, no sooner than 2 s
        // after.
        let stopped = Instant::now();
        running.io.send_text("\x1a");
        running.wait_for("the owner out of the foreground", |state, _| {
            state.gone == Some(job)
        });
        assert!(stopped.elapsed() >= OWNER_GRACE);
        // End the stopped job.
        let job = Pid::from_raw(i32::try_from(job).unwrap()).unwrap();
        rustix::process::kill_process(job, rustix::process::Signal::KILL).unwrap();
    }

    // Exercises the wake for a program that sets the shape of the pointer.
    // Simulates a program that sets the hand after its output woke the
    // main loop, before the next snapshot: the main loop still learns it,
    // so that the pointer changes while it rests.
    #[test]
    fn wakes_when_a_program_sets_the_pointer() {
        let mut running = Running::start();
        running.wait_for_prompt();
        running.wait_until_quiet();
        // Print a letter; its output wakes the main loop.
        assert!(running.io.snapshot(&mut running.snapshot, |_| true));
        running.type_text("printf x\r");
        assert!(running.woken.recv_timeout(WAIT).is_ok());
        // Set the hand without a snapshot in between.
        running.type_text("printf '\\033]22;pointer\\033\\\\'\r");
        assert!(running.woken.recv_timeout(WAIT).is_ok());
        // The state shows the shape, at once or after the next wake.
        let deadline = Instant::now() + WAIT;
        while running.io.state().unwrap().pointer != Some(PointerName::Pointer) {
            assert!(Instant::now() < deadline, "no pointer shape");
            assert!(running.woken.recv_timeout(WAIT).is_ok());
        }
    }

    // Exercises the wakes of a hidden band for events.
    // Simulates a program that writes the clipboard through OSC 52 while
    // the band is hidden: the write wakes the main loop, which takes it.
    #[test]
    fn wakes_a_hidden_band_for_a_clipboard_write() {
        let mut running = Running::start();
        // Hide the band once the shell is idle at its prompt.
        running.wait_for_prompt();
        running.wait_until_quiet();
        running.io.set_visible(false);
        // Write "hi" to the clipboard.
        running.type_text("printf '\\033]52;c;aGk=\\007'\r");
        // The write wakes the main loop, and waits for it in the state.
        running.woken.recv_timeout(WAIT).unwrap();
        let copy = Event::Copy {
            target: CopyTarget::Clipboard,
            text: "hi".to_owned(),
        };
        assert_eq!(running.io.state().unwrap().events, [copy]);
        // It is taken once.
        assert_eq!(running.io.state().unwrap().events, []);
    }

    // Exercises the times of a command: the IO thread stamps its start and
    // its end as it reads them, wakes a hidden band for the end, and gives
    // the end once.
    // Simulates a shell that marks a command with OSC 133 C and D, which
    // fails after 300 ms while the band is hidden.
    #[test]
    fn times_commands_as_their_marks_arrive() {
        let mut running = Running::start();
        // Hide the band once the shell is idle at its prompt.
        running.wait_for_prompt();
        running.wait_until_quiet();
        running.io.set_visible(false);
        // Start a command, wait, and end it with exit code 3.
        running.type_text("printf '\\033]133;C\\007'; sleep 0.3; printf '\\033]133;D;3\\007'\r");
        // The end wakes the main loop with how the command ended and how
        // long it ran.
        let deadline = Instant::now() + WAIT;
        let finished = loop {
            let left = deadline.saturating_duration_since(Instant::now());
            running.woken.recv_timeout(left).unwrap();
            if let Some(finished) = running.io.state().unwrap().finished {
                break finished;
            }
        };
        let failed = CommandEnd {
            outcome: CommandOutcome::Failed,
            code: Some(3),
        };
        assert_eq!(finished.end, failed);
        assert!(finished.took >= Duration::from_millis(300), "{finished:?}");
        assert!(finished.took < WAIT, "{finished:?}");
        // It is given once.
        assert_eq!(running.io.state().unwrap().finished, None);
    }

    // Exercises the end of a running status: the records of a program that
    // works or waits go once the shell is back in the foreground and
    // prints, also while the band is hidden.
    // Simulates a job that waits for a permission in a hidden band, gets
    // its answer and ends, and the shell that prints its prompt.
    #[test]
    fn ends_the_running_status_once_the_shell_is_back() {
        let mut running = Running::start();
        // Hide the band once the shell is idle at its prompt.
        running.wait_for_prompt();
        running.wait_until_quiet();
        running.io.set_visible(false);
        // A job reports that it waits for a permission, then reads a line.
        running
            .type_text("sh -c \"printf '\\033]7501;state=blocked\\007'; head -n 1 >/dev/null\"\r");
        let mut events = Vec::new();
        running.wait_for("the blocked status", |state, _| {
            events.extend(state.events.iter().cloned());
            events.iter().any(|event| {
                matches!(event, Event::Status(Some(status)) if status.state == ProgramState::Blocked)
            })
        });
        // The record stays while the job holds the foreground.
        running.wait_until_quiet();
        assert_eq!(running.io.state().unwrap().events, []);
        // The job gets its line and ends, and the shell prints its prompt.
        running.type_text("\r");
        running.wait_for("the end of the status", |state, _| {
            state.events.contains(&Event::Status(None))
        });
    }

    // Exercises the end of a program that only waits for a prompt: the
    // program goes once the shell is back in the foreground and prints,
    // and its idle record stays.
    // Simulates Claude Code that reports that it is idle in a hidden band
    // and is killed before it can clear its records, and the shell that
    // prints its prompt.
    #[test]
    fn ends_the_program_once_the_shell_is_back() {
        let mut running = Running::start();
        // Hide the band once the shell is idle at its prompt.
        running.wait_for_prompt();
        running.wait_until_quiet();
        running.io.set_visible(false);
        // A job reports that Claude Code is idle, then reads a line.
        running.type_text(
            "sh -c \"printf '\\033]7501;state=idle:app=claude-code\\007'; head -n 1 >/dev/null\"\r",
        );
        let claude = Event::Program(Some("claude-code".to_owned()));
        let mut events = Vec::new();
        running.wait_for("the program", |state, _| {
            events.extend(state.events.iter().cloned());
            events.contains(&claude)
        });
        // The program stays while the job holds the foreground.
        running.wait_until_quiet();
        assert_eq!(running.io.state().unwrap().events, []);
        // The job gets its line and ends without a clear, and the shell
        // prints its prompt: the program goes, the idle record stays.
        running.type_text("\r");
        let mut events = Vec::new();
        running.wait_for("the end of the program", |state, _| {
            events.extend(state.events.iter().cloned());
            events.contains(&Event::Program(None))
        });
        assert!(!events.contains(&Event::Status(None)));
    }

    // Exercises a running status that the shell reports itself: it stays
    // while the job that follows holds the foreground, and goes once the
    // shell is back and prints.
    // Simulates a shell function that reports that it works, then runs a
    // command, as a wrapper of rsync does.
    #[test]
    fn keeps_a_running_status_that_the_shell_reports() {
        let mut running = Running::start();
        // Hide the band once the shell is idle at its prompt.
        running.wait_for_prompt();
        running.wait_until_quiet();
        running.io.set_visible(false);
        // The shell reports that it works, then runs a job that reads a
        // line.
        running.type_text("printf '\\033]7501;state=working\\007'; head -n 1 >/dev/null\r");
        let mut events = Vec::new();
        running.wait_for("the working status", |state, _| {
            events.extend(state.events.iter().cloned());
            events.iter().any(|event| {
                matches!(event, Event::Status(Some(status)) if status.state == ProgramState::Working)
            })
        });
        assert!(!events.contains(&Event::Status(None)));
        // The record stays while the job holds the foreground.
        running.wait_until_quiet();
        assert_eq!(running.io.state().unwrap().events, []);
        // The job gets its line and ends, and the shell prints its prompt.
        running.type_text("\r");
        running.wait_for("the end of the status", |state, _| {
            state.events.contains(&Event::Status(None))
        });
    }

    // Exercises a snapshot that synchronized output holds back.
    // Simulates a program that sets mode 2026: the snapshot sees the mode,
    // takes nothing, and leaves the damage for the next one, which comes
    // once the shell has printed its prompt.
    #[test]
    fn keeps_the_damage_of_a_held_snapshot() {
        let mut running = Running::start();
        // Set the mode, and wait until a snapshot sees it.
        running.type_text("printf '\\033[?2026h'\r");
        let deadline = Instant::now() + WAIT;
        loop {
            let mut synchronized = false;
            let taken = running.io.snapshot(&mut running.snapshot, |mode| {
                synchronized = mode;
                !mode
            });
            if synchronized {
                assert!(!taken);
                break;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(running.woken.recv_timeout(left).is_ok(), "no mode 2026");
        }
        // The held snapshot left the damage, and the next one, once the
        // shell is quiet, takes it.
        running.wait_until_quiet();
        assert!(running.io.state().unwrap().damaged);
        assert!(running.io.snapshot(&mut running.snapshot, |_| true));
        assert!(!running.io.state().unwrap().damaged);
    }

    // Exercises the record of output: it holds that the shell printed
    // since the last take, and a take clears it.
    // Simulates the main loop that takes it as the band hides and again as
    // it shows, with a command that prints in between.
    #[test]
    fn records_that_the_shell_printed() {
        let mut running = Running::start();
        running.wait_for_prompt();
        running.wait_until_quiet();
        // The prompt was output; once taken, nothing is left.
        assert!(running.io.take_printed());
        assert!(!running.io.take_printed());
        // A command prints, and the next take sees it once.
        running.type_text("echo printed\r");
        running.wait_until_quiet();
        assert!(running.io.take_printed());
        assert!(!running.io.take_printed());
    }

    // Exercises the wake at the end of synchronized output.
    // Simulates a program that sets mode 2026 and later resets it: the main
    // loop has its snapshot held back by the mode, and the output of the
    // reset wakes it, so that it draws at once rather than at the deadline
    // of the mode.
    #[test]
    fn wakes_when_synchronized_output_ends() {
        let mut running = Running::start();
        running.wait_for_prompt();
        running.wait_until_quiet();
        assert!(running.io.snapshot(&mut running.snapshot, |_| true));
        // Set the mode, and wait until the shell is quiet again.
        running.type_text("printf '\\033[?2026h'\r");
        assert!(running.woken.recv_timeout(WAIT).is_ok());
        running.wait_until_quiet();
        // The mode holds the snapshot back.
        let mut synchronized = false;
        let taken = running.io.snapshot(&mut running.snapshot, |mode| {
            synchronized = mode;
            !mode
        });
        assert!(synchronized && !taken);
        // Reset the mode: the output that follows wakes the main loop.
        running.type_text("printf '\\033[?2026l'\r");
        assert!(running.woken.recv_timeout(WAIT).is_ok());
    }

    // Exercises a panic of the IO thread.
    // Simulates a bug that panics while the thread handles the output of
    // the shell: the main loop gets an error rather than a band that never
    // changes again.
    #[test]
    fn reports_a_panic_of_the_io_thread() {
        let mut running = Running::start();
        // Make the next wake panic once the shell is idle, and type a key,
        // whose echo wakes.
        running.wait_for_prompt();
        running.wait_until_quiet();
        running.panic_next.store(true, Ordering::Relaxed);
        running.type_text("x");
        // The thread reports the panic and wakes the main loop.
        running.woken.recv_timeout(WAIT).unwrap();
        let error = running.io.state().err().unwrap();
        assert_eq!(error.kind(), PANICKED);
    }

    // Exercises a panic while the IO thread holds the terminal.
    // Simulates a bug that panics in the middle of the output of the shell,
    // with the lock on the terminal held, through the value of
    // RAPPEL_IO_PANIC: the main loop must not see that terminal again.
    #[test]
    fn keeps_a_terminal_that_a_panic_left_from_the_main_loop() {
        let mut running = Running::start_panicking_on(Some(b"boom-42".to_vec()));
        // Print the trigger, which the echo of the command does not hold.
        running.wait_for_prompt();
        running.type_text("echo boom-$((6 * 7))\r");
        // The thread marks the terminal failed before it lets go of it,
        // and wakes the main loop, which then gets the panic from every
        // call and neither a snapshot nor a change of the terminal.
        let deadline = Instant::now() + WAIT;
        while running.io.state().is_ok() {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(running.woken.recv_timeout(left).is_ok(), "no panic");
        }
        assert_eq!(running.io.state().err().unwrap().kind(), PANICKED);
        assert_eq!(running.io.state().err().unwrap().kind(), PANICKED);
        assert!(!running.io.snapshot(&mut running.snapshot, |_| true));
        assert_eq!(running.io.update(|_, _| ()), None);
        assert!(!running.io.send_key(&KeyEvent {
            key: Key::Char('x'),
            action: KeyAction::Press,
            mods: Mods::default(),
            consumed: Mods::default(),
            text: "x".to_owned(),
            base: None,
        }));
    }

    // Exercises the end of an IO thread whose tab closes.
    // Simulates closing a tab while its shell waits at its prompt.
    #[test]
    fn ends_and_reaps_the_shell_when_dropped() {
        let mut running = Running::start();
        // Learn the pid of the shell from what it prints.
        running.wait_for_prompt();
        running.type_text("echo \"<$$>\"\r");
        let mut pid = String::new();
        running.wait_for("the pid of the shell", |_, snapshot| {
            let found = lines(snapshot).into_iter().find_map(|line| {
                let inner = line.strip_prefix('<')?.strip_suffix('>')?;
                inner.parse::<u32>().ok().map(|pid| pid.to_string())
            });
            found.map(|found| pid = found).is_some()
        });
        // Drop the IO: the thread hangs the shell up and reaps it, so its
        // entry under /proc goes.
        let Running { io, .. } = running;
        drop(io);
        let entry = std::path::PathBuf::from(format!("/proc/{pid}"));
        let deadline = Instant::now() + WAIT;
        while entry.exists() {
            assert!(Instant::now() < deadline, "the shell was not reaped");
            thread::sleep(Duration::from_millis(10));
        }
    }

    // Exercises the limit of the queue of bytes for the shell.
    // Simulates a program that prints device queries and reads no input,
    // so that the replies pile up in front of keys that it has not read.
    #[test]
    fn drops_the_replies_past_the_limit_of_the_queue() {
        let mut shared = Shared::new(Terminal::new(80, 24));
        // A query below the limit gets its reply queued.
        shared.terminal.advance(b"\x1b[c");
        assert!(shared.queue_replies());
        assert_eq!(shared.input, DA1_REPLY);
        // With the queue close to the limit, a reply that would pass it is
        // dropped whole, and rappel-vt keeps none.
        shared.input.resize(QUEUE_LIMIT - 4, b'x');
        shared.terminal.advance(b"\x1b[c\x1b[c");
        assert!(!shared.queue_replies());
        assert_eq!(shared.input.len(), QUEUE_LIMIT - 4);
        let mut left = Vec::new();
        shared.terminal.take_replies(&mut left);
        assert!(left.is_empty());
        // Once the shell has read its input, replies are queued again.
        shared.input.clear();
        shared.terminal.advance(b"\x1b[c");
        assert!(shared.queue_replies());
        assert_eq!(shared.input, DA1_REPLY);
    }

    // Exercises the jump to the bottom when a key goes to the shell.
    // Simulates a user who scrolled back and then presses Shift, which
    // sends nothing, and then types a letter.
    #[test]
    fn jumps_to_the_bottom_when_a_key_sends_bytes() {
        let mut terminal = Terminal::new(10, 3);
        for line in 1..=10 {
            terminal.advance(format!("{line}\r\n").as_bytes());
        }
        terminal.scroll_view_up(4);
        let mut input = Vec::new();
        let key = |key, text: &str| KeyEvent {
            key,
            action: KeyAction::Press,
            mods: Mods::default(),
            consumed: Mods::default(),
            text: text.to_owned(),
            base: None,
        };
        // A key that sends nothing leaves the view where it is.
        let shift = key(Key::Modifier(ModifierKey::LeftShift), "");
        assert!(!encode_key(&mut terminal, &shift, &mut input));
        assert_eq!(terminal.view_offset(), 4);
        // A letter goes to the shell and brings the view to the bottom.
        assert!(encode_key(
            &mut terminal,
            &key(Key::Char('a'), "a"),
            &mut input
        ));
        assert_eq!((terminal.view_offset(), input.as_slice()), (0, &b"a"[..]));
        // At the bottom, a letter asks for no frame of its own.
        assert!(!encode_key(
            &mut terminal,
            &key(Key::Char('b'), "b"),
            &mut input
        ));
    }

    // Exercises the jump to the bottom when text is pasted.
    // Simulates a user who scrolled back and pastes a command, which brings
    // the view back as in Ghostty.
    #[test]
    fn jumps_to_the_bottom_on_a_paste() {
        let mut terminal = Terminal::new(10, 3);
        for line in 1..=10 {
            terminal.advance(format!("{line}\r\n").as_bytes());
        }
        terminal.scroll_view_up(4);
        let mut input = Vec::new();
        // The paste goes to the shell and brings the view to the bottom.
        assert!(encode_paste(&mut terminal, "ls\n", &mut input));
        assert_eq!(
            (terminal.view_offset(), input.as_slice()),
            (0, &b"ls\r"[..])
        );
        // At the bottom, a paste asks for no frame of its own.
        assert!(!encode_paste(&mut terminal, "ls", &mut input));
    }

    // Exercises the text that an input method commits: it goes to the
    // shell as it is, also while the kitty keyboard protocol would encode
    // a key, and it brings the view to the bottom.
    // Simulates a user who scrolled back in a program that asked for every
    // key as an escape code, and then composes a letter with an accent.
    #[test]
    fn sends_committed_text_as_it_is_and_jumps_to_the_bottom() {
        let mut terminal = Terminal::new(10, 3);
        terminal.advance(b"\x1b[>31u");
        for line in 1..=10 {
            terminal.advance(format!("{line}\r\n").as_bytes());
        }
        terminal.scroll_view_up(4);
        let mut input = Vec::new();
        // No text sends nothing and leaves the view where it is.
        assert!(!encode_text(&mut terminal, "", &mut input));
        assert_eq!((terminal.view_offset(), input.len()), (4, 0));
        // The letter goes as its UTF-8 bytes, where the key of the same
        // letter goes as an escape code, and the view comes to the bottom.
        assert!(encode_text(&mut terminal, "\u{e9}", &mut input));
        assert_eq!(
            (terminal.view_offset(), input.as_slice()),
            (0, "\u{e9}".as_bytes())
        );
        let key = KeyEvent {
            key: Key::Char('\u{e9}'),
            action: KeyAction::Press,
            mods: Mods::default(),
            consumed: Mods::default(),
            text: "\u{e9}".to_owned(),
            base: None,
        };
        input.clear();
        encode_key(&mut terminal, &key, &mut input);
        assert!(input.starts_with(b"\x1b["));
        // At the bottom, text asks for no frame of its own.
        assert!(!encode_text(&mut terminal, "a", &mut input));
    }
}
