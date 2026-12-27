//! Prints how long a board takes in 3D: `bench3d board.kicad_pcb [view=part of a name] [results] [NAME=folder of models]...`

use std::{collections::HashMap, path::Path, sync::Arc, time::Instant};

use ecad_kicad::LoadedBoard;
use ecad_model::*;
use ecad_render::three::{Library, *};
use ecad_render::{Item, LayerMode};
use gpu::Gpu;
use timer::{Timer, ms, spread};

#[path = "../tests/support/gpu.rs"]
mod gpu;
#[path = "support/results.rs"]
mod results;
#[path = "../tests/support/timer.rs"]
mod timer;

const SIZE: [u32; 2] = [3456, 2234];
const FRAMES: usize = 150;
const ROUNDS: usize = 3;
const ROW: usize = 6;

type Change<'a> = &'a dyn Fn(&mut View);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = Path::new(&args[0]);
    let loaded = ecad_kicad::load_board(path).expect("a board");
    let gpu = Gpu::open().expect("no graphics card");
    println!("{}, {} x {} pixels", gpu.name, SIZE[0], SIZE[1]);
    let scene = build(&loaded.board);
    let on_card = load(&gpu, &scene, path, &loaded, &args[1..]);

    let light = Arc::new(scene.flat.light(&[largest_net(&loaded.board)], None));
    let with_results = args.iter().any(|a| a == "results");
    let results = |what| with_results.then(|| Arc::new(results::paint(path, &scene.flat, what)));
    let (power, heat) = (results("current"), results("heat"));
    let outline = scene.flat.outline;
    let cut = Some(Cut {
        axis: Axis::Y,
        at: outline.min.y.midpoint(outline.max.y),
    });
    let views: [(&str, Change); 14] = [
        ("low quality", &|v| v.quality = Quality::Low),
        ("usual view", &|_| {}),
        ("cut", &|v| v.cut = cut),
        ("largest net lit", &|v| v.light = Some(light.clone())),
        ("pulled apart by 2 mm", &|v| v.spread = 2e6),
        ("pulled apart, cut and lit", &|v| {
            (v.spread, v.cut, v.light) = (2e6, cut, Some(light.clone()));
        }),
        ("see-through parts", &|v| v.parts = 0.4),
        ("one layer", &|v| v.mode = LayerMode::Only),
        ("picked parts", &|v| {
            v.selected = Arc::new((0..20).map(Item::Footprint).collect());
            v.hovered = Some(Item::Footprint(30));
        }),
        ("results, current", &|v| v.painting = power.clone()),
        ("results, heat", &|v| v.painting = heat.clone()),
        ("results, current pulled apart", &|v| {
            (v.painting, v.spread) = (power.clone(), 2e6)
        }),
        ("results, heat pulled apart", &|v| {
            (v.painting, v.spread) = (heat.clone(), 2e6)
        }),
        ("results, heat of one layer", &|v| {
            (v.painting, v.mode) = (heat.clone(), LayerMode::Only)
        }),
    ];

    let start = Instant::now();
    let mut flight = Flight {
        renderer: gpu.renderer_3d(),
        timer: Timer::new(&gpu.device),
        target: gpu.target(SIZE).create_view(&Default::default()),
        base: View::new(&scene, Camera::fit(&scene.volume(), Face::Corner, SIZE, 60.0, LENS)),
        gpu: &gpu,
        on_card: &on_card,
        outline,
    };
    println!("renderer   {:.0} ms to make", ms(start));
    println!("                              middle /  99th / worst of {FRAMES} pictures, each the best of {ROUNDS}");
    let wanted = args.iter().find_map(|a| a.strip_prefix("view="));
    for (name, change) in views {
        if wanted.is_none_or(|w| name.contains(w)) && (with_results || !name.starts_with("results")) {
            flight.time(name, change);
        }
    }
    println!(
        "memory     {:.0} MB for the 3D scene, {:.0} MB for the pictures",
        on_card.bytes() as f64 / 1e6,
        flight.renderer.bytes() as f64 / 1e6
    );
}

/// The scene, after timing how long it takes to build.
fn build(board: &Board) -> Arc<Scene> {
    let best = |f: &dyn Fn()| {
        let all = (0..5).map(|_| {
            let start = Instant::now();
            f();
            ms(start)
        });
        all.fold(f64::MAX, f64::min)
    };
    let flat = Arc::new(ecad_render::Scene::build(board));
    let two = best(&|| drop(std::hint::black_box(ecad_render::Scene::build(board))));
    let three = best(&|| drop(std::hint::black_box(Scene::build(flat.clone()))));
    println!("scene      {two:.0} ms for 2D and {three:.1} ms more for 3D, best of 5");
    Arc::new(Scene::build(flat))
}

