//! A picture whose every pixel is known.

use std::cell::Cell;
use std::rc::Rc;

use ecad_canvas::{Draw, FORMAT, Frame, wgpu};

const SHADER: &str = "
struct Input { seed: u32, work: u32 }
@group(0) @binding(0) var<uniform> input: Input;

@vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment fn fragment(@builtin(position) at: vec4f) -> @location(0) vec4f {
    var waste = at.x;
    for (var i = 0u; i < input.work; i++) { waste = fract(sin(waste) * 43758.5); }
    let colour = vec3u(u32(at.x) % 256u, u32(at.y) % 256u, input.seed);
    return vec4f(vec3f(colour) / 255.0, 1.0 + waste * 1e-9);
}
";

/// The colour of a pixel, counted from the corner of the picture.
pub fn pattern(x: u32, y: u32, seed: u32) -> [u32; 3] {
    [x % 256, y % 256, seed]
}

/// What the canvas has asked for so far.
#[derive(Default)]
pub struct Counts {
    pub prepared: Cell<usize>,
    pub drawn: Cell<usize>,
    /// The last target's size and scale.
    pub target: Cell<(u32, u32, f32)>,
}

/// Draws the pattern, as slowly as `work` makes it.
pub struct Pattern {
    pub seed: u32,
    pub work: u32,
    /// Leaves out a part, which the GPU refuses.
    pub broken: bool,
    pub counts: Rc<Counts>,
    pub gpu: Option<(wgpu::Device, wgpu::RenderPipeline, wgpu::Buffer, wgpu::BindGroup)>,
}

impl Pattern {
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            work: 0,
            broken: false,
            counts: Rc::default(),
            gpu: None,
        }
    }
}

impl Draw for Pattern {
    fn prepare(&mut self, device: &wgpu::Device, _: &wgpu::Queue) {
        self.counts.prepared.update(|n| n + 1);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: None,
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: None,
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let input = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 8,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: input.as_entire_binding(),
            }],
        });
        self.gpu = Some((device.clone(), pipeline, input, group));
    }

    fn draw(&mut self, frame: &mut Frame) -> bool {
        self.counts.drawn.update(|n| n + 1);
        self.counts.target.set((frame.width, frame.height, frame.scale));
        let (_, pipeline, input, group) = self.gpu.as_ref().unwrap();
        let bytes: Vec<u8> = [self.seed, self.work].iter().flat_map(|n| n.to_le_bytes()).collect();
        frame.queue.write_buffer(input, 0, &bytes);
        let mut pass = frame.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: frame.target,
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        if !self.broken {
            pass.set_bind_group(0, group, &[]);
        }
        pass.draw(0..3, 0..1);
        false
    }
}
