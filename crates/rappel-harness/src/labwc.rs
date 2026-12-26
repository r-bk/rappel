use std::{
    cell::RefCell,
    fmt::Display,
    fs::File,
    io::{self, ErrorKind},
    os::{
        fd::AsFd,
        unix::{fs::FileExt, net::UnixStream},
    },
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{MemfdFlags, memfd_create},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
    backend::WaylandError,
    delegate_noop, event_created_child,
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::{self, WlCallback},
        wl_output::{self, WlOutput},
        wl_pointer::ButtonState,
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
    },
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_wlr::{
    foreign_toplevel::v1::client::{
        zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
        zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
    },
    screencopy::v1::client::{
        zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
        zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
    },
    virtual_pointer::v1::client::{
        zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
        zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
    },
};

use crate::{
    App, Error, Frame, capture,
    errors::{self, kind::*},
    measure::monotonic,
    session::READY_TIMEOUT,
};

pub(crate) const DISPLAY: &str = "wayland-0";
pub(crate) const MONITOR: (u32, u32) = (1280, 720);
pub(crate) const ENV: [(&str, &str); 3] = [
    ("WLR_BACKENDS", "headless"),
    ("WLR_RENDERER", "pixman"),
    ("WLR_LIBINPUT_NO_DEVICES", "1"),
];
const KEYMAP: &str = "\
xkb_keymap {
    xkb_keycodes { include \"evdev+aliases(qwerty)\" };
    xkb_types { include \"complete\" };
    xkb_compat { include \"complete\" };
    xkb_symbols { include \"pc+us+inet(evdev)\" };
};
\0";
const XKB_V1: u32 = 1;
const MODIFIERS: [([u32; 2], u32); 4] = [
    ([42, 54], 1 << 0),
    ([29, 97], 1 << 2),
    ([56, 100], 1 << 3),
    ([125, 126], 1 << 6),
];
const STEPS: f64 = 256.0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Toplevel {
    pub app_id: String,
    pub title: String,
    pub focused: bool,
    pub minimized: bool,
    pub fullscreen: bool,
}

impl Toplevel {
    fn set_states(&mut self, states: &[u8]) {
        let (states, _) = states.as_chunks();
        let has = |state: zwlr_foreign_toplevel_handle_v1::State| {
            states.contains(&u32::from(state).to_ne_bytes())
        };
        self.focused = has(zwlr_foreign_toplevel_handle_v1::State::Activated);
        self.minimized = has(zwlr_foreign_toplevel_handle_v1::State::Minimized);
        self.fullscreen = has(zwlr_foreign_toplevel_handle_v1::State::Fullscreen);
    }
}

pub(crate) struct Labwc(RefCell<Client>);

struct Client {
    connection: Connection,
    queue: EventQueue<State>,
    state: State,
    shm: WlShm,
    keyboard: ZwpVirtualKeyboardV1,
    modifiers: u32,
    pointer: ZwlrVirtualPointerV1,
    screencopy: ZwlrScreencopyManagerV1,
    width: u32,
}

#[derive(Default)]
struct State {
    synced: bool,
    globals: Vec<(u32, String, u32)>,
    outputs: Vec<(WlOutput, String)>,
    toplevels: Vec<(ZwlrForeignToplevelHandleV1, Toplevel)>,
    shot: Shot,
}

#[derive(Default)]
struct Shot {
    buffer: Option<Buffer>,
    offered: bool,
    ended: Option<bool>,
}

#[derive(Clone, Copy)]
struct Buffer {
    format: wl_shm::Format,
    width: u32,
    height: u32,
    stride: u32,
}

impl Labwc {
    pub(crate) fn connect(stream: UnixStream, monitors: u32) -> Result<Labwc, Error> {
        let connection = Connection::from_socket(stream).map_err(disconnected)?;
        let mut queue = connection.new_event_queue::<State>();
        let qh = queue.handle();
        let registry = connection.display().get_registry(&qh, ());
        let mut state = State::default();
        sync(&connection, &mut queue, &mut state)?;
        let seat: WlSeat = state.bind(&registry, &qh, 1)?;
        let shm: WlShm = state.bind(&registry, &qh, 1)?;
        let keyboards: ZwpVirtualKeyboardManagerV1 = state.bind(&registry, &qh, 1)?;
        let pointers: ZwlrVirtualPointerManagerV1 = state.bind(&registry, &qh, 1)?;
        let screencopy: ZwlrScreencopyManagerV1 = state.bind(&registry, &qh, 3)?;
        let _toplevels: ZwlrForeignToplevelManagerV1 = state.bind(&registry, &qh, 2)?;
        state.outputs = state
            .globals
            .iter()
            .filter(|(_, interface, _)| interface == WlOutput::interface().name)
            .map(|(name, _, _)| (registry.bind(*name, 4, &qh, ()), String::new()))
            .collect();
        let keyboard = keyboards.create_virtual_keyboard(&seat, &qh, ());
        let keymap = memory(KEYMAP.as_bytes())?;
        keyboard.keymap(XKB_V1, keymap.as_fd(), KEYMAP.len() as u32);
        let mut client = Client {
            connection,
            queue,
            state,
            shm,
            keyboard,
            modifiers: 0,
            pointer: pointers.create_virtual_pointer(Some(&seat), &qh, ()),
            screencopy,
            width: MONITOR.0 * monitors,
        };
        client.sync()?;
        client.state.outputs.sort_by(|a, b| a.1.cmp(&b.1));
        if client.state.outputs.len() != monitors as usize {
            let outputs = client.state.outputs.len();
            tracing::warn!(outputs, monitors, "labwc has another number of outputs");
            return NOT_READY.into();
        }
        Ok(Labwc(RefCell::new(client)))
    }

    pub(crate) fn key(&self, code: u32, pressed: bool) -> Result<(), Error> {
        let mut client = self.0.borrow_mut();
        client.keyboard.key(now(), code, u32::from(pressed));
        if let Some((_, bit)) = MODIFIERS.iter().find(|(codes, _)| codes.contains(&code)) {
            match pressed {
                true => client.modifiers |= bit,
                false => client.modifiers &= !bit,
            }
            client.keyboard.modifiers(client.modifiers, 0, 0, 0);
        }
        client.sync()
    }

    pub(crate) fn button(&self, code: u32, pressed: bool) -> Result<(), Error> {
        let mut client = self.0.borrow_mut();
        let state = match pressed {
            true => ButtonState::Pressed,
            false => ButtonState::Released,
        };
        client.pointer.button(now(), code, state);
        client.pointer.frame();
        client.sync()
    }

    pub(crate) fn move_pointer(&self, x: f64, y: f64) -> Result<(), Error> {
        let mut client = self.0.borrow_mut();
        let steps = |at: f64| (at * STEPS).round() as u32;
        client.pointer.motion_absolute(
            now(),
            steps(x),
            steps(y),
            steps(client.width.into()),
            steps(MONITOR.1.into()),
        );
        client.pointer.frame();
        client.sync()
    }

    pub(crate) fn toplevels(&self) -> Result<Vec<Toplevel>, Error> {
        let mut client = self.0.borrow_mut();
        client.sync()?;
        let toplevels = client.state.toplevels.iter();
        Ok(toplevels.map(|(_, toplevel)| toplevel.clone()).collect())
    }

    pub(crate) fn set_fullscreen(&self, app_id: &str, fullscreen: bool) -> Result<(), Error> {
        let mut client = self.0.borrow_mut();
        client.sync()?;
        let mut toplevels = client.state.toplevels.iter();
        let Some((handle, _)) = toplevels.find(|(_, toplevel)| toplevel.app_id == app_id) else {
            tracing::info!(app_id, "labwc has no window of the app");
            return NOT_READY.into();
        };
        match fullscreen {
            true => handle.set_fullscreen(None),
            false => handle.unset_fullscreen(),
        }
        client.sync()
    }

    pub(crate) fn frame(&self, monitor: usize) -> Result<Frame, Error> {
        self.0.borrow_mut().frame(monitor)
    }
}

impl Client {
    fn sync(&mut self) -> Result<(), Error> {
        sync(&self.connection, &mut self.queue, &mut self.state)
    }

    fn wait(&mut self, done: impl Fn(&State) -> bool) -> Result<(), Error> {
        wait(&mut self.queue, &mut self.state, done)
    }

    fn frame(&mut self, monitor: usize) -> Result<Frame, Error> {
        let qh = self.queue.handle();
        let Some((output, _)) = self.state.outputs.get(monitor) else {
            tracing::info!(monitor, "the session has no such monitor");
            return CAPTURE_FAILED.into();
        };
        let shot = self.screencopy.capture_output(0, output, &qh, ());
        self.state.shot = Shot::default();
        self.wait(|state| state.shot.offered || state.shot.ended.is_some())?;
        let Some(buffer) = self.state.shot.buffer else {
            tracing::warn!("labwc offers no buffer for the screenshot");
            return CAPTURE_FAILED.into();
        };
        let opaque = match buffer.format {
            wl_shm::Format::Xrgb8888 => true,
            wl_shm::Format::Argb8888 => false,
            other => {
                tracing::warn!(?other, "labwc takes screenshots in an unexpected format");
                return CAPTURE_FAILED.into();
            }
        };
        let Buffer {
            format,
            width,
            height,
            stride,
        } = buffer;
        let mut bytes = vec![0; stride as usize * height as usize];
        let file = memory(&bytes)?;
        let size = bytes.len() as i32;
        let pool = self.shm.create_pool(file.as_fd(), size, &qh, ());
        let (columns, rows, row) = (width as i32, height as i32, stride as i32);
        let copy = pool.create_buffer(0, columns, rows, row, format, &qh, ());
        pool.destroy();
        shot.copy(&copy);
        self.wait(|state| state.shot.ended.is_some())?;
        shot.destroy();
        copy.destroy();
        if self.state.shot.ended != Some(true) {
            tracing::warn!("labwc failed to take the screenshot");
            return CAPTURE_FAILED.into();
        }
        file.read_exact_at(&mut bytes, 0).map_err(buffer_failed)?;
        capture::from_shm(&bytes, width, height, stride as usize, opaque)
    }
}

impl State {
    fn bind<I>(
        &self,
        registry: &WlRegistry,
        qh: &QueueHandle<State>,
        version: u32,
    ) -> Result<I, Error>
    where
        I: Proxy + 'static,
        State: Dispatch<I, ()>,
    {
        let wanted = I::interface().name;
        let found = self
            .globals
            .iter()
            .find(|(_, interface, offered)| interface == wanted && *offered >= version);
        let Some((name, ..)) = found else {
            tracing::warn!(wanted, version, "labwc lacks a global");
            return MISSING_GLOBAL.into();
        };
        Ok(registry.bind(*name, version, qh, ()))
    }
}

fn sync(
    connection: &Connection,
    queue: &mut EventQueue<State>,
    state: &mut State,
) -> Result<(), Error> {
    state.synced = false;
    connection.display().sync(&queue.handle(), ());
    wait(queue, state, |state| state.synced)
}

fn wait(
    queue: &mut EventQueue<State>,
    state: &mut State,
    done: impl Fn(&State) -> bool,
) -> Result<(), Error> {
    let deadline = Instant::now() + READY_TIMEOUT;
    loop {
        queue.dispatch_pending(state).map_err(disconnected)?;
        if done(state) {
            return Ok(());
        }
        queue.flush().map_err(disconnected)?;
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        let left = deadline.saturating_duration_since(Instant::now());
        if !readable(guard.connection_fd(), left).map_err(disconnected)? {
            tracing::warn!("labwc did not answer in time");
            return NOT_READY.into();
        }
        match guard.read() {
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
            read => drop(read.map_err(disconnected)?),
        }
    }
}

impl Dispatch<WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            state.globals.push((name, interface, version));
        }
    }
}

