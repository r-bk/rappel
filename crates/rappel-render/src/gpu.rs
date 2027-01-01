use std::{
    collections::HashMap,
    future::Future,
    ops::Range,
    pin::pin,
    sync::mpsc,
    task::{Context, Poll, Waker},
};

use rappel_text::{Bitmap, Format, GlyphKey};
use rappel_ui::{
    Area, Corner, Decoration, ImageLayer, LineStyle, Quadrant, Rect, Rgba, Ring, Row, Scene,
    Terminal,
};

use crate::{
    Correction, Error,
    atlas::{Atlas, Placement},
    errors::kind::*,
    faded,
    graphs::{self, Graphs},
    images::Images,
    opacity, premultiplied,
    rows::{Draws, Held, INSTANCE_WORDS, Kind, Layer, Runs, Slots},
    window_frame::FramePass,
    zoom,
    zoom::Zoom,
};

const FIRST_ATLAS_SIZE: u32 = 1024;
const FIRST_COLOR_ATLAS_SIZE: u32 = 256;
const MAX_ATLAS_SIZE: u32 = 4096;
const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const INSTANCE_STRIDE: u64 = (INSTANCE_WORDS * 4) as u64;
const FILL: u32 = 0;
const DOUBLE: u32 = 1;
const CURLY: u32 = 2;
const DOTTED: u32 = 3;
const DASHED: u32 = 4;
const CORNER: u32 = 5;
const RING: u32 = 6;
const TURN_STEPS: f32 = 4095.0;
const GLOBALS_FLOATS: usize = 8;
const GRAY_SHADER: &str = concat!(
    include_str!("shaders/globals.wgsl"),
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/gray.wgsl")
);
const COLOR_SHADER: &str = concat!(
    include_str!("shaders/globals.wgsl"),
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/color.wgsl")
);
const LCD_SHADER: &str = concat!(
    "enable dual_source_blending;\n",
    include_str!("shaders/globals.wgsl"),
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/lcd.wgsl")
);
const SHAPES_SHADER: &str = concat!(
    include_str!("shaders/globals.wgsl"),
    include_str!("shaders/shapes.wgsl")
);
const LCD_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrc1,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrc1Alpha,
        operation: wgpu::BlendOperation::Add,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RendererOptions {
    pub software: bool,
    pub correction: Correction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

struct Pass {
    pipeline: wgpu::RenderPipeline,
    format: wgpu::TextureFormat,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    atlas: Atlas,
    layer: Layer,
}

struct Shapes {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    under: Layer,
    over: Layer,
    cursor: Layer,
}

struct Counts {
    under: usize,
    graphs: usize,
    samples: usize,
    gray: usize,
    lcd: usize,
    color: usize,
    over: usize,
}

pub struct Renderer {
    gpu: Gpu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part {
    Body,
    Terminal(u64),
    Strip,
    Popup,
}

pub(crate) struct Gpu {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    adapter_name: String,
    software: bool,
    max_size: u32,
    max_buffer: u64,
    max_binding: u64,
    max_atlas: u32,
    correction: Correction,
    globals: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    gray: Pass,
    lcd: Option<Pass>,
    color: Option<Pass>,
    shapes: Shapes,
    graphs: Option<Graphs>,
    images: Option<Images>,
    frames: FramePass,
    slots: Slots,
    held: HashMap<(Part, u64), Held>,
    once: Vec<Held>,
    cursors: Vec<u32>,
    frame: u64,
    body: Option<(Area, Rgba)>,
    target_format: wgpu::TextureFormat,
    zoom: Option<Zoom>,
}

impl Renderer {
    pub fn new(options: RendererOptions) -> Result<Self, Error> {
        let correction = options.correction.check()?;
        let adapter = adapter(&instance(), options.software, None)?;
        Ok(Renderer {
            gpu: Gpu::new(&adapter, correction, TARGET_FORMAT)?,
        })
    }

    pub fn adapter_name(&self) -> &str {
        self.gpu.adapter_name()
    }

    pub fn is_software(&self) -> bool {
        self.gpu.is_software()
    }

    pub fn max_size(&self) -> u32 {
        self.gpu.max_size()
    }

    pub fn draws_subpixel(&self) -> bool {
        self.gpu.draws_subpixel()
    }

    pub fn draw(&mut self, scene: &Scene) -> Result<Frame, Error> {
        if scene.width == 0 || scene.height == 0 {
            return EMPTY_SCENE.into();
        }
        let readback = u64::from(padded_row(scene.width)) * u64::from(scene.height);
        if scene.width > self.gpu.max_size
            || scene.height > self.gpu.max_size
            || readback > self.gpu.max_buffer
        {
            return TOO_LARGE.into();
        }
        let draws = self.gpu.prepare(scene)?;
        let target = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("frame"),
            size: wgpu::Extent3d {
                width: scene.width,
                height: scene.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let clear = if scene.body.is_some() {
            [0.0; 4]
        } else {
            faded(scene.background, opacity(scene))
        };
        let encoder = self.gpu.encode(draws, &view, clear, zoom(scene));
        self.gpu
            .read_back(encoder, &target, scene.width, scene.height)
    }
}

impl Gpu {
    pub(crate) fn new(
        adapter: &wgpu::Adapter,
        correction: Correction,
        target: wgpu::TextureFormat,
    ) -> Result<Self, Error> {
        let dual_source = adapter
            .features()
            .contains(wgpu::Features::DUAL_SOURCE_BLENDING);
        let required_features = if dual_source {
            wgpu::Features::DUAL_SOURCE_BLENDING
        } else {
            wgpu::Features::empty()
        };
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("rappel"),
            required_features,
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|error| {
            tracing::warn!(%error, "cannot open the GPU device");
            NO_DEVICE
        })?;
        let limits = device.limits();
        let info = adapter.get_info();
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: (GLOBALS_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glyphs"),
            entries: &[
                uniform_entry(wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                tops_entry(),
            ],
        });
        let slots = Slots::new(&device);
        let max_atlas = limits.max_texture_dimension_2d.min(MAX_ATLAS_SIZE);
        let first_atlas = FIRST_ATLAS_SIZE.min(max_atlas);
        let bindings = (&layout, &globals, slots.buffer());
        let gray = Pass::new(
            &device,
            bindings,
            GRAY_SHADER,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            (wgpu::TextureFormat::R8Unorm, first_atlas),
            target,
        );
        let lcd = dual_source.then(|| {
            Pass::new(
                &device,
                bindings,
                LCD_SHADER,
                LCD_BLEND,
                (wgpu::TextureFormat::Rgba8Unorm, first_atlas),
                target,
            )
        });
        let shapes = Shapes::new(&device, &globals, slots.buffer(), target);
        let frames = FramePass::new(&device, &shapes.layout, target);
        Ok(Gpu {
            device,
            queue,
            adapter_name: info.name,
            software: info.device_type == wgpu::DeviceType::Cpu,
            max_size: limits.max_texture_dimension_2d,
            max_buffer: limits.max_buffer_size,
            max_binding: limits.max_storage_buffer_binding_size,
            max_atlas,
            correction,
            globals,
            layout,
            gray,
            lcd,
            color: None,
            shapes,
            graphs: None,
            images: None,
            frames,
            slots,
            held: HashMap::new(),
            once: Vec::new(),
            cursors: Vec::new(),
            frame: 0,
            body: None,
            target_format: target,
            zoom: None,
        })
    }

    pub(crate) fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub(crate) fn is_software(&self) -> bool {
        self.software
    }

    pub(crate) fn max_size(&self) -> u32 {
        self.max_size
    }

    pub(crate) fn draws_subpixel(&self) -> bool {
        self.lcd.is_some()
    }

    pub(crate) fn prepare(&mut self, scene: &Scene) -> Result<Draws, Error> {
        let mut full = false;
        let mut draws = loop {
            match self.place(scene, full) {
                Ok(Some(draws)) => break draws,
                Ok(None) => full = true,
                Err(error) => {
                    self.held.clear();
                    self.once.clear();
                    self.slots.clear();
                    return Err(error);
                }
            }
        };
        let cursor = &mut self.shapes.cursor;
        let rects = scene.terminals.iter().map(|terminal| terminal.cursor.len());
        cursor.clear(&self.device, rects.sum());
        cursor.begin();
        for (terminal, drawn) in scene.terminals.iter().zip(&mut draws.terminals) {
            let slot = self.slots.take(shift(terminal));
            self.cursors.push(slot);
            let start = cursor.len();
            for rect in terminal.cursor {
                push_shape(cursor, rect_bounds(rect), rect.color, (FILL, 0), slot);
            }
            drawn.cursor = start..cursor.len();
            drawn.clip = clip(terminal, (scene.width, scene.height));
        }
        draws.frame = [scene.width, scene.height];
        self.frames.prepare(
            &self.device,
            &self.queue,
            scene.frame.as_ref(),
            scene.popup.as_ref().map(|popup| &popup.frame),
        );
        for layer in [
            &self.gray.layer,
            &self.shapes.under,
            &self.shapes.over,
            &self.shapes.cursor,
        ] {
            layer.upload(&self.queue);
        }
        for pass in self.lcd.iter().chain(&self.color) {
            pass.layer.upload(&self.queue);
        }
        if self.slots.upload(&self.device, &self.queue) {
            self.bind_tops();
        }
        if let Some(graphs) = self.graphs.as_mut() {
            let buffers = (&self.globals, self.slots.buffer());
            graphs.upload(&self.device, &self.queue, buffers);
        }
        let pictured = scene
            .terminals
            .iter()
            .any(|terminal| !terminal.images.is_empty());
        if pictured && self.images.is_none() {
            self.images = Some(Images::new(&self.device, self.target_format));
        }
        if let Some(images) = self.images.as_mut() {
            let gpu = (&self.device, &self.queue);
            images.prepare(gpu, &self.globals, &scene.terminals, self.max_size);
        }
        let ratios = self.correction.ratios();
        let globals: [f32; GLOBALS_FLOATS] = [
            scene.width as f32,
            scene.height as f32,
            self.correction.contrast,
            opacity(scene),
            ratios[0],
            ratios[1],
            ratios[2],
            ratios[3],
        ];
        self.queue
            .write_buffer(&self.globals, 0, &floats_to_bytes(&globals));
        Ok(draws)
    }

    fn place(&mut self, scene: &Scene, full: bool) -> Result<Option<Draws>, Error> {
        self.frame += 1;
        let frame = self.frame;
        self.gray.atlas.begin_frame(full);
        for pass in self.lcd.iter_mut().chain(&mut self.color) {
            pass.atlas.begin_frame(full);
        }
        for held in self.once.drain(..) {
            self.slots.give(held.slot);
        }
        for slot in self.cursors.drain(..) {
            self.slots.give(slot);
        }
        if full {
            self.held.clear();
            self.slots.clear();
            self.clear_layers(scene)?;
            self.touch(scene);
        }
        self.gray.layer.begin();
        for pass in self.lcd.iter_mut().chain(&mut self.color) {
            pass.layer.begin();
        }
        self.shapes.under.begin();
        self.shapes.over.begin();
        if let Some(graphs) = self.graphs.as_mut() {
            graphs.begin();
        }
        let mut draws = Draws::default();
        let body = scene.body.map(|area| (area, scene.background));
        let fill = body.map(|(area, color)| Rect {
            x: area.x,
            y: 0,
            width: area.width,
            height: area.height,
            color,
        });
        let body_row = body.map(|(area, _)| Row {
            id: 0,
            y: area.y,
            damaged: self.body != body,
            backgrounds: fill.as_slice(),
            corners: &[],
            rings: &[],
            glyphs: &[],
            decorations: &[],
            graphs: &[],
            samples: &[],
        });
        draws
            .terminals
            .resize_with(scene.terminals.len(), Default::default);
        let terminals = scene.terminals.iter().zip(&mut draws.terminals);
        let parts = [(Part::Body, body_row.as_slice(), 0, &mut draws.body)]
            .into_iter()
            .chain(terminals.map(|(terminal, drawn)| {
                let part = Part::Terminal(terminal.key);
                (
                    part,
                    terminal.rows.as_slice(),
                    shift(terminal),
                    &mut drawn.rows,
                )
            }))
            .chain([
                (Part::Strip, scene.strips.as_slice(), 0, &mut draws.strips),
                (Part::Popup, popup_rows(scene), 0, &mut draws.popup),
            ]);
        for (part, rows, shift, runs) in parts {
            if !self.place_rows(part, rows, shift, full, runs)? {
                return Ok(None);
            }
        }
        self.body = body;
        let slots = &mut self.slots;
        self.held.retain(|_, held| {
            let shown = held.frame == frame;
            if !shown {
                slots.give(held.slot);
            }
            shown
        });
        Ok(Some(draws))
    }

    fn place_rows(
        &mut self,
        part: Part,
        rows: &[Row],
        shift: i32,
        full: bool,
        runs: &mut Runs,
    ) -> Result<bool, Error> {
        let frame = self.frame;
        for row in rows {
            let top = row.y.saturating_add(shift);
            let key = (part, row.id);
            if !full
                && !row.damaged
                && let Some(held) = self.held.get_mut(&key).filter(|held| held.frame != frame)
            {
                held.frame = frame;
                self.slots.set(held.slot, top);
                runs.add(held);
                continue;
            }
            let seen = self.held.get(&key).is_some_and(|held| held.frame == frame);
            if !seen && let Some(old) = self.held.remove(&key) {
                self.slots.give(old.slot);
            }
            if !full && !self.has_room(&Counts::of(std::slice::from_ref(row))) {
                return Ok(false);
            }
            let Some((held, lasting)) = self.place_row(row, top, full)? else {
                return Ok(false);
            };
            runs.add(&held);
            if lasting && !seen {
                self.held.insert(key, held);
            } else {
                self.once.push(held);
            }
        }
        Ok(true)
    }

    fn place_row(
        &mut self,
        row: &Row,
        top: i32,
        full: bool,
    ) -> Result<Option<(Held, bool)>, Error> {
        let slot = self.slots.take(top);
        let mut lasting = true;
        let under = &mut self.shapes.under;
        let start = under.len();
        for rect in row.backgrounds {
            push_shape(under, rect_bounds(rect), rect.color, (FILL, 0), slot);
        }
        for corner in row.corners {
            let bounds = (corner.x, corner.y, corner.radius, corner.radius);
            push_shape(
                under,
                bounds,
                corner.color,
                (CORNER, corner_bits(corner)),
                slot,
            );
        }
        for ring in row.rings {
            let bounds = (ring.x, ring.y, ring.size, ring.size);
            push_shape(under, bounds, ring.color, (RING, ring_bits(ring)), slot);
        }
        let under = start..under.len();
        let graphs = match self.graphs.as_mut() {
            Some(pass) => {
                let start = pass.len();
                for graph in row.graphs {
                    pass.push(graph, row.samples, slot);
                }
                start..pass.len()
            }
            None => 0..0,
        };
        let mut glyphs: Vec<(Kind, Range<u32>)> = Vec::new();
        for glyph in row.glyphs {
            let bitmap = &*glyph.bitmap;
            if bitmap.width == 0 || bitmap.height == 0 {
                continue;
            }
            let (kind, pass) = match bitmap.format {
                Format::Gray => (Kind::Gray, &mut self.gray),
                Format::Lcd => (Kind::Lcd, self.lcd.as_mut().ok_or(NO_DUAL_SOURCE)?),
                Format::Color => match self.color.as_mut() {
                    Some(pass) => (Kind::Color, pass),
                    None => continue,
                },
            };
            let fits = bitmap.width <= self.max_atlas && bitmap.height <= self.max_atlas;
            let at = match pass.place(&self.queue, glyph.key, bitmap) {
                Placement::Kept(at) | Placement::New(at) => at,
                Placement::Once(at) => {
                    lasting = false;
                    at
                }
                Placement::Full | Placement::TooMany if !full => return Ok(None),
                Placement::Full
                    if fits
                        && pass.grow(
                            &self.device,
                            (&self.layout, &self.globals, self.slots.buffer()),
                            self.max_atlas,
                        ) =>
                {
                    return Ok(None);
                }
                Placement::Full | Placement::TooMany => {
                    tracing::trace!(
                        width = bitmap.width,
                        height = bitmap.height,
                        "the glyph atlas is full"
                    );
                    return ATLAS_FULL.into();
                }
            };
            let color = premultiplied(glyph.color);
            let index = pass.layer.push(&glyph_words(glyph, at, color, slot));
            match glyphs.last_mut() {
                Some((last, range)) if *last == kind && range.end == index => range.end += 1,
                _ => glyphs.push((kind, index..index + 1)),
            }
        }
        let over = &mut self.shapes.over;
        let start = over.len();
        for line in row.decorations {
            let style = match line.style {
                LineStyle::Single => FILL,
                LineStyle::Double => DOUBLE,
                LineStyle::Curly => CURLY,
                LineStyle::Dotted => DOTTED,
                LineStyle::Dashed => DASHED,
            };
            let bounds = line_bounds(line);
            push_shape(over, bounds, line.color, (style, line.thickness), slot);
        }
        let over = start..over.len();
        let held = Held {
            slot,
            under,
            graphs,
            glyphs,
            over,
            frame: self.frame,
        };
        Ok(Some((held, lasting)))
    }

    fn has_room(&self, counts: &Counts) -> bool {
        self.shapes.under.has_room(counts.under)
            && self.graphs.as_ref().map_or(counts.graphs == 0, |graphs| {
                graphs.has_room((counts.graphs, counts.samples))
            })
            && self.shapes.over.has_room(counts.over)
            && self.gray.layer.has_room(counts.gray)
            && self.color.as_ref().map_or(counts.color == 0, |color| {
                color.layer.has_room(counts.color)
            })
            && self
                .lcd
                .as_ref()
                .is_none_or(|lcd| lcd.layer.has_room(counts.lcd))
    }

    fn clear_layers(&mut self, scene: &Scene) -> Result<(), Error> {
        let terminals = scene.terminals.iter();
        let mut counts = terminals
            .fold(Counts::of(&scene.strips), |counts, terminal| {
                counts.and(Counts::of(&terminal.rows))
            })
            .and(Counts::of(popup_rows(scene)));
        counts.under += usize::from(scene.body.is_some());
        let largest = [
            counts.under,
            counts.gray,
            counts.lcd,
            counts.color,
            counts.over,
        ]
        .into_iter()
        .max()
        .unwrap_or(0);
        if self.shapes.under.bytes_for(largest) > self.max_buffer {
            return TOO_LARGE.into();
        }
        if counts.graphs > 0 && self.graphs.is_none() {
            let buffers = (&self.globals, self.slots.buffer());
            self.graphs = Some(Graphs::new(&self.device, buffers, self.target_format));
        }
        if let Some(graphs) = self.graphs.as_mut() {
            let wanted = (counts.graphs, counts.samples);
            if !graphs.fits(wanted, (self.max_buffer, self.max_binding)) {
                return TOO_LARGE.into();
            }
            graphs.clear(&self.device, wanted);
        }
        self.shapes.under.clear(&self.device, counts.under);
        self.shapes.over.clear(&self.device, counts.over);
        self.gray.layer.clear(&self.device, counts.gray);
        if let Some(lcd) = self.lcd.as_mut() {
            lcd.layer.clear(&self.device, counts.lcd);
        }
        if counts.color > 0 && self.color.is_none() {
            self.color = Some(Pass::new(
                &self.device,
                (&self.layout, &self.globals, self.slots.buffer()),
                COLOR_SHADER,
                wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
                (
                    wgpu::TextureFormat::Rgba8Unorm,
                    FIRST_COLOR_ATLAS_SIZE.min(self.max_atlas),
                ),
                self.target_format,
            ));
        }
        if let Some(color) = self.color.as_mut() {
            color.layer.clear(&self.device, counts.color);
        }
        Ok(())
    }

    fn touch(&mut self, scene: &Scene) {
        let rows = scene
            .terminals
            .iter()
            .flat_map(|terminal| &terminal.rows)
            .chain(&scene.strips)
            .chain(popup_rows(scene));
        for glyph in rows.flat_map(|row| row.glyphs) {
            let Some(key) = glyph.key else {
                continue;
            };
            match glyph.bitmap.format {
                Format::Gray => self.gray.atlas.touch(key),
                Format::Lcd => {
                    if let Some(lcd) = self.lcd.as_mut() {
                        lcd.atlas.touch(key);
                    }
                }
                Format::Color => {
                    if let Some(color) = self.color.as_mut() {
                        color.atlas.touch(key);
                    }
                }
            }
        }
    }

    fn bind_tops(&mut self) {
        let bindings = (&self.layout, &self.globals, self.slots.buffer());
        self.gray.bind(&self.device, bindings);
        for pass in self.lcd.iter_mut().chain(&mut self.color) {
            pass.bind(&self.device, bindings);
        }
        self.shapes.bind_group = shapes_bind_group(
            &self.device,
            &self.shapes.layout,
            &self.globals,
            self.slots.buffer(),
        );
        if let Some(graphs) = self.graphs.as_mut() {
            graphs.bind(&self.device, (&self.globals, self.slots.buffer()));
        }
    }

    pub(crate) fn encode(
        &mut self,
        draws: Draws,
        view: &wgpu::TextureView,
        clear: [f32; 4],
        zoom: Option<f32>,
    ) -> wgpu::CommandEncoder {
        let Some(zoom) = zoom else {
            if let Some(pass) = &mut self.zoom {
                pass.release();
            }
            return self.encode_frame(draws, view, clear);
        };
        let mut pass = self
            .zoom
            .take()
            .unwrap_or_else(|| Zoom::new(&self.device, self.target_format));
        let (staged, bind_group) = pass.target(&self.device, draws.frame);
        let mut encoder = self.encode_frame(draws, &staged, clear);
        pass.draw(&self.queue, &mut encoder, (view, &bind_group), zoom);
        self.zoom = Some(pass);
        encoder
    }

    fn encode_frame(
        &self,
        draws: Draws,
        view: &wgpu::TextureView,
        clear: [f32; 4],
    ) -> wgpu::CommandEncoder {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        {
            let mut render = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(clear[0]),
                            g: f64::from(clear[1]),
                            b: f64::from(clear[2]),
                            a: f64::from(clear[3]),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.draw_runs(&mut render, &draws.body);
            for (index, terminal) in draws.terminals.iter().enumerate() {
                let [x, y, width, height] = terminal.clip;
                if width == 0 || height == 0 {
                    continue;
                }
                render.set_scissor_rect(x, y, width, height);
                self.draw_images(&mut render, (ImageLayer::UnderBackgrounds, index));
                self.draw_fills(&mut render, &terminal.rows);
                self.draw_images(&mut render, (ImageLayer::UnderText, index));
                self.draw_text(&mut render, &terminal.rows);
                self.draw_images(&mut render, (ImageLayer::OverText, index));
                let cursor = [terminal.cursor.clone()];
                self.shapes.draw(&mut render, &self.shapes.cursor, &cursor);
            }
            let [width, height] = draws.frame;
            render.set_scissor_rect(0, 0, width, height);
            self.draw_runs(&mut render, &draws.strips);
            self.frames.draw_popup(&mut render, &self.shapes.bind_group);
            self.draw_runs(&mut render, &draws.popup);
            self.frames.draw(&mut render, &self.shapes.bind_group);
        }
        encoder
    }

    fn draw_runs(&self, render: &mut wgpu::RenderPass<'_>, runs: &Runs) {
        self.draw_fills(render, runs);
        self.draw_text(render, runs);
    }

    fn draw_images(&self, render: &mut wgpu::RenderPass<'_>, layer: (ImageLayer, usize)) {
        if let Some(images) = &self.images {
            images.draw(render, layer);
        }
    }

    fn draw_fills(&self, render: &mut wgpu::RenderPass<'_>, runs: &Runs) {
        self.shapes.draw(render, &self.shapes.under, &runs.under);
        if let Some(graphs) = &self.graphs {
            graphs.draw(render, &runs.graphs);
        }
    }

    fn draw_text(&self, render: &mut wgpu::RenderPass<'_>, runs: &Runs) {
        let mut bound = None;
        for (kind, range) in &runs.glyphs {
            let pass = match kind {
                Kind::Gray => &self.gray,
                Kind::Lcd => match &self.lcd {
                    Some(lcd) => lcd,
                    None => continue,
                },
                Kind::Color => match &self.color {
                    Some(color) => color,
                    None => continue,
                },
            };
            if bound != Some(*kind) {
                render.set_pipeline(&pass.pipeline);
                render.set_bind_group(0, &pass.bind_group, &[]);
                render.set_vertex_buffer(0, pass.layer.buffer().slice(..));
                bound = Some(*kind);
            }
            render.draw(0..4, range.clone());
        }
        self.shapes.draw(render, &self.shapes.over, &runs.over);
    }

    fn read_back(
        &self,
        mut encoder: wgpu::CommandEncoder,
        target: &wgpu::Texture,
        width: u32,
        height: u32,
    ) -> Result<Frame, Error> {
        let row = width * 4;
        let padded = padded_row(width);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let submission = self.queue.submit([encoder.finish()]);
        let (sender, receiver) = mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: submission,
                timeout: None,
            })
            .map_err(readback_failed)?;
        receiver
            .recv()
            .map_err(readback_failed)?
            .map_err(readback_failed)?;
        let mut pixels = Vec::with_capacity((row * height) as usize);
        {
            let mapped = buffer
                .slice(..)
                .get_mapped_range()
                .map_err(readback_failed)?;
            for line in mapped.chunks(padded as usize).take(height as usize) {
                pixels.extend_from_slice(&line[..row as usize]);
            }
        }
        buffer.unmap();
        Ok(Frame {
            width,
            height,
            pixels,
        })
    }
}

