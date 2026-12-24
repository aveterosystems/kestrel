//! Shows pictures drawn with wgpu inside a GPUI window, without copying them through the CPU.
//!
//! Implement [`Draw`], wrap it in a [`Canvas`] entity and use that like any other view. GPUI paints the picture in the
//! ordinary order, so it can be clipped, rounded and covered like everything else in the window.

mod gpu;

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, ensure};
use gpu::{Gpu, Shared};
use gpui::{
    AppContext as _, Bounds, Context, Corners, IntoElement, ParentElement as _, Pixels, Render, Styled as _, Window,
    canvas, div,
};

pub use wgpu;

/// The format of every target. Write colours sRGB-encoded, with straight alpha.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A canvas that keeps the GPU busy for longer than this shows its last finished picture instead of the newest one, so
/// that the rest of the window does not wait for it.
const SLOW: Duration = Duration::from_millis(8);

/// How long one picture may take before the GPU counts as lost.
const STUCK: Duration = Duration::from_secs(5);

/// Something that draws on a canvas. Both methods run on the interface thread, so they should only record GPU work.
pub trait Draw: 'static {
    /// Builds pipelines and buffers. It is called before the first picture, and again with a new device after the GPU
    /// was lost, when everything made earlier is useless.
    fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue);

    /// Draws over the whole target. Returns whether to draw again at the next display refresh.
    fn draw(&mut self, frame: &mut Frame) -> bool;
}

/// What one picture is drawn with.
pub struct Frame<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// Submitted by the canvas when [`Draw::draw`] returns.
    pub encoder: &'a mut wgpu::CommandEncoder,
    /// Holds nothing useful at the start. Its size is the canvas's in device pixels.
    pub target: &'a wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    /// Device pixels per interface pixel.
    pub scale: f32,
    /// How long the GPU took for the last finished picture, to within a millisecond or so.
    pub took: Duration,
}

/// A GPUI view that fills its parent with what `D` draws. It belongs in one place in one window at a time.
///
/// It draws when it is first shown, when its size or scale changes, after [`Canvas::change`], and at every display
/// refresh while [`Draw::draw`] asks for it. It never draws while it is hidden.
pub struct Canvas<D> {
    drawer: D,
    radius: Pixels,
    changed: bool,
    scale: f32,
    gpu: Option<Rc<Gpu>>,
    /// The picture on show.
    front: Option<Shared>,
    /// A picture still being drawn that will replace the front one when it is finished.
    next: Option<Shared>,
    /// A picture no longer on show, to draw in again.
    spare: Option<Shared>,
    in_flight: usize,
    finished: Option<Instant>,
    gpu_time: Duration,
}

impl<D: Draw> Canvas<D> {
    pub fn new(drawer: D) -> Self {
        Self {
            drawer,
            radius: Pixels::ZERO,
            changed: true,
            scale: 0.,
            gpu: None,
            front: None,
            next: None,
            spare: None,
            in_flight: 0,
            finished: None,
            gpu_time: Duration::ZERO,
        }
    }