/// The scene on the card with its models, which are loaded once anew and once from the cache.
fn load(gpu: &Gpu, scene: &Arc<Scene>, path: &Path, loaded: &LoadedBoard, args: &[String]) -> GpuScene {
    let flat = ecad_render::GpuScene::new(&gpu.device, &gpu.queue, scene.flat.clone()).expect("room");
    println!("memory     {:.0} MB for the 2D scene", flat.bytes() as f64 / 1e6);
    let flat = Arc::new(flat);
    let folders = args.iter().filter_map(|a| a.split_once('='));
    let names: HashMap<String, _> = folders.map(|(a, b)| (a.to_owned(), b.into())).collect();
    let cache = std::env::temp_dir().join(format!("ecad-bench3d-{}", std::process::id()));
    let load = || {
        let mut on_card = GpuScene::new(&gpu.device, scene.clone(), flat.clone());
        let library = Library {
            project: path.parent().unwrap_or(Path::new("")).to_owned(),
            names: names.clone(),
            inside: loaded.models(),
            cache: Some(cache.clone()),
            ..Default::default()
        };
        let start = Instant::now();
        on_card.load(&gpu.device, library, || {});
        let called = ms(start);
        while on_card.progress().waiting > 0 {
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
        (on_card, called, ms(start))
    };
    let (_, _, new) = load();
    let (on_card, called, kept) = load();
    let _ = std::fs::remove_dir_all(&cache);
    let p = on_card.progress();
    println!(
        "parts      {} models in {new:.0} ms, {kept:.0} ms from the cache, {called:.1} ms on the caller, {} failed",
        p.loaded,
        p.failed.len()
    );
    on_card
}

/// The net with most copper.
fn largest_net(board: &Board) -> NetId {
    let mut used = vec![0; board.nets.len()];
    board.tracks.iter().for_each(|t| used[t.net.0 as usize] += 1);
    board.vias.iter().for_each(|v| used[v.net.0 as usize] += 1);
    NetId((1..used.len()).max_by_key(|&i| used[i]).unwrap_or(0) as u32)
}

/// Goes round the board, near and far, and times every picture.
struct Flight<'a> {
    gpu: &'a Gpu,
    renderer: Renderer,
    timer: Timer,
    target: wgpu::TextureView,
    on_card: &'a GpuScene,
    base: View,
    outline: Rect,
}

impl Flight<'_> {
    fn time(&mut self, name: &str, change: Change) {
        let (mut cpu, mut card) = (vec![f64::MAX; FRAMES], vec![f64::MAX; FRAMES]);
        for _ in 0..ROUNDS {
            for i in 0..FRAMES {
                let view = self.view(i, change);
                // Several in a row and the time shared out, or the card would doze off between them and run slowly.
                for k in 0..ROW {
                    cpu[i] = cpu[i].min(self.draw(&view, k));
                }
                self.gpu.wait();
                card[i] = card[i].min(self.timer.read(self.gpu) / ROW as f64);
            }
        }
        let worst = (0..FRAMES).max_by(|a, b| card[*a].total_cmp(&card[*b])).unwrap_or(0);
        println!("{name:27} CPU {}", spread(cpu));
        println!("{:27} GPU {}, worst is {worst}", "", spread(card));
    }

    /// From the whole board down to 8 mm across and back while going round it, from above to nearly level.
    fn view(&self, i: usize, change: Change) -> View {
        let t = i as f64 / FRAMES as f64;
        let depth = (1.0 - (t * 4.0 * std::f64::consts::TAU).cos()) / 2.0;
        let mut view = self.base.clone();
        view.pixel_ratio = 2.0;
        change(&mut view);
        let deepest = SIZE[0] as f64 / 8e6;
        view.camera.scale *= (deepest / view.camera.scale).max(1.0).powf(depth);
        if depth > 0.05 {
            let on = |a: Nm, b: Nm, s: f64| a as f64 + (b - a) as f64 * (0.5 + 0.4 * s);
            view.camera.centre = [
                on(self.outline.min.x, self.outline.max.x, (t * 23.0).sin()),
                on(self.outline.min.y, self.outline.max.y, (t * 17.0).cos()),
                0.0,
            ];
        }
        let tilt = 0.7 + 0.7 * (t * 31.0).sin();
        view.camera.look(t * 6.0, tilt, view.camera.centre);
        view
    }

    /// Draws one of a row, and says how long the processor took.
    fn draw(&mut self, view: &View, k: usize) -> f64 {
        let (gpu, start) = (self.gpu, Instant::now());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        if k == 0 {
            self.stamp(&mut encoder, 0);
        }
        self.renderer.draw(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &self.target,
            SIZE,
            self.on_card,
            view,
        );
        if k + 1 == ROW {
            self.stamp(&mut encoder, 1);
        }
        gpu.queue.submit([encoder.finish()]);
        ms(start)
    }

    /// Apple's cards only take the time at the ends of a pass, so an empty one goes before and after.
    fn stamp(&self, encoder: &mut wgpu::CommandEncoder, at: u32) {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                query_set: &self.timer.set,
                beginning_of_pass_write_index: (at == 0).then_some(0),
                end_of_pass_write_index: (at == 1).then_some(1),
            }),
            ..Default::default()
        });
    }
}
