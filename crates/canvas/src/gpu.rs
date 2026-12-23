use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context as _, Result, anyhow};
use gpui::{App, AppContext as _, Global, Window};

#[cfg_attr(target_os = "macos", path = "share/metal.rs")]
#[cfg_attr(target_os = "windows", path = "share/direct3d.rs")]
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), path = "share/same_device.rs")]
mod share;

pub(crate) use share::Shared;

/// The wgpu device that shares pictures with one of GPUI's devices.
pub(crate) struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), expect(dead_code))]
    native: share::Native,
    lost: Arc<AtomicBool>,
}

/// The devices canvases share, by the GPUI device each belongs to. They stay open until the app ends.
#[derive(Default)]
struct Gpus(Vec<(share::Native, State)>);

enum State {
    Opening,
    Open(Rc<Gpu>),
    Failed,
}

impl Global for Gpus {}

impl Gpu {
    /// The device for a window, or `None` until it is open. It is a new one after either GPUI or the canvas lost
    /// theirs. Windows are painted again when it opens.
    pub fn of(window: &Window, cx: &mut App) -> Result<Option<Rc<Self>>> {
        let native = *window
            .gpu_device()
            .and_then(|device| device.downcast::<share::Native>().ok())
            .context("the window has no GPU to share")?;
        let gpus = &mut cx.default_global::<Gpus>().0;
        gpus.retain(|(_, state)| !matches!(state, State::Open(gpu) if gpu.is_lost()));
        if let Some((_, state)) = gpus.iter().find(|(known, _)| *known == native) {
            return Ok(match state {
                State::Open(gpu) => Some(gpu.clone()),
                State::Opening | State::Failed => None,
            });
        }
        gpus.push((native.clone(), State::Opening));

        // Drivers take tens of milliseconds for this, and longer the first time.
        let opening = cx.background_spawn({
            let native = native.clone();
            async move {
                let lost = Arc::new(AtomicBool::new(false));
                share::open(&native, &lost).map(|(device, queue)| (device, queue, lost))
            }
        });
        cx.spawn(async move |cx| {
            let opened = opening.await;
            cx.update(|cx| {
                let state = match opened {
                    Ok((device, queue, lost)) => State::Open(Rc::new(Self {
                        device,
                        queue,
                        native: native.clone(),
                        lost,
                    })),
                    Err(error) => {
                        log::error!("Could not open the GPU for canvases: {error:#}");
                        State::Failed
                    }
                };
                for (known, old) in &mut cx.default_global::<Gpus>().0 {
                    if *known == native {
                        *old = state;
                        break;
                    }
                }
                cx.refresh_windows();
            });
        })
        .detach();
        Ok(None)
    }

    pub fn is_lost(&self) -> bool {
        // wgpu only says so when polled.
        self.device.poll(wgpu::PollType::Poll).ok();
        self.lost.load(Ordering::Relaxed)
    }

    pub fn lose(&self) {
        self.lost.store(true, Ordering::Relaxed);
    }

    /// Runs `work`, and turns a mistake in how it used the GPU into an error.
    pub fn checked<T>(&self, work: impl FnOnce() -> T) -> Result<T> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result = work();
        match gpui::block_on(scope.pop()) {
            Some(error) => Err(anyhow!("{error}")),
            None => Ok(result),
        }
    }
}

/// Opens a device of our own on the adapter `matches` picks.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn open_on(
    backend: wgpu::Backends,
    lost: &Arc<AtomicBool>,
    matches: impl Fn(&wgpu::Adapter) -> bool,
) -> Result<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: backend,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = gpui::block_on(instance.enumerate_adapters(backend))
        .into_iter()
        .find(matches)
        .context("wgpu does not see the GPU that draws the window")?;
    let (device, queue) = gpui::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("canvas"),
        required_limits: adapter.limits(),
        ..Default::default()
    }))?;
    // Without these two, wgpu panics.
    device.on_uncaptured_error(Arc::new(|error| log::error!("GPU error in a canvas: {error}")));
    device.set_device_lost_callback({
        let lost = lost.clone();
        move |reason, message| {
            log::warn!("The canvas's GPU was lost ({reason:?}): {message}");
            lost.store(true, Ordering::Relaxed);
        }
    });
    Ok((device, queue))
}

/// How canvases use their targets.
fn target(width: u32, height: u32) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("canvas"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: crate::FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    }
}

fn device_size(width: u32, height: u32) -> gpui::Size<gpui::DevicePixels> {
    gpui::size(gpui::DevicePixels(width as i32), gpui::DevicePixels(height as i32))
}
