//! The colours of nets as the graphics card looks them up, so that another colour needs no new scene.

use std::sync::Arc;

use ecad_model::NetId;

use crate::colour::{Colour, rgb};

/// Nets are listed in a square picture, one pixel each.
const SIDE: u32 = 256;

/// The colours that nets are shown in, by their number. Nets without one are shown as ever.
#[derive(Clone, Debug, PartialEq)]
pub struct NetColours {
    /// As `0xRRGGBB`.
    // shortcut: nets from 65,536 on keep the colour of their layer, as the upper half of a prim's bits is full. Give
    // prims a number of their own once a board has that many.
    pub of: Arc<Vec<Option<u32>>>,
    /// Whether copper takes them, or only the connections still to route.
    pub on_copper: bool,
}

impl NetColours {
    pub(crate) fn get(&self, net: u32) -> Option<Colour> {
        let colour = self.of.get(net as usize).copied().flatten();
        colour.filter(|_| net < SIDE * SIDE).map(rgb)
    }
}

/// A net as the upper half of a prim's bits has it.
pub(crate) fn net_bits(net: NetId) -> u32 {
    u16::try_from(net.0).map_or(0, |net| u32::from(net) << 16)
}

/// The list on the graphics card.
pub(crate) struct NetTable {
    texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    written: Option<Arc<Vec<Option<u32>>>>,
}

impl NetTable {
    pub fn new(device: &wgpu::Device) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("net colours"),
            size: EXTENT,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Colours are mixed as they are written everywhere here, and not as light.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Self {
            view: texture.create_view(&Default::default()),
            texture,
            written: None,
        }
    }

    /// Copies the colours if they are not those it has. A new texture has none.
    pub fn write(&mut self, queue: &wgpu::Queue, colours: Option<&NetColours>) {
        let wanted = colours.map(|colours| &colours.of);
        if self.written.as_ref() == wanted {
            return;
        }
        let mut pixels = vec![0u8; (SIDE * SIDE * 4) as usize];
        for (pixel, colour) in pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(wanted.into_iter().flat_map(|of| of.iter()))
        {
            if let Some(colour) = colour {
                let [_, r, g, b] = colour.to_be_bytes();
                pixel.copy_from_slice(&[r, g, b, 255]);
            }
        }
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(SIDE * 4),
            rows_per_image: None,
        };
        queue.write_texture(self.texture.as_image_copy(), &pixels, layout, EXTENT);
        self.written = wanted.cloned();
    }
}

const EXTENT: wgpu::Extent3d = wgpu::Extent3d {
    width: SIDE,
    height: SIDE,
    depth_or_array_layers: 1,
};
