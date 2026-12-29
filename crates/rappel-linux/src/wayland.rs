use std::{
    os::unix::net::UnixStream,
    path::Path,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use rappel_unsafe::WaylandSurfaceHandle;
use rappel_vt::{KeyEvent, Mods, PointerName};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region},
    data_device_manager::{
        DataDeviceManagerState, WritePipe,
        data_device::{DataDevice, DataDeviceHandler},
        data_offer::{DataOfferHandler, DragOffer},
        data_source::{CopyPasteSource, DataSourceHandler},
    },
    delegate_dispatch2, delegate_registry,
    dispatch2::Dispatch2,
    output::{OutputHandler, OutputState},
    primary_selection::{
        PrimarySelectionManagerState,
        device::{PrimarySelectionDevice, PrimarySelectionDeviceHandler},
        selection::{PrimarySelectionSource, PrimarySelectionSourceHandler},
    },
    reexports::{
        calloop::{
            EventLoop, Interest, LoopHandle, Mode, PostAction, RegistrationToken, channel,
            generic::Generic,
            ping::{Ping, make_ping},
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
        protocols_wlr::foreign_toplevel::v1::client::{
            zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
            zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        pointer::{self as seat_pointer, PointerEventKind, PointerHandler},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        xdg::{
            XdgShell, XdgSurface,
            window::{DecorationMode, Window, WindowConfigure, WindowDecorations, WindowHandler},
        },
    },
    shm::{
        Shm, ShmHandler,
        slot::{Buffer, SlotPool},
    },
};
use wayland_client::{
    Connection, Proxy, QueueHandle, WEnum, event_created_child,
    globals::registry_queue_init,
    protocol::{
        wl_buffer::WlBuffer,
        wl_data_device::WlDataDevice,
        wl_data_device_manager::DndAction,
        wl_data_source::WlDataSource,
        wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard},
        wl_output::{self, WlOutput},
        wl_pointer::WlPointer,
        wl_seat::WlSeat,
        wl_shm,
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::{
    ext::background_effect::v1::client::{
        ext_background_effect_manager_v1::{self, ExtBackgroundEffectManagerV1},
        ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
    },
    wp::{
        cursor_shape::v1::client::{
            wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
            wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
        },
        fractional_scale::v1::client::{
            wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
            wp_fractional_scale_v1::{self, WpFractionalScaleV1},
        },
        primary_selection::zv1::client::{
            zwp_primary_selection_device_v1::ZwpPrimarySelectionDeviceV1,
            zwp_primary_selection_source_v1::ZwpPrimarySelectionSourceV1,
        },
        single_pixel_buffer::v1::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1,
        text_input::zv3::client::{
            zwp_text_input_manager_v3::ZwpTextInputManagerV3,
            zwp_text_input_v3::{self, ZwpTextInputV3},
        },
        viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
    },
    xdg::{
        activation::v1::client::{
            xdg_activation_token_v1::{self, XdgActivationTokenV1},
            xdg_activation_v1::XdgActivationV1,
        },
        shell::client::xdg_toplevel::ResizeEdge,
        system_bell::v1::client::xdg_system_bell_v1::XdgSystemBellV1,
    },
};

use crate::{
    Error,
    clipboard::{self, OFFERED, Selection},
    cover::Cover,
    delay::Delay,
    desktop::{self, Desktop},
    drops::{self, Dropped, Taken},
    errors::kind::*,
    hold::{Hold, Step},
    icon::{self, Icon, Order},
    instance::{Call, Reply, Request, Requests},
    keyboard::{Keys, Repeat},
    notify::{self, Notice, Outbox},
    opener::{self, Target},
    placement::Placement,
    pointer::{self, Edge, PointerEvent, PointerKind, PointerShape, Wheel},
    portal::{self, Shortcut},
    scope::Scopes,
    text_input::{Applied, Ime, Preedit, TextInput},
    watch::Watch,
};

const FALLBACK_SIZE: (u32, u32) = (800, 600);
const LAYER_SHELL: (&str, u32) = ("zwlr_layer_shell_v1", 4);
const FOREIGN_TOPLEVEL: (&str, u32) = ("zwlr_foreign_toplevel_manager_v1", 2);
const TITLE_BYTES: usize = 1024;
const TOKEN_BYTES: usize = 1024;
const SETTLE: Duration = Duration::from_millis(200);
pub(crate) const SCALE_DENOMINATOR: f64 = 120.0;

pub fn has_wayland_library() -> bool {
    wayland_sys::client::is_lib_available()
}

pub fn has_wayland_compositor(display: &Path, runtime: Option<&Path>) -> bool {
    let socket = match (display.is_absolute(), runtime) {
        (true, _) => display.to_path_buf(),
        (false, Some(runtime)) if runtime.is_absolute() => runtime.join(display),
        (false, _) => return false,
    };
    UnixStream::connect(socket).is_ok()
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlatformOptions {
    pub app_id: String,
    pub title: String,
    pub placement: Placement,
    pub window: bool,
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Configure {
        width: u32,
        height: u32,
        scale: f64,
        margin: u32,
        resizable: bool,
        maximized: bool,
        fullscreen: bool,
        tiled: bool,
        decorated: bool,
    },
    Frame,
    Close,
    Request {
        request: Request,
        token: Option<String>,
    },
    Quit {
        token: Option<String>,
        reply: Option<Reply>,
    },
    Restart {
        token: Option<String>,
        reply: Option<Reply>,
        caller: Option<u32>,
    },
    Focus(bool),
    Key(KeyEvent),
    Pointer(PointerEvent),
    Paste(String),
    Drop {
        x: f64,
        y: f64,
        dropped: Dropped,
    },
    Wake,
    OpenAbout {
        token: Option<String>,
    },
    About(AboutEvent),
    Desktop(Desktop),
    FileChanged,
    NoticeClicked(String),
    Preedit(Option<Preedit>),
    Committed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum AboutEvent {
    Configure { scale: f64, decorated: bool },
    Focus(bool),
    Pointer(PointerEvent),
    Key(KeyEvent),
    Close,
}

#[derive(Clone, Debug)]
pub struct Waker(Ping);

impl Waker {
    pub fn wake(&self) {
        self.0.ping();
    }
}

pub struct Platform {
    connection: Connection,
    event_loop: EventLoop<'static, State>,
    state: State,
}

struct State {
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    keyboard: Option<Keyboard>,
    pointer: Option<Pointer>,
    cursor_shapes: Option<WpCursorShapeManagerV1>,
    shape: PointerShape,
    data_devices: Option<DataDeviceManagerState>,
    primary_devices: Option<PrimarySelectionManagerState>,
    clipboard: Option<Owned<CopyPasteSource>>,
    primary: Option<Owned<PrimarySelectionSource>>,
    text_inputs: Option<ZwpTextInputManagerV3>,
    text_input: Option<TextInput>,
    serial: Option<u32>,
    delay: Delay,
    compositor: CompositorState,
    subcompositor: WlSubcompositor,
    xdg_shell: XdgShell,
    layer_shell: Option<LayerShell>,
    viewporter: WpViewporter,
    fractional_manager: Option<WpFractionalScaleManagerV1>,
    qh: QueueHandle<State>,
    handle: LoopHandle<'static, State>,
    app_id: String,
    title: String,
    placement: Placement,
    root: Option<Root>,
    surface: WlSurface,
    band: Option<Band>,
    activation: Option<XdgActivationV1>,
    bell: Option<XdgSystemBellV1>,
    effects: Option<ExtBackgroundEffectManagerV1>,
    effect: Option<ExtBackgroundEffectSurfaceV1>,
    blurs: bool,
    blur: bool,
    outbox: Option<Arc<Outbox>>,
    focused: bool,
    maximized: bool,
    fullscreen: bool,
    tiled: bool,
    decorated: bool,
    margin: u32,
    reach: u32,
    radius: u32,
    size: Option<(u32, u32)>,
    window_size: Option<(u32, u32)>,
    fallback_size: bool,
    scale: f64,
    drawn: Option<Drawn>,
    opaque: bool,
    shm: Shm,
    about: Option<AboutWindow>,
    keys_to_about: bool,
    settling: Option<RegistrationToken>,
    hold: Hold,
    unsure: Option<String>,
    events: Vec<Event>,
}

struct AboutWindow {
    window: Window,
    viewport: WpViewport,
    fractional: Option<WpFractionalScaleV1>,
    pool: Option<SlotPool>,
    buffer: Option<Buffer>,
    size: (u32, u32),
    margin: u32,
    scale: f64,
    configured: bool,
    decorated: bool,
    focused: bool,
    pressed: Option<u32>,
}

impl AboutWindow {
    fn margin(&self) -> u32 {
        match self.decorated {
            true => 0,
            false => self.margin,
        }
    }

    fn place(&self, compositor: &CompositorState) {
        let (width, height) = self.size;
        let margin = self.margin();
        self.window
            .set_window_geometry(margin, margin, width, height);
        let region = Region::new(compositor).ok();
        if let Some(region) = &region {
            let at = margin as i32;
            region.add(at, at, width as i32, height as i32);
        }
        self.window
            .set_input_region(region.as_ref().map(Region::wl_region));
    }
}

impl Drop for AboutWindow {
    fn drop(&mut self) {
        self.viewport.destroy();
        if let Some(fractional) = &self.fractional {
            fractional.destroy();
        }
    }
}

struct Keyboard {
    seat: WlSeat,
    keyboard: WlKeyboard,
    keys: Keys,
    repeat: Repeat<State>,
    clipboard: Option<DataDevice>,
    primary: Option<PrimarySelectionDevice>,
    ime: Option<Ime>,
}

struct Owned<S> {
    source: S,
    text: Rc<[u8]>,
    serial: u32,
}

struct Pointer {
    seat: WlSeat,
    pointer: WlPointer,
    shape: Option<WpCursorShapeDeviceV1>,
    entered: Option<u32>,
    pressed: Option<u32>,
    shown: Option<PointerShape>,
    on_about: bool,
    wheel: Wheel,
}

#[derive(Clone, Copy, PartialEq)]
struct Drawn {
    width: u32,
    height: u32,
    scale: f64,
    margin: u32,
    resizable: bool,
    maximized: bool,
    fullscreen: bool,
    tiled: bool,
    decorated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Inner {
    at: i32,
    width: i32,
    height: i32,
    radius: i32,
}

impl Inner {
    fn of(drawn: Drawn, radius: u32) -> Inner {
        let inside = |size: u32| size.saturating_sub(2 * drawn.margin) as i32;
        let (width, height) = (inside(drawn.width), inside(drawn.height));
        let rounded = drawn.margin > 0 && !drawn.tiled;
        Inner {
            at: drawn.margin as i32,
            width,
            height,
            radius: match rounded {
                true => (radius as i32).min(width / 2).min(height / 2),
                false => 0,
            },
        }
    }
}

struct Band {
    viewport: WpViewport,
    pixel: WlBuffer,
}

enum Role {
    Window(Window),
    Layer(LayerSurface),
}

struct Root {
    role: Role,
    subsurface: Option<WlSubsurface>,
    viewport: WpViewport,
    fractional: Option<WpFractionalScaleV1>,
    attached: bool,
    placed: bool,
    target: Option<WlOutput>,
    position: Option<(i32, i32)>,
    toplevels: Option<Toplevels>,
}

struct Toplevels {
    manager: ZwlrForeignToplevelManagerV1,
    cover: Cover<ZwlrForeignToplevelHandleV1>,
    layer: Layer,
}

impl Drop for Toplevels {
    fn drop(&mut self) {
        for handle in self.cover.windows() {
            handle.destroy();
        }
        self.manager.stop();
    }
}

impl Role {
    fn surface(&self) -> &WlSurface {
        match self {
            Role::Window(window) => window.wl_surface(),
            Role::Layer(layer) => layer.wl_surface(),
        }
    }

    fn is_layer(&self, surface: &WlSurface) -> bool {
        matches!(self, Role::Layer(layer) if layer.wl_surface() == surface)
    }

    fn window(&self) -> Option<&Window> {
        match self {
            Role::Window(window) => Some(window),
            Role::Layer(_) => None,
        }
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        if let Some(subsurface) = &self.subsurface {
            subsurface.destroy();
        }
        self.viewport.destroy();
        if let Some(fractional) = &self.fractional {
            fractional.destroy();
        }
    }
}

impl Platform {
    pub fn connect(options: &PlatformOptions) -> Result<Platform, Error> {
        let connection = Connection::connect_to_env().map_err(|error| {
            tracing::warn!(%error, "cannot connect to the Wayland compositor");
            NO_COMPOSITOR
        })?;
        Self::with_connection(connection, options)
    }

    pub fn connect_to(socket: &Path, options: &PlatformOptions) -> Result<Platform, Error> {
        let stream = UnixStream::connect(socket).map_err(|error| {
            tracing::warn!(%error, socket = %socket.display(), "cannot connect to the Wayland compositor");
            NO_COMPOSITOR
        })?;
        let connection = Connection::from_socket(stream).map_err(|error| {
            tracing::warn!(%error, "cannot connect to the Wayland compositor");
            NO_COMPOSITOR
        })?;
        Self::with_connection(connection, options)
    }

    pub fn surface_handle(&self) -> Result<WaylandSurfaceHandle, Error> {
        Ok(WaylandSurfaceHandle::new(self.state.surface.clone())?)
    }

    pub fn band_size(&self) -> Option<(u32, u32, f64)> {
        self.state.band.as_ref()?;
        let state = &self.state;
        let output = state
            .placement
            .monitor
            .as_deref()
            .and_then(|name| state.output_named(name))
            .or_else(|| state.outputs.outputs().next());
        let info = output.and_then(|output| state.outputs.info(&output));
        let scale = f64::from(info.as_ref().map_or(1, |info| info.scale_factor).max(1));
        let area = info
            .and_then(|info| info.logical_size)
            .and_then(|(width, height)| {
                Some((u32::try_from(width).ok()?, u32::try_from(height).ok()?))
            })
            .filter(|&(width, height)| width > 0 && height > 0)
            .unwrap_or(FALLBACK_SIZE);
        let band = state.placement.layout(area, scale);
        Some((band.width, band.height, scale))
    }

    pub fn set_window_size(&mut self, width: u32, height: u32) {
        let (width, height) = (width.max(1), height.max(1));
        self.state.window_size = Some((width, height));
        if std::mem::take(&mut self.state.fallback_size) {
            self.state.resize(width, height);
        }
    }

    pub fn set_min_size(&self, width: u32, height: u32) {
        if let Some(window) = self.state.window() {
            window.set_min_size(Some((width, height)));
        }
    }

    pub fn set_margin(&mut self, margin: u32, reach: u32) {
        self.state.margin = margin;
        self.state.reach = reach;
        if let Some((width, height)) = self.state.size {
            self.state.resize(width, height);
        }
    }

    pub fn set_corner_radius(&mut self, radius: u32) {
        self.state.radius = radius;
        self.state.update_opaque_region();
        self.state.update_blur_region();
    }

    pub fn set_title(&mut self, title: &str) {
        let title = bounded(title);
        title.clone_into(&mut self.state.title);
        if let Some(window) = self.state.window() {
            window.set_title(title.to_owned());
        }
    }

    pub fn set_placement(&mut self, placement: Placement) {
        self.state.placement = placement;
        self.state.update_drawn();
        self.state.commit_root();
    }

    pub fn set_opaque(&mut self, opaque: bool) {
        self.state.opaque = opaque;
        self.state.update_opaque_region();
    }

    pub fn set_blur(&mut self, blur: bool) {
        self.state.blur = blur;
        self.state.update_blur_region();
    }

    pub fn bind_hotkey(&mut self, shortcut: Shortcut) -> Result<(), Error> {
        let (sender, channel) = channel::channel();
        self.event_loop
            .handle()
            .insert_source(channel, |event, _, state| {
                if let channel::Event::Msg(token) = event {
                    state.events.push(Event::Request {
                        request: Request::Toggle,
                        token,
                    });
                }
            })
            .map_err(|error| {
                tracing::warn!(%error, "cannot add the hotkey channel to the event loop");
                NO_EVENT_LOOP
            })?;
        portal::spawn(self.state.app_id.clone(), shortcut, sender);
        Ok(())
    }

    pub fn follow_desktop(&mut self) -> Result<Scopes, Error> {
        let (sender, channel) = channel::channel();
        self.event_loop
            .handle()
            .insert_source(channel, |event, _, state| {
                if let channel::Event::Msg(desktop) = event {
                    state.events.push(Event::Desktop(desktop));
                }
            })
            .map_err(|error| {
                tracing::warn!(%error, "cannot add the desktop's settings to the event loop");
                NO_EVENT_LOOP
            })?;
        let (scopes, shells) = Scopes::new();
        desktop::spawn(sender, shells);
        Ok(scopes)
    }

    pub fn first_desktop(&mut self, until: Instant) -> Result<Option<Desktop>, Error> {
        first_desktop(self, until)
    }

    pub fn serve_icon(&mut self, title: &str, shown: bool) -> Result<Icon, Error> {
        let (sender, channel) = channel::channel();
        self.event_loop
            .handle()
            .insert_source(channel, |event, _, state| {
                if let channel::Event::Msg((order, token)) = event {
                    state.events.push(match order {
                        Order::Request(Request::Quit) => Event::Quit { token, reply: None },
                        Order::Request(request) => Event::Request { request, token },
                        Order::About => Event::OpenAbout { token },
                    });
                }
            })
            .map_err(|error| {
                tracing::warn!(%error, "cannot add the top-bar icon to the event loop");
                NO_EVENT_LOOP
            })?;
        Ok(icon::spawn(
            self.state.app_id.clone(),
            title.to_owned(),
            shown,
            sender,
        ))
    }

    pub fn watch(&mut self, mut watch: Watch) {
        let fd = match watch.fd().try_clone() {
            Ok(fd) => fd,
            Err(error) => {
                tracing::warn!(path = %watch.path().display(), %error, "rappel cannot watch this file");
                return;
            }
        };
        let path = watch.path().to_owned();
        let source = Generic::new(fd, Interest::READ, Mode::Level);
        let inserted = self
            .event_loop
            .handle()
            .insert_source(source, move |_, _, state| {
                if watch.changed() {
                    state.settle();
                }
                Ok(PostAction::Continue)
            });
        if let Err(error) = inserted {
            tracing::warn!(path = %path.display(), %error, "rappel cannot add the watch of this file to the event loop");
        }
    }

    pub fn serve(&mut self, requests: Requests) -> Result<(), Error> {
        self.event_loop
            .handle()
            .insert_source(requests.0, |event, _, state| {
                let channel::Event::Msg(call) = event else {
                    return;
                };
                let Call {
                    at,
                    request,
                    token,
                    reply,
                } = call;
                let event = match request {
                    Request::Quit => Event::Quit { token, reply },
                    Request::Restart(caller) => Event::Restart {
                        token,
                        reply,
                        caller,
                    },
                    Request::Toggle => return state.toggle(at, token),
                    Request::Show | Request::Hide | Request::NewTab => {
                        Event::Request { request, token }
                    }
                };
                state.end_wait();
                state.events.push(event);
            })
            .map_err(|error| {
                tracing::warn!(%error, "cannot add the commands to the event loop");
                NO_EVENT_LOOP
            })?;
        Ok(())
    }

    pub fn waker(&mut self) -> Result<Waker, Error> {
        let (ping, source) = make_ping().map_err(|error| {
            tracing::warn!(%error, "cannot make a waker for the event loop");
            NO_EVENT_LOOP
        })?;
        self.event_loop
            .handle()
            .insert_source(source, |(), &mut (), state| state.events.push(Event::Wake))
            .map_err(|error| {
                tracing::warn!(%error, "cannot add the waker to the event loop");
                NO_EVENT_LOOP
            })?;
        Ok(Waker(ping))
    }

    pub fn map(&mut self) {
        self.state.map();
    }

    pub fn set_pointer_shape(&mut self, shape: PointerShape) {
        self.state.shape = shape;
        self.state.show_shape();
    }

    pub fn copy(&mut self, selection: Selection, text: String) {
        self.state.copy(selection, text);
    }

    pub fn paste(&mut self, selection: Selection) {
        self.state.paste(selection);
    }

    pub fn unmap(&mut self) {
        if self.state.band.is_none() {
            tracing::info!("rappel draws into its window, so it keeps the window mapped");
            return;
        }
        self.state.root = None;
        self.state.size = None;
        self.state.drawn = None;
        self.state.set_focused(false);
    }

    pub fn is_above_windows(&self) -> bool {
        self.state
            .root
            .as_ref()
            .is_some_and(|root| matches!(root.role, Role::Layer(_)))
    }

    pub fn is_covered(&self) -> bool {
        self.state
            .root
            .as_ref()
            .and_then(|root| root.toplevels.as_ref())
            .is_some_and(|toplevels| toplevels.cover.hides_band())
    }

    pub fn start_move(&self) {
        if let Some((window, seat, serial)) = self.state.grab() {
            window.move_(seat, serial);
        }
    }

    pub fn show_window_menu(&self, x: f64, y: f64) {
        if let Some((window, seat, serial)) = self.state.grab() {
            let at = (x.round() as i32, y.round() as i32);
            window.show_window_menu(seat, serial, at);
        }
    }

    pub fn start_resize(&self, edge: Edge) {
        if let Some((window, seat, serial)) = self.state.grab() {
            let edge = match edge {
                Edge::Top => ResizeEdge::Top,
                Edge::Bottom => ResizeEdge::Bottom,
                Edge::Left => ResizeEdge::Left,
                Edge::Right => ResizeEdge::Right,
                Edge::TopLeft => ResizeEdge::TopLeft,
                Edge::TopRight => ResizeEdge::TopRight,
                Edge::BottomLeft => ResizeEdge::BottomLeft,
                Edge::BottomRight => ResizeEdge::BottomRight,
            };
            window.resize(seat, serial, edge);
        }
    }

    pub fn minimize(&self) {
        if let Some(window) = self.state.window() {
            window.set_minimized();
        }
    }

    pub fn toggle_maximized(&self) {
        if let Some(window) = self.state.window() {
            if self.state.maximized {
                window.unset_maximized();
            } else {
                window.set_maximized();
            }
        }
    }

    pub fn open(&self, target: Target) {
        let state = &self.state;
        let parts = (&state.activation, &state.root, &state.pointer, state.serial);
        let (Some(activation), Some(root), Some(pointer), Some(serial)) = parts else {
            opener::spawn(target, None);
            return;
        };
        let opening = Opening(Mutex::new(Some(target)));
        let token = activation.get_activation_token(&state.qh, opening);
        token.set_serial(serial, &pointer.seat);
        token.set_surface(root.role.surface());
        token.set_app_id(state.app_id.clone());
        token.commit();
    }

    pub fn ring_bell(&self) {
        if let Some(bell) = &self.state.bell {
            let root = self.state.root.as_ref();
            bell.ring(root.map(|root| root.role.surface()));
        }
    }

    pub fn notify(&mut self, notice: Notice) {
        if self.state.outbox.is_none() {
            let (sender, channel) = channel::channel();
            let inserted = self
                .event_loop
                .handle()
                .insert_source(channel, |event, _, state| {
                    if let channel::Event::Msg(id) = event {
                        state.events.push(Event::NoticeClicked(id));
                    }
                });
            if let Err(error) = inserted {
                tracing::warn!(%error, "cannot add the clicks on notifications to the event loop");
            }
            self.state.outbox = Some(notify::spawn(self.state.app_id.clone(), sender));
        }
        if let Some(outbox) = &self.state.outbox {
            outbox.send(notice);
        }
    }

    pub fn activate(&self, token: String) {
        if !fits(&token) {
            tracing::warn!(
                bytes = token.len(),
                "the activation token is too long for a Wayland message, so rappel drops it"
            );
            return;
        }
        match (&self.state.activation, &self.state.root) {
            (Some(activation), Some(root)) => activation.activate(token, root.role.surface()),
            (None, _) => tracing::info!(
                "the compositor lacks xdg-activation, so rappel cannot take the focus"
            ),
            (_, None) => tracing::info!("rappel has no window to activate"),
        }
    }

    pub fn open_about(&mut self, title: &str, width: u32, height: u32, margin: u32) {
        self.state.open_about(title, width, height, margin);
    }

    pub fn resize_about(&mut self, width: u32, height: u32) {
        self.state.resize_about(width, height);
    }

    pub fn is_about_open(&self) -> bool {
        self.state.about.is_some()
    }

    pub fn activate_about(&self, token: String) {
        let Some(about) = &self.state.about else {
            return;
        };
        match (&self.state.activation, fits(&token)) {
            (Some(activation), true) => activation.activate(token, about.window.wl_surface()),
            (Some(_), false) => tracing::warn!(
                bytes = token.len(),
                "the activation token is too long for a Wayland message, so rappel drops it"
            ),
            (None, _) => tracing::info!(
                "the compositor lacks xdg-activation, so rappel cannot give About the focus"
            ),
        }
    }

    pub fn present_about(&mut self, width: u32, height: u32, paint: impl FnOnce(&mut [u8])) {
        self.state.present_about(width, height, paint);
    }

    pub fn close_about(&mut self) {
        if self.state.about.take().is_some() {
            self.state.keys_to_about = false;
            if let Some(pointer) = &mut self.state.pointer
                && pointer.on_about
            {
                pointer.on_about = false;
                pointer.entered = None;
            }
        }
    }

    pub fn start_about_move(&self) {
        if let (Some(about), Some(pointer)) = (&self.state.about, &self.state.pointer)
            && let Some(serial) = about.pressed
        {
            about.window.move_(&pointer.seat, serial);
        }
    }

    pub fn show_about_menu(&self, x: f64, y: f64) {
        if let (Some(about), Some(pointer)) = (&self.state.about, &self.state.pointer)
            && let Some(serial) = about.pressed
        {
            let at = (x.round() as i32, y.round() as i32);
            about.window.show_window_menu(&pointer.seat, serial, at);
        }
    }

    pub fn set_text_input(&mut self, input: Option<TextInput>) {
        if self.state.text_input != input {
            self.state.text_input = input;
            self.state.sync_text_input();
        }
    }

    pub fn request_frame(&self) {
        self.state.surface.frame(
            &self.state.qh,
            FrameCallbackData(self.state.surface.clone()),
        );
    }

    pub fn dispatch(&mut self, timeout: Option<Duration>) -> Result<Vec<Event>, Error> {
        let timeout = if self.state.events.is_empty() {
            timeout
        } else {
            Some(Duration::ZERO)
        };
        self.run_loop(timeout)?;
        Ok(std::mem::take(&mut self.state.events))
    }

    pub fn take_input_delay(&mut self) -> Option<Duration> {
        self.state.delay.take()
    }

    fn run_loop(&mut self, timeout: Option<Duration>) -> Result<(), Error> {
        let _ = self.connection.flush();
        self.event_loop
            .dispatch(timeout, &mut self.state)
            .map_err(|error| {
                tracing::warn!(%error, "the connection to the compositor failed");
                DISCONNECTED
            })?;
        Ok(())
    }

    fn with_connection(
        connection: Connection,
        options: &PlatformOptions,
    ) -> Result<Platform, Error> {
        let (globals, mut queue) = registry_queue_init::<State>(&connection).map_err(|error| {
            tracing::warn!(%error, "cannot list the globals of the compositor");
            NO_COMPOSITOR
        })?;
        let qh = queue.handle();
        let event_loop = EventLoop::try_new().map_err(|error| {
            tracing::warn!(%error, "cannot make the event loop");
            NO_EVENT_LOOP
        })?;
        let missing = |name: &str, error: &dyn std::fmt::Display| {
            tracing::warn!(%error, name, "the compositor lacks a protocol rappel needs");
            MISSING_GLOBAL
        };
        let compositor =
            CompositorState::bind(&globals, &qh).map_err(|e| missing("wl_compositor", &e))?;
        let subcompositor: WlSubcompositor = globals
            .bind(&qh, 1..=1, Ignore)
            .map_err(|e| missing("wl_subcompositor", &e))?;
        let xdg_shell = XdgShell::bind(&globals, &qh).map_err(|e| missing("xdg_wm_base", &e))?;
        let offers = |(interface, version): (&str, u32)| {
            globals.contents().with_list(|list| {
                list.iter()
                    .any(|global| global.interface == interface && global.version >= version)
            })
        };
        let layer_shell = (offers(LAYER_SHELL) && !options.window)
            .then(|| LayerShell::bind(&globals, &qh).ok())
            .flatten();
        if layer_shell.is_some() && !offers(FOREIGN_TOPLEVEL) {
            tracing::info!(
                "the compositor lacks wlr-foreign-toplevel-management, so the band stays on the top layer"
            );
        }
        let shm = Shm::bind(&globals, &qh).map_err(|e| missing("wl_shm", &e))?;
        let viewporter: WpViewporter = globals
            .bind(&qh, 1..=1, Ignore)
            .map_err(|e| missing("wp_viewporter", &e))?;
        let pixels: WpSinglePixelBufferManagerV1 = globals
            .bind(&qh, 1..=1, Ignore)
            .map_err(|e| missing("wp_single_pixel_buffer_manager_v1", &e))?;
        let fractional_manager: Option<WpFractionalScaleManagerV1> =
            globals.bind(&qh, 1..=1, Ignore).ok();
        if fractional_manager.is_none() {
            tracing::info!(
                "the compositor lacks fractional scale; rappel follows the integer scale"
            );
        }
        let activation: Option<XdgActivationV1> = globals.bind(&qh, 1..=1, Ignore).ok();
        let bell: Option<XdgSystemBellV1> = globals.bind(&qh, 1..=1, Ignore).ok();
        if bell.is_none() {
            tracing::info!("the compositor lacks xdg-system-bell, so the bell does not ring");
        }
        let effects: Option<ExtBackgroundEffectManagerV1> = globals.bind(&qh, 1..=1, Effects).ok();
        if effects.is_none() {
            tracing::info!(
                "the compositor lacks ext-background-effect, so what shows through the band stays sharp"
            );
        }
        let cursor_shapes: Option<WpCursorShapeManagerV1> = globals.bind(&qh, 1..=1, Ignore).ok();
        let text_inputs: Option<ZwpTextInputManagerV3> = globals.bind(&qh, 1..=2, Ignore).ok();
        if text_inputs.is_none() {
            tracing::info!(
                "the compositor lacks text-input-v3, so input methods do not reach rappel"
            );
        }
        let data_devices = DataDeviceManagerState::bind(&globals, &qh).ok();
        if data_devices.is_none() {
            tracing::info!("the compositor lacks a clipboard, so rappel cannot copy or paste");
        }
        let primary_devices = PrimarySelectionManagerState::bind(&globals, &qh).ok();
        if primary_devices.is_none() {
            tracing::info!("the compositor lacks the primary selection");
        }
        if cursor_shapes.is_none() {
            tracing::info!(
                "the compositor lacks cursor-shape, so rappel leaves the pointer as it is"
            );
        }

        let surface = compositor.create_surface(&qh);
        let band = (!options.window).then(|| Band {
            viewport: viewporter.get_viewport(&surface, &qh, Ignore),
            pixel: pixels.create_u32_rgba_buffer(0, 0, 0, 0, &qh, Ignore),
        });

        let mut state = State {
            registry: RegistryState::new(&globals),
            outputs: OutputState::new(&globals, &qh),
            seats: SeatState::new(&globals, &qh),
            keyboard: None,
            pointer: None,
            cursor_shapes,
            shape: PointerShape::default(),
            data_devices,
            primary_devices,
            clipboard: None,
            primary: None,
            text_inputs,
            text_input: None,
            serial: None,
            delay: Delay::default(),
            compositor,
            subcompositor,
            xdg_shell,
            layer_shell,
            viewporter,
            fractional_manager,
            qh,
            handle: event_loop.handle(),
            app_id: options.app_id.clone(),
            title: options.title.clone(),
            placement: options.placement.clone(),
            root: None,
            surface,
            band,
            activation,
            bell,
            effects,
            effect: None,
            blurs: false,
            blur: false,
            outbox: None,
            focused: false,
            maximized: false,
            fullscreen: false,
            tiled: false,
            decorated: false,
            margin: 0,
            reach: 0,
            radius: 0,
            size: None,
            window_size: None,
            fallback_size: false,
            scale: 1.0,
            drawn: None,
            opaque: false,
            shm,
            about: None,
            keys_to_about: false,
            settling: None,
            hold: Hold::default(),
            unsure: None,
            events: Vec::new(),
        };
        let hidden = state.band.is_some() && options.hidden;
        if state.band.is_some() && (state.placement.monitor.is_some() || hidden) {
            queue.roundtrip(&mut state).map_err(|error| {
                tracing::warn!(%error, "the connection to the compositor failed");
                DISCONNECTED
            })?;
        }
        if !hidden {
            state.map();
        }
        WaylandSource::new(connection.clone(), queue)
            .insert(event_loop.handle())
            .map_err(|error| {
                tracing::warn!(%error, "cannot add the Wayland source to the event loop");
                NO_EVENT_LOOP
            })?;
        Ok(Platform {
            connection,
            event_loop,
            state,
        })
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if self.band.is_none() {
            std::mem::forget(self.root.take());
        }
    }
}

impl State {
    fn settle(&mut self) {
        if let Some(token) = self.settling.take() {
            self.handle.remove(token);
        }
        let timer = Timer::from_duration(SETTLE);
        let settled = self.handle.insert_source(timer, |_, _, state| {
            state.settling = None;
            state.events.push(Event::FileChanged);
            TimeoutAction::Drop
        });
        match settled {
            Ok(token) => self.settling = Some(token),
            Err(error) => {
                tracing::warn!(%error, "cannot wait for a watched file to settle");
                self.events.push(Event::FileChanged);
            }
        }
    }

    fn toggle(&mut self, at: Instant, token: Option<String>) {
        let keyboard = self.keyboard.as_ref();
        let repeat = keyboard.and_then(|keyboard| keyboard.keys.repeat_info());
        match self.hold.toggle(at, repeat) {
            Step::Toggle => self.push_toggle(token),
            Step::Wait(wait) => {
                self.unsure = token;
                let timer = Timer::from_duration(wait);
                let waits = self.handle.insert_source(timer, |_, _, state| {
                    state.handle.insert_idle(State::end_wait);
                    TimeoutAction::Drop
                });
                if let Err(error) = waits {
                    tracing::warn!(%error, "cannot wait for the repeats of a held key");
                    self.end_wait();
                }
            }
            Step::Skip => self.unsure = None,
        }
    }

    fn end_wait(&mut self) {
        if self.hold.waited() {
            let token = self.unsure.take();
            self.push_toggle(token);
        }
    }

    fn push_toggle(&mut self, token: Option<String>) {
        self.events.push(Event::Request {
            request: Request::Toggle,
            token,
        });
    }

    fn map(&mut self) {
        if self.root.is_some() {
            return;
        }
        if self.fractional_manager.is_none() {
            self.scale = 1.0;
        }
        let qh = &self.qh;
        let surface = match self.band {
            Some(_) => self.compositor.create_surface(qh),
            None => self.surface.clone(),
        };
        let viewport = self.viewporter.get_viewport(&surface, qh, Ignore);
        let fractional = self
            .fractional_manager
            .as_ref()
            .map(|manager| manager.get_fractional_scale(&surface, qh, Scale));
        let target = self.band.as_ref().and_then(|_| self.target());
        let toplevels = self.layer_shell.as_ref().and_then(|_| {
            let versions = FOREIGN_TOPLEVEL.1..=3;
            let manager = self.registry.bind_one(qh, versions, ToplevelEvents).ok()?;
            Some(Toplevels {
                manager,
                cover: Cover::new(),
                layer: Layer::Top,
            })
        });
        let role = match &self.layer_shell {
            Some(shell) => {
                let namespace = Some(self.app_id.clone());
                let layer =
                    shell.create_layer_surface(qh, surface, Layer::Top, namespace, target.as_ref());
                layer.set_anchor(Anchor::all());
                layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
                Role::Layer(layer)
            }
            None => {
                let decorations = match self.band {
                    Some(_) => WindowDecorations::None,
                    None => WindowDecorations::RequestServer,
                };
                let window = self.xdg_shell.create_window(surface, decorations, qh);
                window.set_app_id(self.app_id.clone());
                window.set_title(self.title.clone());
                if target.is_some() {
                    window.set_fullscreen(target.as_ref());
                    window.unset_fullscreen();
                }
                if self.band.is_some() {
                    window.set_maximized();
                }
                Role::Window(window)
            }
        };
        let subsurface = self.band.as_ref().map(|_| {
            let subsurface =
                self.subcompositor
                    .get_subsurface(&self.surface, role.surface(), qh, Ignore);
            subsurface.set_desync();
            subsurface
        });
        role.surface().commit();
        self.root = Some(Root {
            role,
            subsurface,
            viewport,
            fractional,
            attached: false,
            placed: false,
            target,
            position: None,
            toplevels,
        });
    }

    fn open_about(&mut self, title: &str, width: u32, height: u32, margin: u32) {
        if self.about.is_some() {
            return;
        }
        let qh = &self.qh;
        let surface = self.compositor.create_surface(qh);
        let viewport = self.viewporter.get_viewport(&surface, qh, Ignore);
        let fractional = self
            .fractional_manager
            .as_ref()
            .map(|manager| manager.get_fractional_scale(&surface, qh, AboutScale));
        let window = self
            .xdg_shell
            .create_window(surface, WindowDecorations::RequestServer, qh);
        window.set_app_id(self.app_id.clone());
        window.set_title(bounded(title).to_owned());
        let size = (width.max(1), height.max(1));
        window.set_min_size(Some(size));
        window.set_max_size(Some(size));
        let scale = match self.fractional_manager {
            Some(_) => self.scale,
            None => 1.0,
        };
        let about = AboutWindow {
            window,
            viewport,
            fractional,
            pool: None,
            buffer: None,
            size,
            margin,
            scale,
            configured: false,
            decorated: false,
            focused: false,
            pressed: None,
        };
        about.place(&self.compositor);
        about.window.commit();
        self.about = Some(about);
    }

    fn resize_about(&mut self, width: u32, height: u32) {
        let Some(about) = &mut self.about else {
            return;
        };
        let size = (width.max(1), height.max(1));
        about.size = size;
        about.window.set_min_size(Some(size));
        about.window.set_max_size(Some(size));
        about.place(&self.compositor);
    }

    fn present_about(&mut self, width: u32, height: u32, paint: impl FnOnce(&mut [u8])) {
        let Some(about) = &mut self.about else {
            return;
        };
        let (Ok(width), Ok(height)) = (i32::try_from(width.max(1)), i32::try_from(height.max(1)))
        else {
            return;
        };
        let Some(stride) = width.checked_mul(4) else {
            return;
        };
        if about.pool.is_none() {
            let len = (stride as usize) * (height as usize);
            match SlotPool::new(len, &self.shm) {
                Ok(pool) => about.pool = Some(pool),
                Err(error) => {
                    tracing::warn!(%error, "cannot make the memory of the About window");
                    return;
                }
            }
        }
        let Some(pool) = &mut about.pool else {
            return;
        };
        let (buffer, canvas) =
            match pool.create_buffer(width, height, stride, wl_shm::Format::Argb8888) {
                Ok(created) => created,
                Err(error) => {
                    tracing::warn!(%error, "cannot make a buffer for the About window");
                    return;
                }
            };
        paint(canvas);
        let surface = about.window.wl_surface();
        if let Err(error) = buffer.attach_to(surface) {
            tracing::warn!(%error, "cannot attach the buffer of the About window");
            return;
        }
        surface.damage_buffer(0, 0, width, height);
        let (logical_width, logical_height) = about.size;
        about.viewport.set_destination(
            (logical_width + 2 * about.margin()) as i32,
            (logical_height + 2 * about.margin()) as i32,
        );
        about.window.commit();
        about.buffer = Some(buffer);
    }

    fn is_about(&self, surface: &WlSurface) -> bool {
        self.about
            .as_ref()
            .is_some_and(|about| about.window.wl_surface() == surface)
    }

    fn key(&self, event: KeyEvent) -> Event {
        match self.keys_to_about {
            true => Event::About(AboutEvent::Key(event)),
            false => Event::Key(event),
        }
    }

    fn target(&self) -> Option<WlOutput> {
        let name = self.placement.monitor.as_deref()?;
        let output = self.output_named(name);
        if output.is_none() {
            tracing::warn!(
                monitor = name,
                "rappel finds no monitor with this name and places the window as with monitor = auto"
            );
        }
        output
    }

    fn output_named(&self, name: &str) -> Option<WlOutput> {
        self.outputs.outputs().find(|output| {
            self.outputs
                .info(output)
                .and_then(|info| info.name)
                .is_some_and(|output_name| output_name == name)
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        let margin = self.margin();
        let Some(root) = &mut self.root else {
            return;
        };
        self.size = Some((width, height));
        root.viewport
            .set_destination((width + 2 * margin) as i32, (height + 2 * margin) as i32);
        if self.band.is_none()
            && let Some(window) = root.role.window()
        {
            window.set_window_geometry(margin, margin, width, height);
            let reach = self.reach.min(margin);
            let region = match reach < margin {
                true => Region::new(&self.compositor).ok(),
                false => None,
            };
            if let Some(region) = &region {
                let at = (margin - reach) as i32;
                let (width, height) = (width + 2 * reach, height + 2 * reach);
                region.add(at, at, width as i32, height as i32);
            }
            window.set_input_region(region.as_ref().map(Region::wl_region));
        }
        if let Some(band) = &self.band {
            let surface = root.role.surface();
            if !root.attached {
                root.attached = true;
                surface.attach(Some(&band.pixel), 0, 0);
                if let Ok(region) = Region::new(&self.compositor) {
                    surface.set_input_region(Some(region.wl_region()));
                }
            }
            surface.damage_buffer(0, 0, 1, 1);
        }
        self.update_drawn();
        self.commit_root();
    }

    fn commit_root(&self) {
        if let (Some(_), Some(root)) = (&self.band, &self.root)
            && root.attached
        {
            root.role.surface().commit();
        }
    }

    fn update_layer(&mut self) {
        let Some(root) = &mut self.root else {
            return;
        };
        let (Role::Layer(surface), Some(toplevels)) = (&root.role, &mut root.toplevels) else {
            return;
        };
        let layer = toplevels.cover.layer();
        if layer == toplevels.layer {
            return;
        }
        toplevels.layer = layer;
        surface.set_layer(layer);
        self.commit_root();
    }

    fn place_band(&mut self, x: i32, y: i32) {
        let Some(root) = &mut self.root else {
            return;
        };
        if root.position == Some((x, y)) {
            return;
        }
        root.position = Some((x, y));
        if let Some(subsurface) = &root.subsurface {
            subsurface.set_position(x, y);
        }
    }

    fn margin(&self) -> u32 {
        if self.band.is_some() || self.maximized || self.fullscreen || self.decorated {
            0
        } else {
            self.margin
        }
    }

    fn update_drawn(&mut self) {
        let Some((width, height)) = self.size else {
            return;
        };
        let margin = self.margin();
        let (width, height) = if self.band.is_some() {
            let band = self.placement.layout((width, height), self.scale);
            self.place_band(band.x, band.y);
            (band.width, band.height)
        } else {
            (width + 2 * margin, height + 2 * margin)
        };
        let drawn = Drawn {
            width,
            height,
            scale: self.scale,
            margin,
            resizable: self.band.is_none()
                && !self.maximized
                && !self.fullscreen
                && !self.tiled
                && !self.decorated,
            maximized: self.maximized,
            fullscreen: self.fullscreen,
            tiled: self.tiled,
            decorated: self.decorated,
        };
        if self.drawn == Some(drawn) {
            return;
        }
        self.drawn = Some(drawn);
        if let Some(band) = &self.band {
            band.viewport.set_destination(width as i32, height as i32);
        }
        self.update_opaque_region();
        self.update_blur_region();
        self.events.push(Event::Configure {
            width,
            height,
            scale: self.scale,
            margin,
            resizable: drawn.resizable,
            maximized: drawn.maximized,
            fullscreen: drawn.fullscreen,
            tiled: drawn.tiled,
            decorated: drawn.decorated,
        });
    }

    fn update_blur_region(&mut self) {
        let wanted = self.blur && self.blurs;
        if !wanted && self.effect.is_none() {
            return;
        }
        let effect = match (&self.effect, &self.effects) {
            (Some(effect), _) => effect,
            (None, Some(effects)) => {
                self.effect
                    .insert(effects.get_background_effect(&self.surface, &self.qh, Ignore))
            }
            (None, None) => return,
        };
        let region = match self.drawn {
            Some(drawn) if wanted => Region::new(&self.compositor).ok().inspect(|region| {
                for [x, y, width, height] in blur_boxes(Inner::of(drawn, self.radius)) {
                    region.add(x, y, width, height);
                }
            }),
            _ => None,
        };
        effect.set_blur_region(region.as_ref().map(Region::wl_region));
    }

    fn update_opaque_region(&self) {
        let region = match self.drawn {
            Some(drawn) if self.opaque => Region::new(&self.compositor).ok().inspect(|region| {
                let Inner {
                    at,
                    width,
                    height,
                    radius: r,
                } = Inner::of(drawn, self.radius);
                region.add(at + r, at, width - 2 * r, height);
                if r > 0 {
                    region.add(at, at + r, r, height - 2 * r);
                    region.add(at + width - r, at + r, r, height - 2 * r);
                }
            }),
            _ => None,
        };
        self.surface
            .set_opaque_region(region.as_ref().map(Region::wl_region));
    }
}

impl WindowHandler for State {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, window: &Window) {
        match self.is_about(window.wl_surface()) {
            true => self.events.push(Event::About(AboutEvent::Close)),
            false => self.events.push(Event::Close),
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        window: &Window,
        configure: WindowConfigure,
        _: u32,
    ) {
        if let Some(about) = &mut self.about
            && about.window == *window
        {
            let decorated = configure.decoration_mode == DecorationMode::Server;
            let first = !std::mem::replace(&mut about.configured, true);
            if first || decorated != about.decorated {
                about.decorated = decorated;
                about.place(&self.compositor);
                self.events.push(Event::About(AboutEvent::Configure {
                    scale: about.scale,
                    decorated,
                }));
            }
            if configure.is_activated() != about.focused {
                about.focused = configure.is_activated();
                self.events
                    .push(Event::About(AboutEvent::Focus(about.focused)));
            }
            return;
        }
        let (width, height) = match configure.new_size {
            (Some(width), Some(height)) => {
                self.fallback_size = false;
                (width.get(), height.get())
            }
            _ => match self.size.or(self.window_size) {
                Some(size) => size,
                None => {
                    self.fallback_size = true;
                    FALLBACK_SIZE
                }
            },
        };
        self.maximized = configure.is_maximized();
        self.fullscreen = configure.is_fullscreen();
        self.tiled = configure.is_tiled_left()
            || configure.is_tiled_right()
            || configure.is_tiled_top()
            || configure.is_tiled_bottom();
        self.decorated = self.band.is_none() && configure.decoration_mode == DecorationMode::Server;
        self.resize(width, height);
        self.set_focused(configure.is_activated());
    }
}

impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if self.is_root(layer.wl_surface()) {
            self.events.push(Event::Close);
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if !self.is_root(layer.wl_surface()) {
            return;
        }
        let (width, height) = match configure.new_size {
            (0, _) | (_, 0) => self.size.unwrap_or(FALLBACK_SIZE),
            size => size,
        };
        self.resize(width, height);
    }
}

impl CompositorHandler for State {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &WlSurface,
        factor: i32,
    ) {
        let root = self.root.as_ref().map(|root| root.role.surface());
        if self.fractional_manager.is_none() && root == Some(surface) {
            self.scale = f64::from(factor);
            self.update_drawn();
            self.commit_root();
        }
        if self.fractional_manager.is_none()
            && let Some(about) = &mut self.about
            && about.window.wl_surface() == surface
        {
            about.rescale(f64::from(factor), &mut self.events);
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        if *surface == self.surface {
            self.events.push(Event::Frame);
        }
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &WlSurface,
        output: &WlOutput,
    ) {
        let Some(root) = &mut self.root else {
            return;
        };
        if root.placed || root.role.surface() != surface {
            return;
        }
        root.placed = true;
        let name = self.outputs.info(output).and_then(|info| info.name);
        if root.target.take().is_some_and(|target| &target != output) {
            tracing::warn!(
                monitor = self.placement.monitor,
                on = name,
                "the compositor put the window on another monitor than the one named"
            );
        }
        tracing::info!(monitor = name, "the window is on a monitor");
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard if self.keyboard.is_none() => {
                let keyboard = seat.get_keyboard(qh, KeyboardEvents);
                let clipboard = self
                    .data_devices
                    .as_ref()
                    .map(|devices| devices.get_data_device(qh, &seat));
                let primary = self
                    .primary_devices
                    .as_ref()
                    .map(|devices| devices.get_selection_device(qh, &seat));
                let ime = self
                    .text_inputs
                    .as_ref()
                    .map(|inputs| Ime::new(inputs.get_text_input(&seat, qh, TextInputEvents)));
                self.keyboard = Some(Keyboard {
                    seat,
                    keyboard,
                    keys: Keys::new(),
                    repeat: Repeat::new(self.handle.clone()),
                    clipboard,
                    primary,
                    ime,
                });
            }
            Capability::Pointer if self.pointer.is_none() => {
                let pointer = match self.seats.get_pointer(qh, &seat) {
                    Ok(pointer) => pointer,
                    Err(error) => {
                        tracing::warn!(%error, "rappel cannot use the pointer of the seat");
                        return;
                    }
                };
                let shape = self
                    .cursor_shapes
                    .as_ref()
                    .map(|shapes| shapes.get_pointer(&pointer, qh, Ignore));
                self.pointer = Some(Pointer {
                    seat,
                    pointer,
                    shape,
                    entered: None,
                    pressed: None,
                    shown: None,
                    on_about: false,
                    wheel: Wheel::default(),
                });
            }
            _ => {}
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard => self.release_keyboard(&seat),
            Capability::Pointer => self.release_pointer(&seat),
            _ => {}
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: WlSeat) {
        self.release_keyboard(&seat);
        self.release_pointer(&seat);
    }
}

impl State {
    fn focus_layer(&mut self, surface: &WlSurface, focused: bool) {
        let Some(root) = self
            .root
            .as_mut()
            .filter(|root| root.role.is_layer(surface))
        else {
            return;
        };
        if let Some(toplevels) = &mut root.toplevels {
            toplevels.cover.set_focused(focused);
        }
        self.update_layer();
        self.set_focused(focused);
    }

    fn toplevels(&mut self) -> Option<&mut Toplevels> {
        self.root.as_mut()?.toplevels.as_mut()
    }

    fn set_focused(&mut self, focused: bool) {
        if focused != self.focused {
            self.focused = focused;
            self.events.push(Event::Focus(focused));
        }
    }

    fn repeat_key(&mut self, code: u32) -> bool {
        match self
            .keyboard
            .as_ref()
            .and_then(|keyboard| keyboard.keys.repeat(code))
        {
            Some(event) => {
                self.events.push(self.key(event));
                true
            }
            None => false,
        }
    }

    fn sync_text_input(&mut self) {
        let Some(ime) = self
            .keyboard
            .as_mut()
            .and_then(|keyboard| keyboard.ime.as_mut())
        else {
            return;
        };
        let root = self
            .root
            .as_ref()
            .filter(|root| ime.focus() == Some(root.role.surface()));
        let (x, y) = match (&self.band, root) {
            (Some(_), Some(root)) => root.position.unwrap_or_default(),
            _ => (0, 0),
        };
        let wanted = self.text_input.filter(|_| root.is_some()).map(|mut input| {
            input.caret.x += x;
            input.caret.y += y;
            input
        });
        let (moved, ended) = ime.update(wanted);
        if let Some(Applied::Preedit(preedit)) = ended {
            self.events.push(Event::Preedit(preedit));
        }
        if moved {
            self.commit_root();
        }
    }

    fn release_keyboard(&mut self, seat: &WlSeat) {
        if let Some(mut keyboard) = self.keyboard.take_if(|keyboard| keyboard.seat == *seat) {
            keyboard.repeat.stop();
            keyboard.keyboard.release();
        }
    }

    fn release_pointer(&mut self, seat: &WlSeat) {
        if let Some(pointer) = self.pointer.take_if(|pointer| pointer.seat == *seat) {
            if let Some(shape) = pointer.shape {
                shape.destroy();
            }
            pointer.pointer.release();
        }
    }

    fn window(&self) -> Option<&Window> {
        self.root.as_ref()?.role.window()
    }

    fn is_root(&self, surface: &WlSurface) -> bool {
        self.root
            .as_ref()
            .is_some_and(|root| root.role.surface() == surface)
    }

    fn grab(&self) -> Option<(&Window, &WlSeat, u32)> {
        let window = self.window()?;
        let pointer = self.pointer.as_ref()?;
        Some((window, &pointer.seat, pointer.pressed?))
    }

    fn mods(&self) -> Mods {
        self.keyboard
            .as_ref()
            .map_or_else(Mods::default, |keyboard| keyboard.keys.mods())
    }

    fn show_shape(&mut self) {
        let wanted = self.shape;
        let Some(pointer) = self.pointer.as_mut().filter(|pointer| !pointer.on_about) else {
            return;
        };
        let (Some(device), Some(serial)) = (&pointer.shape, pointer.entered) else {
            return;
        };
        if pointer.shown == Some(wanted) {
            return;
        }
        pointer.shown = Some(wanted);
        device.set_shape(
            serial,
            match wanted {
                PointerShape::Text => Shape::Text,
                PointerShape::Arrow => Shape::Default,
                PointerShape::Hand => Shape::Pointer,
                PointerShape::Resize(Edge::Top) => Shape::NResize,
                PointerShape::Resize(Edge::Bottom) => Shape::SResize,
                PointerShape::Resize(Edge::Left) => Shape::WResize,
                PointerShape::Resize(Edge::Right) => Shape::EResize,
                PointerShape::Resize(Edge::TopLeft) => Shape::NwResize,
                PointerShape::Resize(Edge::TopRight) => Shape::NeResize,
                PointerShape::Resize(Edge::BottomLeft) => Shape::SwResize,
                PointerShape::Resize(Edge::BottomRight) => Shape::SeResize,
                PointerShape::Named(name) => named_shape(name),
            },
        );
    }
}

impl State {
    fn copy(&mut self, selection: Selection, text: String) {
        let (Some(keyboard), Some(serial)) = (&self.keyboard, self.serial) else {
            tracing::info!("rappel has had no input yet, so it cannot copy");
            return;
        };
        let text: Rc<[u8]> = text.into_bytes().into();
        match selection {
            Selection::Clipboard => {
                let (Some(devices), Some(device)) = (&self.data_devices, &keyboard.clipboard)
                else {
                    return;
                };
                if let Some(owned) = self
                    .clipboard
                    .as_mut()
                    .filter(|owned| !clipboard::newer(serial, owned.serial))
                {
                    owned.text = text;
                    return;
                }
                if text.is_empty() {
                    device.unset_selection(serial);
                    self.clipboard = None;
                    return;
                }
                let source = devices.create_copy_paste_source(&self.qh, OFFERED);
                source.set_selection(device, serial);
                self.clipboard = Some(Owned {
                    source,
                    text,
                    serial,
                });
            }
            Selection::Primary => {
                let (Some(devices), Some(device)) = (&self.primary_devices, &keyboard.primary)
                else {
                    return;
                };
                if let Some(owned) = self
                    .primary
                    .as_mut()
                    .filter(|owned| !clipboard::newer(serial, owned.serial))
                {
                    owned.text = text;
                    return;
                }
                if text.is_empty() {
                    device.unset_selection(serial);
                    self.primary = None;
                    return;
                }
                let source = devices.create_selection_source(&self.qh, OFFERED);
                source.set_selection(device, serial);
                self.primary = Some(Owned {
                    source,
                    text,
                    serial,
                });
            }
        }
    }

    fn paste(&mut self, selection: Selection) {
        let own = match selection {
            Selection::Clipboard => self.clipboard.as_ref().map(|owned| &owned.text),
            Selection::Primary => self.primary.as_ref().map(|owned| &owned.text),
        };
        if let Some(text) = own {
            let text = String::from_utf8_lossy(text).into_owned();
            self.events.push(Event::Paste(text));
            return;
        }
        let keyboard = self.keyboard.as_ref();
        let received = match selection {
            Selection::Clipboard => keyboard
                .and_then(|keyboard| keyboard.clipboard.as_ref())
                .and_then(|device| device.data().selection_offer())
                .and_then(|offer| {
                    let mime = offer.with_mime_types(clipboard::preferred)?;
                    Some(offer.receive(mime.to_owned()).map_err(|e| e.to_string()))
                }),
            Selection::Primary => keyboard
                .and_then(|keyboard| keyboard.primary.as_ref())
                .and_then(|device| device.data().selection_offer())
                .and_then(|offer| {
                    let mime = offer.with_mime_types(clipboard::preferred)?;
                    Some(offer.receive(mime.to_owned()).map_err(|e| e.to_string()))
                }),
        };
        match received {
            None => tracing::info!(?selection, "there is no text to paste"),
            Some(Err(error)) => tracing::warn!(%error, "rappel cannot read the pasted text"),
            Some(Ok(pipe)) => {
                clipboard::receive(&self.handle, pipe.into(), |state: &mut State, text| {
                    state.events.push(Event::Paste(text));
                })
            }
        }
    }

    fn dragged(&self, device: &WlDataDevice) -> Option<DragOffer> {
        let own = self.keyboard.as_ref()?.clipboard.as_ref()?;
        (own.inner() == device).then(|| own.data().drag_offer())?
    }

    fn droppable(&self, offer: &DragOffer) -> Option<&'static str> {
        (offer.surface == self.surface).then(|| offer.with_mime_types(drops::preferred))?
    }

    fn send(&self, text: Option<&Rc<[u8]>>, pipe: WritePipe) {
        if let Some(text) = text {
            clipboard::send(&self.handle, pipe.into(), text.clone());
        }
    }
}

impl DataDeviceHandler for State {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        device: &WlDataDevice,
        _: f64,
        _: f64,
        _: &WlSurface,
    ) {
        let Some(offer) = self.dragged(device) else {
            return;
        };
        let mime = self.droppable(&offer);
        offer.accept_mime_type(offer.serial, mime.map(str::to_owned));
        if mime.is_some() {
            offer.set_actions(DndAction::Copy, DndAction::Copy);
        }
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, _: f64, _: f64) {}

    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice) {
        let Some(offer) = self.dragged(device) else {
            return;
        };
        let mime = self.droppable(&offer);
        let (x, y) = (offer.x, offer.y);
        let taken = Taken::new(offer);
        let Some(mime) = mime else {
            return;
        };
        match taken.receive(mime) {
            Err(error) => tracing::warn!(%error, "rappel cannot read what was dropped"),
            Ok(pipe) => {
                clipboard::receive(&self.handle, pipe.into(), move |state: &mut State, text| {
                    let dropped = Dropped::read(mime, text);
                    state.events.push(Event::Drop { x, y, dropped });
                    taken.finish();
                })
            }
        }
    }
}

impl DataOfferHandler for State {
    fn source_actions(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }

    fn selected_action(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
}

impl DataSourceHandler for State {
    fn accept_mime(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: Option<String>,
    ) {
    }

    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        source: &WlDataSource,
        _: String,
        pipe: WritePipe,
    ) {
        let text = self
            .clipboard
            .as_ref()
            .filter(|owned| owned.source.inner() == source)
            .map(|owned| &owned.text);
        self.send(text, pipe);
    }

    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        if let Some(owned) = &self.clipboard
            && owned.source.inner() == source
        {
            self.clipboard = None;
        } else {
            source.destroy();
        }
    }

    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}

    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}

    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}

