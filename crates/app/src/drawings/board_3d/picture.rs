//! Pictures of the board in 3D: drawing one out of sight, reading it back, and saving the view as one.

use std::time::Duration;

use ecad_canvas::{FORMAT, wgpu};
use ecad_render::three::{GpuScene, Renderer, View};
use gpui::{Context, Window};

use crate::{
    drawings::{board_3d::Board3dDraw, card::Card},
    workspace::Workspace,
};

impl Board3dDraw {
    /// Draws it once more, larger.
    fn picture(&mut self) -> Option<Shot> {
        let mut shared = self.shared.borrow_mut();
        let Some((device, Card::Here(renderer))) = &mut shared.solid else {
            return None;
        };
        let made = self.loaded.here()?;
        let by = (3840. / f64::from(self.eye.size[0].max(1))).clamp(1., 4.);
        let size = self.eye.size.map(|v| (f64::from(v) * by) as u32);
        let mut view = self.view();
        view.camera.scale *= by;
        view.pixel_ratio *= by as f32;
        Some(shoot(device, renderer, &made.solid, &view, size))
    }
}

/// A picture on the graphics card.
pub(crate) struct Shot {
    device: wgpu::Device,
    buffer: wgpu::Buffer,
    /// Bytes in each row of the buffer.
    row: u32,
    size: [u32; 2],
    sent: Option<wgpu::SubmissionIndex>,
}

/// Draws a view out of sight.
pub(super) fn shoot(
    device: &wgpu::Device,
    renderer: &mut Renderer,
    solid: &GpuScene,
    view: &View,
    size: [u32; 2],
) -> Shot {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("picture"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let row = (size[0] * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("picture"),
        size: u64::from(row) * u64::from(size[1]),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let queue = device.queue();
    let mut encoder = device.create_command_encoder(&Default::default());
    let target = texture.create_view(&Default::default());
    renderer.draw(device, &queue, &mut encoder, &target, size, solid, view);
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    let sent = queue.submit([encoder.finish()]);
    let device = device.clone();
    Shot {
        device,
        buffer,
        row,
        size,
        sent,
    }
}

impl Shot {
    /// Reads it back as a PNG. That waits for the graphics card.
    fn png(self) -> Result<Vec<u8>, String> {
        png(self.size, &self.pixels()?)
    }

    /// Reads back its colours, four bytes for each pixel. That waits for the graphics card.
    pub(super) fn pixels(self) -> Result<Vec<u8>, String> {
        self.buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let wait = wgpu::PollType::Wait {
            submission_index: self.sent,
            timeout: Some(Duration::from_secs(20)),
        };
        self.device.poll(wait).map_err(|e| e.to_string())?;
        let data = self.buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        let rows = data.chunks(self.row as usize);
        Ok(rows.flat_map(|r| &r[..self.size[0] as usize * 4]).copied().collect())
    }
}

pub(super) fn png([width, height]: [u32; 2], pixels: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = vec![];
    let mut png = png::Encoder::new(&mut out, width, height);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    let mut to = png.write_header().map_err(|e| e.to_string())?;
    to.write_image_data(pixels).map_err(|e| e.to_string())?;
    to.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

impl Workspace {
    pub(crate) fn save_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let made = self.board_3d.canvas.update(cx, |s, cx| s.change(cx).picture());
        match made {
            Some(shot) => {
                let name = format!("{}-3d.png", self.design.name.replace([' ', '/'], "-"));
                self.save_as(name, move || shot.png(), window, cx);
            }
            None => self.flash("The 3D view isn't ready yet.", cx),
        }
    }
}
