use std::{
    fs::File,
    io::Write,
    os::{fd::AsFd, unix::fs::FileExt},
};

use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_offer::WlDataOffer,
        wl_data_source::{self, WlDataSource},
        wl_keyboard::{self, WlKeyboard},
        wl_pointer::{self, WlPointer},
        wl_registry::WlRegistry,
        wl_seat::{self, WlSeat},
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};

use crate::{Error, errors::kind::*};

pub const APP_ID: &str = "io.rbk.rappel.reference";
const SIZE: (i32, i32) = (320, 240);
pub const ACCEPTED_COLOR: [u8; 3] = [0x20, 0xa0, 0x40];
pub const DRAGGED_COLOR: [u8; 3] = [0x80, 0x20, 0xa0];
pub const IDLE_COLOR: [u8; 3] = [0x20, 0x60, 0xc0];
const COLORS: [[u8; 3]; 4] = [
    IDLE_COLOR,
    [0xe0, 0xa0, 0x20],
    DRAGGED_COLOR,
    ACCEPTED_COLOR,
];
const IDLE: usize = 0;
const DRAGGED: usize = 2;
const ACCEPTED: usize = 3;
const STRIPES: [u32; 2] = [0xffff_ffff, 0xff00_0000];
const STRIPE: i32 = 2;
const KEY_D: u32 = 32;

#[derive(Clone, Copy, Debug)]
pub struct Dragged {
    pub mime: &'static str,
    pub content: &'static str,
}

struct Drag {
    dragged: Dragged,
    manager: WlDataDeviceManager,
    device: WlDataDevice,
    pointer: Option<WlPointer>,
}

struct Client {
    shm: WlShm,
    surface: WlSurface,
    keyboard: Option<WlKeyboard>,
    drag: Option<Drag>,
    size: (i32, i32),
    color: usize,
    mode: Mode,
    waiting: bool,
    closed: bool,
    error: Option<Error>,
}

impl Client {
    fn draw(&mut self, qh: &QueueHandle<Self>) {
        if let Err(error) = self.try_draw(qh) {
            self.error = Some(error);
        }
    }

    fn try_draw(&mut self, qh: &QueueHandle<Self>) -> Result<(), Error> {
        let (width, height) = self.size;
        let stride = width * 4;
        let pixels = match self.mode {
            Mode::Striped => (0..width)
                .flat_map(|x| STRIPES[(x / STRIPE % 2) as usize].to_le_bytes())
                .collect::<Vec<u8>>()
                .repeat(height as usize),
            Mode::Still | Mode::Animated => {
                let [r, g, b] = COLORS[self.color];
                [b, g, r, 0xff].repeat((width * height) as usize)
            }
        };
        let fd = memfd_create("rappel-reference", MemfdFlags::CLOEXEC)
            .map_err(|error| buffer_failed(error.into()))?;
        let file = File::from(fd);
        file.write_all_at(&pixels, 0).map_err(buffer_failed)?;
        let pool = self
            .shm
            .create_pool(file.as_fd(), pixels.len() as i32, qh, ());
        let buffer = pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, qh, ());
        pool.destroy();
        self.surface.attach(Some(&buffer), 0, 0);
        self.surface.damage_buffer(0, 0, width, height);
        if self.mode == Mode::Animated && !self.waiting {
            self.surface.frame(qh, ());
            self.waiting = true;
        }
        self.surface.commit();
        Ok(())
    }

    fn show(&mut self, color: usize, qh: &QueueHandle<Self>) {
        if self.color != color {
            self.color = color;
            self.draw(qh);
        }
    }
}

fn buffer_failed(error: std::io::Error) -> Error {
    tracing::warn!(%error, "cannot make a buffer");
    BUFFER_FAILED.into()
}