impl PrimarySelectionDeviceHandler for State {
    fn selection(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &ZwpPrimarySelectionDeviceV1,
    ) {
    }
}

impl PrimarySelectionSourceHandler for State {
    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        source: &ZwpPrimarySelectionSourceV1,
        _: String,
        pipe: WritePipe,
    ) {
        let text = self
            .primary
            .as_ref()
            .filter(|owned| owned.source.inner() == source)
            .map(|owned| &owned.text);
        self.send(text, pipe);
    }

    fn cancelled(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        source: &ZwpPrimarySelectionSourceV1,
    ) {
        if let Some(owned) = &self.primary
            && owned.source.inner() == source
        {
            self.primary = None;
        } else {
            source.destroy();
        }
    }
}

impl PointerHandler for State {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        proxy: &WlPointer,
        events: &[seat_pointer::PointerEvent],
    ) {
        for event in events {
            let Some(pointer) = self
                .pointer
                .as_mut()
                .filter(|pointer| pointer.pointer == *proxy)
            else {
                return;
            };
            if let Some(about) = self
                .about
                .as_mut()
                .filter(|about| *about.window.wl_surface() == event.surface)
            {
                let kind = match event.kind {
                    PointerEventKind::Enter { serial } => {
                        pointer.on_about = true;
                        pointer.entered = Some(serial);
                        pointer.shown = Some(PointerShape::Arrow);
                        if let Some(device) = &pointer.shape {
                            device.set_shape(serial, Shape::Default);
                        }
                        PointerKind::Enter
                    }
                    PointerEventKind::Leave { .. } => {
                        pointer.on_about = false;
                        pointer.entered = None;
                        about.pressed = None;
                        PointerKind::Leave
                    }
                    PointerEventKind::Motion { .. } => PointerKind::Motion,
                    PointerEventKind::Press { button, serial, .. } => {
                        self.serial = Some(serial);
                        about.pressed = Some(serial);
                        match pointer::button(button) {
                            Some(button) => PointerKind::Press(button),
                            None => continue,
                        }
                    }
                    PointerEventKind::Release { button, serial, .. } => {
                        self.serial = Some(serial);
                        match pointer::button(button) {
                            Some(button) => PointerKind::Release(button),
                            None => continue,
                        }
                    }
                    PointerEventKind::Axis { .. } => continue,
                };
                let (x, y) = event.position;
                let mods = self
                    .keyboard
                    .as_ref()
                    .map_or_else(Mods::default, |keyboard| keyboard.keys.mods());
                self.events
                    .push(Event::About(AboutEvent::Pointer(PointerEvent {
                        kind,
                        x,
                        y,
                        mods,
                    })));
                continue;
            }
            if event.surface != self.surface {
                continue;
            }
            let kind = match event.kind {
                PointerEventKind::Enter { serial } => {
                    pointer.on_about = false;
                    pointer.entered = Some(serial);
                    pointer.shown = None;
                    self.show_shape();
                    PointerKind::Enter
                }
                PointerEventKind::Leave { .. } => {
                    pointer.entered = None;
                    pointer.pressed = None;
                    PointerKind::Leave
                }
                PointerEventKind::Motion { .. } => PointerKind::Motion,
                PointerEventKind::Press {
                    button,
                    serial,
                    time,
                } => {
                    self.serial = Some(serial);
                    self.delay.add(time);
                    pointer.pressed = Some(serial);
                    match pointer::button(button) {
                        Some(button) => PointerKind::Press(button),
                        None => continue,
                    }
                }
                PointerEventKind::Release {
                    button,
                    serial,
                    time,
                } => {
                    self.serial = Some(serial);
                    self.delay.add(time);
                    match pointer::button(button) {
                        Some(button) => PointerKind::Release(button),
                        None => continue,
                    }
                }
                PointerEventKind::Axis {
                    horizontal,
                    vertical,
                    source,
                    ..
                } => match pointer.wheel.scroll(source, &horizontal, &vertical) {
                    Some(kind) => kind,
                    None => continue,
                },
            };
            let (x, y) = event.position;
            let mods = self.mods();
            self.events
                .push(Event::Pointer(PointerEvent { kind, x, y, mods }));
        }
    }
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState, SeatState];
}