impl Dispatch<WlCallback, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.synced = true;
    }
}

impl Dispatch<WlOutput, ()> for State {
    fn event(
        state: &mut Self,
        output: &WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            let mut outputs = state.outputs.iter_mut();
            if let Some((_, known)) = outputs.find(|(known, _)| known == output) {
                *known = name;
            }
        }
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            state.toplevels.push((toplevel, Toplevel::default()));
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut toplevels = state.toplevels.iter_mut();
        let Some((_, toplevel)) = toplevels.find(|(known, _)| known == handle) else {
            return;
        };
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::Title { title } => toplevel.title = title,
            zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => toplevel.app_id = app_id,
            zwlr_foreign_toplevel_handle_v1::Event::State { state } => toplevel.set_states(&state),
            zwlr_foreign_toplevel_handle_v1::Event::Closed => {
                state.toplevels.retain(|(known, _)| known != handle);
                handle.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrScreencopyFrameV1,
        event: zwlr_screencopy_frame_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let shot = &mut state.shot;
        match event {
            zwlr_screencopy_frame_v1::Event::Buffer {
                format: WEnum::Value(format),
                width,
                height,
                stride,
            } => {
                shot.buffer = Some(Buffer {
                    format,
                    width,
                    height,
                    stride,
                });
            }
            zwlr_screencopy_frame_v1::Event::BufferDone => shot.offered = true,
            zwlr_screencopy_frame_v1::Event::Ready { .. } => shot.ended = Some(true),
            zwlr_screencopy_frame_v1::Event::Failed => shot.ended = Some(false),
            _ => {}
        }
    }
}

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlShmPool);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ignore ZwpVirtualKeyboardV1);
delegate_noop!(State: ignore ZwlrVirtualPointerManagerV1);
delegate_noop!(State: ignore ZwlrVirtualPointerV1);
delegate_noop!(State: ignore ZwlrScreencopyManagerV1);

