use std::collections::HashMap;
use std::future::Future;
use std::ops::Range;
use std::pin::pin;
use std::sync::mpsc;
use std::task::{Context, Poll, Waker};

use rappel_text::{Bitmap, Format};

use crate::atlas::Shelves;
use crate::errors::kind::*;
use crate::{Correction, Error, Rgba, Scene};

const ATLAS_SIZE: u32 = 1024;
const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const INSTANCE_FLOATS: usize = 10;
const GLOBALS_FLOATS: usize = 8;
const GRAY_SHADER: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/gray.wgsl")
);
const LCD_SHADER: &str = concat!(
    "enable dual_source_blending;\n",
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/lcd.wgsl")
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
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    shelves: Shelves,
    instances: Vec<f32>,
}

type Uploads<'a> = HashMap<(Kind, u32, u32, &'a [u8]), (u32, u32)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Gray,
    Lcd,
}

pub(crate) type Runs = Vec<(Kind, Range<u32>)>;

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
    correction: Correction,
    globals: wgpu::Buffer,
    gray: Pass,
    lcd: Option<Pass>,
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
        let runs = self.gpu.prepare(scene)?;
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
        let encoder = self.gpu.encode(runs, &view, scene.background);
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
        let gray = Pass::new(
            &device,
            &layout,
            &globals,
            GRAY_SHADER,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            wgpu::TextureFormat::R8Unorm,
            target,
        );
        let lcd = dual_source.then(|| {
            Pass::new(
                &device,
                &layout,
                &globals,
                LCD_SHADER,
                LCD_BLEND,
                wgpu::TextureFormat::Rgba8Unorm,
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
            correction,
            globals,
            gray,
            lcd,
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

    pub(crate) fn prepare(&mut self, scene: &Scene) -> Result<Runs, Error> {
        self.gray.reset();
        if let Some(lcd) = self.lcd.as_mut() {
            lcd.reset();
        }
        let mut uploaded: Uploads = HashMap::new();
        let mut runs: Runs = Vec::new();
        for glyph in &scene.glyphs {
            let bitmap = glyph.bitmap;
            if bitmap.width == 0 || bitmap.height == 0 {
                continue;
            }
            let (kind, pass) = match bitmap.format {
                Format::Gray => (Kind::Gray, &mut self.gray),
                Format::Lcd => (Kind::Lcd, self.lcd.as_mut().ok_or(NO_DUAL_SOURCE)?),
            };
            let key = (kind, bitmap.width, bitmap.height, bitmap.data.as_slice());
            let at = match uploaded.get(&key) {
                Some(&at) => at,
                None => {
                    let at = pass.upload(&self.queue, bitmap)?;
                    uploaded.insert(key, at);
                    at
                }
            };
            let index = pass.push(glyph.x, glyph.y, bitmap, at, glyph.color.premultiplied());
            match runs.last_mut() {
                Some((last, range)) if *last == kind && range.end == index => range.end += 1,
                _ => runs.push((kind, index..index + 1)),
            }
        }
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
        Ok(runs)
    }

    pub(crate) fn encode(
        &self,
        runs: Runs,
        view: &wgpu::TextureView,
        background: Rgba,
    ) -> wgpu::CommandEncoder {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        let background = background.premultiplied();
        let gray_buffer = self.gray.instance_buffer(&self.device, &self.queue);
        let lcd_buffer = self
            .lcd
            .as_ref()
            .and_then(|pass| pass.instance_buffer(&self.device, &self.queue));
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
            for (kind, range) in runs {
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
        format: wgpu::TextureFormat,
        target: wgpu::TextureFormat,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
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
        });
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
            texture,
            bind_group,
            shelves: Shelves::new(ATLAS_SIZE, ATLAS_SIZE),
            instances: Vec::new(),
        }
    }

    fn reset(&mut self) {
        self.shelves.clear();
        self.instances.clear();
    }

    fn upload(&mut self, queue: &wgpu::Queue, bitmap: &Bitmap) -> Result<(u32, u32), Error> {
        let (u, v) = self
            .shelves
            .allocate(bitmap.width, bitmap.height)
            .ok_or(ATLAS_FULL)?;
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
        Ok((u, v))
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
        power_preference: if software {
            wgpu::PowerPreference::None
        } else {
            wgpu::PowerPreference::HighPerformance
        },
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