struct Ignore;

impl<I: Proxy> Dispatch2<I, State> for Ignore {
    fn event(&self, _: &mut State, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<State>) {}
}

struct KeyboardEvents;

impl Dispatch2<WlKeyboard, State> for KeyboardEvents {
    fn event(
        &self,
        state: &mut State,
        proxy: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        let Some(keyboard) = state
            .keyboard
            .as_mut()
            .filter(|keyboard| keyboard.keyboard == *proxy)
        else {
            return;
        };
        let keys = &mut keyboard.keys;
        let event = match event {
            wl_keyboard::Event::Keymap { format, fd, size } => {
                keyboard.repeat.stop();
                if format == WEnum::Value(KeymapFormat::XkbV1) {
                    keys.read_keymap(fd.into(), size);
                } else {
                    tracing::warn!(
                        ?format,
                        "rappel cannot read the keymap format of the compositor"
                    );
                }
                None
            }
            wl_keyboard::Event::Enter {
                serial, surface, ..
            } => {
                state.serial = Some(serial);
                state.keys_to_about = state
                    .about
                    .as_ref()
                    .is_some_and(|about| *about.window.wl_surface() == surface);
                state.focus_layer(&surface, true);
                return;
            }
            wl_keyboard::Event::Leave { surface, .. } => {
                keyboard.repeat.stop();
                keys.leave();
                state.keys_to_about = false;
                state.focus_layer(&surface, false);
                return;
            }
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(key_state),
                serial,
                time,
            } => {
                state.serial = Some(serial);
                state.delay.add(time);
                match key_state {
                    KeyState::Pressed => {
                        let tick = move |state: &mut State| state.repeat_key(key);
                        keyboard.repeat.press(keys, key, tick)
                    }
                    KeyState::Repeated => keys.repeat(key),
                    KeyState::Released => keyboard.repeat.release(keys, key),
                    _ => None,
                }
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                keyboard.repeat.stop();
                keys.set_repeat(rate, delay);
                None
            }
            wl_keyboard::Event::Modifiers {
                serial,
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
            } => {
                state.serial = Some(serial);
                keys.set_modifiers(mods_depressed, mods_latched, mods_locked, group);
                None
            }
            _ => None,
        };
        if let Some(event) = event {
            state.events.push(state.key(event));
        }
    }
}

