//! Two canvases under a see-through GPUI panel. Move the pointer over them, and resize the window.
//!
//! `cargo run --release -p ecad-canvas --example two_canvases -- bench` runs through a few loads instead, for four
//! seconds or the number given after `bench`, prints how long frames took, and closes.

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use ecad_canvas::{Canvas, Draw, FORMAT, Frame, wgpu};
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement, MouseMoveEvent,
    ParentElement as _, PlatformInput, Render, Styled as _, Window, WindowBounds, WindowOptions, div,
    prelude::FluentBuilder as _, px, rgb, rgba, size,
};

const SHADER: &str = "
struct Input { size: vec2f, pointer: vec2f, time: f32, scale: f32, work: u32, tint: f32 }
@group(0) @binding(0) var<uniform> input: Input;

@vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// How much of a pixel a line of this width covers, at a distance from its middle.
fn line(distance: f32, width: f32) -> f32 { return clamp(width / 2.0 + 0.5 - abs(distance), 0.0, 1.0); }

@fragment fn fragment(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let offset = at.xy - input.size / 2.0;
    let turn = mat2x2f(cos(input.time), sin(input.time), -sin(input.time), cos(input.time));
    let pitch = 24.0 * input.scale;
    let cell = (fract(turn * offset / pitch) - 0.5) * pitch;
    let grid = max(line(cell.x, input.scale), line(cell.y, input.scale));
    let ring = line(abs(length(cell)) - pitch * 0.3, 2.0 * input.scale);
    let cross = max(line(at.x - input.pointer.x, 1.0), line(at.y - input.pointer.y, 1.0));
    var waste = at.x;
    for (var i = 0u; i < input.work; i++) { waste = fract(sin(waste) * 43758.5); }
    var colour = vec3f(0.07, 0.08, 0.1) + waste * 1e-9;
    colour = mix(colour, vec3f(0.25, 0.28, 0.33), grid);
    colour = mix(colour, vec3f(input.tint, 0.65, 1.0 - input.tint), ring);
    return vec4f(mix(colour, vec3f(1.0), cross), 1.0);
}
";

struct Pattern {
    tint: f32,
    moving: bool,
    work: u32,
    pointer: (f32, f32),
    /// When the pointer moved, until that is drawn.
    moved: Option<Instant>,
    /// How long pointer moves waited until their picture was submitted.
    waits: Vec<Duration>,
    drawn: Vec<Instant>,
    started: Instant,
    gpu: Option<(wgpu::RenderPipeline, wgpu::Buffer, wgpu::BindGroup)>,
}

impl Pattern {
    fn new(tint: f32) -> Self {
        Self {
            tint,
            moving: true,
            work: 0,
            pointer: (-10., -10.),
            moved: None,
            waits: Vec::new(),
            drawn: Vec::new(),
            started: Instant::now(),
            gpu: None,
        }
    }
}

impl Draw for Pattern {
    fn prepare(&mut self, device: &wgpu::Device, _: &wgpu::Queue) {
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
            size: 32,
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
        self.gpu = Some((pipeline, input, group));
    }

    fn draw(&mut self, frame: &mut Frame) -> bool {
        let Some((pipeline, input, group)) = &self.gpu else {
            return false;
        };
        self.drawn.push(Instant::now());
        self.waits.extend(self.moved.take().map(|moved| moved.elapsed()));
        let (x, y) = self.pointer;
        let numbers = [
            (frame.width as f32).to_le_bytes(),
            (frame.height as f32).to_le_bytes(),
            (x * frame.scale).to_le_bytes(),
            (y * frame.scale).to_le_bytes(),
            (self.started.elapsed().as_secs_f32() * 0.2).to_le_bytes(),
            frame.scale.to_le_bytes(),
            self.work.to_le_bytes(),
            self.tint.to_le_bytes(),
        ];
        frame.queue.write_buffer(input, 0, numbers.as_flattened());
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
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
        self.moving
    }
}

struct Page {
    canvases: [Entity<Canvas<Pattern>>; 2],
    /// Where the canvases are, to tell them where the pointer is.
    places: [Rc<RefCell<Bounds<gpui::Pixels>>>; 2],
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pane = |index: usize| {
            let (canvas, place) = (self.canvases[index].clone(), self.places[index].clone());
            div()
                .relative()
                .flex_1()
                .h_full()
                .on_mouse_move({
                    let place = place.clone();
                    move |event: &MouseMoveEvent, _, cx| {
                        let at = event.position - place.borrow().origin;
                        canvas.update(cx, |canvas, cx| {
                            let pattern = canvas.change(cx);
                            pattern.pointer = (at.x.into(), at.y.into());
                            pattern.moved.get_or_insert_with(Instant::now);
                        });
                    }
                })
                .child(self.canvases[index].clone())
                .child(
                    gpui::canvas(move |bounds, _, _| *place.borrow_mut() = bounds, |_, _, _, _| ())
                        .absolute()
                        .size_full(),
                )
        };
        let times = self.canvases.each_ref().map(|canvas| canvas.read(cx).gpu_time());
        div()
            .size_full()
            .flex()
            .gap_2()
            .p_2()
            .bg(rgb(0x1b1d22))
            .child(pane(0))
            .child(pane(1))
            .child(
                div()
                    .absolute()
                    .left(px(60.))
                    .top(px(60.))
                    .w(px(320.))
                    .p_4()
                    .rounded_xl()
                    .border_1()
                    .border_color(rgba(0xffffff40))
                    .bg(rgba(0x303848b0))
                    .text_color(rgb(0xffffff))
                    .child("A GPUI panel above a wgpu canvas")
                    .children(times.map(|time| format!("Drawn in {:.1} ms", time.as_secs_f64() * 1000.)))
                    .when(cfg!(debug_assertions), |panel| panel.child("Debug build")),
            )
    }
}

