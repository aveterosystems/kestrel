//! Pictures as large as the canvas, which stay until its size changes.

use wgpu::BindingResource::TextureView;

use super::{
    Renderer,
    pipelines::{COVER, DEPTH, PICKED, PICTURE, SAMPLES},
};
use crate::{
    gpu::{array_view, bind, canvas, layer_view},
    three::frame::Rows,
};

pub(super) struct Room {
    size: [u32; 2],
    /// Pictures with four channels each.
    pub channels: Vec<wgpu::TextureView>,
    pub colour: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    /// The board as it is in the end.
    pub picture: wgpu::TextureView,
    /// What is selected and hovered, once there is something.
    pub picked: Option<wgpu::TextureView>,
    /// What the main pass and the last one read.
    pub main: wgpu::BindGroup,
    pub last: wgpu::BindGroup,
}

impl Room {
    /// How much of the card's memory it takes.
    pub fn bytes(&self) -> u64 {
        let one = self.size[0] as u64 * self.size[1] as u64;
        let picked = if self.picked.is_some() { 2 } else { 0 };
        one * (self.channels.len() as u64 * 4 + 2 * SAMPLES as u64 * 4 + 4 + picked)
    }

    /// The size of the picture when it is drawn `coarse` times coarser.
    pub fn size(&self, coarse: f32) -> [f32; 2] {
        self.size.map(|s| s as f32 / (1.0 + coarse))
    }
}

/// What lies along the cut, a row for each height.
pub(super) struct CutRows {
    along: u32,
    count: u32,
    pub view: wgpu::TextureView,
}

impl CutRows {
    /// How much of the card's memory it takes.
    pub fn bytes(&self) -> u64 {
        self.along as u64 * self.count as u64 * 4
    }
}

impl Renderer {
    /// Makes sure there is room for `count` pictures of channels, and for what is `picked` out.
    pub(super) fn make_room(&mut self, device: &wgpu::Device, size: [u32; 2], count: u32, picked: bool) {
        let fits = |r: &Room| r.size == size && r.channels.len() >= count as usize && (!picked || r.picked.is_some());
        if self.room.as_ref().is_some_and(fits) {
            return;
        }
        // It only ever gets more channels, or turning a net on and off would make new pictures each time.
        let old = self.room.take().filter(|r| r.size == size);
        let count = old.as_ref().map_or(1, |r| r.channels.len() as u32).max(count);
        let picked = picked || old.is_some_and(|r| r.picked.is_some());
        let one = |format| canvas(device, [size[0], size[1], 1], format).create_view(&Default::default());
        let channels = canvas(device, [size[0], size[1], count], COVER);
        let picture = one(PICTURE);
        let picked = picked.then(|| one(PICKED));
        let last = [
            (5, TextureView(&picture)),
            (6, TextureView(picked.as_ref().unwrap_or(&self.blank))),
            (7, self.last.as_entire_binding()),
        ];
        self.room = Some(Room {
            size,
            main: self.bind_main(device, &channels),
            last: bind(device, &self.layouts.last, last),
            channels: (0..count).map(|i| layer_view(&channels, i, 0)).collect(),
            colour: brief(device, size, PICTURE),
            depth: brief(device, size, DEPTH),
            picture,
            picked,
        });
    }

    fn bind_main(&self, device: &wgpu::Device, channels: &wgpu::Texture) -> wgpu::BindGroup {
        let empty = self.heights.is_none().then(|| super::heights::empty(device));
        let heights = self.heights.as_ref().map(|h| &h.view).or(empty.as_ref());
        let rows = self.rows.as_ref().map_or(&self.blank, |r| &r.view);
        let channels = array_view(channels);
        let mut entries = vec![
            (0, self.slots.resource()),
            (1, TextureView(&channels)),
            (3, TextureView(rows)),
        ];
        entries.extend(heights.map(|h| (2, TextureView(h))));
        bind(device, &self.layouts.main, entries)
    }

    /// Makes sure there are rows enough for the cut.
    pub(super) fn make_rows(&mut self, device: &wgpu::Device, rows: &Rows) {
        if self.rows.as_ref().is_some_and(|r| r.count >= rows.count) {
            return;
        }
        let texture = canvas(device, [rows.along, rows.count, 1], COVER);
        self.rows = Some(CutRows {
            along: rows.along,
            count: rows.count,
            view: texture.create_view(&Default::default()),
        });
        self.room = None;
    }
}

/// A picture with soft edges that does not outlive the pass, for which chips that draw in tiles need no memory.
fn brief(device: &wgpu::Device, size: [u32; 2], format: wgpu::TextureFormat) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("3D"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: SAMPLES,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TRANSIENT_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    texture.create_view(&Default::default())
}
