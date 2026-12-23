//! Windows: GPUI draws with Direct3D 11, and wgpu with Direct3D 12 on the same adapter. Both open the same texture, and
//! a shared fence puts their uses of it in order on the GPU.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use anyhow::{Context as _, Result};
use gpui::ExternalTexture;
use gpui_renderer_d3d11::SharedTexture;
use wgpu::hal::api::Dx12;
use windows::{
    Win32::{
        Foundation::{GENERIC_ALL, HANDLE},
        Graphics::{
            Direct3D11::{ID3D11Device, ID3D11Device1, ID3D11Device5, ID3D11Fence, ID3D11Texture2D},
            Direct3D12::{
                D3D12_FENCE_FLAG_SHARED, D3D12_HEAP_FLAG_SHARED, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS, D3D12_RESOURCE_STATE_COMMON, ID3D12Device,
                ID3D12DeviceChild, ID3D12Fence, ID3D12Resource,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGIDevice,
            },
        },
    },
    core::{Interface as _, Owned, PCWSTR},
};

use super::Gpu;

pub(crate) type Native = ID3D11Device;

/// Fences whose picture is gone, kept until the GPU has signalled them for the last time.
static RETIRED: Mutex<Vec<(ID3D12Fence, u64)>> = Mutex::new(Vec::new());

pub(crate) fn open(native: &Native, lost: &Arc<AtomicBool>) -> Result<(wgpu::Device, wgpu::Queue)> {
    // SAFETY: plain queries on a live device.
    let adapter = unsafe { native.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()? }.AdapterLuid;
    super::open_on(wgpu::Backends::DX12, lost, |candidate| {
        // SAFETY: the adapter is only read.
        unsafe { candidate.as_hal::<Dx12>() }
            // SAFETY: a plain query on a live adapter.
            .and_then(|candidate| unsafe { candidate.as_raw().GetDesc() }.ok())
            .is_some_and(|candidate| candidate.AdapterLuid == adapter)
    })
}

pub(crate) struct Shared {
    pub view: wgpu::TextureView,
    pub external: Arc<ExternalTexture>,
    fence: ID3D12Fence,
}

impl Shared {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Result<Self> {
        let device = {
            // SAFETY: the device is only used to create resources.
            let device = unsafe { gpu.device.as_hal::<Dx12>() }.context("no Direct3D 12 device")?;
            device.raw_device().clone()
        };
        let resource = create_texture(&device, width, height).context("creating a shared texture")?;
        // SAFETY: a plain call on a live device.
        let fence: ID3D12Fence =
            unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_SHARED) }.context("creating a shared fence")?;

        let handle = share(&device, &resource)?;
        // SAFETY: the handle is a texture's.
        let texture: ID3D11Texture2D = unsafe { gpu.native.cast::<ID3D11Device1>()?.OpenSharedResource1(*handle) }
            .context("opening the shared texture")?;
        let mut view = None;
        // SAFETY: the texture belongs to this device, and `view` outlives the call.
        unsafe { gpu.native.CreateShaderResourceView(&texture, None, Some(&mut view)) }?;
        let handle = share(&device, &fence)?;
        let mut opened: Option<ID3D11Fence> = None;
        // SAFETY: the handle is a fence's, and `opened` outlives the call.
        unsafe {
            gpu.native
                .cast::<ID3D11Device5>()?
                .OpenSharedFence(*handle, &mut opened)
        }
        .context("opening the shared fence")?;
        let external = ExternalTexture::new(
            super::device_size(width, height),
            SharedTexture {
                view: view.context("no view of the shared texture")?,
                fence: opened.context("no shared fence")?,
                value: AtomicU64::new(0),
            },
        );

        let descriptor = super::target(width, height);
        // SAFETY: the resource was made on this device with the same size and format.
        let texture = unsafe {
            let texture = wgpu::hal::dx12::Device::texture_from_raw(
                resource,
                descriptor.format,
                descriptor.dimension,
                descriptor.size,
                1,
                1,
                None,
            );
            // The common state is the one Direct3D 11 needs, and the one `submit` leaves.
            gpu.device
                .create_texture_from_hal::<Dx12>(texture, &descriptor, wgpu::wgt::TextureUses::PRESENT, false)
        };
        Ok(Self {
            view: texture.create_view(&Default::default()),
            external,
            fence,
        })
    }

    pub fn submit(&self, gpu: &Gpu, mut encoder: wgpu::CommandEncoder) -> Result<wgpu::SubmissionIndex> {
        let shared = self.external.native::<SharedTexture>().context("no shared texture")?;
        let value = shared.value.load(Ordering::Relaxed);
        encoder.transition_resources(
            std::iter::empty(),
            std::iter::once(wgpu::wgt::TextureTransition {
                texture: self.view.texture(),
                selector: None,
                state: wgpu::wgt::TextureUses::PRESENT,
            }),
        );
        let queue = {
            // SAFETY: the queue only receives waits and signals on this picture's fence.
            let queue = unsafe { gpu.queue.as_hal::<Dx12>() }.context("no Direct3D 12 queue")?;
            queue.as_raw().clone()
        };
        // SAFETY: the fence lives until the GPU has passed it, see `RETIRED`.
        unsafe { queue.Wait(&self.fence, value) }?;
        let submission = gpu.queue.submit([encoder.finish()]);
        // SAFETY: as above.
        unsafe { queue.Signal(&self.fence, value + 1) }?;
        shared.value.store(value + 1, Ordering::Relaxed);
        submission.context("nothing was submitted")
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let value = self
            .external
            .native::<SharedTexture>()
            .map_or(0, |shared| shared.value.load(Ordering::Relaxed));
        let mut retired = RETIRED.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: a plain query on a live fence. A lost device reports the highest value.
        retired.retain(|(fence, value)| unsafe { fence.GetCompletedValue() } < *value);
        retired.push((self.fence.clone(), value));
    }
}

fn create_texture(device: &ID3D12Device, width: u32, height: u32) -> Result<ID3D12Resource> {
    let mut resource = None;
    // SAFETY: the descriptions and `resource` outlive the call.
    unsafe {
        device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            },
            D3D12_HEAP_FLAG_SHARED,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: width.into(),
                Height: height,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS,
                ..Default::default()
            },
            D3D12_RESOURCE_STATE_COMMON,
            None,
            &mut resource,
        )
    }?;
    resource.context("no texture")
}

fn share(device: &ID3D12Device, object: &impl windows::core::Interface) -> Result<Owned<HANDLE>> {
    // SAFETY: the object belongs to this device, and the new handle is owned here.
    unsafe {
        let handle = device.CreateSharedHandle(
            &object.cast::<ID3D12DeviceChild>()?,
            None,
            GENERIC_ALL.0,
            PCWSTR::null(),
        )?;
        Ok(Owned::new(handle))
    }
}