struct ToplevelEvents;

impl Dispatch2<ZwlrForeignToplevelManagerV1, State> for ToplevelEvents {
    fn event(
        &self,
        state: &mut State,
        proxy: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event else {
            return;
        };
        match state
            .toplevels()
            .filter(|toplevels| toplevels.manager == *proxy)
        {
            Some(toplevels) => toplevels.cover.add(toplevel),
            None => toplevel.destroy(),
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ToplevelEvents),
    ]);
}

impl Dispatch2<ZwlrForeignToplevelHandleV1, State> for ToplevelEvents {
    fn event(
        &self,
        state: &mut State,
        proxy: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        let Some(toplevels) = state.toplevels() else {
            return;
        };
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::State { state } => {
                toplevels.cover.set_states(proxy, &state);
            }
            zwlr_foreign_toplevel_handle_v1::Event::Closed => {
                toplevels.cover.remove(proxy);
                proxy.destroy();
            }
            _ => return,
        }
        state.update_layer();
    }
}

struct TextInputEvents;

impl Dispatch2<ZwpTextInputV3, State> for TextInputEvents {
    fn event(
        &self,
        state: &mut State,
        proxy: &ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        let Some(ime) = state
            .keyboard
            .as_mut()
            .and_then(|keyboard| keyboard.ime.as_mut())
            .filter(|ime| ime.input() == proxy)
        else {
            return;
        };
        let applied = match event {
            zwp_text_input_v3::Event::Enter { surface } => {
                ime.enter(surface);
                state.sync_text_input();
                return;
            }
            zwp_text_input_v3::Event::Leave { .. } => ime.leave().into_iter().collect(),
            zwp_text_input_v3::Event::PreeditString {
                text,
                cursor_begin,
                cursor_end,
            } => {
                ime.set_preedit(text, cursor_begin, cursor_end);
                return;
            }
            zwp_text_input_v3::Event::PreeditHint { start, end, hint } => {
                ime.set_hint(start, end, hint);
                return;
            }
            zwp_text_input_v3::Event::CommitString { text } => {
                ime.set_commit(text);
                return;
            }
            zwp_text_input_v3::Event::Done { .. } => ime.done(),
            _ => return,
        };
        let composed = applied
            .iter()
            .any(|applied| matches!(applied, Applied::Preedit(_)));
        state
            .events
            .extend(applied.into_iter().map(|applied| match applied {
                Applied::Committed(text) => Event::Committed(text),
                Applied::Preedit(preedit) => Event::Preedit(preedit),
            }));
        if composed {
            state.sync_text_input();
        }
    }
}