    /// Rounds the canvas's corners.
    pub fn rounded(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    /// The same for a canvas that is already in use. It takes effect when the canvas is next painted.
    pub fn set_radius(&mut self, radius: Pixels) {
        self.radius = radius;
    }

    pub fn drawer(&self) -> &D {
        &self.drawer
    }

    /// Gives access to the drawer, and draws again.
    pub fn change(&mut self, cx: &mut Context<Self>) -> &mut D {
        self.changed = true;
        cx.notify();
        &mut self.drawer
    }

    /// How long the GPU took for the last finished picture, to within a millisecond or so.
    pub fn gpu_time(&self) -> Duration {
        self.gpu_time
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let size = window.snap_bounds(bounds).size;
        let (width, height) = (size.width.0 as u32, size.height.0 as u32);
        if width == 0 || height == 0 {
            return;
        }
        if let Err(error) = self.update(width, height, window, cx) {
            log::error!("Could not draw a canvas: {error:#}");
            if self.gpu.as_ref().is_some_and(|gpu| gpu.is_lost()) {
                window.request_animation_frame();
            }
        }
        if let Some(front) = &self.front {
            window.paint_external_texture(bounds, Corners::all(self.radius), &front.external);
        }
    }

    /// Draws a new picture if one is due.
    fn update(&mut self, width: u32, height: u32, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let gpu = Gpu::of(window, cx)?;
        if self.gpu.as_ref().map(Rc::as_ptr) != gpu.as_ref().map(Rc::as_ptr) {
            // Pictures from another device are useless, and showing them is a mistake.
            (self.gpu, self.front, self.next, self.spare) = (None, None, None, None);
        }
        let Some(gpu) = gpu else { return Ok(()) };
        if self.gpu.is_none() {
            self.in_flight = 0;
            self.changed = true;
            gpu.checked(|| self.drawer.prepare(&gpu.device, &gpu.queue))?;
            self.gpu = Some(gpu.clone());
        }

        let fits = |picture: &Shared| {
            let texture = picture.view.texture();
            (texture.width(), texture.height()) == (width, height)
        };
        let scale = window.scale_factor();
        let resized = !self.front.as_ref().is_some_and(fits);
        let slow = self.gpu_time > SLOW;
        let busy = self.in_flight >= if slow { 1 } else { 2 };
        let due = resized || self.scale != scale || (self.changed && !busy);
        if !due {
            return Ok(());
        }
        let largest = gpu.device.limits().max_texture_dimension_2d;
        ensure!(
            width.max(height) <= largest,
            "{width} by {height} pixels is more than the GPU can draw"
        );

        let picture = match self.spare.take().filter(fits) {
            Some(spare) => spare,
            None => gpu.checked(|| Shared::new(&gpu, width, height))??,
        };
        // A drawer that fails is not asked again until something changes.
        self.changed = false;
        self.scale = scale;
        let (again, submission) = gpu.checked(|| {
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            let again = self.drawer.draw(&mut Frame {
                device: &gpu.device,
                queue: &gpu.queue,
                encoder: &mut encoder,
                target: &picture.view,
                width,
                height,
                scale,
                took: self.gpu_time,
            });
            (again, picture.submit(&gpu, encoder))
        })?;
        let submission = submission.context("submitting")?;
        self.changed = again;
        self.in_flight += 1;
        if slow && !resized {
            self.next = Some(picture);
        } else {
            self.next = None;
            self.spare = self.front.replace(picture).filter(fits);
            if again {
                window.request_animation_frame();
            }
        }

        let submitted = Instant::now();
        let device = gpu.device.clone();
        let wait = cx.background_spawn(async move {
            let done = device.poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(STUCK),
            });
            (done, Instant::now())
        });
        cx.spawn(async move |this, cx| {
            let (done, finished) = wait.await;
            if let Err(error) = done {
                log::error!("The GPU stopped responding: {error}");
                gpu.lose();
            }
            // The canvas may be gone by now.
            this.update(cx, |this, cx| this.finish(&gpu, submitted, finished, cx))
                .ok();
        })
        .detach();
        Ok(())
    }

    fn finish(&mut self, gpu: &Rc<Gpu>, submitted: Instant, finished: Instant, cx: &mut Context<Self>) {
        if !self.gpu.as_ref().is_some_and(|current| Rc::ptr_eq(current, gpu)) {
            return;
        }
        self.in_flight -= 1;
        let started = self.finished.map_or(submitted, |previous| previous.max(submitted));
        self.gpu_time = finished.saturating_duration_since(started);
        self.finished = Some(finished);
        let replaced = self.in_flight == 0 && self.next.is_some();
        if replaced {
            self.spare = std::mem::replace(&mut self.front, self.next.take());
        }
        if replaced || self.changed || gpu.is_lost() {
            cx.notify();
        }
    }
}

impl<D: Draw> Render for Canvas<D> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let paint = move |bounds, (), window: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |this, cx| this.paint(bounds, window, cx));
        };
        div().size_full().child(canvas(|_, _, _| (), paint).size_full())
    }
}
