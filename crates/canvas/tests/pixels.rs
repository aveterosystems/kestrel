//! Draws a picture whose every pixel is known with wgpu, lets GPUI put it in a window, and reads the window back.

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use ecad_canvas::{Canvas, Draw, FORMAT, Frame, wgpu};
use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, HeadlessAppContext, IntoElement, ParentElement as _,
    Pixels, Render, Rgba, Size, Styled as _, Window, div, px, rgb, rgba, size,
};

const SHADER: &str = "
struct Input { seed: u32, work: u32 }
@group(0) @binding(0) var<uniform> input: Input;

@vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment fn fragment(@builtin(position) at: vec4f) -> @location(0) vec4f {
    var waste = at.x;
    for (var i = 0u; i < input.work; i++) { waste = fract(sin(waste) * 43758.5); }
    let colour = vec3u(u32(at.x) % 256u, u32(at.y) % 256u, input.seed);
    return vec4f(vec3f(colour) / 255.0, 1.0 + waste * 1e-9);
}
";

fn pattern(x: u32, y: u32, seed: u32) -> [u32; 3] {
    [x % 256, y % 256, seed]
}

#[derive(Default)]
struct Counts {
    prepared: Cell<usize>,
    drawn: Cell<usize>,
    /// The last target's size and scale.
    target: Cell<(u32, u32, f32)>,
}

struct Pattern {
    seed: u32,
    work: u32,
    broken: bool,
    counts: Rc<Counts>,
    gpu: Option<(wgpu::Device, wgpu::RenderPipeline, wgpu::Buffer, wgpu::BindGroup)>,
}

impl Pattern {
    fn new(seed: u32) -> Self {
        Self {
            seed,
            work: 0,
            broken: false,
            counts: Rc::default(),
            gpu: None,
        }
    }
}

impl Draw for Pattern {
    fn prepare(&mut self, device: &wgpu::Device, _: &wgpu::Queue) {
        self.counts.prepared.update(|n| n + 1);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: None,
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: None,
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let input = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 8,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: input.as_entire_binding(),
            }],
        });
        self.gpu = Some((device.clone(), pipeline, input, group));
    }

    fn draw(&mut self, frame: &mut Frame) -> bool {
        self.counts.drawn.update(|n| n + 1);
        self.counts.target.set((frame.width, frame.height, frame.scale));
        let (_, pipeline, input, group) = self.gpu.as_ref().unwrap();
        let bytes: Vec<u8> = [self.seed, self.work].iter().flat_map(|n| n.to_le_bytes()).collect();
        frame.queue.write_buffer(input, 0, &bytes);
        let mut pass = frame.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: frame.target,
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        if !self.broken {
            pass.set_bind_group(0, group, &[]);
        }
        pass.draw(0..3, 0..1);
        false
    }
}

const BACKGROUND: u32 = 0x204060;

/// Three canvases: one rounded and half under a panel, one clipped by its parent and one see-through.
struct Page {
    covered: Entity<Canvas<Pattern>>,
    clipped: Entity<Canvas<Pattern>>,
    faint: Entity<Canvas<Pattern>>,
    covered_size: Size<Pixels>,
}

impl Page {
    fn new(cx: &mut App) -> Self {
        Self {
            covered: cx.new(|_| Canvas::new(Pattern::new(10)).rounded(px(16.))),
            clipped: cx.new(|_| Canvas::new(Pattern::new(20))),
            faint: cx.new(|_| Canvas::new(Pattern::new(30))),
            covered_size: size(px(120.), px(80.)),
        }
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let at = |x: f32, y: f32| div().absolute().left(px(x)).top(px(y));
        div()
            .relative()
            .size_full()
            .bg(rgb(BACKGROUND))
            .child(
                at(10., 10.)
                    .w(self.covered_size.width)
                    .h(self.covered_size.height)
                    .child(self.covered.clone()),
            )
            .child(at(60., 40.).w(px(100.)).h(px(60.)).bg(rgba(0xffffff80)))
            .child(
                at(170., 10.)
                    .w(px(60.))
                    .h(px(40.))
                    .overflow_hidden()
                    .child(at(0., 0.).w(px(120.)).h(px(80.)).child(self.clipped.clone())),
            )
            .child(
                at(10., 110.)
                    .w(px(80.))
                    .h(px(60.))
                    .opacity(0.5)
                    .child(self.faint.clone()),
            )
    }
}

