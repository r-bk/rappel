use std::{collections::HashMap, ops::Range};

use rappel_ui::{ImageLayer, Terminal};

use crate::gpu::{floats_to_bytes, shift, uniform_entry};

const IMAGE_FLOATS: usize = 8;
const IMAGES_SHADER: &str = concat!(
    include_str!("shaders/globals.wgsl"),
    include_str!("shaders/images.wgsl")
);

struct Texture {
    bind_group: wgpu::BindGroup,
    frame: u64,
}

pub(crate) struct Images {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    buffer: wgpu::Buffer,
    capacity: usize,
    textures: HashMap<u64, Texture>,
    drawn: Vec<(u64, ImageLayer)>,
    terminals: Vec<Range<u32>>,
    frame: u64,
}

impl Images {
    pub(crate) fn new(device: &wgpu::Device, target: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("images"),
            entries: &[
                uniform_entry(wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("images"),
            source: wgpu::ShaderSource::Wgsl(IMAGES_SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("images"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("images"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: (IMAGE_FLOATS * 4) as u64,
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("images"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Images {
            pipeline,
            layout,
            sampler,
            buffer: instance_buffer(device, 1),
            capacity: 1,
            textures: HashMap::new(),
            drawn: Vec::new(),
            terminals: Vec::new(),
            frame: 0,
        }
    }

    pub(crate) fn prepare(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        globals: &wgpu::Buffer,
        terminals: &[Terminal],
        max_size: u32,
    ) {
        self.frame += 1;
        self.drawn.clear();
        self.terminals.clear();
        let count: usize = terminals.iter().map(|terminal| terminal.images.len()).sum();
        let mut floats = Vec::with_capacity(count * IMAGE_FLOATS);
        for terminal in terminals {
            let start = self.drawn.len() as u32;
            self.place((device, queue), globals, (terminal, max_size), &mut floats);
            self.terminals.push(start..self.drawn.len() as u32);
        }
        let frame = self.frame;
        self.textures.retain(|_, texture| texture.frame == frame);
        if self.drawn.len() > self.capacity {
            self.capacity = self.drawn.len().next_power_of_two();
            self.buffer = instance_buffer(device, self.capacity);
        }
        if !floats.is_empty() {
            queue.write_buffer(&self.buffer, 0, &floats_to_bytes(&floats));
        }
    }

    fn place(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        globals: &wgpu::Buffer,
        (terminal, max_size): (&Terminal, u32),
        floats: &mut Vec<f32>,
    ) {
        let shift = shift(terminal);
        for image in terminal.images {
            let pixels = &*image.pixels;
            let (width, height) = (pixels.width(), pixels.height());
            if width > max_size || height > max_size || image.width == 0 || image.height == 0 {
                continue;
            }
            let bindings = (&self.layout, globals, &self.sampler);
            let texture = self.textures.entry(pixels.id()).or_insert_with(|| Texture {
                bind_group: upload((device, queue), bindings, (width, height), pixels.data()),
                frame: 0,
            });
            texture.frame = self.frame;
            let source = image.source;
            let (width, height) = (width as f32, height as f32);
            floats.extend([
                image.x as f32,
                image.y.saturating_add(shift) as f32,
                image.width as f32,
                image.height as f32,
                source.x / width,
                source.y / height,
                (source.x + source.width) / width,
                (source.y + source.height) / height,
            ]);
            self.drawn.push((pixels.id(), image.layer));
        }
    }

    pub(crate) fn draw(
        &self,
        render: &mut wgpu::RenderPass<'_>,
        (layer, terminal): (ImageLayer, usize),
    ) {
        let Some(range) = self.terminals.get(terminal) else {
            return;
        };
        let mut bound = false;
        let drawn = &self.drawn[range.start as usize..range.end as usize];
        for (at, &(id, drawn)) in (range.start..).zip(drawn) {
            let Some(texture) = self.textures.get(&id).filter(|_| drawn == layer) else {
                continue;
            };
            if !bound {
                render.set_pipeline(&self.pipeline);
                render.set_vertex_buffer(0, self.buffer.slice(..));
                bound = true;
            }
            render.set_bind_group(0, &texture.bind_group, &[]);
            render.draw(0..4, at..at + 1);
        }
    }
}

fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("images"),
        size: (capacity * IMAGE_FLOATS * 4) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn upload(
    (device, queue): (&wgpu::Device, &wgpu::Queue),
    (layout, globals, sampler): (&wgpu::BindGroupLayout, &wgpu::Buffer, &wgpu::Sampler),
    (width, height): (u32, u32),
    data: &[u8],
) -> wgpu::BindGroup {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("image"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("image"),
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
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}
