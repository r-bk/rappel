use std::{
    future::Future,
    ops::Range,
    pin::pin,
    sync::mpsc,
    task::{Context, Poll, Waker},
};

use rappel_text::{Bitmap, Format, GlyphKey};
use rappel_ui::{Decoration, LineStyle, Rect, Rgba, Scene};

use crate::{
    Correction, Error,
    atlas::{Atlas, Placement},
    errors::kind::*,
    premultiplied,
};

const FIRST_ATLAS_SIZE: u32 = 1024;
const MAX_ATLAS_SIZE: u32 = 4096;
const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const INSTANCE_FLOATS: usize = 10;
const SHAPE_BYTES: usize = 40;
const FILL: u32 = 0;
const DOUBLE: u32 = 1;
const CURLY: u32 = 2;
const DOTTED: u32 = 3;
const DASHED: u32 = 4;
const GLOBALS_FLOATS: usize = 8;
const GRAY_SHADER: &str = concat!(
    include_str!("shaders/globals.wgsl"),
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/gray.wgsl")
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
    instances: Vec<f32>,
}

struct Shapes {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    instances: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Gray,
    Lcd,
}

type Runs = Vec<(Kind, Range<u32>)>;

pub(crate) struct Draws {
    under: Range<u32>,
    glyphs: Runs,
    over: Range<u32>,
}

pub struct Renderer {
    gpu: Gpu,
}