/// GPUI has headless renderers for macOS and Linux only. On Windows this draws for a window that is never shown.
#[cfg(target_os = "windows")]
struct Hidden(gpui_renderer_d3d11::D3D11Renderer);

#[cfg(target_os = "windows")]
impl Hidden {
    fn new(session: &gpui_renderer_d3d11::D3D11Session) -> anyhow::Result<Self> {
        use windows::{Win32::UI::WindowsAndMessaging::*, core::w};
        let (style, extended) = (WS_POPUP, WINDOW_EX_STYLE::default());
        // SAFETY: a plain call, with a window class every process has.
        let window =
            unsafe { CreateWindowExW(extended, w!("STATIC"), None, style, 0, 0, 1, 1, None, None, None, None) }?;
        let font = gpui_renderer_d3d11::FontRenderingParams {
            gamma_ratios: [0.; 4],
            grayscale_enhanced_contrast: 0.,
            subpixel_enhanced_contrast: 0.,
            is_bgr: false,
        };
        Ok(Self(session.create_renderer(window, font)?))
    }
}

#[cfg(target_os = "windows")]
impl gpui::PlatformHeadlessRenderer for Hidden {
    fn render_scene_to_image(
        &mut self,
        scene: &gpui::Scene,
        size: Size<gpui::DevicePixels>,
    ) -> anyhow::Result<image::RgbaImage> {
        self.0.resize(size);
        self.0.render_to_image(scene, gpui::WindowBackgroundAppearance::Opaque)
    }

    fn render_scene(&mut self, scene: &gpui::Scene, size: Size<gpui::DevicePixels>) -> anyhow::Result<()> {
        self.0.resize(size);
        self.0.draw(scene, gpui::WindowBackgroundAppearance::Opaque)
    }

    fn sprite_atlas(&self) -> Arc<dyn gpui::PlatformAtlas> {
        self.0.sprite_atlas()
    }
}

fn context() -> HeadlessAppContext {
    #[cfg(target_os = "windows")]
    let renderer = {
        let session = gpui_renderer_d3d11::D3D11Session::new(true).unwrap();
        move || {
            Ok(Some(
                Box::new(Hidden::new(&session)?) as Box<dyn gpui::PlatformHeadlessRenderer>
            ))
        }
    };
    #[cfg(not(target_os = "windows"))]
    let renderer = gpui_platform::current_headless_renderer;
    HeadlessAppContext::with_platform(Arc::new(gpui::NoopTextSystem::new()), Arc::new(()), renderer)
}

fn open(cx: &mut HeadlessAppContext) -> (AnyWindowHandle, Entity<Page>) {
    let window = cx
        .open_window(size(px(300.), px(200.)), |_, cx| cx.new(|cx| Page::new(cx)))
        .unwrap();
    let page = cx.update(|cx| window.entity(cx)).unwrap();
    cx.run_until_parked();
    (window.into(), page)
}

struct Shot {
    image: image::RgbaImage,
    scale: f32,
}

