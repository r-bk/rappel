use std::ops::Range;

use rappel_ui::{Rgba, WindowFrame};

use crate::{gpu::floats_to_bytes, premultiplied};

const PIECE_FLOATS: usize = 20;
const PIECE_BYTES: u64 = (PIECE_FLOATS * 4) as u64;
const FIRST_PIECES: usize = 64;
const CUT: f32 = 0.0;
const SHADOW: f32 = 1.0;
const RING: f32 = 2.0;
const FRAME_SHADER: &str = concat!(
    include_str!("shaders/globals.wgsl"),
    include_str!("shaders/frame.wgsl")
);
const CUT_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
};

pub(crate) struct FramePass {
    cut: wgpu::RenderPipeline,
    paint: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    capacity: usize,
    pieces: Vec<f32>,
    staged: Vec<f32>,
    paints: Vec<f32>,
    cuts: Range<u32>,
    painted: Range<u32>,
    popped: Range<u32>,
}

impl FramePass {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        target: wgpu::TextureFormat,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("frame"),
            source: wgpu::ShaderSource::Wgsl(FRAME_SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("frame"),
            bind_group_layouts: &[Some(layout)],
            ..Default::default()
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32x4,
        ];
        let pipeline = |label, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: PIECE_BYTES,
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
            })
        };
        FramePass {
            cut: pipeline("frame cut", CUT_BLEND),
            paint: pipeline(
                "frame paint",
                wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            ),
            buffer: piece_buffer(device, FIRST_PIECES),
            capacity: FIRST_PIECES,
            pieces: Vec::new(),
            staged: Vec::new(),
            paints: Vec::new(),
            cuts: 0..0,
            painted: 0..0,
            popped: 0..0,
        }
    }

    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: Option<&WindowFrame>,
        popup: Option<&WindowFrame>,
    ) {
        self.staged.clear();
        self.paints.clear();
        if let Some(frame) = frame {
            cut(frame, &mut self.staged);
            paint(frame, &mut self.paints);
        }
        let count = |pieces: &[f32]| (pieces.len() / PIECE_FLOATS) as u32;
        self.cuts = 0..count(&self.staged);
        self.painted = self.cuts.end..self.cuts.end + count(&self.paints);
        self.staged.append(&mut self.paints);
        if let Some(popup) = popup {
            paint(popup, &mut self.paints);
        }
        self.popped = self.painted.end..self.painted.end + count(&self.paints);
        self.staged.append(&mut self.paints);
        if self.staged == self.pieces {
            return;
        }
        let wanted = self.staged.len() / PIECE_FLOATS;
        if wanted > self.capacity {
            self.capacity = wanted.next_power_of_two();
            self.buffer = piece_buffer(device, self.capacity);
        }
        if !self.staged.is_empty() {
            queue.write_buffer(&self.buffer, 0, &floats_to_bytes(&self.staged));
        }
        std::mem::swap(&mut self.pieces, &mut self.staged);
    }

    pub(crate) fn draw(&self, render: &mut wgpu::RenderPass<'_>, bind_group: &wgpu::BindGroup) {
        self.draw_ranges(
            render,
            bind_group,
            [(&self.cut, &self.cuts), (&self.paint, &self.painted)],
        );
    }

    pub(crate) fn draw_popup(
        &self,
        render: &mut wgpu::RenderPass<'_>,
        bind_group: &wgpu::BindGroup,
    ) {
        self.draw_ranges(render, bind_group, [(&self.paint, &self.popped)]);
    }

    fn draw_ranges<const N: usize>(
        &self,
        render: &mut wgpu::RenderPass<'_>,
        bind_group: &wgpu::BindGroup,
        ranges: [(&wgpu::RenderPipeline, &Range<u32>); N],
    ) {
        for (pipeline, range) in ranges {
            if range.is_empty() {
                continue;
            }
            render.set_pipeline(pipeline);
            render.set_bind_group(0, bind_group, &[]);
            render.set_vertex_buffer(0, self.buffer.slice(..));
            render.draw(0..4, range.clone());
        }
    }
}

pub(crate) fn shape(frame: &WindowFrame) -> Option<([f32; 4], f32)> {
    let area = frame.area;
    if area.width == 0 || area.height == 0 {
        return None;
    }
    let radius = frame.radius.min(area.width / 2).min(area.height / 2) as f32;
    let bounds = [
        area.x as f32,
        area.y as f32,
        area.width as f32,
        area.height as f32,
    ];
    Some((bounds, radius))
}

fn cut(frame: &WindowFrame, cuts: &mut Vec<f32>) {
    let Some((bounds, radius)) = shape(frame).filter(|&(_, radius)| radius > 0.0) else {
        return;
    };
    let [x, y, width, height] = bounds;
    for (cx, cy) in [
        (x, y),
        (x + width - radius, y),
        (x, y + height - radius),
        (x + width - radius, y + height - radius),
    ] {
        push(
            cuts,
            [cx, cy, radius, radius],
            (bounds, bounds),
            [radius, 0.0, 0.0, CUT],
            Rgba::default(),
        );
    }
}

fn paint(frame: &WindowFrame, paints: &mut Vec<f32>) {
    let Some((bounds, radius)) = shape(frame) else {
        return;
    };
    for shadow in frame.shadows.iter().rev() {
        if shadow.color.a == 0 {
            continue;
        }
        let sigma = shadow.blur.max(0.0) / 2.0;
        let reach = (3.0 * sigma + shadow.spread.max(0.0)).ceil() + 1.0;
        let [x, y, width, height] = bounds;
        let cast = [x, y + shadow.down, width, height];
        let shape = [radius, shadow.spread, sigma, SHADOW];
        let inside = radius.max(shadow.down.abs());
        for quad in around(cast, reach, inside).into_iter().flatten() {
            push(paints, quad, (cast, bounds), shape, shadow.color);
        }
    }
    if let Some((width, color)) = frame.outline
        && width > 0
        && color.a > 0
    {
        let shape = [radius, width as f32, 0.0, RING];
        for quad in around(bounds, 0.0, radius.max(width as f32))
            .into_iter()
            .flatten()
        {
            push(paints, quad, (bounds, bounds), shape, color);
        }
    }
}

pub(crate) fn around(
    [x, y, width, height]: [f32; 4],
    outside: f32,
    inside: f32,
) -> [Option<[f32; 4]>; 4] {
    let inside = inside.min(width / 2.0).min(height / 2.0);
    let across = width + 2.0 * outside;
    let band = outside + inside;
    let side = height - 2.0 * inside;
    let sides = side > 0.0;
    [
        Some([x - outside, y - outside, across, band]),
        Some([x - outside, y + height - inside, across, band]),
        sides.then_some([x - outside, y + inside, band, side]),
        sides.then_some([x + width - inside, y + inside, band, side]),
    ]
}

fn push(
    pieces: &mut Vec<f32>,
    quad: [f32; 4],
    (bounds, mask): ([f32; 4], [f32; 4]),
    shape: [f32; 4],
    color: Rgba,
) {
    if quad[2] <= 0.0 || quad[3] <= 0.0 {
        return;
    }
    pieces.extend(quad);
    pieces.extend(bounds);
    pieces.extend(mask);
    pieces.extend(shape);
    pieces.extend(premultiplied(color));
}

fn piece_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("frame pieces"),
        size: capacity as u64 * PIECE_BYTES,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