struct Opening(Mutex<Option<Target>>);

impl Dispatch2<XdgActivationTokenV1, State> for Opening {
    fn event(
        &self,
        _: &mut State,
        proxy: &XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token } = event {
            proxy.destroy();
            let target = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(target) = target {
                opener::spawn(target, Some(token));
            }
        }
    }
}

struct Effects;

impl Dispatch2<ExtBackgroundEffectManagerV1, State> for Effects {
    fn event(
        &self,
        state: &mut State,
        _: &ExtBackgroundEffectManagerV1,
        event: ext_background_effect_manager_v1::Event,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        if let ext_background_effect_manager_v1::Event::Capabilities { flags } = event {
            state.blurs = match flags {
                WEnum::Value(flags) => {
                    flags.contains(ext_background_effect_manager_v1::Capability::Blur)
                }
                WEnum::Unknown(bits) => {
                    bits & ext_background_effect_manager_v1::Capability::Blur.bits() != 0
                }
            };
            tracing::info!(blur = state.blurs, "the compositor tells whether it blurs");
            state.update_blur_region();
        }
    }
}

struct Scale;

impl Dispatch2<WpFractionalScaleV1, State> for Scale {
    fn event(
        &self,
        state: &mut State,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            state.scale = f64::from(scale) / SCALE_DENOMINATOR;
            state.update_drawn();
            state.commit_root();
        }
    }
}