pub(crate) fn config(apps: &[App]) -> String {
    let bindings: String = apps
        .iter()
        .flat_map(|app| app.shortcuts.iter().map(move |shortcut| (app, shortcut)))
        .map(|(app, (id, trigger))| {
            format!(
                "    <keybind key=\"{trigger}\">\n      \
                 <action name=\"Execute\" command=\"{} {id}\"/>\n    \
                 </keybind>\n",
                app.exec.display()
            )
        })
        .collect();
    format!("<labwc_config>\n  <keyboard>\n{bindings}  </keyboard>\n</labwc_config>\n")
}

fn memory(bytes: &[u8]) -> Result<File, Error> {
    let fd = memfd_create("rappel-harness", MemfdFlags::CLOEXEC)
        .map_err(|error| buffer_failed(error.into()))?;
    let file = File::from(fd);
    file.write_all_at(bytes, 0).map_err(buffer_failed)?;
    Ok(file)
}

fn buffer_failed(error: io::Error) -> errors::ErrorKind {
    tracing::warn!(%error, "cannot share memory with labwc");
    BUFFER_FAILED
}

fn readable(fd: impl AsFd, timeout: Duration) -> rustix::io::Result<bool> {
    let timeout = Timespec::try_from(timeout).map_err(|_| rustix::io::Errno::INVAL)?;
    let mut fds = [PollFd::new(&fd, PollFlags::IN)];
    rustix::io::retry_on_intr(|| poll(&mut fds, Some(&timeout))).map(|ready| ready > 0)
}