impl Counts {
    fn of(rows: &[Row]) -> Counts {
        let mut counts = Counts {
            under: 0,
            graphs: 0,
            samples: 0,
            gray: 0,
            lcd: 0,
            color: 0,
            over: 0,
        };
        for row in rows {
            counts.under += row.backgrounds.len() + row.corners.len() + row.rings.len();
            counts.over += row.decorations.len();
            let (graphs, samples) = graphs::counts(row.graphs, row.samples);
            counts.graphs += graphs;
            counts.samples += samples;
            for glyph in row.glyphs {
                match glyph.bitmap.format {
                    Format::Gray => counts.gray += 1,
                    Format::Lcd => counts.lcd += 1,
                    Format::Color => counts.color += 1,
                }
            }
        }
        counts
    }

    fn and(self, other: Counts) -> Counts {
        Counts {
            under: self.under + other.under,
            graphs: self.graphs + other.graphs,
            samples: self.samples + other.samples,
            gray: self.gray + other.gray,
            lcd: self.lcd + other.lcd,
            color: self.color + other.color,
            over: self.over + other.over,
        }
    }
}

type Bindings<'a> = (
    &'a wgpu::BindGroupLayout,
    &'a wgpu::Buffer,
    &'a wgpu::Buffer,
);

impl Pass {
    fn new(
        device: &wgpu::Device,
        bindings: Bindings,
        source: &str,
        blend: wgpu::BlendState,
        (format, size): (wgpu::TextureFormat, u32),
        target: wgpu::TextureFormat,
    ) -> Self {
        let texture = atlas_texture(device, format, size);
        let bind_group = atlas_bind_group(device, bindings, &texture);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glyphs"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glyphs"),
            bind_group_layouts: &[Some(bindings.0)],
            ..Default::default()
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x2,
            2 => Float32x4,
            3 => Uint32,
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glyphs"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: INSTANCE_STRIDE,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Pass {
            pipeline,
            format,
            texture,
            bind_group,
            atlas: Atlas::new(size),
            layer: Layer::new(device, "glyphs"),
        }
    }

    fn bind(&mut self, device: &wgpu::Device, bindings: Bindings) {
        self.bind_group = atlas_bind_group(device, bindings, &self.texture);
    }

    fn place(&mut self, queue: &wgpu::Queue, key: Option<GlyphKey>, bitmap: &Bitmap) -> Placement {
        let placement = self.atlas.place(key, bitmap.width, bitmap.height);
        if let Placement::New(at) | Placement::Once(at) = placement {
            self.upload(queue, bitmap, at);
        }
        placement
    }

    fn grow(&mut self, device: &wgpu::Device, bindings: Bindings, max: u32) -> bool {
        let size = self.atlas.size();
        if size >= max {
            return false;
        }
        let size = (size * 2).min(max);
        let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let texture = atlas_texture(device, self.format, size);
        if let Some(error) = block_on(scope.pop()) {
            tracing::trace!(%error, size, "no GPU memory for a larger glyph atlas");
            return false;
        }
        self.bind_group = atlas_bind_group(device, bindings, &texture);
        self.texture = texture;
        self.atlas = Atlas::new(size);
        tracing::trace!(size, "the glyph atlas grows");
        true
    }

    fn upload(&self, queue: &wgpu::Queue, bitmap: &Bitmap, (u, v): (u32, u32)) {
        let expanded: Vec<u8>;
        let (data, bytes_per_pixel) = match bitmap.format {
            Format::Gray => (bitmap.data.as_slice(), 1),
            Format::Lcd => {
                expanded = bitmap
                    .data
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .flat_map(|&[r, g, b]| [r, g, b, 255])
                    .collect();
                (expanded.as_slice(), 4)
            }
            Format::Color => (bitmap.data.as_slice(), 4),
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: u, y: v, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bitmap.width * bytes_per_pixel),
                rows_per_image: Some(bitmap.height),
            },
            wgpu::Extent3d {
                width: bitmap.width,
                height: bitmap.height,
                depth_or_array_layers: 1,
            },
        );
    }
}

