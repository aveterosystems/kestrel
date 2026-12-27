//! Draws a board to a PNG: `picture board.kicad_pcb out.png [key=value]...`
//! Keys: at=x,y (mm), width=mm, layer=F.Cu, mode=all|dim|only, flip, light, net=name, from=x,y, grid=mm, size=w,h,
//! ratio, theme=light, every, select=R1, time=seconds, show=layer,layer

use std::{path::Path, sync::Arc, time::Instant};

use ecad_model::*;
use ecad_render::*;

#[path = "../tests/support/gpu.rs"]
mod gpu;
#[path = "../tests/support/reader.rs"]
mod reader;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |key: &str| args.iter().skip(2).find_map(|a| a.strip_prefix(key)?.strip_prefix('='));
    let has = |key: &str| args.iter().any(|a| a == key);
    let pair = |key: &str| {
        get(key)
            .and_then(|v| v.split_once(','))
            .map(|(x, y)| (x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap()))
    };

    let board = reader::read(Path::new(&args[0]));
    let start = Instant::now();
    let scene = Scene::build(&board);
    println!("scene {:?}, edge {:?}", start.elapsed(), scene.outline);
    let size = pair("size").map_or([1728, 1117], |(w, h)| [w as u32, h as u32]);
    let ratio: f32 = get("ratio").map_or(1.0, |r| r.parse().unwrap());
    let mut camera = Camera::fit(scene.outline, size, 40.0 * ratio as f64, has("flip"));
    if let Some((x, y)) = pair("at") {
        camera.centre = [x * 1e6, y * 1e6];
    }
    if let Some(w) = get("width") {
        camera.scale = size[0] as f64 / (w.parse::<f64>().unwrap() * 1e6);
    }
    let mut view = View::new(&board, camera);
    view.pixel_ratio = ratio;
    let layer = |name: &str| {
        LayerId(
            board
                .layers
                .iter()
                .position(|l| &*l.name == name)
                .expect("no such layer") as u8,
        )
    };
    if let Some(l) = get("layer") {
        view.active = layer(l);
    }
    if let Some(l) = get("show") {
        view.visible = l.split(',').map(layer).collect();
    }
    if has("every") {
        view.visible = (0..board.layers.len().min(128)).map(|i| LayerId(i as u8)).collect();
    }
    match get("mode") {
        Some("all") => view.mode = LayerMode::All,
        Some("only") => view.mode = LayerMode::Only,
        _ => {}
    }
    if get("theme") == Some("light") {
        view.theme = Arc::new(Theme::light(&board));
    }
    if let Some(g) = get("grid") {
        view.grid = Some(ecad_render::Grid {
            step: mm(g.parse().unwrap()),
            origin: Point::ZERO,
            lines: has("lines"),
        });
    }
    if let Some(r) = get("select") {
        let of = |i: usize| Item::Footprint(i as u32);
        view.selected = Arc::new(
            board
                .footprints
                .iter()
                .enumerate()
                .filter(|(_, f)| r.split(',').any(|r| r == f.reference()))
                .map(|(i, _)| of(i))
                .collect(),
        );
    }
    if has("light") || get("net").is_some() {
        let from = pair("from")
            .map(|(x, y)| Point::mm(x, y))
            .or(Some(Point::new(camera.centre[0] as i64, camera.centre[1] as i64)));
        let named = get("net")
            .and_then(|n| board.nets.iter().position(|b| &*b.name == n))
            .map(|i| NetId(i as u32));
        let picked = || {
            scene
                .pick(&view, from.unwrap(), 5.0)
                .into_iter()
                .map(|i| i.net(&scene.board))
                .find(|n| *n != NetId::NONE)
        };
        let net = named.or_else(picked).expect("no net there");
        let start = Instant::now();
        let light = scene.light(&[net], from);
        println!(
            "light {} {:?}, reach {:.1} mm",
            board.nets[net.0 as usize].name,
            start.elapsed(),
            light.reach / 1e6
        );
        view.light = Some(Arc::new(light));
    }
    let mut gpu = gpu::Gpu::open().expect("no graphics card");
    let scene = gpu.upload(scene);
    if let Some(t) = get("time") {
        view.time = Some(0.0);
        gpu.draw(&scene, &view, size);
        view.time = Some(t.parse().unwrap());
    }
    gpu.draw(&scene, &view, size).save(Path::new(&args[1]));
}
