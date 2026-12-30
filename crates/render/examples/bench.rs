//! Prints how long a board takes: `bench board.kicad_pcb [width height [part of a view's name]]`

use std::{path::Path, sync::Arc, time::Instant};

use ecad_model::*;
use ecad_render::*;

#[path = "../tests/support/gpu.rs"]
mod gpu;
#[path = "../tests/support/reader.rs"]
mod reader;
#[path = "../tests/support/timer.rs"]
mod timer;
use timer::{Timer, ms, spread};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let size = [1, 2].map(|i| args.get(i).and_then(|a| a.parse().ok()).unwrap_or([0, 3456, 2234][i]));
    let mut gpu = gpu::Gpu::open().expect("no graphics card");
    let board = reader::read(Path::new(&args[0]));
    println!("{}, {} x {} pixels", gpu.name, size[0], size[1]);
    let scene = build(&board);
    let middle = Point::new(
        scene.outline.min.x.midpoint(scene.outline.max.x),
        scene.outline.min.y.midpoint(scene.outline.max.y),
    );
    let light = light(&scene, middle);
    let base = View::new(&board, Camera::fit(scene.outline, size, 40.0, false));
    pick(&scene, &base, middle);

    let start = Instant::now();
    let scene = gpu.upload(scene);
    gpu.queue.submit([]);
    gpu.wait();
    println!(
        "upload     {:.0} ms, {:.0} MB on the card",
        ms(start),
        scene.bytes() as f64 / 1e6
    );
    let timer = Timer::new(&gpu.device);
    let wanted = |name: &str| args.get(3).is_none_or(|a| name.contains(a));
    for (name, view) in views(&board, &base, light).into_iter().filter(|v| wanted(v.0)) {
        let area = scene.scene.outline;
        timer.frames(&mut gpu, name, size, area, |gpu, encoder, target, camera, time| {
            let view = View {
                pixel_ratio: 2.0,
                camera,
                time: Some(time),
                ..view.clone()
            };
            gpu.renderer
                .draw(&gpu.device, &gpu.queue, encoder, target, size, &scene, &view);
        });
    }
    println!("mask pictures {:.0} MB", gpu.renderer.bytes() as f64 / 1e6);
}

/// The scene, after timing how long it takes to build.
fn build(board: &Board) -> Scene {
    println!(
        "{} tracks, {} vias, {} footprints, {} zones",
        board.tracks.len(),
        board.vias.len(),
        board.footprints.len(),
        board.zones.len()
    );
    let builds = [(); 5].map(|()| {
        let start = Instant::now();
        std::hint::black_box(Scene::build(board));
        ms(start)
    });
    let scene = Scene::build(board);
    let (shapes, triangles) = scene.counts();
    println!(
        "scene      {:.0} ms best, {:.0} ms worst of 5, {shapes} shapes, {triangles} triangles",
        builds.iter().copied().fold(f64::MAX, f64::min),
        builds.iter().copied().fold(0.0, f64::max)
    );
    scene
}

/// The net with most copper, lit from the middle of the board.
fn light(scene: &Scene, middle: Point) -> Arc<Light> {
    let board = &scene.board;
    let mut used = vec![0; board.nets.len()];
    board.tracks.iter().for_each(|t| used[t.net.0 as usize] += 1);
    board.vias.iter().for_each(|v| used[v.net.0 as usize] += 1);
    let largest = (1..used.len()).max_by_key(|&i| used[i]).unwrap_or(0);
    let start = Instant::now();
    let light = scene.light(&[NetId(largest as u32)], Some(middle));
    println!("light      {:.0} ms for {}", ms(start), board.nets[largest].name);
    Arc::new(light)
}

/// Times finding what lies under the pointer and in a box, all over the board.
fn pick(scene: &Scene, base: &View, middle: Point) {
    let mut view = base.clone();
    let mut picks = vec![];
    let mut boxes = vec![];
    for i in 0..400 {
        view.camera.scale = base.camera.scale * [1.0, 4.0, 20.0, 100.0][i % 4];
        let at = Point::new(
            scene.outline.min.x + (scene.outline.max.x - scene.outline.min.x) * (i as i64 * 37 % 400) / 400,
            scene.outline.min.y + (scene.outline.max.y - scene.outline.min.y) * (i as i64 * 91 % 400) / 400,
        );
        let start = Instant::now();
        std::hint::black_box(scene.pick(&view, at, 5.0));
        picks.push(ms(start));
        let start = Instant::now();
        std::hint::black_box(scene.pick_box(&view, Rect::around([middle, at]), i % 2 == 0));
        boxes.push(ms(start));
    }
    println!("                                  middle /  99th / worst");
    println!("pick a point                    {}", spread(picks));
    println!("pick a box                      {}", spread(boxes));
}

fn views(board: &Board, base: &View, light: Arc<Light>) -> Vec<(&'static str, View)> {
    let every: LayerSet = (0..board.layers.len().min(128)).map(|i| LayerId(i as u8)).collect();
    vec![
        ("usual view", base.clone()),
        (
            "forty thousand connections to route",
            View {
                ratsnest: Arc::new(ratsnest(base)),
                light: Some(light.clone()),
                ..base.clone()
            },
        ),
        (
            "twenty thousand marks of errors",
            View {
                flags: Arc::new(flags(base)),
                ..base.clone()
            },
        ),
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
                grid: Some(ecad_render::Grid {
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
    ]
}

/// Marks all over the picture, half of them warnings.
fn flags(base: &View) -> Flags {
    let across = 3000.0 / base.camera.scale;
    let part = |i: usize, by: usize| ((i * by % 10_007) as f64 / 10_007.0 - 0.5) * across;
    let place = |i: usize| {
        let [x, y] = base.camera.centre;
        Point::new((x + part(i, 7919)) as Nm, (y + part(i, 104_729) * 0.6) as Nm)
    };
    Flags {
        errors: (0..10_000).map(place).collect(),
        warnings: (10_000..20_000).map(place).collect(),
        ..Flags::default()
    }
}

/// Lines all over the picture, each up to a tenth of it long.
fn ratsnest(base: &View) -> Ratsnest {
    let across = 3000.0 / base.camera.scale;
    let part = |i: usize, by: usize| ((i * by % 1009) as f64 / 1009.0 - 0.5) * across;
    let line = |i: usize| {
        let at = [
            base.camera.centre[0] + part(i, 7919),
            base.camera.centre[1] + part(i, 104_729) * 0.6,
        ];
        let to = [at[0] + part(i, 611_953) * 0.2, at[1] + part(i, 1_299_709) * 0.2];
        let [a, b] = [at, to].map(|p| Point::new(p[0] as Nm, p[1] as Nm));
        (NetId(i as u32 % 500), a, b)
    };
    Ratsnest::new((0..40_000).map(line))
}