impl Shapes {
    fn new(
        device: &wgpu::Device,
        globals: &wgpu::Buffer,
        tops: &wgpu::Buffer,
        target: wgpu::TextureFormat,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shapes"),
            entries: &[uniform_entry(wgpu::ShaderStages::VERTEX), tops_entry()],
        });
        let bind_group = shapes_bind_group(device, &layout, globals, tops);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shapes"),
            source: wgpu::ShaderSource::Wgsl(SHAPES_SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shapes"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Uint32x2,
            3 => Uint32,
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shapes"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: INSTANCE_STRIDE,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Shapes {
            pipeline,
            layout,
            bind_group,
            under: Layer::new(device, "backgrounds"),
            over: Layer::new(device, "decorations"),
            cursor: Layer::new(device, "cursor"),
        }
    }

    fn draw(&self, render: &mut wgpu::RenderPass<'_>, layer: &Layer, ranges: &[Range<u32>]) {
        if ranges.iter().all(Range::is_empty) {
            return;
        }
        render.set_pipeline(&self.pipeline);
        render.set_bind_group(0, &self.bind_group, &[]);
        render.set_vertex_buffer(0, layer.buffer().slice(..));
        for range in ranges.iter().filter(|range| !range.is_empty()) {
            render.draw(0..4, range.clone());
        }
    }
}