pub(crate) struct Gpu {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    adapter_name: String,
    software: bool,
    max_size: u32,
    max_buffer: u64,
    max_atlas: u32,
    correction: Correction,
    globals: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    gray: Pass,
    lcd: Option<Pass>,
    shapes: Shapes,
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
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let encoder = self.gpu.encode(draws, &view, scene.background);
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
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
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
            ],
        });
        let shapes = Shapes::new(&device, &globals, target);
        let max_atlas = limits.max_texture_dimension_2d.min(MAX_ATLAS_SIZE);
        let first_atlas = FIRST_ATLAS_SIZE.min(max_atlas);
        let gray = Pass::new(
            &device,
            &layout,
            &globals,
            GRAY_SHADER,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            (wgpu::TextureFormat::R8Unorm, first_atlas),
            target,
        );
        let lcd = dual_source.then(|| {
            Pass::new(
                &device,
                &layout,
                &globals,
                LCD_SHADER,
                LCD_BLEND,
                (wgpu::TextureFormat::Rgba8Unorm, first_atlas),
                target,
            )
        });
        Ok(Gpu {
            device,
            queue,
            adapter_name: info.name,
            software: info.device_type == wgpu::DeviceType::Cpu,
            max_size: limits.max_texture_dimension_2d,
            max_buffer: limits.max_buffer_size,
            max_atlas,
            correction,
            globals,
            layout,
            gray,
            lcd,
            shapes,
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
        let glyphs = loop {
            if let Some(runs) = self.place(scene)? {
                break runs;
            }
        };
        let shapes = &mut self.shapes;
        shapes.instances.clear();
        for row in &scene.rows {
            for rect in row.backgrounds {
                shapes.push_rect(rect, row.y);
            }
        }
        let under = 0..shapes.len();
        for row in &scene.rows {
            for line in row.decorations {
                shapes.push_decoration(line, row.y);
            }
        }
        for rect in scene.cursor {
            shapes.push_rect(rect, 0);
        }
        let over = under.end..shapes.len();
        let ratios = self.correction.ratios();
        let globals: [f32; GLOBALS_FLOATS] = [
            scene.width as f32,
            scene.height as f32,
            self.correction.contrast,
            0.0,
            ratios[0],
            ratios[1],
            ratios[2],
            ratios[3],
        ];
        self.queue
            .write_buffer(&self.globals, 0, &floats_to_bytes(&globals));
        Ok(Draws {
            under,
            glyphs,
            over,
        })
    }

    fn place(&mut self, scene: &Scene) -> Result<Option<Runs>, Error> {
        self.gray.begin_frame();
        if let Some(lcd) = self.lcd.as_mut() {
            lcd.begin_frame();
        }
        let mut runs: Runs = Vec::new();
        for (row, glyph) in scene
            .rows
            .iter()
            .flat_map(|row| row.glyphs.iter().map(move |glyph| (row, glyph)))
        {
            let bitmap = &*glyph.bitmap;
            if bitmap.width == 0 || bitmap.height == 0 {
                continue;
            }
            let (kind, pass) = match bitmap.format {
                Format::Gray => (Kind::Gray, &mut self.gray),
                Format::Lcd => (Kind::Lcd, self.lcd.as_mut().ok_or(NO_DUAL_SOURCE)?),
            };
            let fits = bitmap.width <= self.max_atlas && bitmap.height <= self.max_atlas;
            let at = match pass.place(&self.queue, glyph.key, bitmap) {
                Placement::Kept(at) | Placement::New(at) => at,
                Placement::Full
                    if fits
                        && pass.grow(&self.device, &self.layout, &self.globals, self.max_atlas) =>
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
            let y = glyph.y + row.y;
            let index = pass.push(glyph.x, y, bitmap, at, premultiplied(glyph.color));
            match runs.last_mut() {
                Some((last, range)) if *last == kind && range.end == index => range.end += 1,
                _ => runs.push((kind, index..index + 1)),
            }
        }
        Ok(Some(runs))
    }

    pub(crate) fn encode(
        &self,
        draws: Draws,
        view: &wgpu::TextureView,
        background: Rgba,
    ) -> wgpu::CommandEncoder {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        let background = premultiplied(background);
        let gray_buffer = self.gray.instance_buffer(&self.device, &self.queue);
        let lcd_buffer = self
            .lcd
            .as_ref()
            .and_then(|pass| pass.instance_buffer(&self.device, &self.queue));
        let shape_buffer = self.shapes.instance_buffer(&self.device, &self.queue);
        {
            let mut render = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(background[0]),
                            g: f64::from(background[1]),
                            b: f64::from(background[2]),
                            a: f64::from(background[3]),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.shapes
                .draw(&mut render, shape_buffer.as_ref(), draws.under);
            for (kind, range) in draws.glyphs {
                let (pass, buffer) = match kind {
                    Kind::Gray => (Some(&self.gray), gray_buffer.as_ref()),
                    Kind::Lcd => (self.lcd.as_ref(), lcd_buffer.as_ref()),
                };
                let (Some(pass), Some(buffer)) = (pass, buffer) else {
                    continue;
                };
                render.set_pipeline(&pass.pipeline);
                render.set_bind_group(0, &pass.bind_group, &[]);
                render.set_vertex_buffer(0, buffer.slice(..));
                render.draw(0..4, range);
            }
            self.shapes
                .draw(&mut render, shape_buffer.as_ref(), draws.over);
        }
        encoder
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
                submission_index: Some(submission),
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

impl Pass {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        source: &str,
        blend: wgpu::BlendState,
        (format, size): (wgpu::TextureFormat, u32),
        target: wgpu::TextureFormat,
    ) -> Self {
        let texture = atlas_texture(device, format, size);
        let bind_group = atlas_bind_group(device, layout, globals, &texture);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glyphs"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glyphs"),
            bind_group_layouts: &[Some(layout)],
            ..Default::default()
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x2,
            2 => Float32x4,
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glyphs"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: (INSTANCE_FLOATS * 4) as u64,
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
            instances: Vec::new(),
        }
    }

    fn begin_frame(&mut self) {
        self.atlas.begin_frame();
        self.instances.clear();
    }

    fn place(&mut self, queue: &wgpu::Queue, key: Option<GlyphKey>, bitmap: &Bitmap) -> Placement {
        let placement = self.atlas.place(key, bitmap.width, bitmap.height);
        if let Placement::New(at) = placement {
            self.upload(queue, bitmap, at);
        }
        placement
    }

    fn grow(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        max: u32,
    ) -> bool {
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
        self.bind_group = atlas_bind_group(device, layout, globals, &texture);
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

    fn push(&mut self, x: i32, y: i32, bitmap: &Bitmap, at: (u32, u32), color: [f32; 4]) -> u32 {
        let index = (self.instances.len() / INSTANCE_FLOATS) as u32;
        self.instances.extend_from_slice(&[
            x as f32,
            y as f32,
            bitmap.width as f32,
            bitmap.height as f32,
            at.0 as f32,
            at.1 as f32,
        ]);
        self.instances.extend_from_slice(&color);
        index
    }

    fn instance_buffer(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<wgpu::Buffer> {
        if self.instances.is_empty() {
            return None;
        }
        let bytes = floats_to_bytes(&self.instances);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, &bytes);
        Some(buffer)
    }
}

impl Shapes {
    fn new(device: &wgpu::Device, globals: &wgpu::Buffer, target: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shapes"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shapes"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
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
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shapes"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: SHAPE_BYTES as u64,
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
            bind_group,
            instances: Vec::new(),
        }
    }

    fn len(&self) -> u32 {
        (self.instances.len() / SHAPE_BYTES) as u32
    }

    fn push_rect(&mut self, rect: &Rect, top: i32) {
        let bounds = (rect.x, rect.y + top, rect.width, rect.height);
        self.push(bounds, rect.color, FILL, 0);
    }

    fn push_decoration(&mut self, line: &Decoration, top: i32) {
        let style = match line.style {
            LineStyle::Single => FILL,
            LineStyle::Double => DOUBLE,
            LineStyle::Curly => CURLY,
            LineStyle::Dotted => DOTTED,
            LineStyle::Dashed => DASHED,
        };
        let bounds = (line.x, line.y + top, line.width, line.height);
        self.push(bounds, line.color, style, line.thickness);
    }

    fn push(
        &mut self,
        (x, y, width, height): (i32, i32, u32, u32),
        color: Rgba,
        style: u32,
        thickness: u32,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        let floats = [x as f32, y as f32, width as f32, height as f32];
        let color = premultiplied(color);
        for value in floats.iter().chain(&color) {
            self.instances.extend_from_slice(&value.to_ne_bytes());
        }
        self.instances.extend_from_slice(&style.to_ne_bytes());
        self.instances.extend_from_slice(&thickness.to_ne_bytes());
    }

    fn instance_buffer(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<wgpu::Buffer> {
        if self.instances.is_empty() {
            return None;
        }
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shapes"),
            size: self.instances.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, &self.instances);
        Some(buffer)
    }

    fn draw(
        &self,
        render: &mut wgpu::RenderPass<'_>,
        buffer: Option<&wgpu::Buffer>,
        range: Range<u32>,
    ) {
        let Some(buffer) = buffer.filter(|_| !range.is_empty()) else {
            return;
        };
        render.set_pipeline(&self.pipeline);
        render.set_bind_group(0, &self.bind_group, &[]);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.draw(0..4, range);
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
    })
}

