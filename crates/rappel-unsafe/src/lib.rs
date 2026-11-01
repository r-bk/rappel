use std::ptr::NonNull;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use errors::Error;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle,
    WaylandWindowHandle, WindowHandle,
};
use wayland_backend::client::Backend;
use wayland_client::Proxy;
use wayland_client::protocol::wl_surface::WlSurface;

use crate::errors::kind::*;

pub struct WaylandSurfaceHandle {
    backend: Backend,
    surface: WlSurface,
}

impl WaylandSurfaceHandle {
    pub fn new(surface: WlSurface) -> Result<Self, Error> {
        let Some(backend) = surface.backend().upgrade() else {
            tracing::info!(surface = %surface.id(), "the Wayland connection of the surface is closed");
            return WAYLAND_CONNECTION_CLOSED.into();
        };
        Ok(Self { backend, surface })
    }
}

impl HasDisplayHandle for WaylandSurfaceHandle {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.backend.display_handle()
    }
}

impl HasWindowHandle for WaylandSurfaceHandle {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let surface =
            NonNull::new(self.surface.id().as_ptr().cast()).ok_or(HandleError::Unavailable)?;
        let raw = RawWindowHandle::Wayland(WaylandWindowHandle::new(surface));
        // SAFETY: `surface` points to a live `wl_surface` proxy, because
        // `as_ptr` returns null once the proxy is destroyed. It belongs to the
        // display of `self.backend`, which `self` keeps connected, so the
        // pointer stays valid while `self` is borrowed, as long as nothing
        // destroys the surface: the crate's AGENTS.md binds every user of this
        // handle to that rule.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::Duration;

    use raw_window_handle::{
        HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
    };
    use wayland_client::globals::{GlobalListContents, registry_queue_init};
    use wayland_client::protocol::wl_compositor::WlCompositor;
    use wayland_client::protocol::wl_registry::WlRegistry;
    use wayland_client::protocol::wl_surface::WlSurface;
    use wayland_client::{Connection, Proxy, QueueHandle, delegate_noop};
    use wayland_server::protocol::wl_compositor::{self, WlCompositor as ServerCompositor};
    use wayland_server::protocol::wl_surface::WlSurface as ServerSurface;
    use wayland_server::{
        Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
    };

    use super::WaylandSurfaceHandle;
    use crate::errors::kind::*;

    struct Server;

    impl GlobalDispatch<ServerCompositor, ()> for Server {
        fn bind(
            _: &mut Self,
            _: &DisplayHandle,
            _: &Client,
            resource: New<ServerCompositor>,
            _: &(),
            data_init: &mut DataInit<'_, Self>,
        ) {
            data_init.init(resource, ());
        }
    }

    impl Dispatch<ServerCompositor, ()> for Server {
        fn request(
            _: &mut Self,
            _: &Client,
            _: &ServerCompositor,
            request: wl_compositor::Request,
            _: &(),
            _: &DisplayHandle,
            data_init: &mut DataInit<'_, Self>,
        ) {
            if let wl_compositor::Request::CreateSurface { id } = request {
                data_init.init(id, ());
            }
        }
    }

    impl Dispatch<ServerSurface, ()> for Server {
        fn request(
            _: &mut Self,
            _: &Client,
            _: &ServerSurface,
            _: <ServerSurface as Resource>::Request,
            _: &(),
            _: &DisplayHandle,
            _: &mut DataInit<'_, Self>,
        ) {
        }
    }

    struct App;

    impl wayland_client::Dispatch<WlRegistry, GlobalListContents> for App {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: <WlRegistry as Proxy>::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    delegate_noop!(App: ignore WlCompositor);
    delegate_noop!(App: ignore WlSurface);

    struct Compositor {
        stop: Arc<AtomicBool>,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl Drop for Compositor {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(thread) = self.thread.take() {
                thread.join().unwrap();
            }
        }
    }

    fn connect() -> (Compositor, Connection) {
        let (server_end, client_end) = UnixStream::pair().unwrap();
        let mut display = Display::<Server>::new().unwrap();
        let mut handle = display.handle();
        handle.create_global::<Server, ServerCompositor, ()>(6, ());
        handle.insert_client(server_end, Arc::new(())).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let running = stop.clone();
        let thread = thread::spawn(move || {
            let mut server = Server;
            while !running.load(Ordering::Relaxed) {
                display.dispatch_clients(&mut server).unwrap();
                display.flush_clients().unwrap();
                thread::sleep(Duration::from_millis(1));
            }
        });
        let compositor = Compositor {
            stop,
            thread: Some(thread),
        };
        (compositor, Connection::from_socket(client_end).unwrap())
    }

    // Exercises the window and display handles of a live surface.
    // Simulates a client that made a wl_surface on an in-process compositor.
    #[test]
    fn hands_out_the_surface_and_its_display() {
        // Connect to the in-process compositor and make a surface on it.
        let (_compositor, connection) = connect();
        let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
        let qh = queue.handle();
        let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
        let surface = compositor.create_surface(&qh, ());
        let handle = WaylandSurfaceHandle::new(surface.clone()).unwrap();
        // Check that the window handle points to the surface's proxy.
        let RawWindowHandle::Wayland(window) = handle.window_handle().unwrap().as_raw() else {
            panic!("not a Wayland window handle");
        };
        assert_eq!(window.surface.as_ptr(), surface.id().as_ptr().cast());
        // Check that the display handle points to the connection's display.
        let RawDisplayHandle::Wayland(display) = handle.display_handle().unwrap().as_raw() else {
            panic!("not a Wayland display handle");
        };
        assert_eq!(
            display.display.as_ptr(),
            connection.backend().display_ptr().cast()
        );
    }

    // Exercises the window handle of a destroyed surface.
    // Simulates a client that destroyed the surface before asking for it.
    #[test]
    fn refuses_a_destroyed_surface() {
        // Make a surface and a handle for it, then destroy the surface.
        let (_compositor, connection) = connect();
        let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
        let qh = queue.handle();
        let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
        let surface = compositor.create_surface(&qh, ());
        let handle = WaylandSurfaceHandle::new(surface.clone()).unwrap();
        surface.destroy();
        // Check that the handle no longer hands out a pointer.
        assert!(matches!(
            handle.window_handle(),
            Err(HandleError::Unavailable)
        ));
    }

    // Exercises the hold the handle keeps on the connection.
    // Simulates a client that drops its connection while a handle lives.
    #[test]
    fn keeps_the_connection_open() {
        // Make a surface and a handle for it.
        let (_compositor, connection) = connect();
        let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
        let qh = queue.handle();
        let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
        let surface = compositor.create_surface(&qh, ());
        let handle = WaylandSurfaceHandle::new(surface.clone()).unwrap();
        // Drop the client's own references to the connection.
        drop(queue);
        drop(connection);
        // Check that the connection stays open and the handle still works.
        assert!(surface.backend().upgrade().is_some());
        assert!(handle.window_handle().is_ok());
    }

    // Exercises the constructor on a closed connection.
    // Simulates a client that makes a handle after dropping its connection.
    #[test]
    fn refuses_a_surface_of_a_closed_connection() {
        // Make a surface, then drop every strong reference to its connection.
        let (_compositor, connection) = connect();
        let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
        let qh = queue.handle();
        let compositor: WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
        let surface = compositor.create_surface(&qh, ());
        drop(queue);
        drop(connection);
        // Check that no handle is made.
        let error = WaylandSurfaceHandle::new(surface).err().unwrap();
        assert_eq!(error.kind(), WAYLAND_CONNECTION_CLOSED);
    }
}
