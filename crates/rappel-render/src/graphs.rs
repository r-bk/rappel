use std::ops::Range;

use rappel_ui::{Clip, Graph, GraphBase, GraphStyle};

use crate::{
    gpu::{tops_entry, uniform_entry},
    premultiplied,
    rows::Layer,
};

const GRAPH_WORDS: usize = 32;
const FLOAT_WORDS: usize = 27;
const FROM_TOP: u32 = 1;
const CELLS: u32 = 2;
const SAMPLE_HEADROOM: usize = 32;
const GRAPHS_SHADER: &str = concat!(
    include_str!("shaders/globals.wgsl"),
    include_str!("shaders/graphs.wgsl")
);

pub(crate) struct Graphs {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    layer: Layer,
    samples: Layer,
    stale: bool,
}

impl Graphs {
    pub(crate) fn new(
        device: &wgpu::Device,
        (globals, tops): (&wgpu::Buffer, &wgpu::Buffer),
        target: wgpu::TextureFormat,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("graphs"),
            entries: &[
                uniform_entry(wgpu::ShaderStages::VERTEX),
                tops_entry(),
                samples_entry(),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("graphs"),
            source: wgpu::ShaderSource::Wgsl(GRAPHS_SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("graphs"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32x4,
            5 => Float32x2,
            6 => Float32x4,
            7 => Float32,
            8 => Uint32x4,
            9 => Uint32,
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("graphs"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: (GRAPH_WORDS * 4) as u64,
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
        let layer = Layer::of(device, "graphs", GRAPH_WORDS, wgpu::BufferUsages::VERTEX);
        let samples = Layer::of(device, "samples", 1, wgpu::BufferUsages::STORAGE)
            .with_headroom(SAMPLE_HEADROOM);
        let bind_group = bind_group(device, &layout, (globals, tops, samples.buffer()));
        Graphs {
            pipeline,
            layout,
            bind_group,
            layer,
            samples,
            stale: false,
        }
    }

    pub(crate) fn bind(
        &mut self,
        device: &wgpu::Device,
        (globals, tops): (&wgpu::Buffer, &wgpu::Buffer),
    ) {
        let buffers = (globals, tops, self.samples.buffer());
        self.bind_group = bind_group(device, &self.layout, buffers);
        self.stale = false;
    }

    pub(crate) fn fits(
        &self,
        (graphs, samples): (usize, usize),
        (buffer, binding): (u64, u64),
    ) -> bool {
        self.layer.bytes_for(graphs) <= buffer
            && self.samples.bytes_for(samples) <= binding.min(buffer)
    }

    pub(crate) fn has_room(&self, (graphs, samples): (usize, usize)) -> bool {
        self.layer.has_room(graphs) && self.samples.has_room(samples)
    }

    pub(crate) fn clear(&mut self, device: &wgpu::Device, (graphs, samples): (usize, usize)) {
        self.layer.clear(device, graphs);
        if self.samples.clear(device, samples) {
            self.stale = true;
        }
    }

    pub(crate) fn begin(&mut self) {
        self.layer.begin();
        self.samples.begin();
    }

    pub(crate) fn len(&self) -> u32 {
        self.layer.len()
    }

    pub(crate) fn push(&mut self, graph: &Graph, samples: &[f32], slot: u32) {
        if graph.width == 0 || graph.height == 0 {
            return;
        }
        let shown = shown(graph, samples);
        let start = self.samples.len();
        for &sample in shown {
            self.samples.push(&[share(sample).to_bits()]);
        }
        let colors = graph.colors.map(premultiplied);
        let style = match graph.style {
            GraphStyle::Area {
                line,
                glow,
                fill_at_line,
                fill_at_base,
                ..
            } => [
                positive(line),
                positive(glow),
                share(fill_at_line),
                share(fill_at_base),
            ],
            GraphStyle::Cells {
                cell_width,
                cell_height,
                gap,
                unlit,
            } => [
                cell_width.max(1) as f32,
                cell_height.max(1) as f32,
                gap as f32,
                share(unlit),
            ],
        };
        let base = match graph.base {
            GraphBase::Bottom => 0,
            GraphBase::Top => FROM_TOP,
        };
        let flags = match graph.style {
            GraphStyle::Area { .. } => base,
            GraphStyle::Cells { .. } => base | CELLS,
        };
        let clip = graph.clip.unwrap_or(Clip {
            x: graph.x,
            y: graph.y,
            width: graph.width,
            height: graph.height,
            radius: 0,
        });
        let clip = [
            clip.x as f32,
            clip.y as f32,
            clip.width as f32,
            clip.height as f32,
            clip.radius as f32,
        ];
        let mut words = [0; GRAPH_WORDS];
        let floats = [
            graph.x as f32,
            graph.y as f32,
            graph.width as f32,
            graph.height as f32,
        ]
        .into_iter()
        .chain(colors.into_iter().flatten())
        .chain(style)
        .chain(graph.levels)
        .chain(clip);
        for (word, value) in words.iter_mut().zip(floats) {
            *word = value.to_bits();
        }
        words[FLOAT_WORDS..].copy_from_slice(&[
            start,
            shown.len() as u32,
            span(graph),
            flags,
            slot,
        ]);
        self.layer.push(&words);
    }

    pub(crate) fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        buffers: (&wgpu::Buffer, &wgpu::Buffer),
    ) {
        if self.stale {
            self.bind(device, buffers);
        }
        self.layer.upload(queue);
        self.samples.upload(queue);
    }

    pub(crate) fn draw(&self, render: &mut wgpu::RenderPass<'_>, ranges: &[Range<u32>]) {
        if ranges.iter().all(Range::is_empty) {
            return;
        }
        render.set_pipeline(&self.pipeline);
        render.set_bind_group(0, &self.bind_group, &[]);
        render.set_vertex_buffer(0, self.layer.buffer().slice(..));
        for range in ranges.iter().filter(|range| !range.is_empty()) {
            render.draw(0..4, range.clone());
        }
    }
}

pub(crate) fn counts(graphs: &[Graph], samples: &[f32]) -> (usize, usize) {
    let shown = graphs.iter().map(|graph| shown(graph, samples).len()).sum();
    (graphs.len(), shown)
}

fn shown<'a>(graph: &Graph, samples: &'a [f32]) -> &'a [f32] {
    let samples = samples.get(graph.samples.clone()).unwrap_or_default();
    &samples[samples.len().saturating_sub(span(graph) as usize)..]
}

fn span(graph: &Graph) -> u32 {
    match graph.style {
        GraphStyle::Area { span, .. } => span.max(2),
        GraphStyle::Cells {
            cell_width, gap, ..
        } => graph.width.saturating_add(gap) / cell_width.max(1).saturating_add(gap),
    }
}

fn share(value: f32) -> f32 {
    if value > 0.0 { value.min(1.0) } else { 0.0 }
}

fn positive(value: f32) -> f32 {
    if value > 0.0 { value } else { 0.0 }
}

fn samples_entry() -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: 3,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    (globals, tops, samples): (&wgpu::Buffer, &wgpu::Buffer, &wgpu::Buffer),
) -> wgpu::BindGroup {
    let entries =
        [(0, globals), (2, tops), (3, samples)].map(|(binding, buffer)| wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("graphs"),
        layout,
        entries: &entries,
    })
}
