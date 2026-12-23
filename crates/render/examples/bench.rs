//! Prints how long a board takes: `bench board.kicad_pcb [width height [part of a view's name]]`

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use ecad_model::*;
use ecad_render::*;

#[path = "../tests/support/gpu.rs"]
mod gpu;
#[path = "../tests/support/reader.rs"]
mod reader;

const FRAMES: usize = 300;
const ROUNDS: usize = 6;

struct Timer {
    set: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    read: wgpu::Buffer,
}

impl Timer {
    fn new(device: &wgpu::Device) -> Self {
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolved: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            read: buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST),
        }
    }
}

/// Middle, 99th of a hundred, and worst.
fn spread(mut all: Vec<f64>) -> String {
    all.sort_by(f64::total_cmp);
    let at = |share: f64| all[((all.len() - 1) as f64 * share) as usize];
    format!("{:5.2} / {:5.2} / {:5.2} ms", at(0.5), at(0.99), at(1.0))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let size = [1, 2].map(|i| args.get(i).and_then(|a| a.parse().ok()).unwrap_or([0, 3456, 2234][i]));
    let mut gpu = gpu::Gpu::open().expect("no graphics card");
    let board = reader::read(Path::new(&args[0]));
    println!("{}, {} x {} pixels", gpu.name, size[0], size[1]);
    println!(
        "{} tracks, {} vias, {} footprints, {} zones",
        board.tracks.len(),
        board.vias.len(),
        board.footprints.len(),
        board.zones.len()
    );

    let builds: Vec<Duration> = (0..5)
        .map(|_| {
            let start = Instant::now();
            std::hint::black_box(Scene::build(&board));
            start.elapsed()
        })
        .collect();
    let scene = Scene::build(&board);
    let (shapes, triangles) = scene.counts();
    println!(
        "scene      {:.0} ms best, {:.0} ms worst of 5, {shapes} shapes, {triangles} triangles",
        builds.iter().min().unwrap().as_secs_f64() * 1e3,
        builds.iter().max().unwrap().as_secs_f64() * 1e3
    );

    // The net with most copper, lit from the middle of the board.
    let mut used = vec![0; board.nets.len()];
    board.tracks.iter().for_each(|t| used[t.net.0 as usize] += 1);
    board.vias.iter().for_each(|v| used[v.net.0 as usize] += 1);
    let largest = (1..used.len()).max_by_key(|&i| used[i]).unwrap_or(0);
    let middle = Point::new(
        scene.outline.min.x.midpoint(scene.outline.max.x),
        scene.outline.min.y.midpoint(scene.outline.max.y),
    );
    let start = Instant::now();
    let light = Arc::new(scene.light(&[NetId(largest as u32)], Some(middle)));
    println!(
        "light      {:.0} ms for {}",
        start.elapsed().as_secs_f64() * 1e3,
        board.nets[largest].name
    );

    let whole = Camera::fit(scene.outline, size, 40.0, false);
    let base = View::new(&board, whole);
    let mut view = base.clone();
    let mut picks = vec![];
    let mut boxes = vec![];
    for i in 0..400 {
        view.camera.scale = whole.scale * [1.0, 4.0, 20.0, 100.0][i % 4];
        let at = Point::new(
            scene.outline.min.x + (scene.outline.max.x - scene.outline.min.x) * (i as i64 * 37 % 400) / 400,
            scene.outline.min.y + (scene.outline.max.y - scene.outline.min.y) * (i as i64 * 91 % 400) / 400,
        );
        let start = Instant::now();
        std::hint::black_box(scene.pick(&view, at, 5.0));
        picks.push(start.elapsed().as_secs_f64() * 1e3);
        let start = Instant::now();
        std::hint::black_box(scene.pick_box(&view, Rect::around([middle, at]), i % 2 == 0));
        boxes.push(start.elapsed().as_secs_f64() * 1e3);
    }
    println!("                                  middle /  99th / worst");
    println!("pick a point                    {}", spread(picks));
    println!("pick a box                      {}", spread(boxes));

    let start = Instant::now();
    let scene = gpu.upload(scene);
    gpu.queue.submit([]);
    gpu.wait();
    println!(
        "upload     {:.0} ms, {:.0} MB on the card",
        start.elapsed().as_secs_f64() * 1e3,
        scene.bytes() as f64 / 1e6
    );

    let timer = Timer::new(&gpu.device);
    let timed = gpu
        .device
        .features()
        .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
    let target = gpu.target(size);
    let target = target.create_view(&Default::default());
    let every: LayerSet = (0..board.layers.len().min(128)).map(|i| LayerId(i as u8)).collect();
    let views = [
        ("usual view", base.clone()),
        (
            "all layers alike",
            View {
                mode: LayerMode::All,
                ..base.clone()
            },
        ),
        (
            "every layer there is, with grid",
            View {
                visible: every,
                mode: LayerMode::All,
                grid: Some(Grid {
                    step: MM / 2,
                    origin: Point::ZERO,
                    lines: false,
                }),
                ..base.clone()
            },
        ),
        (
            "one layer",
            View {
                mode: LayerMode::Only,
                ..base.clone()
            },
        ),
        (
            "largest net lit",
            View {
                light: Some(light),
                ..base.clone()
            },
        ),
    ];
    for (name, view) in views
        .into_iter()
        .filter(|v| args.get(3).is_none_or(|a| v.0.contains(a)))
    {
        // Each picture is drawn several times and the best counts, so other work on the machine is left out.
        // The worst of them all is printed too.
        let (mut cpu, mut card) = (vec![f64::MAX; FRAMES], vec![f64::MAX; FRAMES]);
        let mut noisy = (0.0f64, 0.0f64);
        let mut across = vec![0.0; FRAMES];
        for round in 0..ROUNDS {
            for frame in 0..FRAMES {
                // From the whole board down to 1 mm across and back, over a path that crosses all of it.
                let t = frame as f64 / FRAMES as f64;
                let depth = (1.0 - (t * 6.0 * std::f64::consts::TAU).cos()) / 2.0;
                let deepest = size[0] as f64 / 1e6;
                let mut view = View {
                    pixel_ratio: 2.0,
                    ..view.clone()
                };
                view.camera.scale = whole.scale * (deepest / whole.scale).powf(depth);
                let r = scene.scene.outline;
                view.camera.centre = [
                    r.min.x as f64 + (r.max.x - r.min.x) as f64 * (0.5 + 0.45 * (t * 23.0).sin()),
                    r.min.y as f64 + (r.max.y - r.min.y) as f64 * (0.5 + 0.45 * (t * 17.0).cos()),
                ];
                view.time = Some((round * FRAMES + frame) as f64 / 120.0);
                across[frame] = size[0] as f64 / view.camera.scale / 1e6;
                let start = Instant::now();
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                if timed {
                    encoder.write_timestamp(&timer.set, 0);
                }
                gpu.renderer
                    .draw(&gpu.device, &gpu.queue, &mut encoder, &target, size, &scene, &view);
                if timed {
                    encoder.write_timestamp(&timer.set, 1);
                    encoder.resolve_query_set(&timer.set, 0..2, &timer.resolved, 0);
                    encoder.copy_buffer_to_buffer(&timer.resolved, 0, &timer.read, 0, 16);
                }
                gpu.queue.submit([encoder.finish()]);
                let took = start.elapsed().as_secs_f64() * 1e3;
                let drawn = if timed {
                    timer.read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
                    gpu.wait();
                    let ticks: Vec<u64> =
                        bytemuck::pod_collect_to_vec(&timer.read.slice(..).get_mapped_range().unwrap());
                    timer.read.unmap();
                    ticks[1].saturating_sub(ticks[0]) as f64 * gpu.queue.get_timestamp_period() as f64 / 1e6
                } else {
                    gpu.wait();
                    start.elapsed().as_secs_f64() * 1e3 - took
                };
                noisy = (noisy.0.max(took), noisy.1.max(drawn));
                (cpu[frame], card[frame]) = (cpu[frame].min(took), card[frame].min(drawn));
            }
        }
        let worst = (0..FRAMES).max_by(|&a, &b| card[a].total_cmp(&card[b])).unwrap_or(0);
        println!("{name}, slowest with {:.1} mm across", across[worst]);
        println!(
            "  processor                     {}, {:.1} ms with noise",
            spread(cpu),
            noisy.0
        );
        println!(
            "  graphics card                 {}, {:.1} ms with noise",
            spread(card),
            noisy.1
        );
    }
    println!("mask pictures {:.0} MB", gpu.renderer.bytes() as f64 / 1e6);
}