struct AboutScale;

impl Dispatch2<WpFractionalScaleV1, State> for AboutScale {
    fn event(
        &self,
        state: &mut State,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &Connection,
        _: &QueueHandle<State>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && let Some(about) = &mut state.about
        {
            about.rescale(f64::from(scale) / SCALE_DENOMINATOR, &mut state.events);
        }
    }
}

impl AboutWindow {
    fn rescale(&mut self, scale: f64, events: &mut Vec<Event>) {
        if self.scale == scale {
            return;
        }
        self.scale = scale;
        if self.configured {
            events.push(Event::About(AboutEvent::Configure {
                scale,
                decorated: self.decorated,
            }));
        }
    }
}

impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_registry!(State);
delegate_dispatch2!(State);

fn blur_boxes(inner: Inner) -> Vec<[i32; 4]> {
    let Inner {
        at,
        width,
        height,
        radius,
    } = inner;
    let mut boxes = vec![[at, at + radius, width, height - 2 * radius]];
    for (row, inset) in corner_insets(radius).into_iter().enumerate() {
        let row = row as i32;
        let span = width - 2 * inset;
        boxes.push([at + inset, at + row, span, 1]);
        boxes.push([at + inset, at + height - 1 - row, span, 1]);
    }
    boxes.retain(|&[_, _, width, height]| width > 0 && height > 0);
    boxes
}

