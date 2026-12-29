//! What pictures of boards and of schematic sheets share on the graphics card.
//!
//! Each layer is first drawn as plain strength into one channel of a mask, where overlaps keep the strongest
//! value. One pass then puts all the layers together in their colours, lowest first.
//!
//! - `prims`: solids as the graphics card takes them
//! - `palette`: which place each layer and colour has
//! - `globals`: the numbers every program reads; `net_colours`: the colours of nets, which they look up
//! - `seen`: the part of a drawing that is in view
//! - `composite`: how layers are put together, and the grid
//! - `masks`: the pictures layers are drawn into first
//! - `marks`: things in progress, over everything else
//! - `dimension`: a gap between two things, drawn beside it
//! - `flags`: places where something is wrong
//! - `pipelines` and `shaders`: the programs themselves

pub(crate) mod composite;
pub(crate) mod dimension;
pub(crate) mod flags;
pub(crate) mod globals;
pub(crate) mod marks;
mod masks;
pub(crate) mod net_colours;
pub(crate) mod palette;
mod pipelines;
pub(crate) mod prims;
pub(crate) mod seen;

use bytemuck::{Pod, Zeroable, bytes_of};

use crate::gpu::{Stream, array_view, picture, uniform};
use composite::Composite;
use globals::Globals;
use masks::Masks;
use net_colours::NetTable;
#[cfg(test)]
pub(crate) use pipelines::SHADER;
pub(crate) use pipelines::Solids;
use pipelines::{Layouts, Pipelines};

/// Enough for every layer there can be, and every copper layer lit as well.
pub(crate) const COMPOSITES: usize = 32;
const STRIDE: u64 = 512;

/// A letter to draw, from the picture of all letters.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Letter {
    /// Pixels from the middle of the picture to the letter's place in the row.
    pub at: [f32; 2],
    /// Which way the text runs, as long as a letter is high.
    pub along: [f32; 2],
    /// Its box in the letter picture.
    pub cell: [u16; 4],
    pub colour: u32,
    /// Pixels of halo. Zero has none.
    pub halo: f32,
}

pub(crate) struct Flat {
    linear: bool,
    pub pipelines: Pipelines,
    pub layouts: Layouts,
    pub sampler: wgpu::Sampler,
    pub globals: wgpu::Buffer,
    /// For what is lit.
    pub lit_globals: wgpu::Buffer,
    composites: wgpu::Buffer,
    blank: wgpu::TextureView,
    /// For copper that no light travels along.
    pub no_field: wgpu::TextureView,
    pub bind: wgpu::BindGroup,
    pub masks: Masks,
    pub net_table: NetTable,
    /// Marks that change with each frame.
    pub moving: Stream,
}

impl Flat {
    /// `format` is that of the textures it will draw into. A plain one gives the same picture as an sRGB one.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let layouts = Layouts::new(device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let globals = uniform(device, size_of::<Globals>() as u64);
        let net_table = NetTable::new(device);
        let composites = uniform(device, COMPOSITES as u64 * STRIDE);
        let texture = picture(device, queue, [1, 1, 1], &[0]);
        let (blank, no_field) = (texture.create_view(&Default::default()), array_view(&texture));
        Self {
            linear: format.remove_srgb_suffix() != format,
            pipelines: Pipelines::new(device, &layouts, format),
            lit_globals: uniform(device, size_of::<Globals>() as u64),
            bind: bind_globals(device, &layouts.globals, &globals, &no_field, &sampler, &net_table.view),
            masks: Masks::new(
                device,
                &layouts.composite,
                &composites,
                &blank,
                [0, 0],
                [vec![], vec![]],
            ),
            moving: Stream::new(device),
            net_table,
            layouts,
            sampler,
            globals,
            composites,
            blank,
            no_field,
        }
    }

    /// Bindings for other globals, with the distances light travels in filled areas.
    pub(crate) fn bind(
        &self,
        device: &wgpu::Device,
        globals: &wgpu::Buffer,
        field: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        bind_globals(
            device,
            &self.layouts.globals,
            globals,
            field,
            &self.sampler,
            &self.net_table.view,
        )
    }

    /// Globals of its own for something drawn elsewhere or in another way, with their bindings.
    pub(crate) fn own_globals(&self, device: &wgpu::Device) -> (wgpu::Buffer, wgpu::BindGroup) {
        let own = uniform(device, size_of::<Globals>() as u64);
        let bind = self.bind(device, &own, &self.no_field);
        (own, bind)
    }

    /// Bindings for a picture of letters.
    pub(crate) fn bind_letters(&self, device: &wgpu::Device, letters: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layouts.letters,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(letters),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    pub(crate) fn write_globals(&self, queue: &wgpu::Queue, to: &wgpu::Buffer, globals: &Globals) {
        let linear = if self.linear { 1.0 } else { 0.0 };
        queue.write_buffer(to, 0, bytes_of(&Globals { linear, ..*globals }));
    }

    /// Sets how the layers are put together in each pass over the target. There is room for [`COMPOSITES`].
    pub(crate) fn write_composites(&self, queue: &wgpu::Queue, all: &[Composite]) {
        let mut out = vec![0u8; all.len().min(COMPOSITES) * STRIDE as usize];
        for (room, one) in out.chunks_mut(STRIDE as usize).zip(all) {
            room[..size_of::<Composite>()].copy_from_slice(bytes_of(one));
        }
        queue.write_buffer(&self.composites, 0, &out);
    }

    /// Puts the masks together over what is there, in the way that was written at place `which`.
    pub(crate) fn lay(&self, pass: &mut wgpu::RenderPass, which: usize) {
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_pipeline(&self.pipelines.composite);
        pass.set_bind_group(1, &self.masks.bind, &[(which as u64 * STRIDE) as u32]);
        pass.draw(0..3, 0..1);
    }

    pub(crate) fn draw_inks(&self, pass: &mut wgpu::RenderPass, inks: &Stream) {
        if inks.len > 0 {
            pass.set_pipeline(&self.pipelines.ink);
            pass.set_vertex_buffer(0, inks.buffer.slice(..));
            pass.draw(0..4, 0..inks.len);
        }
    }
}

fn bind_globals(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    field: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    nets: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(field),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(nets),
            },
        ],
    })
}
