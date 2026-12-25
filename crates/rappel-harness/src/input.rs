use std::{
    cell::RefCell,
    fmt::Display,
    os::{fd::OwnedFd, unix::net::UnixStream},
    time::{Duration, Instant},
};

use reis::{
    PendingRequestResult, ei,
    event::{Device, DeviceCapability, EiEvent, EiEventConverter},
    handshake::EiHandshaker,
};
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::{
    Error,
    errors::{ErrorKind, kind::*},
    kwin,
    measure::monotonic,
    session::{READY_TIMEOUT, bad_reply, call},
};

const EIS: &str = "org.kde.KWin.EIS.RemoteDesktop";
const EIS_PATH: &str = "/org/kde/KWin/EIS/RemoteDesktop";
const KEYBOARD_AND_POINTER: i32 = 1 | 2;
const STEP: i32 = 120;

pub(crate) struct Input(RefCell<Client>);

struct Client {
    context: ei::Context,
    events: EiEventConverter,
    devices: Vec<Device>,
    started: u32,
}

impl Input {
    pub(crate) fn connect(bus: &zbus::Connection) -> Result<Input, Error> {
        let reply = call(
            bus,
            kwin::NAME,
            EIS_PATH,
            EIS,
            "connectToEIS",
            &(KEYBOARD_AND_POINTER,),
        )?;
        let (socket, _): (zbus::OwnedFd, i32) = reply.body().deserialize().map_err(bad_reply)?;
        let context =
            ei::Context::new(UnixStream::from(OwnedFd::from(socket))).map_err(disconnected)?;
        let deadline = Instant::now() + READY_TIMEOUT;
        let mut handshaker =
            EiHandshaker::new("rappel-harness", ei::handshake::ContextType::Sender);
        let handshake = loop {
            let event = next_event(&context, deadline)?;
            if let Some(handshake) = handshaker.handle_event(event).map_err(disconnected)? {
                break handshake;
            }
        };
        let mut client = Client {
            events: EiEventConverter::new(&context, handshake),
            context,
            devices: Vec::new(),
            started: 0,
        };
        while client.interface::<ei::Keyboard>().is_none()
            || client.interface::<ei::PointerAbsolute>().is_none()
        {
            let event = next_event(&client.context, deadline)?;
            client.handle(event)?;
        }
        Ok(Input(RefCell::new(client)))
    }

    pub(crate) fn key(&self, code: u32, pressed: bool) -> Result<(), Error> {
        let state = match pressed {
            true => ei::keyboard::KeyState::Press,
            false => ei::keyboard::KeyState::Released,
        };
        self.send(|keyboard: &ei::Keyboard| keyboard.key(code, state))
    }

    pub(crate) fn button(&self, code: u32, pressed: bool) -> Result<(), Error> {
        let state = match pressed {
            true => ei::button::ButtonState::Press,
            false => ei::button::ButtonState::Released,
        };
        self.send(|button: &ei::Button| button.button(code, state))
    }

    pub(crate) fn move_pointer(&self, x: f64, y: f64) -> Result<(), Error> {
        self.send(|pointer: &ei::PointerAbsolute| pointer.motion_absolute(x as f32, y as f32))
    }

    pub(crate) fn scroll(&self, steps: i32) -> Result<(), Error> {
        self.send(|scroll: &ei::Scroll| scroll.scroll_discrete(0, steps * STEP))
    }

    pub(crate) fn scroll_by(&self, distance: f64) -> Result<(), Error> {
        self.send(|scroll: &ei::Scroll| scroll.scroll(0.0, distance as f32))
    }

    fn send<I: ei::Interface>(&self, request: impl FnOnce(&I)) -> Result<(), Error> {
        let mut client = self.0.borrow_mut();
        client.sync()?;
        let Some((device, interface)) = client.interface::<I>() else {
            tracing::warn!(interface = I::NAME, "KWin offers no device for this input");
            return NOT_READY.into();
        };
        request(&interface);
        let time = (monotonic() / 1000).unsigned_abs();
        device
            .device()
            .frame(client.events.connection().serial(), time);
        client.sync()
    }
}

impl Client {
    fn interface<I: ei::Interface>(&self) -> Option<(Device, I)> {
        self.devices
            .iter()
            .find_map(|device| Some((device.clone(), device.interface::<I>()?)))
    }

    fn sync(&mut self) -> Result<(), Error> {
        let done = self.events.connection().connection().sync(1);
        self.flush()?;
        let deadline = Instant::now() + READY_TIMEOUT;
        loop {
            match next_event(&self.context, deadline)? {
                ei::Event::Callback(callback, _) if callback == done => return Ok(()),
                event => self.handle(event)?,
            }
        }
    }

    fn handle(&mut self, event: ei::Event) -> Result<(), Error> {
        self.events.handle_event(event).map_err(disconnected)?;
        while let Some(event) = self.events.next_event() {
            match event {
                EiEvent::SeatAdded(added) => added.seat.bind_capabilities(
                    DeviceCapability::Keyboard
                        | DeviceCapability::PointerAbsolute
                        | DeviceCapability::Button
                        | DeviceCapability::Scroll,
                ),
                EiEvent::DeviceResumed(resumed) => {
                    self.started += 1;
                    resumed
                        .device
                        .device()
                        .start_emulating(resumed.serial, self.started);
                    self.devices.push(resumed.device);
                }
                EiEvent::DevicePaused(paused) => {
                    self.devices.retain(|device| *device != paused.device);
                }
                EiEvent::DeviceRemoved(removed) => {
                    self.devices.retain(|device| *device != removed.device);
                }
                EiEvent::Disconnected(end) => {
                    tracing::warn!(?end, "KWin closed the connection of the input");
                    return DISCONNECTED.into();
                }
                _ => {}
            }
        }
        self.flush()
    }

    fn flush(&self) -> Result<(), Error> {
        self.context
            .flush()
            .map_err(|error| disconnected(error).into())
    }
}

fn next_event(context: &ei::Context, deadline: Instant) -> Result<ei::Event, Error> {
    loop {
        match context.pending_event() {
            Some(PendingRequestResult::Request(event)) => return Ok(event),
            Some(PendingRequestResult::ParseError(error)) => return disconnected(error).into(),
            Some(PendingRequestResult::InvalidObject(_)) => continue,
            None => {}
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if !readable(context, left).map_err(disconnected)? {
            tracing::warn!("KWin did not answer the input in time");
            return NOT_READY.into();
        }
        context.read().map_err(disconnected)?;
    }
}

fn readable(context: &ei::Context, timeout: Duration) -> rustix::io::Result<bool> {
    let timeout = Timespec::try_from(timeout).map_err(|_| rustix::io::Errno::INVAL)?;
    let mut fds = [PollFd::new(context, PollFlags::IN)];
    rustix::io::retry_on_intr(|| poll(&mut fds, Some(&timeout))).map(|ready| ready > 0)
}

fn disconnected(error: impl Display) -> ErrorKind {
    tracing::warn!(%error, "the input of KWin failed");
    DISCONNECTED
}
