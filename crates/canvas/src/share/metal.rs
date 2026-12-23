//! macOS: wgpu opens the same `MTLDevice` as GPUI, so both can use a texture directly. They have separate queues, so a
//! shared event puts their uses of it in order on the GPU.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use anyhow::{Context as _, Result};
use gpui::ExternalTexture;
use gpui_platform_apple::metal_renderer::SharedTexture;
use objc2::{Message as _, rc::Retained, runtime::ProtocolObject};
use objc2_metal::{
    MTLBlitCommandEncoder, MTLBuffer, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLOrigin,
    MTLResourceOptions, MTLSize, MTLTexture,
};
use wgpu::hal::api::Metal;

use super::Gpu;

pub(crate) type Native = Retained<ProtocolObject<dyn MTLDevice>>;

pub(crate) fn open(native: &Native, lost: &Arc<AtomicBool>) -> Result<(wgpu::Device, wgpu::Queue)> {
    super::open_on(wgpu::Backends::METAL, lost, |adapter| {
        // SAFETY: the adapter is only read.
        unsafe { adapter.as_hal::<Metal>() }
            .is_some_and(|adapter| adapter.raw_device().registryID() == native.registryID())
    })
}

pub(crate) struct Shared {
    pub view: wgpu::TextureView,
    pub external: Arc<ExternalTexture>,
    /// Receives the pixel that [`Shared::fence`] copies.
    pixel: Retained<ProtocolObject<dyn MTLBuffer>>,
}

impl Shared {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Result<Self> {
        let texture = gpu.device.create_texture(&super::target(width, height));
        let raw = {
            // SAFETY: the texture is only used on the GPU, in the order `submit` and GPUI set.
            let raw = unsafe { texture.as_hal::<Metal>() }.context("no Metal texture")?;
            raw.raw_handle().retain()
        };
        let event = gpu.native.newSharedEvent().context("creating a shared event")?;
        let pixel = gpu
            .native
            .newBufferWithLength_options(4, MTLResourceOptions::StorageModePrivate)
            .context("creating a buffer")?;
        let external = ExternalTexture::new(
            super::device_size(width, height),
            SharedTexture {
                texture: raw,
                event,
                value: AtomicU64::new(0),
            },
        );
        Ok(Self {
            view: texture.create_view(&Default::default()),
            external,
            pixel,
        })
    }

    /// Metal runs command buffers that share no resource in any order, even on one queue, so an event alone does not
    /// hold back wgpu's. Copying a pixel of the target next to it does.
    pub fn submit(&self, gpu: &Gpu, encoder: wgpu::CommandEncoder) -> Result<wgpu::SubmissionIndex> {
        let shared = self.external.native::<SharedTexture>().context("no shared texture")?;
        let value = shared.value.load(Ordering::Relaxed);
        let queue = {
            // SAFETY: the queue only receives complete command buffers.
            let queue = unsafe { gpu.queue.as_hal::<Metal>() }.context("no Metal queue")?;
            queue.as_raw().retain()
        };

        let before = queue.commandBuffer().context("creating a command buffer")?;
        before.encodeWaitForEvent_value(shared.event.as_ref(), value);
        self.touch(&before, &shared.texture)?;
        let after = queue.commandBuffer().context("creating a command buffer")?;
        self.touch(&after, &shared.texture)?;
        after.encodeSignalEvent_value(shared.event.as_ref(), value + 1);

        before.commit();
        let submission = gpu.queue.submit([encoder.finish()]);
        after.commit();
        shared.value.store(value + 1, Ordering::Relaxed);
        submission.context("nothing was submitted")
    }

    fn touch(
        &self,
        commands: &ProtocolObject<dyn MTLCommandBuffer>,
        texture: &ProtocolObject<dyn MTLTexture>,
    ) -> Result<()> {
        let blit = commands.blitCommandEncoder().context("creating a blit encoder")?;
        // SAFETY: the texture has at least one pixel, and the buffer holds four bytes.
        unsafe {
            blit.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toBuffer_destinationOffset_destinationBytesPerRow_destinationBytesPerImage(
                texture,
                0,
                0,
                MTLOrigin { x: 0, y: 0, z: 0 },
                MTLSize { width: 1, height: 1, depth: 1 },
                &self.pixel,
                0,
                4,
                4,
            );
        }
        blit.endEncoding();
        Ok(())
    }
}
