//! Pictures as large as the canvas, where layers are drawn as plain strength before they get their colours.

use std::num::NonZeroU64;

use super::{Flat, composite::Composite, pipelines::MASK};

pub(crate) struct Masks {
    pub size: [u32; 2],
    pub views: Vec<wgpu::TextureView>,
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
        views: Vec<wgpu::TextureView>,
    ) -> Self {
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: composites,
                offset: 0,
                size: NonZeroU64::new(size_of::<Composite>() as u64),
            }),
        }];
        entries.extend((0..4).map(|i| wgpu::BindGroupEntry {
            binding: i as u32 + 1,
            resource: wgpu::BindingResource::TextureView(views.get(i).unwrap_or(blank)),
        }));
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &entries,
        });
        Self { size, views, bind }
    }
}

impl Flat {
    /// Makes sure there are masks enough of the right size.
    pub(crate) fn make_room(&mut self, device: &wgpu::Device, size: [u32; 2], count: usize) {
        let mut views = if self.masks.size == size {
            std::mem::take(&mut self.masks.views)
        } else {
            vec![]
        };
        if self.masks.size == size && views.len() >= count {
            self.masks.views = views;
            return;
        }
        while views.len() < count {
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
            views.push(texture.create_view(&Default::default()));
        }
        let layout = &self.layouts.composite;
        self.masks = Masks::new(device, layout, &self.composites, &self.blank, size, views);
    }

    /// Bytes of the masks on the graphics card. They grow with the canvas.
    pub(crate) fn bytes(&self) -> u64 {
        let [w, h] = self.masks.size.map(u64::from);
        self.masks.views.len() as u64 * 4 * w * h
    }
}
