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
#[path = "../tests/support/timer.rs"]
mod timer;
use timer::{Timer, spread};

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
        timer.frames(
            &mut gpu,
            name,
            size,
            scene.scene.outline,
            |gpu, encoder, target, camera, time| {
                let view = View {
                    pixel_ratio: 2.0,
                    camera,
                    time: Some(time),
                    ..view.clone()
                };
                gpu.renderer
                    .draw(&gpu.device, &gpu.queue, encoder, target, size, &scene, &view);
            },
        );
    }
    println!("mask pictures {:.0} MB", gpu.renderer.bytes() as f64 / 1e6);
}