impl Dispatch<WlRegistry, GlobalListContents> for Client {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        wm_base: &XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for Client {
    fn event(
        client: &mut Self,
        xdg_surface: &XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surface.ack_configure(serial);
            client.draw(qh);
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Client {
    fn event(
        client: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                client.size = if width > 0 && height > 0 {
                    (width, height)
                } else {
                    SIZE
                };
            }
            xdg_toplevel::Event::Close => client.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for Client {
    fn event(
        client: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        else {
            return;
        };
        if capabilities.contains(wl_seat::Capability::Keyboard) && client.keyboard.is_none() {
            client.keyboard = Some(seat.get_keyboard(qh, ()));
        }
        if let Some(drag) = &mut client.drag
            && capabilities.contains(wl_seat::Capability::Pointer)
            && drag.pointer.is_none()
        {
            drag.pointer = Some(seat.get_pointer(qh, ()));
        }
    }
}

impl Dispatch<WlPointer, ()> for Client {
    fn event(
        client: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button {
            serial,
            state: WEnum::Value(wl_pointer::ButtonState::Pressed),
            ..
        } = event
            && let Some(drag) = &client.drag
        {
            let source = drag.manager.create_data_source(qh, ());
            source.offer(drag.dragged.mime.to_owned());
            source.set_actions(DndAction::Copy | DndAction::Move);
            drag.device
                .start_drag(Some(&source), &client.surface, None, serial);
            client.show(DRAGGED, qh);
        }
    }
}

impl Dispatch<WlDataSource, ()> for Client {
    fn event(
        client: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Action {
                dnd_action: WEnum::Value(action),
            } => {
                let color = match action {
                    DndAction::Copy => ACCEPTED,
                    _ => DRAGGED,
                };
                client.show(color, qh);
            }
            wl_data_source::Event::Send { fd, .. } => {
                if let Some(drag) = &client.drag
                    && let Err(error) = File::from(fd).write_all(drag.dragged.content.as_bytes())
                {
                    tracing::warn!(%error, "cannot send what was dragged");
                }
            }
            wl_data_source::Event::DndFinished => client.closed = true,
            wl_data_source::Event::Cancelled => {
                source.destroy();
                client.show(IDLE, qh);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlDataDevice, ()> for Client {
    fn event(
        _: &mut Self,
        _: &WlDataDevice,
        _: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    event_created_child!(Client, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

impl Dispatch<WlKeyboard, ()> for Client {
    fn event(
        client: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            key,
            state: WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } = event
        {
            if key == KEY_D {
                client.closed = true;
                return;
            }
            client.color = usize::from(client.color == 0);
            client.draw(qh);
        }
    }
}

impl Dispatch<WlBuffer, ()> for Client {
    fn event(
        _: &mut Self,
        buffer: &WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            buffer.destroy();
        }
    }
}

impl Dispatch<WlCallback, ()> for Client {
    fn event(
        client: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            client.waiting = false;
            client.color = 1 - client.color;
            client.draw(qh);
        }
    }
}

delegate_noop!(Client: ignore WlCompositor);
delegate_noop!(Client: ignore WlSurface);
delegate_noop!(Client: ignore WlShm);
delegate_noop!(Client: ignore WlShmPool);
delegate_noop!(Client: ignore WlDataDeviceManager);
delegate_noop!(Client: ignore WlDataOffer);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Still,
    Animated,
    Striped,
}

pub fn run(connection: &Connection) -> Result<(), Error> {
    serve(connection, Mode::Still, None)
}

pub fn drag(connection: &Connection, dragged: Dragged) -> Result<(), Error> {
    serve(connection, Mode::Still, Some(dragged))
}

pub fn animate(connection: &Connection) -> Result<(), Error> {
    serve(connection, Mode::Animated, None)
}

pub fn stripes(connection: &Connection) -> Result<(), Error> {
    serve(connection, Mode::Striped, None)
}

fn serve(connection: &Connection, mode: Mode, dragged: Option<Dragged>) -> Result<(), Error> {
    let (globals, mut queue) = registry_queue_init::<Client>(connection).map_err(|error| {
        tracing::warn!(%error, "cannot list the globals");
        NO_COMPOSITOR
    })?;
    let qh = queue.handle();
    let missing = |error| {
        tracing::warn!(%error, "the compositor lacks a global");
        MISSING_GLOBAL
    };
    let compositor: WlCompositor = globals.bind(&qh, 4..=6, ()).map_err(missing)?;
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).map_err(missing)?;
    let wm_base: XdgWmBase = globals.bind(&qh, 1..=6, ()).map_err(missing)?;
    let seat: WlSeat = globals.bind(&qh, 1..=9, ()).map_err(missing)?;
    let drag = match dragged {
        Some(dragged) => {
            let manager: WlDataDeviceManager = globals.bind(&qh, 3..=3, ()).map_err(missing)?;
            Some(Drag {
                dragged,
                device: manager.get_data_device(&seat, &qh, ()),
                manager,
                pointer: None,
            })
        }
        None => None,
    };
    let surface = compositor.create_surface(&qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
    let toplevel = xdg_surface.get_toplevel(&qh, ());
    toplevel.set_app_id(APP_ID.to_owned());
    toplevel.set_title("rappel reference client".to_owned());
    surface.commit();
    let mut client = Client {
        shm,
        surface,
        keyboard: None,
        drag,
        size: SIZE,
        color: IDLE,
        mode,
        waiting: false,
        closed: false,
        error: None,
    };
    while !client.closed {
        queue.blocking_dispatch(&mut client).map_err(|error| {
            tracing::warn!(%error, "the connection to the compositor failed");
            DISCONNECTED
        })?;
        if let Some(error) = client.error.take() {
            return Err(error);
        }
    }
    Ok(())
}
