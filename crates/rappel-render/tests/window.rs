mod common;

use std::{
    fs::File,
    os::unix::{fs::FileExt, net::UnixStream},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use rappel_render::{
    Correction, Instance, Presented, Renderer, RendererOptions, WindowRenderer, errors::kind::*,
};
use rappel_text::{Bitmap, Format};
use rappel_ui::{Area, Glyph, Rgba, Row, Scene, Terminal};
use rappel_unsafe::WaylandSurfaceHandle;
use wayland_client::{
    Connection, EventQueue, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_compositor::WlCompositor as ClientCompositor, wl_registry::WlRegistry,
        wl_surface::WlSurface as ClientSurface,
    },
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_callback::{self, WlCallback},
        wl_compositor::{self, WlCompositor},
        wl_shm::{self, WlShm},
        wl_shm_pool::{self, WlShmPool},
        wl_surface::{self, WlSurface},
    },
};

const TRANSLUCENT: Rgba = Rgba {
    r: 0x30,
    g: 0x30,
    b: 0x30,
    a: 0xc0,
};

struct Shot {
    width: u32,
    height: u32,
    format: wl_shm::Format,
    pixels: Vec<u8>,
    damage: Vec<[i32; 4]>,
}

struct ShmBuffer {
    pool: Arc<File>,
    offset: i32,
    width: i32,
    height: i32,
    stride: i32,
    format: wl_shm::Format,
}

impl ShmBuffer {
    fn read(&self) -> Shot {
        let width = self.width as usize;
        let mut row = vec![0; width * 4];
        let mut pixels = Vec::with_capacity(row.len() * self.height as usize);
        for y in 0..self.height {
            let at = i64::from(self.offset) + i64::from(y) * i64::from(self.stride);
            self.pool.read_exact_at(&mut row, at as u64).unwrap();
            for &[b, g, r, a] in row.as_chunks::<4>().0 {
                pixels.extend_from_slice(&[r, g, b, a]);
            }
        }
        Shot {
            width: self.width as u32,
            height: self.height as u32,
            format: self.format,
            pixels,
            damage: Vec::new(),
        }
    }
}

struct Server {
    attached: Option<WlBuffer>,
    damage: Vec<[i32; 4]>,
    callbacks: Vec<WlCallback>,
    shots: Arc<Mutex<Vec<Shot>>>,
}

impl Server {
    fn commit(&mut self) {
        let damage = std::mem::take(&mut self.damage);
        if let Some(buffer) = self.attached.take() {
            let shm: &ShmBuffer = buffer.data().unwrap();
            let shot = Shot {
                damage,
                ..shm.read()
            };
            self.shots.lock().unwrap().push(shot);
            buffer.release();
        }
        for callback in self.callbacks.drain(..) {
            callback.done(0);
        }
    }
}

impl GlobalDispatch<WlCompositor, ()> for Server {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WlCompositor>,
        _: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl GlobalDispatch<WlShm, ()> for Server {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WlShm>,
        _: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let shm = data_init.init(resource, ());
        shm.format(wl_shm::Format::Argb8888);
        shm.format(wl_shm::Format::Xrgb8888);
    }
}

impl Dispatch<WlCompositor, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlCompositor,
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

impl Dispatch<WlShm, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlShm,
        request: wl_shm::Request,
        _: &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm::Request::CreatePool { id, fd, .. } = request {
            data_init.init(id, Arc::new(File::from(fd)));
        }
    }
}

impl Dispatch<WlShmPool, Arc<File>> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlShmPool,
        request: wl_shm_pool::Request,
        pool: &Arc<File>,
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm_pool::Request::CreateBuffer {
            id,
            offset,
            width,
            height,
            stride,
            format,
        } = request
        {
            let buffer = ShmBuffer {
                pool: pool.clone(),
                offset,
                width,
                height,
                stride,
                format: format.into_result().unwrap(),
            };
            data_init.init(id, buffer);
        }
    }
}