fn corner_insets(radius: i32) -> Vec<i32> {
    let r = f64::from(radius.max(0));
    (0..radius.max(0))
        .map(|row| {
            let dy = r - f64::from(row) - 0.5;
            (r - (r * r - dy * dy).max(0.0).sqrt()).round() as i32
        })
        .collect()
}

fn named_shape(name: PointerName) -> Shape {
    match name {
        PointerName::Default => Shape::Default,
        PointerName::ContextMenu => Shape::ContextMenu,
        PointerName::Help => Shape::Help,
        PointerName::Pointer => Shape::Pointer,
        PointerName::Progress => Shape::Progress,
        PointerName::Wait => Shape::Wait,
        PointerName::Cell => Shape::Cell,
        PointerName::Crosshair => Shape::Crosshair,
        PointerName::Text => Shape::Text,
        PointerName::VerticalText => Shape::VerticalText,
        PointerName::Alias => Shape::Alias,
        PointerName::Copy => Shape::Copy,
        PointerName::Move => Shape::Move,
        PointerName::NoDrop => Shape::NoDrop,
        PointerName::NotAllowed => Shape::NotAllowed,
        PointerName::Grab => Shape::Grab,
        PointerName::Grabbing => Shape::Grabbing,
        PointerName::EResize => Shape::EResize,
        PointerName::NResize => Shape::NResize,
        PointerName::NeResize => Shape::NeResize,
        PointerName::NwResize => Shape::NwResize,
        PointerName::SResize => Shape::SResize,
        PointerName::SeResize => Shape::SeResize,
        PointerName::SwResize => Shape::SwResize,
        PointerName::WResize => Shape::WResize,
        PointerName::EwResize => Shape::EwResize,
        PointerName::NsResize => Shape::NsResize,
        PointerName::NeswResize => Shape::NeswResize,
        PointerName::NwseResize => Shape::NwseResize,
        PointerName::ColResize => Shape::ColResize,
        PointerName::RowResize => Shape::RowResize,
        PointerName::AllScroll => Shape::AllScroll,
        PointerName::ZoomIn => Shape::ZoomIn,
        PointerName::ZoomOut => Shape::ZoomOut,
    }
}

