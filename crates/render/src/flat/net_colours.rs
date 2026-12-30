//! The colours of nets as the graphics card looks them up, so that another colour needs no new scene.

use std::sync::Arc;

use ecad_model::NetId;

use crate::{
    camera::Camera,
    colour::{Colour, rgb},
};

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
    pub style: NetStyle,
    /// Whether copper keeps that style from afar, where it is too small to make out. Otherwise it turns solid there.
    pub keeps_style: bool,
}

/// How copper is drawn in the colour of its net. What the net's colour leaves has that of the layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetStyle {
    #[default]
    Solid,
    Checks,
    Stripes,
    Outline,
    Centre,
}

/// Interface pixels to the millimetre below which styles turn solid.
const STYLES_READ: f64 = 24.0;

impl NetColours {
    pub(crate) fn get(&self, net: u32) -> Option<Colour> {
        let colour = self.of.get(net as usize).copied().flatten();
        colour.filter(|_| net < SIDE * SIDE).map(rgb)
    }

    /// The style at so many interface pixels to the millimetre.
    pub(crate) fn style_at(&self, close: f64) -> NetStyle {
        if self.keeps_style || close >= STYLES_READ {
            self.style
        } else {
            NetStyle::Solid
        }
    }
}

/// The style as `styles.wgsl` reads it: which, the pixels until its pattern repeats, and how far into that the middle of
/// the picture is.
pub(crate) fn pattern(colours: &NetColours, camera: &Camera, ratio: f32) -> [f32; 4] {
    let close = camera.scale * 1e6 / f64::from(ratio);
    let style = colours.style_at(close);
    let repeats = match style {
        NetStyle::Checks => 2.0 * (0.075 * close).clamp(3.0, 14.0),
        _ => (0.2 * close).clamp(6.0, 26.0),
    } * f64::from(ratio);
    let into = camera.centre.map(|at| (at * camera.scale).rem_euclid(repeats) as f32);
    [style as u32 as f32, repeats as f32, into[0], into[1]]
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

#[cfg(test)]
mod tests {
    use super::*;

    fn at(scale: f64, keeps_style: bool, centre: f64) -> [f32; 4] {
        let colours = NetColours {
            of: Arc::default(),
            on_copper: true,
            style: NetStyle::Checks,
            keeps_style,
        };
        let camera = Camera {
            centre: [centre, 0.0],
            scale: scale * 2.0 / 1e6,
            flipped: false,
        };
        pattern(&colours, &camera, 2.0)
    }

    #[test]
    fn a_style_turns_solid_from_afar_unless_it_is_kept() {
        assert_eq!(at(23.9, false, 0.0)[0], NetStyle::Solid as u32 as f32);
        assert_eq!(at(24.1, false, 0.0)[0], NetStyle::Checks as u32 as f32);
        assert_eq!(at(1.0, true, 0.0)[0], NetStyle::Checks as u32 as f32);
    }

    #[test]
    fn a_pattern_grows_with_the_board_within_limits_and_moves_with_it() {
        assert_eq!(
            [10.0, 100.0, 1000.0].map(|close| at(close, true, 0.0)[1]),
            [12.0, 30.0, 56.0]
        );
        // A tenth of a millimetre is 20 pixels here, of the 30 in which it repeats.
        assert!((at(100.0, true, 0.1e6)[2] - 20.0).abs() < 1e-3);
        assert!((at(100.0, true, 0.2e6)[2] - 10.0).abs() < 1e-3);
    }
}