fn popup_rows<'a>(scene: &'a Scene) -> &'a [Row<'a>] {
    scene.popup.as_ref().map_or(&[], |popup| &popup.rows)
}

pub(crate) fn shift(terminal: &Terminal) -> i32 {
    -i32::try_from(terminal.offset).unwrap_or(i32::MAX)
}

fn clip(terminal: &Terminal, (width, height): (u32, u32)) -> [u32; 4] {
    let area = terminal.area;
    let span = |start: i32, length: u32, size: u32| {
        let size = i64::from(size);
        let from = i64::from(start).clamp(0, size);
        let to = (i64::from(start) + i64::from(length)).clamp(0, size);
        (from as u32, (to - from) as u32)
    };
    let (x, width) = span(area.x, area.width, width);
    let (y, height) = span(area.y, area.height, height);
    [x, y, width, height]
}

fn rect_bounds(rect: &Rect) -> (i32, i32, u32, u32) {
    (rect.x, rect.y, rect.width, rect.height)
}

fn corner_bits(corner: &Corner) -> u32 {
    let center = match corner.center {
        Quadrant::TopLeft => 0,
        Quadrant::TopRight => 1,
        Quadrant::BottomLeft => 2,
        Quadrant::BottomRight => 3,
    };
    center | u32::from(corner.outside) << 2
}