/// Prints the middle and the worst of some times, in milliseconds.
fn report(what: &str, mut times: Vec<Duration>) {
    times.sort();
    let Some(last) = times.len().checked_sub(1) else {
        return println!("  {what}: none");
    };
    let at = |part: f64| times[(last as f64 * part) as usize].as_secs_f64() * 1000.;
    println!(
        "  {what}: {} times, median {:.2} ms, 95 % {:.2}, 99 % {:.2}, longest {:.2}",
        times.len(),
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.),
    );
}

/// Records when the window starts each of its frames, whether or not a canvas draws in it, until `frames` is `None`.
fn count_frames(window: &Window, frames: Rc<RefCell<Option<Vec<Instant>>>>) {
    window.on_next_frame(move |window, _| {
        let Some(()) = frames.borrow_mut().as_mut().map(|frames| frames.push(Instant::now())) else {
            return;
        };
        window.refresh();
        count_frames(window, frames);
    });
}

fn gaps(times: &[Instant]) -> Vec<Duration> {
    times.windows(2).map(|pair| pair[1] - pair[0]).collect()
}

/// What happens every 8 milliseconds of a load, given the seconds since it began.
type Step = fn(f32, &mut Window, &mut App);

/// The name, whether the canvases move, how much extra work the first one has, and what else happens.
const LOADS: [(&str, bool, u32, Step); 6] = [
    ("Nothing moves", false, 0, |_, _, _| ()),
    ("Both canvases move", true, 0, |_, _, _| ()),
    (
        "Both canvases move, and the window changes size all the time",
        true,
        0,
        |time, window, _| {
            let phase = time * 3.;
            window.resize(size(px(1100. + 300. * phase.sin()), px(700. + 150. * phase.cos())));
        },
    ),
    ("One canvas is slow", true, 3000, |_, _, _| ()),
    ("Both canvases move again", true, 0, |_, _, _| ()),
    ("The pointer moves over a still canvas", false, 0, |time, window, cx| {
        let position = gpui::point(px(200. + 100. * time.sin()), px(400. + 100. * time.cos()));
        window.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position,
                ..Default::default()
            }),
            cx,
        );
    }),
];

async fn bench(page: Entity<Page>, window: gpui::AnyWindowHandle, cx: &mut gpui::AsyncApp) -> anyhow::Result<()> {
    let canvases = page.read_with(cx, |page, _| page.canvases.clone());
    let pause = |cx: &gpui::AsyncApp, millis| cx.background_executor().timer(Duration::from_millis(millis));
    let frames = Rc::new(RefCell::new(None));
    let seconds = std::env::args()
        .nth(2)
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(4.);
    pause(cx, 1500).await;

    for (name, moving, work, step) in LOADS {
        println!("{name}:");
        for (canvas, work) in canvases.iter().zip([work, 0]) {
            canvas.update(cx, |canvas, cx| {
                let pattern = canvas.change(cx);
                (pattern.moving, pattern.work) = (moving, work);
                pattern.waits.clear();
            });
        }
        pause(cx, 700).await;
        let before = canvases
            .each_ref()
            .map(|canvas| canvas.read_with(cx, |canvas, _| canvas.drawer().drawn.len()));
        // Counting makes the window paint all the time.
        if moving {
            *frames.borrow_mut() = Some(Vec::new());
            cx.update_window(window, |_, window, _| count_frames(window, frames.clone()))?;
        }
        let start = Instant::now();
        let mut gpu_times = [Vec::new(), Vec::new()];
        while start.elapsed().as_secs_f32() < seconds {
            pause(cx, 8).await;
            cx.update_window(window, |_, window, cx| step(start.elapsed().as_secs_f32(), window, cx))?;
            for (canvas, times) in canvases.iter().zip(&mut gpu_times) {
                times.push(canvas.read_with(cx, |canvas, _| canvas.gpu_time()));
            }
        }
        if moving {
            report("between window frames", gaps(&frames.take().unwrap_or_default()));
        }
        for (index, canvas) in canvases.iter().enumerate() {
            let (drawn, waits) = canvas.update(cx, |canvas, _| {
                let drawer = canvas.drawer();
                (drawer.drawn[before[index]..].to_vec(), drawer.waits.clone())
            });
            println!("  canvas {}:", index + 1);
            report("  between pictures", gaps(&drawn));
            report("  on the GPU", std::mem::take(&mut gpu_times[index]));
            if !waits.is_empty() {
                report("  from pointer to submitted", waits);
            }
        }
    }
    cx.update(|cx| cx.quit());
    Ok(())
}

/// Shows what the canvas has to say when something fails.
struct Log;

impl log::Log for Log {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{}: {}", record.level(), record.args());
        }
    }

    fn flush(&self) {}
}

fn main() {
    if log::set_logger(&Log).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    let benching = std::env::args().any(|argument| argument == "bench");
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1100.), px(700.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        let page = cx.new(|cx| Page {
            canvases: [0.9, 0.2].map(|tint| cx.new(|_| Canvas::new(Pattern::new(tint)).rounded(px(12.)))),
            places: Default::default(),
        });
        let root = page.clone();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
        cx.spawn(async move |cx| {
            let result = match cx.update(|cx| cx.open_window(options, |_, _| root)).await {
                Ok(window) if benching => bench(page, window.into(), cx).await,
                result => result.map(drop),
            };
            if let Err(error) = result {
                eprintln!("Stopped: {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
