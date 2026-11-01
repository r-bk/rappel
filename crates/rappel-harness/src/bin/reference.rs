use std::fs::File;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;

use rappel_harness::Error;
use rappel_harness::errors::kind::*;
use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::xdg::shell::client::xdg_surface::{self, XdgSurface};
use wayland_protocols::xdg::shell::client::xdg_toplevel::{self, XdgToplevel};
use wayland_protocols::xdg::shell::client::xdg_wm_base::{self, XdgWmBase};

const APP_ID: &str = "io.github.r_bk.Rappel.Reference";
const SIZE: (i32, i32) = (320, 240);
const COLORS: [u32; 2] = [0xff20_60c0, 0xffe0_a020];

struct Client {
    shm: WlShm,
    surface: WlSurface,
    keyboard: Option<WlKeyboard>,
    size: (i32, i32),
    color: usize,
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
        let pixels = COLORS[self.color]
            .to_le_bytes()
            .repeat((width * height) as usize);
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
        self.surface.commit();
        Ok(())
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
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
            && capabilities.contains(wl_seat::Capability::Keyboard)
            && client.keyboard.is_none()
        {
            client.keyboard = Some(seat.get_keyboard(qh, ()));
        }
    }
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
            state: WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } = event
        {
            client.color = 1 - client.color;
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

delegate_noop!(Client: ignore WlCompositor);
delegate_noop!(Client: ignore WlSurface);
delegate_noop!(Client: ignore WlShm);
delegate_noop!(Client: ignore WlShmPool);

fn main() -> Result<(), Error> {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let connection = Connection::connect_to_env().map_err(|error| {
        tracing::warn!(%error, "cannot connect to the compositor");
        Error::from(NO_COMPOSITOR)
    })?;
    let (globals, mut queue) = registry_queue_init::<Client>(&connection).map_err(|error| {
        tracing::warn!(%error, "cannot list the globals");
        Error::from(NO_COMPOSITOR)
    })?;
    let qh = queue.handle();
    let missing = |error| {
        tracing::warn!(%error, "the compositor lacks a global");
        Error::from(MISSING_GLOBAL)
    };
    let compositor: WlCompositor = globals.bind(&qh, 4..=6, ()).map_err(missing)?;
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).map_err(missing)?;
    let wm_base: XdgWmBase = globals.bind(&qh, 1..=6, ()).map_err(missing)?;
    let _seat: WlSeat = globals.bind(&qh, 1..=9, ()).map_err(missing)?;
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
        size: SIZE,
        color: 0,
        closed: false,
        error: None,
    };
    while !client.closed {
        queue.blocking_dispatch(&mut client).map_err(|error| {
            tracing::warn!(%error, "the connection to the compositor failed");
            Error::from(DISCONNECTED)
        })?;
        if let Some(error) = client.error.take() {
            return Err(error);
        }
    }
    Ok(())
}