fn fits(token: &str) -> bool {
    token.len() <= TOKEN_BYTES
}

fn bounded(title: &str) -> &str {
    &title[..title.floor_char_boundary(TITLE_BYTES)]
}

trait Dispatch {
    fn events(&mut self) -> &mut Vec<Event>;
    fn dispatch_for(&mut self, timeout: Duration) -> Result<(), Error>;
}

impl Dispatch for Platform {
    fn events(&mut self) -> &mut Vec<Event> {
        &mut self.state.events
    }

    fn dispatch_for(&mut self, timeout: Duration) -> Result<(), Error> {
        self.run_loop(Some(timeout))
    }
}

fn first_desktop(source: &mut impl Dispatch, until: Instant) -> Result<Option<Desktop>, Error> {
    let mut dispatched = false;
    loop {
        let found = source
            .events()
            .extract_if(.., |event| matches!(event, Event::Desktop(_)))
            .last();
        if let Some(Event::Desktop(desktop)) = found {
            return Ok(Some(desktop));
        }
        let left = until.saturating_duration_since(Instant::now());
        if dispatched && left.is_zero() {
            return Ok(None);
        }
        source.dispatch_for(left)?;
        dispatched = true;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    struct Source {
        events: Vec<Event>,
        arriving: VecDeque<Vec<Event>>,
        timeouts: Vec<Duration>,
    }

    impl Source {
        fn new(events: Vec<Event>, arriving: Vec<Vec<Event>>) -> Source {
            Source {
                events,
                arriving: arriving.into(),
                timeouts: Vec::new(),
            }
        }
    }

    impl Dispatch for Source {
        fn events(&mut self) -> &mut Vec<Event> {
            &mut self.events
        }

        fn dispatch_for(&mut self, timeout: Duration) -> Result<(), Error> {
            self.timeouts.push(timeout);
            let arrived = self.arriving.pop_front().unwrap_or_default();
            self.events.extend(arrived);
            Ok(())
        }
    }

    fn drawn(width: u32, height: u32, margin: u32, tiled: bool) -> Drawn {
        Drawn {
            width,
            height,
            scale: 1.0,
            margin,
            resizable: !tiled,
            maximized: false,
            fullscreen: false,
            tiled,
            decorated: false,
        }
    }

    // Exercises the check that libwayland-client loads, which rappel
    // install runs.
    // Simulates the system of the check, which has the library as every
    // GNOME desktop has.
    #[test]
    fn finds_the_wayland_library() {
        assert!(has_wayland_library());
    }

    // Exercises the check that a compositor listens where WAYLAND_DISPLAY
    // points, by the rule of libwayland-client.
    // Simulates the socket of a compositor in a runtime directory, named
    // by its name and by its absolute path, a name without a socket, and a
    // name without a runtime directory or with a relative one.
    #[test]
    fn finds_a_listening_compositor() {
        let dir = std::env::temp_dir().join(format!("rappel-compositor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(dir.join("wayland-9")).unwrap();
        // The name joins the runtime directory, and an absolute path
        // stands alone.
        assert!(has_wayland_compositor(Path::new("wayland-9"), Some(&dir)));
        assert!(has_wayland_compositor(&dir.join("wayland-9"), None));
        // No socket, or no absolute runtime directory, finds none.
        assert!(!has_wayland_compositor(Path::new("wayland-8"), Some(&dir)));
        assert!(!has_wayland_compositor(Path::new("wayland-9"), None));
        let relative = Path::new("run");
        assert!(!has_wayland_compositor(
            Path::new("wayland-9"),
            Some(relative)
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the rows of a rounded corner in the blur region: each row
    // starts where the circle of the corner crosses its middle, so that
    // the blur follows the corner rather than filling its square.
    // Simulates a corner of the radius of rappel's window, and no corner
    // at all, as in a maximized window or the band.
    #[test]
    fn follows_a_rounded_corner_row_by_row() {
        // The top row starts 11 px in, and the rows move out to the edge.
        let insets = corner_insets(rappel_ui::WINDOW_RADIUS as i32);
        assert_eq!(insets, [11, 8, 7, 5, 4, 3, 3, 2, 1, 1, 1, 0, 0, 0, 0]);
        // No radius gives no rows.
        assert!(corner_insets(0).is_empty());
        assert!(corner_insets(-1).is_empty());
    }

    // Exercises the boxes of the blur region of a window: they cover the
    // inside of its margin, round its corners, and leave out boxes
    // without pixels.
    // Simulates a free window of 150 by 50 px inside a margin of 25 px, the
    // same window tiled, and a window too low for its radius.
    #[test]
    fn blurs_the_inside_of_a_window() {
        let radius = rappel_ui::WINDOW_RADIUS;
        // A free window: the band between the corners, then the top and
        // bottom row of each corner, inset alike.
        let free = blur_boxes(Inner::of(drawn(200, 100, 25, false), radius));
        assert_eq!(free[0], [25, 40, 150, 20]);
        assert_eq!(free[1], [36, 25, 128, 1]);
        assert_eq!(free[2], [36, 74, 128, 1]);
        assert_eq!(free.len(), 1 + 2 * radius as usize);
        let rows: i32 = free.iter().map(|&[_, _, _, height]| height).sum();
        assert_eq!(rows, 50);
        // A tiled window keeps its margin and has square corners.
        let tiled = blur_boxes(Inner::of(drawn(200, 100, 25, true), radius));
        assert_eq!(tiled, [[25, 25, 150, 50]]);
        // A window 20 px high rounds by 10 px, and the band between the
        // corners, which has no rows, is left out.
        let low = blur_boxes(Inner::of(drawn(200, 70, 25, false), radius));
        assert_eq!(low.len(), 20);
        assert_eq!(low[0], [32, 25, 136, 1]);
    }

    fn desktop(high_contrast: bool) -> Desktop {
        Desktop {
            high_contrast,
            ..Desktop::default()
        }
    }

    // Exercises the wait for the first reading of the desktop's settings.
    // Simulates a start that took longer than the wait: the reading came
    // in time, but has not been dispatched yet.
    #[test]
    fn takes_a_reading_that_came_before_a_past_deadline() {
        let past = Instant::now() - Duration::from_secs(1);
        let mut source = Source::new(Vec::new(), vec![vec![Event::Desktop(desktop(true))]]);
        // One dispatch that does not wait brings the reading.
        assert_eq!(
            first_desktop(&mut source, past).unwrap(),
            Some(desktop(true))
        );
        assert_eq!(source.timeouts, [Duration::ZERO]);
    }

    // Exercises a wait that ends without a reading.
    // Simulates a desktop thread that sent nothing by the deadline.
    #[test]
    fn gives_up_after_the_deadline_without_a_reading() {
        let past = Instant::now() - Duration::from_secs(1);
        let mut source = Source::new(vec![Event::Frame], Vec::new());
        // One dispatch finds nothing, and the events stay for the loop.
        assert_eq!(first_desktop(&mut source, past).unwrap(), None);
        assert_eq!(source.timeouts, [Duration::ZERO]);
        assert_eq!(source.events, [Event::Frame]);
    }

    // Exercises readings that are already queued.
    // Simulates two readings among other events, as when the settings
    // changed while the binary set up the GPU.
    #[test]
    fn takes_the_newest_reading_and_keeps_the_other_events() {
        let later = Instant::now() + Duration::from_secs(60);
        let events = vec![
            Event::Frame,
            Event::Desktop(desktop(false)),
            Event::Focus(true),
            Event::Desktop(desktop(true)),
        ];
        let mut source = Source::new(events, Vec::new());
        // The newest reading comes back without a dispatch, and the other
        // events stay, in their order.
        assert_eq!(
            first_desktop(&mut source, later).unwrap(),
            Some(desktop(true))
        );
        assert!(source.timeouts.is_empty());
        assert_eq!(source.events, [Event::Frame, Event::Focus(true)]);
    }

    // Exercises the bound on the title of the window.
    // Simulates a short title, a long one, and a long one whose bound falls
    // inside a character of two bytes.
    #[test]
    fn bounds_the_title_to_a_whole_character() {
        // A short title stays as it is.
        assert_eq!(bounded("vim notes.txt"), "vim notes.txt");
        // A long title keeps its first 1024 bytes.
        let long = "a".repeat(5000);
        assert_eq!(bounded(&long).len(), 1024);
        // A character across the bound goes whole.
        let across = format!("{}\u{e9}", "a".repeat(1023));
        assert_eq!(bounded(&across), "a".repeat(1023));
    }

    // Exercises the bound on an activation token.
    // Simulates the token of a launcher, and tokens that a caller on the
    // session bus or the environment of rappel toggle could pass, up to one
    // that would take the request past the size of a Wayland message.
    #[test]
    fn drops_a_token_too_long_for_a_wayland_message() {
        // A token of Mutter, and one at the bound, are passed on.
        assert!(fits("2f6c9c0e-7b1e-4d4e-9f43-0b5e0e2f8a51_TIME123456"));
        assert!(fits(&"t".repeat(1024)));
        // A longer one is dropped.
        assert!(!fits(&"t".repeat(1025)));
        assert!(!fits(&"t".repeat(5000)));
    }

    // Exercises a wait of the event loop without a timeout that follows a
    // wait with one.
    // Simulates the main loop after a frame: a wake ends the wait for the
    // frame callback at once, and the next wait, with nothing to wait for,
    // has no timeout. With polling 3.12.0 the timer of the first wait stayed
    // armed and ended the second one with no event (smol-rs/polling#284).
    #[test]
    fn waits_for_a_wake_after_a_timed_wait_ended_early() {
        let mut event_loop: EventLoop<u32> = EventLoop::try_new().unwrap();
        let (ping, source) = make_ping().unwrap();
        event_loop
            .handle()
            .insert_source(source, |(), &mut (), wakes| *wakes += 1)
            .unwrap();
        let mut wakes = 0;
        // A wake ends a wait with a timeout of 100 ms at once.
        ping.ping();
        event_loop
            .dispatch(Some(Duration::from_millis(100)), &mut wakes)
            .unwrap();
        assert_eq!(wakes, 1);
        // Another thread wakes the loop well after that timeout would end.
        let late = ping.clone();
        let waker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            late.ping();
        });
        // The wait without a timeout returns only with that wake.
        event_loop.dispatch(None, &mut wakes).unwrap();
        waker.join().unwrap();
        assert_eq!(wakes, 2);
    }
}