fn ring_bits(ring: &Ring) -> u32 {
    let turns = |share: f32| (share.clamp(0.0, 1.0) * TURN_STEPS).round() as u32;
    ring.thickness.min(0xff) | turns(ring.start) << 8 | turns(ring.sweep) << 20
}

fn line_bounds(line: &Decoration) -> (i32, i32, u32, u32) {
    (line.x, line.y, line.width, line.height)
}

fn push_shape(
    layer: &mut Layer,
    (x, y, width, height): (i32, i32, u32, u32),
    color: Rgba,
    (style, thickness): (u32, u32),
    slot: u32,
) {
    if width == 0 || height == 0 {
        return;
    }
    let [r, g, b, a] = premultiplied(color);
    layer.push(&[
        (x as f32).to_bits(),
        (y as f32).to_bits(),
        (width as f32).to_bits(),
        (height as f32).to_bits(),
        r.to_bits(),
        g.to_bits(),
        b.to_bits(),
        a.to_bits(),
        style,
        thickness,
        slot,
    ]);
}

fn glyph_words(
    glyph: &rappel_ui::Glyph,
    (u, v): (u32, u32),
    [r, g, b, a]: [f32; 4],
    slot: u32,
) -> [u32; INSTANCE_WORDS] {
    [
        (glyph.x as f32).to_bits(),
        (glyph.y as f32).to_bits(),
        (glyph.bitmap.width as f32).to_bits(),
        (glyph.bitmap.height as f32).to_bits(),
        (u as f32).to_bits(),
        (v as f32).to_bits(),
        r.to_bits(),
        g.to_bits(),
        b.to_bits(),
        a.to_bits(),
        slot,
    ]
}