fn atlas_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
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

fn floats_to_bytes(values: &[f32]) -> Vec<u8> {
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
    use std::{path::Path, rc::Rc};

    use rappel_text::{Antialias, Face, HintStyle, LcdFilter, RenderOptions};
    use rappel_ui::{Glyph, Row};

    use super::*;
    use crate::atlas::MAX_GLYPHS;

    const ADWAITA_MONO: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../rappel-text/fixtures/fonts/AdwaitaMono-Regular.ttf"
    );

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
            glyphs,
            decorations: &[],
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
            rows: vec![row(&[glyph])],
            ..Default::default()
        })
    }

    // Exercises when an atlas grows.
    // Simulates on lavapipe a glyph wider than the largest atlas, and then
    // one wider than the first atlas.
    #[test]
    fn grows_the_atlas_only_for_a_glyph_that_fits_the_largest() {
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

    // Exercises the cap on the glyphs of an atlas.
    // Simulates on lavapipe a frame of more distinct one-pixel glyphs than
    // the cap, which a larger atlas would not hold either.
    #[test]
    fn does_not_grow_the_atlas_for_the_cap_on_glyphs() {
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let options = RenderOptions {
            pixels: 17.0,
            antialias: Antialias::Gray,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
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
            rows: vec![row(&glyphs)],
            ..Default::default()
        };
        let error = renderer.draw(&scene).err().unwrap();
        assert_eq!(error.kind(), ATLAS_FULL);
        assert_eq!(renderer.gpu.gray.atlas.size(), FIRST_ATLAS_SIZE);
    }
}