impl Dispatch<WlBuffer, ShmBuffer> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlBuffer,
        _: wl_buffer::Request,
        _: &ShmBuffer,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WlSurface, ()> for Server {
    fn request(
        server: &mut Self,
        _: &Client,
        _: &WlSurface,
        request: wl_surface::Request,
        _: &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_surface::Request::Attach { buffer, .. } => server.attached = buffer,
            wl_surface::Request::DamageBuffer {
                x,
                y,
                width,
                height,
            }
            | wl_surface::Request::Damage {
                x,
                y,
                width,
                height,
            } => server.damage.push([x, y, width, height]),
            wl_surface::Request::Frame { callback } => {
                server.callbacks.push(data_init.init(callback, ()));
            }
            wl_surface::Request::Commit => server.commit(),
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlCallback,
        _: wl_callback::Request,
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
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(App: ignore ClientCompositor);
delegate_noop!(App: ignore ClientSurface);

struct Compositor {
    shots: Arc<Mutex<Vec<Shot>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Compositor {
    fn shot(&self, width: u32, height: u32) -> Shot {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            {
                let mut shots = self.shots.lock().unwrap();
                if let Some(at) = shots
                    .iter()
                    .position(|shot| shot.width == width && shot.height == height)
                {
                    return shots.swap_remove(at);
                }
            }
            assert!(Instant::now() < deadline, "no {width}x{height} frame");
            thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Compositor {
    fn next(&self) -> Shot {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            {
                let mut shots = self.shots.lock().unwrap();
                if !shots.is_empty() {
                    return shots.remove(0);
                }
            }
            assert!(Instant::now() < deadline, "no frame");
            thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

fn window() -> (Compositor, EventQueue<App>, WaylandSurfaceHandle) {
    let (server_end, client_end) = UnixStream::pair().unwrap();
    let mut display = Display::<Server>::new().unwrap();
    let mut handle = display.handle();
    handle.create_global::<Server, WlCompositor, ()>(6, ());
    handle.create_global::<Server, WlShm, ()>(1, ());
    handle.insert_client(server_end, Arc::new(())).unwrap();
    let shots = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let mut server = Server {
        attached: None,
        damage: Vec::new(),
        callbacks: Vec::new(),
        shots: shots.clone(),
    };
    let running = stop.clone();
    let thread = thread::spawn(move || {
        while !running.load(Ordering::Relaxed) {
            display.dispatch_clients(&mut server).unwrap();
            display.flush_clients().unwrap();
            thread::sleep(Duration::from_millis(1));
        }
    });
    let compositor = Compositor {
        shots,
        stop,
        thread: Some(thread),
    };
    let connection = Connection::from_socket(client_end).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    let qh = queue.handle();
    let wl_compositor: ClientCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
    let surface = wl_compositor.create_surface(&qh, ());
    let window = WaylandSurfaceHandle::new(surface).unwrap();
    (compositor, queue, window)
}

fn options() -> RendererOptions {
    RendererOptions {
        software: true,
        correction: Correction::NONE,
    }
}

fn bitmaps() -> [Rc<Bitmap>; 2] {
    let gray = Bitmap {
        format: Format::Gray,
        width: 6,
        height: 8,
        left: 0,
        top: 0,
        data: (0..48).map(|i| (i * 5) as u8).collect(),
    };
    let lcd = Bitmap {
        format: Format::Lcd,
        width: 4,
        height: 8,
        left: 0,
        top: 0,
        data: (0..96).map(|i| (40 + i * 2) as u8).collect(),
    };
    [Rc::new(gray), Rc::new(lcd)]
}

fn glyphs(width: u32, height: u32, bitmaps: &[Rc<Bitmap>; 2]) -> Vec<Glyph> {
    let [gray, lcd] = bitmaps;
    vec![
        Glyph {
            x: 3,
            y: 4,
            key: None,
            bitmap: gray.clone(),
            color: Rgba::opaque(255, 255, 255),
        },
        Glyph {
            x: 12,
            y: 4,
            key: None,
            bitmap: lcd.clone(),
            color: Rgba::opaque(0xf0, 0xc0, 0x40),
        },
        Glyph {
            x: width as i32 - 4,
            y: height as i32 - 6,
            key: None,
            bitmap: gray.clone(),
            color: Rgba {
                r: 0,
                g: 255,
                b: 0,
                a: 0x80,
            },
        },
    ]
}

fn scene(width: u32, height: u32, glyphs: &[Glyph]) -> Scene<'_> {
    Scene {
        width,
        height,
        background: TRANSLUCENT,
        body: None,
        frame: None,
        opacity: 1.0,
        zoom: 1.0,
        terminals: vec![Terminal {
            key: 0,
            area: Area {
                x: 0,
                y: 0,
                width,
                height,
            },
            offset: 0,
            rows: vec![Row {
                id: 0,
                y: 0,
                damaged: true,
                backgrounds: &[],
                corners: &[],
                rings: &[],
                glyphs,
                decorations: &[],
                graphs: &[],
                samples: &[],
            }],
            images: &[],
            cursor: &[],
        }],
        strips: Vec::new(),
        popup: None,
    }
}

// Exercises a frame presented into a window.
// Simulates a band of grayscale and subpixel text on a translucent
// background, shown by a compositor that reads it from shared memory.
#[test]
fn presents_what_it_draws_offscreen() {
    let _gpu = common::lock_gpu();
    // Make a renderer for a window of the in-process compositor.
    let (compositor, _queue, window) = window();
    let mut renderer = WindowRenderer::new(&Instance::default(), options(), window).unwrap();
    assert!(renderer.is_software());
    assert!(renderer.draws_subpixel());
    assert!(renderer.draws_translucent());
    // Present a scene of glyphs on a translucent background.
    let glyphs = glyphs(64, 32, &bitmaps());
    let scene = scene(64, 32, &glyphs);
    assert_eq!(renderer.present(&scene).unwrap(), Presented::Shown);
    // The compositor gets the frame the offscreen renderer draws, with its
    // alpha.
    let shot = compositor.shot(64, 32);
    assert_eq!(shot.format, wl_shm::Format::Argb8888);
    let frame = Renderer::new(options()).unwrap().draw(&scene).unwrap();
    assert_eq!(shot.pixels, frame.pixels);
}

// Exercises the damage that a window gives the compositor with each frame.
// Simulates a band whose last glyph changes while the others stay, as a
// typed character does, with a driver that passes regions, as lavapipe
// does.
#[test]
fn damages_only_what_changed() {
    let _gpu = common::lock_gpu();
    let (compositor, _queue, window) = window();
    let mut renderer = WindowRenderer::new(&Instance::default(), options(), window).unwrap();
    let mut offscreen = Renderer::new(options()).unwrap();
    let glyphs = glyphs(64, 32, &bitmaps());
    let (kept, typed) = glyphs.split_at(2);
    let frame = |damaged| {
        let mut scene = scene(64, 32, kept);
        let row = scene.terminals[0].rows[0];
        scene.terminals[0].rows[0].damaged = false;
        scene.terminals[0].rows.push(Row {
            id: 1,
            damaged,
            glyphs: typed,
            ..row
        });
        scene
    };
    // The first frame damages the whole window.
    assert_eq!(renderer.present(&frame(true)).unwrap(), Presented::Shown);
    assert_eq!(compositor.next().damage, [[0, 0, 64, 32]]);
    // The same frame again damages a single pixel.
    assert_eq!(renderer.present(&frame(false)).unwrap(), Presented::Shown);
    assert_eq!(compositor.next().damage, [[0, 0, 1, 1]]);
    // A damaged row damages the box of its glyph, cut at the edge, and
    // the compositor still gets the whole frame.
    let scene = frame(true);
    assert_eq!(renderer.present(&scene).unwrap(), Presented::Shown);
    let shot = compositor.next();
    assert_eq!(shot.damage, [[60, 26, 4, 6]]);
    assert_eq!(shot.pixels, offscreen.draw(&scene).unwrap().pixels);
}

// Exercises a window whose damage regions are turned off and on again.
// Simulates a user who sets damage-regions #false, and then #true.
#[test]
fn damages_the_whole_frame_without_damage_regions() {
    let _gpu = common::lock_gpu();
    let (compositor, _queue, window) = window();
    let mut renderer = WindowRenderer::new(&Instance::default(), options(), window).unwrap();
    let glyphs = glyphs(64, 32, &bitmaps());
    let mut scene = scene(64, 32, &glyphs);
    // Without damage regions, the driver damages the whole surface at each
    // frame, the same one included.
    renderer.set_damage_regions(false);
    for _ in 0..2 {
        assert_eq!(renderer.present(&scene).unwrap(), Presented::Shown);
        assert_eq!(compositor.next().damage, [[0, 0, i32::MAX, i32::MAX]]);
    }
    // Turned on again, they damage the whole window first, since the
    // frames in between were not followed, and then a single pixel for
    // the same frame.
    renderer.set_damage_regions(true);
    scene.terminals[0].rows[0].damaged = false;
    assert_eq!(renderer.present(&scene).unwrap(), Presented::Shown);
    assert_eq!(compositor.next().damage, [[0, 0, 64, 32]]);
    assert_eq!(renderer.present(&scene).unwrap(), Presented::Shown);
    assert_eq!(compositor.next().damage, [[0, 0, 1, 1]]);
}

// Exercises a window whose size changes between frames.
// Simulates the band moving to a monitor of another size.
#[test]
fn follows_the_size_of_the_scene() {
    let _gpu = common::lock_gpu();
    let (compositor, _queue, window) = window();
    let mut renderer = WindowRenderer::new(&Instance::default(), options(), window).unwrap();
    let mut offscreen = Renderer::new(options()).unwrap();
    let bitmaps = bitmaps();
    for (width, height) in [(64, 32), (40, 48), (64, 32)] {
        // Present a scene of the next size.
        let glyphs = glyphs(width, height, &bitmaps);
        let scene = scene(width, height, &glyphs);
        assert_eq!(renderer.present(&scene).unwrap(), Presented::Shown);
        // The compositor gets a frame of that size, drawn in full.
        let shot = compositor.shot(width, height);
        assert_eq!(shot.pixels, offscreen.draw(&scene).unwrap().pixels);
    }
}

// Exercises scenes the window cannot show.
// Simulates a band without a size yet, and one wider than the GPU's
// largest texture.
#[test]
fn refuses_scenes_it_cannot_present() {
    let _gpu = common::lock_gpu();
    let (_compositor, _queue, window) = window();
    let mut renderer = WindowRenderer::new(&Instance::default(), options(), window).unwrap();
    // A zero-sized scene is an error, not a crash.
    let empty = Scene {
        width: 0,
        height: 10,
        background: TRANSLUCENT,
        ..Default::default()
    };
    let error = renderer.present(&empty).err().unwrap();
    assert_eq!(error.kind(), EMPTY_SCENE);
    // So is one past the device's limit.
    let wide = Scene {
        width: renderer.max_size() + 1,
        height: 10,
        background: TRANSLUCENT,
        ..Default::default()
    };
    let error = renderer.present(&wide).err().unwrap();
    assert_eq!(error.kind(), TOO_LARGE);
}

// Exercises a window whose compositor goes away before the first frame.
// Simulates GNOME Shell restarting or crashing under the band.
#[test]
fn reports_a_lost_surface() {
    let _gpu = common::lock_gpu();
    let (compositor, _queue, window) = window();
    let mut renderer = WindowRenderer::new(&Instance::default(), options(), window).unwrap();
    // Close the compositor's end of the connection.
    drop(compositor);
    // Presenting is an error, not a crash.
    let bitmaps = bitmaps();
    let glyphs = glyphs(64, 32, &bitmaps);
    let error = renderer.present(&scene(64, 32, &glyphs)).err().unwrap();
    assert_eq!(error.kind(), SURFACE_LOST);
}
