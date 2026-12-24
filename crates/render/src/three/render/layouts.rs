//! What is bound for the programs, in groups.

use super::finish::Last;
use crate::{
    gpu::{array_view, bind, globals_binding, picture_binding, sampler_binding},
    three::frame::{Globals, Slot},
};
use wgpu::BindingResource::{Sampler, TextureView};

pub(super) struct Layouts {
    pub globals: wgpu::BindGroupLayout,
    pub slot: wgpu::BindGroupLayout,
    /// The channels, the heights of parts and the rows along the cut.
    pub main: wgpu::BindGroupLayout,
    pub halve: wgpu::BindGroupLayout,
    pub results: wgpu::BindGroupLayout,
    pub last: wgpu::BindGroupLayout,
}

impl Layouts {
    /// Tells the card about all of them.
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries })
        };
        let slot = globals_binding(0, size_of::<Slot>() as u64, true);
        Self {
            globals: layout(&[
                globals_binding(0, size_of::<Globals>() as u64, false),
                sampler_binding(1),
                picture_binding(2, true, true),
            ]),
            slot: layout(&[slot]),
            main: layout(&[
                slot,
                picture_binding(1, true, true),
                picture_binding(2, true, true),
                picture_binding(3, false, false),
            ]),
            halve: layout(&[picture_binding(4, false, true)]),
            results: layout(&[picture_binding(0, true, true)]),
            last: layout(&[
                picture_binding(5, false, true),
                picture_binding(6, false, true),
                globals_binding(7, size_of::<Last>() as u64, false),
            ]),
        }
    }

    /// `field` has the distances light travels in filled areas.
    pub fn bind_globals(
        &self,
        device: &wgpu::Device,
        globals: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
        field: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        let entries = [
            (0, globals.as_entire_binding()),
            (1, Sampler(sampler)),
            (2, TextureView(field)),
        ];
        bind(device, &self.globals, entries)
    }

    /// Binds the settings of single draws.
    pub fn bind_slots(&self, device: &wgpu::Device, slots: wgpu::BindingResource) -> wgpu::BindGroup {
        bind(device, &self.slot, [(0, slots)])
    }

    /// Binds the pictures of the results.
    pub fn bind_results(&self, device: &wgpu::Device, results: &wgpu::Texture) -> wgpu::BindGroup {
        bind(device, &self.results, [(0, TextureView(&array_view(results)))])
    }
}