fn shoot(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> Shot {
    let image = cx.capture_screenshot(window).unwrap();
    let scale = cx.update_window(window, |_, window, _| window.scale_factor()).unwrap();
    Shot { image, scale }
}

impl Shot {
    /// Compares the pixels of a rectangle, given in interface pixels, with what `expected` says about each device
    /// pixel counted from the rectangle's corner.
    #[track_caller]
    fn check(&self, what: &str, [x, y, w, h]: [f32; 4], tolerance: u32, expected: impl Fn(u32, u32) -> [u32; 3]) {
        let device = |n: f32| (n * self.scale).round() as u32;
        let (left, top) = (device(x), device(y));
        for (dx, dy) in (0..device(y + h) - top).flat_map(|dy| (0..device(x + w) - left).map(move |dx| (dx, dy))) {
            let found = self.image.get_pixel(left + dx, top + dy).0;
            let expected = expected(dx, dy);
            let close = (0..3).all(|i| u32::from(found[i]).abs_diff(expected[i]) <= tolerance);
            assert!(
                close,
                "{what}: pixel {dx}, {dy} is {found:?}, not {expected:?}, at scale {}",
                self.scale
            );
        }
    }

    #[track_caller]
    fn check_covered(&self, seed: u32, size: Size<Pixels>) {
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        let offset = |n: f32| (n * self.scale).round() as u32 - (10. * self.scale).round() as u32;
        // Between the round corners, and left of the panel.
        let inner = offset(26.);
        self.check("covered canvas", [26., 10., 34., h], 0, |x, y| {
            pattern(x + inner, y, seed)
        });
        self.check("covered canvas's edge", [10., 26., 50., h - 32.], 0, |x, y| {
            pattern(x, y + offset(26.), seed)
        });
        self.check("canvas under the panel", [60., 40., w - 50., h - 46.], 1, |x, y| {
            mix(pattern(x + offset(60.), y + offset(40.), seed), [255; 3], 128. / 255.)
        });
        for corner in [[10., 10.], [6. + w, 10.], [10., 6. + h]] {
            self.check("round corner", [corner[0], corner[1], 4., 4.], 0, |_, _| background());
        }
        self.check("right of the canvas", [10. + w, 10., 150. - w, 29.], 0, |_, _| {
            background()
        });
        self.check("below the canvas", [10., 10. + h, 49., 90. - h], 0, |_, _| background());
    }

    #[track_caller]
    fn check_others(&self) {
        self.check("clipped canvas", [170., 10., 60., 40.], 0, |x, y| pattern(x, y, 20));
        self.check("right of the clip", [230., 10., 60., 80.], 0, |_, _| background());
        self.check("below the clip", [170., 50., 60., 40.], 0, |_, _| background());
        self.check("see-through canvas", [10., 110., 80., 60.], 1, |x, y| {
            mix(background(), pattern(x, y, 30), 0.5)
        });
    }
}

fn mix(below: [u32; 3], above: [u32; 3], alpha: f32) -> [u32; 3] {
    std::array::from_fn(|i| (below[i] as f32 * (1. - alpha) + above[i] as f32 * alpha).round() as u32)
}

fn background() -> [u32; 3] {
    let colour: Rgba = rgb(BACKGROUND);
    [colour.r, colour.g, colour.b].map(|c| (c * 255.).round() as u32)
}

/// Prints what the canvas and GPUI have to say, which the test runner shows when the test fails.
struct Log;

impl log::Log for Log {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        eprintln!("{} {}: {}", record.level(), record.target(), record.args());
    }

    fn flush(&self) {}
}

