//! Prints how long a board takes in 3D: `bench3d board.kicad_pcb [view=part of a name] [results] [NAME=folder of models]...`

use std::{collections::HashMap, path::Path, sync::Arc, time::Instant};

use ecad_model::*;
use ecad_render::{Item, LayerMode, three::*};

#[path = "../tests/support/gpu.rs"]
mod gpu;
#[path = "support/results.rs"]
mod results;

const SIZE: [u32; 2] = [3456, 2234];
const FRAMES: usize = 150;
const ROUNDS: usize = 3;
const ROW: usize = 6;

fn ms(from: Instant) -> f64 {
    from.elapsed().as_secs_f64() * 1e3
}

/// Middle, 99th of a hundred, and worst.
fn spread(mut all: Vec<f64>) -> String {
    all.sort_by(f64::total_cmp);
    let at = |share: f64| all[((all.len() - 1) as f64 * share) as usize];
    format!("{:5.2} / {:5.2} / {:5.2} ms", at(0.5), at(0.99), at(1.0))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = Path::new(&args[0]);
    let loaded = ecad_kicad::load_board(path).expect("a board");
    let names: HashMap<String, _> = args[1..]
        .iter()
        .filter_map(|a| a.split_once('='))
        .map(|(a, b)| (a.to_owned(), b.into()))
        .collect();
    let gpu = gpu::Gpu::open().expect("no graphics card");
    println!("{}, {} x {} pixels", gpu.name, SIZE[0], SIZE[1]);

    let best = |f: &dyn Fn()| {
        let all = (0..5).map(|_| {
            let start = Instant::now();
            f();
            ms(start)
        });
        all.fold(f64::MAX, f64::min)
    };
    let flat = Arc::new(ecad_render::Scene::build(&loaded.board));
    let two = best(&|| drop(std::hint::black_box(ecad_render::Scene::build(&loaded.board))));
    let three = best(&|| drop(std::hint::black_box(Scene::build(flat.clone()))));
    println!("scene      {two:.0} ms for 2D and {three:.1} ms more for 3D, best of 5");
    let scene = Arc::new(Scene::build(flat.clone()));
    let flat = Arc::new(ecad_render::GpuScene::new(&gpu.device, &gpu.queue, flat).expect("room"));

    let cache = std::env::temp_dir().join(format!("ecad-bench3d-{}", std::process::id()));
    let load = || {
        let mut on_card = GpuScene::new(&gpu.device, scene.clone(), flat.clone());
        let library = Library {
            project: path.parent().unwrap_or(Path::new("")).to_owned(),
            names: names.clone(),
            inside: loaded.models(),
            cache: Some(cache.clone()),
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

    // The net with most copper.
    let mut used = vec![0; loaded.board.nets.len()];
    loaded.board.tracks.iter().for_each(|t| used[t.net.0 as usize] += 1);
    loaded.board.vias.iter().for_each(|v| used[v.net.0 as usize] += 1);
    let largest = (1..used.len()).max_by_key(|&i| used[i]).unwrap_or(0);
    let light = Arc::new(scene.flat.light(&[NetId(largest as u32)], None));

    let results = |what: &str| {
        let on = args.iter().any(|a| a == "results");
        on.then(|| Arc::new(results::paint(path, &scene.flat, what)))
    };
    let (power, heat) = (results("current"), results("heat"));

    let outline = scene.flat.outline;
    let base = View::new(&scene, Camera::fit(&scene.volume(), Face::Corner, SIZE, 60.0, LENS));
    let cut = Some(Cut {
        axis: Axis::Y,
        at: outline.min.y.midpoint(outline.max.y),
    });
    type Change<'a> = &'a dyn Fn(&mut View);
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
    let set = gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
        label: None,
        ty: wgpu::QueryType::Timestamp,
        count: 2,
    });
    let buffer = |usage| {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage,
            mapped_at_creation: false,
        })
    };
    let resolved = buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
    let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let target = gpu.target(SIZE).create_view(&Default::default());
    // Apple's cards only take the time at the ends of a pass, so an empty one goes before and after.
    let stamp = |encoder: &mut wgpu::CommandEncoder, at: u32| {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                query_set: &set,
                beginning_of_pass_write_index: (at == 0).then_some(0),
                end_of_pass_write_index: (at == 1).then_some(1),
            }),
            ..Default::default()
        });
    };
    let start = Instant::now();
    let mut renderer = gpu.renderer_3d();
    println!("renderer   {:.0} ms to make", ms(start));
    let wanted = args.iter().find_map(|a| a.strip_prefix("view="));
    println!("                              middle /  99th / worst of {FRAMES} pictures, each the best of {ROUNDS}");
    for (name, change) in views
        .iter()
        .filter(|v| wanted.is_none_or(|w| v.0.contains(w)) && (heat.is_some() || !v.0.starts_with("results")))
    {
        let (mut cpu, mut card) = (vec![f64::MAX; FRAMES], vec![f64::MAX; FRAMES]);
        for _ in 0..ROUNDS {
            for i in 0..FRAMES {
                // From the whole board down to 8 mm across and back while going round it, from above to nearly level.
                let t = i as f64 / FRAMES as f64;
                let depth = (1.0 - (t * 4.0 * std::f64::consts::TAU).cos()) / 2.0;
                let mut view = base.clone();
                view.pixel_ratio = 2.0;
                change(&mut view);
                let deepest = SIZE[0] as f64 / 8e6;
                view.camera.scale *= (deepest / view.camera.scale).max(1.0).powf(depth);
                if depth > 0.05 {
                    let on = |a: Nm, b: Nm, s: f64| a as f64 + (b - a) as f64 * (0.5 + 0.4 * s);
                    view.camera.centre = [
                        on(outline.min.x, outline.max.x, (t * 23.0).sin()),
                        on(outline.min.y, outline.max.y, (t * 17.0).cos()),
                        0.0,
                    ];
                }
                let tilt = 0.7 + 0.7 * (t * 31.0).sin();
                view.camera.look(t * 6.0, tilt, view.camera.centre);
                // Several in a row and the time shared out, or the card would doze off between them and run slowly.
                for k in 0..ROW {
                    let start = Instant::now();
                    let mut encoder = gpu.device.create_command_encoder(&Default::default());
                    if k == 0 {
                        stamp(&mut encoder, 0);
                    }
                    renderer.draw(&gpu.device, &gpu.queue, &mut encoder, &target, SIZE, &on_card, &view);
                    if k + 1 == ROW {
                        stamp(&mut encoder, 1);
                    }
                    gpu.queue.submit([encoder.finish()]);
                    cpu[i] = cpu[i].min(ms(start));
                }
                gpu.wait();
                // Apart from the picture, or Metal reads the times before the last one is there.
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                encoder.resolve_query_set(&set, 0..2, &resolved, 0);
                encoder.copy_buffer_to_buffer(&resolved, 0, &read, 0, 16);
                gpu.queue.submit([encoder.finish()]);
                read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
                gpu.wait();
                let ticks: Vec<u64> = bytemuck::pod_collect_to_vec(&read.slice(..).get_mapped_range().unwrap());
                read.unmap();
                let took = ticks[1].saturating_sub(ticks[0]) as f64 * gpu.queue.get_timestamp_period() as f64 / 1e6;
                let took = took / ROW as f64;
                card[i] = card[i].min(took);
            }
        }
        let worst = (0..FRAMES).max_by(|a, b| card[*a].total_cmp(&card[*b])).unwrap_or(0);
        println!("{name:27} CPU {}", spread(cpu));
        println!("{:27} GPU {}, worst is {worst}", "", spread(card));
    }
    println!(
        "memory     {:.0} MB for the 2D scene, {:.0} MB for the 3D one, {:.0} MB for the pictures",
        flat.bytes() as f64 / 1e6,
        on_card.bytes() as f64 / 1e6,
        renderer.bytes() as f64 / 1e6
    );
}