pub(crate) fn uniform_entry(visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(crate) fn tops_entry() -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: 2,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn atlas_texture(device: &wgpu::Device, format: wgpu::TextureFormat, size: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("atlas"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn atlas_bind_group(
    device: &wgpu::Device,
    (layout, globals, tops): Bindings,
    texture: &wgpu::Texture,
) -> wgpu::BindGroup {
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("glyphs"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: tops.as_entire_binding(),
            },
        ],
    })
}

fn shapes_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    tops: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shapes"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: tops.as_entire_binding(),
            },
        ],
    })
}

pub(crate) fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        flags: wgpu::InstanceFlags::empty(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

pub fn has_adapter() -> bool {
    adapter(&instance(), false, None).is_ok()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    pub driver: String,
    pub software: bool,
    pub picked: bool,
}

pub fn adapters() -> Vec<Adapter> {
    let instance = instance();
    let picked = adapter(&instance, false, None)
        .ok()
        .map(|adapter| adapter.get_info());
    block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN))
        .iter()
        .map(wgpu::Adapter::get_info)
        .map(|info| Adapter {
            picked: picked.as_ref() == Some(&info),
            software: info.device_type == wgpu::DeviceType::Cpu,
            driver: format!("{} {}", info.driver, info.driver_info)
                .trim()
                .to_owned(),
            name: info.name,
        })
        .collect()
}