#[test]
fn canvases_land_in_the_window() {
    log::set_logger(&Log).unwrap();
    log::set_max_level(log::LevelFilter::Info);
    let mut cx = context();
    let cx = &mut cx;
    let (window, page) = open(cx);
    let covered = cx.update(|cx| page.read(cx).covered.clone());
    let counts = cx.update(|cx| covered.read(cx).drawer().counts.clone());
    let normal = size(px(120.), px(80.));

    let shot = shoot(cx, window);
    shot.check_covered(10, normal);
    shot.check_others();

    // Nothing changed, so nothing is drawn, even when the window paints itself again.
    let drawn = counts.drawn.get();
    cx.update_window(window, |_, window, _| window.refresh()).unwrap();
    cx.run_until_parked();
    shoot(cx, window).check_covered(10, normal);
    assert_eq!(counts.drawn.get(), drawn, "an idle canvas was drawn");

    // Every change is drawn once, and shown at once unless the GPU was slow just before.
    for seed in 11..40 {
        let quick = cx.update(|cx| covered.read(cx).gpu_time()) < Duration::from_millis(8);
        cx.update(|cx| covered.update(cx, |canvas, cx| canvas.change(cx).seed = seed));
        if quick {
            shoot(cx, window).check_covered(seed, normal);
        }
        cx.run_until_parked();
        shoot(cx, window).check_covered(seed, normal);
    }
    assert_eq!(counts.drawn.get(), drawn + 29);

    // New sizes, some between pixels, are never stretched or late.
    for step in 0..20 {
        let size = size(px(120. - step as f32 * 1.3), px(80. + step as f32 * 0.45));
        cx.update(|cx| {
            page.update(cx, |page, cx| {
                page.covered_size = size;
                cx.notify();
            })
        });
        let shot = shoot(cx, window);
        // GPUI's layout decides which way a pixel that is only half covered goes.
        let (width, height, scale) = counts.target.get();
        let drawn = gpui::size(px(width as f32 / scale), px(height as f32 / scale));
        let off = (drawn.width - size.width).abs().max((drawn.height - size.height).abs());
        assert!(off <= px(1. / scale), "asked for {size:?}, drew {drawn:?}");
        shot.check_covered(39, drawn);
    }
    cx.run_until_parked();

    // A pane without a size draws nothing, and comes back.
    let drawn = counts.drawn.get();
    for (width, draws) in [(0., 0), (120., 1)] {
        cx.update(|cx| {
            page.update(cx, |page, cx| {
                page.covered_size = size(px(width), px(80.));
                cx.notify();
            })
        });
        cx.run_until_parked();
        assert_eq!(counts.drawn.get(), drawn + draws);
    }
    shoot(cx, window).check_covered(39, normal);

    for scale in [1., 1.5, 3., 2.] {
        cx.simulate_window_scale_factor_change(window, scale);
        cx.run_until_parked();
        let shot = shoot(cx, window);
        assert_eq!(shot.scale, scale);
        shot.check_covered(39, normal);
        shot.check_others();
    }

    // A second window shares the GPU.
    let (second, _) = open(cx);
    for _ in 0..3 {
        shoot(cx, second).check_covered(10, normal);
        shoot(cx, window).check_covered(39, normal);
    }

    // A mistake in a drawer keeps the last picture.
    cx.update(|cx| {
        covered.update(cx, |canvas, cx| {
            let drawer = canvas.change(cx);
            (drawer.broken, drawer.seed) = (true, 40);
        })
    });
    cx.run_until_parked();
    shoot(cx, window).check_covered(39, normal);
    cx.update(|cx| covered.update(cx, |canvas, cx| canvas.change(cx).broken = false));
    cx.run_until_parked();
    shoot(cx, window).check_covered(40, normal);

    // A slow canvas shows its last finished picture until the next one is ready.
    let mut work = 1000;
    while cx.update(|cx| covered.read(cx).gpu_time()) < Duration::from_millis(20) {
        work *= 2;
        assert!(work < 1 << 28, "no work is slow enough");
        cx.update(|cx| covered.update(cx, |canvas, cx| canvas.change(cx).work = work));
        cx.run_until_parked();
    }
    cx.update(|cx| covered.update(cx, |canvas, cx| canvas.change(cx).seed = 41));
    shoot(cx, window).check_covered(40, normal);
    cx.run_until_parked();
    shoot(cx, window).check_covered(41, normal);

    // A slow canvas with a new size has no finished picture that fits, so the window waits for it on the GPU.
    for width in [100., 120.] {
        let size = size(px(width), px(80.));
        cx.update(|cx| {
            page.update(cx, |page, cx| {
                page.covered_size = size;
                cx.notify();
            })
        });
        shoot(cx, window).check_covered(41, size);
        cx.run_until_parked();
    }
    cx.update(|cx| covered.update(cx, |canvas, cx| canvas.change(cx).work = 0));
    cx.run_until_parked();

    // On Linux the device is GPUI's own, and GPUI looks after it.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let prepared = counts.prepared.get();
        cx.update(|cx| covered.read(cx).drawer().gpu.as_ref().unwrap().0.destroy());
        cx.update(|cx| covered.update(cx, |canvas, cx| canvas.change(cx).seed = 42));
        cx.run_until_parked();
        let shot = shoot(cx, window);
        assert_eq!(counts.prepared.get(), prepared + 1);
        shot.check_covered(42, normal);
        cx.update_window(window, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
        shoot(cx, window).check_others();
    }
}
