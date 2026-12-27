//! Prints how long the largest sheet of a project takes, as drawn and with its symbols in the other styles:
//! `bench_sheet top.kicad_sch [width height]`

use std::{path::Path, sync::Arc, time::Instant};

use ecad_model::*;
use ecad_nets::Nets;
use ecad_render::*;

#[path = "../tests/support/gpu.rs"]
mod gpu;
#[path = "../tests/support/timer.rs"]
mod timer;
use timer::{Timer, spread};

/// Best and worst of twenty.
fn several<T>(what: &str, mut work: impl FnMut() -> T) -> T {
    let mut took = vec![];
    let mut run = || {
        let start = Instant::now();
        let out = work();
        took.push(start.elapsed().as_secs_f64() * 1e3);
        out
    };
    (1..20).for_each(|_| drop(run()));
    let out = run();
    println!(
        "{what:10} {:.2} ms best, {:.2} ms worst of 20",
        took.iter().copied().fold(f64::MAX, f64::min),
        took.iter().copied().fold(0.0, f64::max)
    );
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let size = [1, 2].map(|i| args.get(i).and_then(|a| a.parse().ok()).unwrap_or([0, 3456, 2234][i]));
    let mut gpu = gpu::Gpu::open().expect("no graphics card");
    let schematic = ecad_kicad::load_schematic(Path::new(&args[0])).unwrap().schematic;
    println!("{}, {} x {} pixels, {}", gpu.name, size[0], size[1], args[0]);
    let nets = several("nets", || Arc::new(Nets::build(&schematic)));
    let build = |i| SheetScene::build(&schematic, i, &nets).unwrap();
    let most = (0..schematic.instances.len()).max_by_key(|&i| build(i).counts());
    let instance = most.unwrap();
    let scene = several("scene", || build(instance));
    let styles = [("European", SymbolStyle::European), ("American", SymbolStyle::American)];
    let styled = styles.map(|(name, symbols)| {
        let style = SheetStyle {
            symbols,
            ..Default::default()
        };

        let scene = several(name, || {
            SheetScene::styled(&schematic, instance, &nets, style.clone()).unwrap()
        });
        let all = || (0..schematic.instances.len()).map(|i| SheetScene::styled(&schematic, i, &nets, style.clone()));
        several("all sheets", || all().collect::<Vec<_>>());
        (name, scene)
    });
    let sheet = scene.sheet();
    println!(
        "{} sheets, {} nets; {}: {} symbols, {} wires, {} labels, {} solids, {} triangles",
        schematic.instances.len(),
        nets.all().count(),
        sheet.file,
        sheet.symbols.len(),
        sheet.wires.len(),
        sheet.labels.len(),
        scene.counts().0,
        scene.counts().1
    );
    let here = |n: &ecad_nets::Net| nets.items(*n).iter().filter(|i| i.0 as usize == instance).count();
    let largest = nets.all().max_by_key(here).expect("no nets");
    let area = scene.bounds;
    let middle = Point::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y));
    println!("lighting {}, with {} things here", nets.name(largest), here(&largest));
    let light = Arc::new(several("light", || scene.light(&[largest], Some(middle))));

    let whole = Camera::fit(area, size, 40.0, false);
    let mut view = SheetView::new(whole);
    let (mut picks, mut boxes) = (vec![], vec![]);
    for i in 0..4000 {
        view.camera.scale = whole.scale * [1.0, 4.0, 20.0, 100.0][i % 4];
        let at = Point::new(
            area.min.x + (area.max.x - area.min.x) * (i as i64 * 37 % 4000) / 4000,
            area.min.y + (area.max.y - area.min.y) * (i as i64 * 1091 % 4000) / 4000,
        );
        let start = Instant::now();
        std::hint::black_box(scene.pick(&view, at, 5.0));
        picks.push(start.elapsed().as_secs_f64() * 1e6);
        let start = Instant::now();
        std::hint::black_box(scene.pick_box(Rect::around([middle, at]), i % 2 == 0));
        boxes.push(start.elapsed().as_secs_f64() * 1e6);
    }
    println!("                                  middle /  99th / worst");
    println!("pick a point                    {}", spread(picks).replace("ms", "µs"));
    println!("pick a box                      {}", spread(boxes).replace("ms", "µs"));

    let start = Instant::now();
    let sheet = gpu.upload_sheet(scene);
    gpu.queue.submit([]);
    gpu.wait();
    println!(
        "upload     {:.1} ms, {:.1} MB on the card",
        start.elapsed().as_secs_f64() * 1e3,
        sheet.bytes() as f64 / 1e6
    );
    let timer = Timer::new(&gpu.device);
    let grid = Some(ecad_render::Grid {
        step: 50 * 25_400,
        origin: Point::ZERO,
        lines: false,
    });
    for (name, light, grid) in [
        ("usual view", None, None),
        ("with grid", None, grid),
        ("largest net lit", Some(light), grid),
    ] {
        view.light = light;
        view.grid = grid;
        timer.frames(&mut gpu, name, size, area, |gpu, encoder, target, camera, time| {
            let view = SheetView {
                pixel_ratio: 2.0,
                camera,
                time: Some(time),
                ..view.clone()
            };
            gpu.sheets
                .draw(&gpu.device, &gpu.queue, encoder, target, size, &sheet, &view);
        });
    }
    (view.light, view.grid) = (None, None);
    for (name, scene) in styled {
        println!("{name}: {} solids, {} triangles", scene.counts().0, scene.counts().1);
        let sheet = gpu.upload_sheet(scene);
        timer.frames(&mut gpu, name, size, area, |gpu, encoder, target, camera, time| {
            let view = SheetView {
                pixel_ratio: 2.0,
                camera,
                time: Some(time),
                ..view.clone()
            };
            gpu.sheets
                .draw(&gpu.device, &gpu.queue, encoder, target, size, &sheet, &view);
        });
    }
    println!("mask pictures {:.0} MB", gpu.sheets.bytes() as f64 / 1e6);
}
