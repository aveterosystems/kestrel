//! Linux: GPUI draws with wgpu too, so canvases use its device and queue. The order of submission is the order on the
//! GPU, and wgpu makes each use of a texture wait for the one before.

use std::sync::{Arc, atomic::AtomicBool};

use anyhow::{Context as _, Result};
use gpui::ExternalTexture;

use super::Gpu;

pub(crate) type Native = (wgpu::Device, wgpu::Queue);

pub(crate) fn open((device, queue): &Native, _lost: &Arc<AtomicBool>) -> Result<Native> {
    Ok((device.clone(), queue.clone()))
}

pub(crate) struct Shared {
    pub view: wgpu::TextureView,
    pub external: Arc<ExternalTexture>,
}

impl Shared {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Result<Self> {
        let view = gpu
            .device
            .create_texture(&super::target(width, height))
            .create_view(&Default::default());
        let external = ExternalTexture::new(super::device_size(width, height), view.clone());
        Ok(Self { view, external })
    }

    pub fn submit(&self, gpu: &Gpu, encoder: wgpu::CommandEncoder) -> Result<wgpu::SubmissionIndex> {
        gpu.queue.submit([encoder.finish()]).context("nothing was submitted")
    }
}