pub(crate) fn adapter(
    instance: &wgpu::Instance,
    software: bool,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, Error> {
    block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::None,
        force_fallback_adapter: software,
        compatible_surface: surface,
        ..Default::default()
    }))
    .map_err(|error| {
        tracing::warn!(%error, "no GPU adapter");
        NO_ADAPTER.into()
    })
}

fn readback_failed(error: impl std::fmt::Display) -> Error {
    tracing::trace!(%error, "reading the frame back failed");
    READBACK_FAILED.into()
}

fn padded_row(width: u32) -> u32 {
    (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT
}

pub(crate) fn floats_to_bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::yield_now();
    }
}

#[cfg(test)]
mod tests {
    use std::{
        path::Path,
        rc::Rc,
        sync::{Mutex, MutexGuard, PoisonError},
    };

    use rappel_text::{Antialias, Face, HintStyle, LcdFilter, RenderOptions};
    use rappel_ui::{Area, Glyph, Row};

    use super::*;
    use crate::atlas::MAX_GLYPHS;

    const ADWAITA_MONO: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../rappel-text/fixtures/fonts/AdwaitaMono-Regular.ttf"
    );

    static GPU: Mutex<()> = Mutex::new(());

    fn lock_gpu() -> MutexGuard<'static, ()> {
        GPU.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // Exercises the check for a GPU adapter that rappel install runs.
    // Simulates the system of the check, whose Vulkan loader and
    // lavapipe give an adapter as a system with a driver does.
    #[test]
    fn finds_an_adapter() {
        let _gpu = lock_gpu();
        assert!(has_adapter());
    }

    // Exercises the list of the GPU adapters that rappel report writes.
    // Simulates the system of the check, which has lavapipe and maybe a GPU.
    #[test]
    fn lists_the_adapters_with_the_one_it_picks() {
        let _gpu = lock_gpu();
        let adapters = adapters();
        // Every adapter has a name, and the one that rappel picks is among
        // them once.
        assert!(adapters.iter().all(|adapter| !adapter.name.is_empty()));
        let picked = adapters.iter().filter(|adapter| adapter.picked).count();
        assert_eq!(picked, 1, "{adapters:?}");
    }

    fn software() -> Renderer {
        Renderer::new(RendererOptions {
            software: true,
            ..Default::default()
        })
        .unwrap()
    }

    fn row(glyphs: &[Glyph]) -> Row<'_> {
        Row {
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
        }
    }

    fn terminal(rows: Vec<Row<'_>>) -> Terminal<'_> {
        Terminal {
            key: 0,
            area: Area {
                x: 0,
                y: 0,
                width: 8,
                height: 8,
            },
            offset: 0,
            rows,
            images: &[],
            cursor: &[],
        }
    }

    fn draw(renderer: &mut Renderer, width: u32) -> Result<Frame, Error> {
        let bitmap = Bitmap {
            format: Format::Gray,
            width,
            height: 1,
            left: 0,
            top: 0,
            data: vec![255; width as usize],
        };
        let glyph = Glyph {
            x: 0,
            y: 0,
            key: None,
            bitmap: Rc::new(bitmap),
            color: Rgba::opaque(255, 255, 255),
        };
        renderer.draw(&Scene {
            width: 8,
            height: 8,
            terminals: vec![terminal(vec![row(&[glyph])])],
            ..Default::default()
        })
    }

    // Exercises the scissor rectangle that a terminal draws in.
    // Simulates a frame 64 by 32 px with a terminal as large as the frame,
    // one inside it, one that starts above and left of the frame, one that
    // crosses its right and bottom edges, one outside it and one without a
    // width.
    #[test]
    fn clips_the_area_to_the_frame() {
        let clipped = |x, y, width, height| {
            let area = Area {
                x,
                y,
                width,
                height,
            };
            clip(
                &Terminal {
                    area,
                    ..terminal(Vec::new())
                },
                (64, 32),
            )
        };
        assert_eq!(clipped(0, 0, 64, 32), [0, 0, 64, 32]);
        assert_eq!(clipped(4, 2, 10, 20), [4, 2, 10, 20]);
        assert_eq!(clipped(-4, -2, 10, 20), [0, 0, 6, 18]);
        assert_eq!(clipped(60, 30, 10, 20), [60, 30, 4, 2]);
        assert_eq!(clipped(70, 40, 10, 20), [64, 32, 0, 0]);
        assert_eq!(clipped(4, 2, 0, 20), [4, 2, 0, 20]);
    }

    // Exercises when an atlas grows.
    // Simulates on lavapipe a glyph wider than the largest atlas, and then
    // one wider than the first atlas.
    #[test]
    fn grows_the_atlas_only_for_a_glyph_that_fits_the_largest() {
        let _gpu = lock_gpu();
        let mut renderer = software();
        // The glyph too wide for any atlas is refused, and the atlas keeps
        // its size.
        let error = draw(&mut renderer, MAX_ATLAS_SIZE + 1).err().unwrap();
        assert_eq!(error.kind(), ATLAS_FULL);
        assert_eq!(renderer.gpu.gray.atlas.size(), FIRST_ATLAS_SIZE);
        // The glyph wider than the first atlas doubles it.
        draw(&mut renderer, FIRST_ATLAS_SIZE + 1).unwrap();
        assert_eq!(renderer.gpu.gray.atlas.size(), 2 * FIRST_ATLAS_SIZE);
    }

    // Exercises what each frame appends to the instance buffers.
    // Simulates two rows of a fill and three keyed glyphs, drawn first in
    // full, then without damage, then with the second row damaged.
    #[test]
    fn appends_only_the_damaged_rows() {
        let _gpu = lock_gpu();
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let options = RenderOptions {
            pixels: 17.0,
            antialias: Antialias::Gray,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
            autohint: false,
            bitmaps: true,
        };
        let bitmap = Rc::new(Bitmap {
            format: Format::Gray,
            width: 2,
            height: 2,
            left: 0,
            top: 0,
            data: vec![255; 4],
        });
        let glyphs: Vec<Glyph> = (0..3)
            .map(|glyph| Glyph {
                x: 3 * glyph as i32,
                y: 0,
                key: Some(GlyphKey::new(&face, glyph, &options, 0)),
                bitmap: bitmap.clone(),
                color: Rgba::opaque(255, 255, 255),
            })
            .collect();
        let fills = [Rect {
            x: 0,
            y: 0,
            width: 8,
            height: 4,
            color: Rgba::opaque(0, 0, 255),
        }];
        let scene = |damaged: [bool; 2]| Scene {
            width: 8,
            height: 8,
            terminals: vec![terminal(
                (0..2)
                    .map(|row| Row {
                        id: row as u64,
                        y: 4 * row as i32,
                        damaged: damaged[row],
                        backgrounds: &fills,
                        corners: &[],
                        rings: &[],
                        glyphs: &glyphs,
                        decorations: &[],
                        graphs: &[],
                        samples: &[],
                    })
                    .collect(),
            )],
            ..Default::default()
        };
        let appended = |renderer: &Renderer| {
            let gpu = &renderer.gpu;
            (gpu.gray.layer.len(), gpu.shapes.under.len())
        };
        let mut renderer = software();
        // The first frame appends both rows.
        renderer.draw(&scene([true, true])).unwrap();
        assert_eq!(appended(&renderer), (6, 2));
        // A frame without damage appends nothing.
        renderer.draw(&scene([false, false])).unwrap();
        assert_eq!(appended(&renderer), (6, 2));
        // A damaged row is appended again.
        renderer.draw(&scene([false, true])).unwrap();
        assert_eq!(appended(&renderer), (9, 3));
    }

    // Exercises the cap on the glyphs of an atlas.
    // Simulates on lavapipe a frame of more distinct one-pixel glyphs than
    // the cap, which a larger atlas would not hold either.
    #[test]
    fn does_not_grow_the_atlas_for_the_cap_on_glyphs() {
        let _gpu = lock_gpu();
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let options = RenderOptions {
            pixels: 17.0,
            antialias: Antialias::Gray,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
            autohint: false,
            bitmaps: true,
        };
        let bitmap = Rc::new(Bitmap {
            format: Format::Gray,
            width: 1,
            height: 1,
            left: 0,
            top: 0,
            data: vec![255],
        });
        let glyphs: Vec<Glyph> = (0..=MAX_GLYPHS as u32)
            .map(|glyph| Glyph {
                x: 0,
                y: 0,
                key: Some(GlyphKey::new(&face, glyph, &options, 0)),
                bitmap: bitmap.clone(),
                color: Rgba::opaque(255, 255, 255),
            })
            .collect();
        let mut renderer = software();
        // The frame is refused, and the atlas keeps its size.
        let scene = Scene {
            width: 8,
            height: 8,
            terminals: vec![terminal(vec![row(&glyphs)])],
            ..Default::default()
        };
        let error = renderer.draw(&scene).err().unwrap();
        assert_eq!(error.kind(), ATLAS_FULL);
        assert_eq!(renderer.gpu.gray.atlas.size(), FIRST_ATLAS_SIZE);
    }
}