fn now() -> u32 {
    (monotonic() / 1_000_000) as u32
}

fn disconnected(error: impl Display) -> errors::ErrorKind {
    tracing::warn!(%error, "the connection to labwc failed");
    DISCONNECTED
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the key bindings that a labwc session starts with.
    // Simulates an app with a shortcut and one without any.
    #[test]
    fn binds_the_shortcuts_of_apps() {
        let app = |shortcuts: &[(&str, &str)]| App {
            id: "io.rbk.rappel".to_owned(),
            exec: "/bin/rappel".into(),
            shortcuts: shortcuts
                .iter()
                .map(|(id, trigger)| (id.to_string(), trigger.to_string()))
                .collect(),
        };
        // The key runs the program with the id of the shortcut as its
        // command.
        assert_eq!(
            config(&[app(&[("toggle", "F12")])]),
            "<labwc_config>\n  <keyboard>\n    <keybind key=\"F12\">\n      \
             <action name=\"Execute\" command=\"/bin/rappel toggle\"/>\n    \
             </keybind>\n  </keyboard>\n</labwc_config>\n"
        );
        // An app without shortcuts binds nothing.
        assert_eq!(
            config(&[app(&[])]),
            "<labwc_config>\n  <keyboard>\n  </keyboard>\n</labwc_config>\n"
        );
    }

    // Exercises reading the states of a window.
    // Simulates a fullscreen window with the focus that loses both.
    #[test]
    fn reads_the_states_of_a_window() {
        use zwlr_foreign_toplevel_handle_v1::State::{Activated, Fullscreen, Minimized};

        let bytes = |states: &[zwlr_foreign_toplevel_handle_v1::State]| -> Vec<u8> {
            states
                .iter()
                .flat_map(|state| u32::from(*state).to_ne_bytes())
                .collect()
        };
        let flags =
            |toplevel: &Toplevel| (toplevel.focused, toplevel.minimized, toplevel.fullscreen);
        let mut toplevel = Toplevel::default();
        // Both states are there.
        toplevel.set_states(&bytes(&[Activated, Fullscreen]));
        assert_eq!(flags(&toplevel), (true, false, true));
        // The next states replace them.
        toplevel.set_states(&bytes(&[Minimized]));
        assert_eq!(flags(&toplevel), (false, true, false));
    }
}
