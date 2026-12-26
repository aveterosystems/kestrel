//! Pictures as large as the canvas, where layers are drawn as plain strength before they get their colours.

use std::num::NonZeroU64;

use super::{
    Flat,
    composite::{BATCH, Composite, TINTS},
    pipelines::MASK,
};

pub(crate) struct Masks {
    pub size: [u32; 2],
    pub views: Vec<wgpu::TextureView>,
    /// Pictures of copper in the colours of its nets, one for each layer that has any.
    pub tints: Vec<wgpu::TextureView>,
    /// The masks together with how to put them together.
    pub bind: wgpu::BindGroup,
}

impl Masks {
    /// `blank` stands in for masks that are not there.
    pub(super) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        composites: &wgpu::Buffer,
        blank: &wgpu::TextureView,
        size: [u32; 2],
        [views, tints]: [Vec<wgpu::TextureView>; 2],
    ) -> Self {
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: composites,
                offset: 0,
                size: NonZeroU64::new(size_of::<Composite>() as u64),
            }),
        }];
        let pictures = |all: &[wgpu::TextureView], count| -> Vec<_> {
            (0..count).map(|i| all.get(i).unwrap_or(blank).clone()).collect()
        };
        let pictures = [pictures(&views, BATCH / 4), pictures(&tints, TINTS)].concat();
        entries.extend((1..).zip(&pictures).map(|(binding, view)| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        }));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &entries,
        });
        Self {
            size,
            views,
            tints,
            bind,
        }
    }
}

impl Flat {
    /// Makes sure there are masks enough of the right size, and pictures of coloured copper.
    pub(crate) fn make_room(&mut self, device: &wgpu::Device, size: [u32; 2], counts: [usize; 2]) {
        let masks = &mut self.masks;
        let mut all = [std::mem::take(&mut masks.views), std::mem::take(&mut masks.tints)];
        if masks.size != size {
            all = [vec![], vec![]];
        } else if all.iter().zip(counts).all(|(views, count)| views.len() >= count) {
            [masks.views, masks.tints] = all;
            return;
        }
        for (views, count) in all.iter_mut().zip(counts) {
            let new = views.len()..count.max(views.len());
            views.extend(new.map(|_| picture(device, size)));
        }
        let layout = &self.layouts.composite;
        self.masks = Masks::new(device, layout, &self.composites, &self.blank, size, all);
    }

    /// Bytes of the masks on the graphics card. They grow with the canvas.
    pub(crate) fn bytes(&self) -> u64 {
        let [w, h] = self.masks.size.map(u64::from);
        (self.masks.views.len() + self.masks.tints.len()) as u64 * 4 * w * h
    }
}

fn picture(device: &wgpu::Device, size: [u32; 2]) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("mask"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: MASK,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    texture.create_view(&Default::default())
}
