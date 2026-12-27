//! The pictures on a sheet: their copies on the graphics card, and drawing them.

use std::sync::{Arc, Weak};

use ecad_picture::Pixels;

use crate::{
    flat::Flat,
    gpu::{Stream, bind},
    mesh::{Local, local},
    schematic::SheetScene,
};

pub(super) struct Pictures {
    sampler: wgpu::Sampler,
    /// Those that are on the graphics card, for as long as a scene has them.
    known: Vec<(Weak<Pixels>, wgpu::BindGroup)>,
    /// Which of them are drawn, from the bottom up, each where `places` says.
    drawn: Vec<usize>,
    places: Stream,
}

impl Pictures {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            known: vec![],
            drawn: vec![],
            places: Stream::new(device),
        }
    }

    /// Takes in what is on a sheet now.
    pub fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, flat: &Flat, scene: &SheetScene) {
        self.known.retain(|(pixels, _)| pixels.strong_count() > 0);
        self.drawn.clear();
        let mut places: Vec<[Local; 2]> = vec![];
        for (area, pixels) in &scene.pictures {
            let known = self.known.iter().position(|(of, _)| of.as_ptr() == Arc::as_ptr(pixels));
            let place = known.unwrap_or_else(|| {
                let texture = texture(device, queue, pixels);
                let view = wgpu::BindingResource::TextureView(&texture);
                let sampler = wgpu::BindingResource::Sampler(&self.sampler);
                let bound = bind(device, &flat.layouts.letters, [(0, view), (1, sampler)]);
                self.known.push((Arc::downgrade(pixels), bound));
                self.known.len() - 1
            });
            self.drawn.push(place);
            places.push([local(area.min, scene.origin), local(area.max, scene.origin)]);
        }
        self.places.write(device, queue, &places);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass, flat: &Flat) {
        if self.drawn.is_empty() {
            return;
        }
        pass.set_pipeline(&flat.pipelines.picture);
        pass.set_vertex_buffer(0, self.places.buffer.slice(..));
        for (n, &place) in (0..).zip(&self.drawn) {
            pass.set_bind_group(1, &self.known[place].1, &[]);
            pass.draw(0..4, n..n + 1);
        }
    }
}

/// Copies a picture with all its smaller ones, leaving out what is larger than this graphics card allows.
fn texture(device: &wgpu::Device, queue: &wgpu::Queue, pixels: &Pixels) -> wgpu::TextureView {
    let most = device.limits().max_texture_dimension_2d;
    let size = |level: usize| [pixels.width, pixels.height].map(|side| (side >> level).max(1));
    let first = (0..pixels.levels.len()).find(|&n| size(n).iter().all(|&side| side <= most));
    let first = first.unwrap_or(pixels.levels.len() - 1);
    let extent = |[width, height]: [u32; 2]| wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent(size(first)),
        mip_level_count: (pixels.levels.len() - first) as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (n, level) in pixels.levels.iter().enumerate().skip(first) {
        let to = wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: (n - first) as u32,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        };
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * size(n)[0]),
            rows_per_image: None,
        };
        queue.write_texture(to, level, layout, extent(size(n)));
    }
    texture.create_view(&Default::default())
}
