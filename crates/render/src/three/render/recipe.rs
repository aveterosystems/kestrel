//! What a pipeline is made of, and how the system is asked to make it.

use super::{
    layouts::Layouts,
    pipelines::{DEPTH, PICTURE, SAMPLES},
};
use crate::gpu::{VertexBuffer, together};

/// How a pipeline treats depth. Nearer is larger.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Deep {
    No,
    Write,
    Read,
    /// Only what lies exactly on what was written before.
    Same,
}

pub(super) const OVER: Option<wgpu::BlendState> = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
/// Keeps the larger of each channel.
pub(super) const MOST: Option<wgpu::BlendState> = blend(
    wgpu::BlendFactor::One,
    [wgpu::BlendFactor::One; 2],
    wgpu::BlendOperation::Max,
);
/// Takes away from each channel by itself.
pub(super) const LESS: Option<wgpu::BlendState> = blend(
    wgpu::BlendFactor::Zero,
    [wgpu::BlendFactor::OneMinusSrc, wgpu::BlendFactor::OneMinusSrcAlpha],
    wgpu::BlendOperation::Add,
);

const fn blend(
    src_factor: wgpu::BlendFactor,
    dst: [wgpu::BlendFactor; 2],
    operation: wgpu::BlendOperation,
) -> Option<wgpu::BlendState> {
    let [color, alpha] = dst;
    Some(wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor,
            dst_factor: color,
            operation,
        },
        alpha: wgpu::BlendComponent {
            src_factor,
            dst_factor: alpha,
            operation,
        },
    })
}

/// What one pipeline is made of.
pub(super) struct Recipe<'a> {
    pub vertex: &'a str,
    pub fragment: &'a str,
    pub buffers: &'static [VertexBuffer],
    /// The groups after the first.
    pub groups: &'a [&'a wgpu::BindGroupLayout],
    /// `None` only writes depth.
    pub target: Option<(wgpu::TextureFormat, Option<wgpu::BlendState>)>,
    pub deep: Deep,
    /// Whether some of the board is cut away.
    pub cut: bool,
}

/// What every pipeline is made with.
#[derive(Clone, Copy)]
pub(super) struct Kit<'a> {
    pub device: &'a wgpu::Device,
    pub module: &'a wgpu::ShaderModule,
    pub layouts: &'a Layouts,
}

impl Kit<'_> {
    /// Makes them all at once, on several threads.
    pub fn together<const N: usize>(self, recipes: [Recipe; N]) -> [wgpu::RenderPipeline; N] {
        together(recipes, |recipe| self.make(recipe))
    }

    fn make(self, recipe: Recipe) -> wgpu::RenderPipeline {
        let options = wgpu::PipelineCompilationOptions {
            constants: if recipe.cut { &[("CUT", 1.0)] } else { &[] },
            ..Default::default()
        };
        let (format, blend) = recipe.target.unwrap_or((PICTURE, None));
        let write_mask = if recipe.target.is_some() {
            wgpu::ColorWrites::ALL
        } else {
            wgpu::ColorWrites::empty()
        };
        self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(recipe.fragment),
            layout: Some(&self.layout(recipe.groups)),
            vertex: wgpu::VertexState {
                module: self.module,
                entry_point: Some(recipe.vertex),
                compilation_options: options.clone(),
                buffers: recipe.buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: topology(recipe.vertex),
                ..Default::default()
            },
            depth_stencil: depth_of(recipe.deep),
            multisample: wgpu::MultisampleState {
                count: if recipe.deep == Deep::No { 1 } else { SAMPLES },
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: self.module,
                entry_point: Some(recipe.fragment),
                compilation_options: options,
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    fn layout(self, after: &[&wgpu::BindGroupLayout]) -> wgpu::PipelineLayout {
        let mut groups = vec![Some(&self.layouts.globals)];
        groups.extend(after.iter().copied().map(Some));
        self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &groups,
            immediate_size: 0,
        })
    }
}

/// Those that draw a box of four corners for each instance do it as a strip.
fn topology(vertex: &str) -> wgpu::PrimitiveTopology {
    match vertex {
        "cover_vertex" | "drill_vertex" | "lit_vertex" | "section_vertex" | "tile_vertex" => {
            wgpu::PrimitiveTopology::TriangleStrip
        }
        _ => wgpu::PrimitiveTopology::TriangleList,
    }
}

fn depth_of(deep: Deep) -> Option<wgpu::DepthStencilState> {
    (deep != Deep::No).then(|| wgpu::DepthStencilState {
        format: DEPTH,
        depth_write_enabled: Some(deep == Deep::Write),
        depth_compare: Some(if deep == Deep::Same {
            wgpu::CompareFunction::Equal
        } else {
            wgpu::CompareFunction::GreaterEqual
        }),
        stencil: Default::default(),
        bias: Default::default(),
    })
}
