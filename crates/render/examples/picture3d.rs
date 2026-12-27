//! Draws a board in 3D to a PNG: `picture3d board.kicad_pcb out.png [key=value]...`
//! Keys: from=top|bottom|front|back|left|right|corner, turn=azimuth,tilt (degrees), at=x,y (mm), width=mm, flat,
//! cut=x|y,mm, spread=mm, layer=F.Cu, only, show=layer,layer, net=name, start=x,y, light-theme, mask=rrggbb,
//! parts=0..1, not-placed, blocks, paste, low, select=R1,R2, hover=R3, size=w,h, ratio, cache=folder, results=drop|current|heat.

use std::{path::Path, sync::Arc, time::Instant};

use ecad_model::*;
use ecad_render::{
    Item, LayerMode, Theme, rgb,
    three::{Library, *},
};

#[path = "../tests/support/gpu.rs"]
mod gpu;
#[path = "support/results.rs"]
mod results;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |key: &str| args.iter().skip(2).find_map(|a| a.strip_prefix(key)?.strip_prefix('='));
    let has = |key: &str| args.iter().any(|a| a == key);
    let number = |v: &str| v.parse::<f64>().expect("a number");
    let pair = |key: &str| {
        get(key)
            .and_then(|v| v.split_once(','))
            .map(|(x, y)| (number(x), number(y)))
    };

    let path = Path::new(&args[0]);
    let loaded = ecad_kicad::load_board(path).expect("a board");
    let start = Instant::now();
    let flat = Arc::new(ecad_render::Scene::build(&loaded.board));
    let built = start.elapsed();
    let scene = Arc::new(Scene::build(flat.clone()));
    println!("scene {built:?} and {:?} more for 3D", start.elapsed() - built);

    let gpu = gpu::Gpu::open().expect("no graphics card");
    let flat = Arc::new(ecad_render::GpuScene::new(&gpu.device, &gpu.queue, flat).expect("room"));
    let start = Instant::now();
    let mut on_card = GpuScene::new(&gpu.device, scene.clone(), flat);
    println!("on the graphics card in {:?}", start.elapsed());
    let start = Instant::now();
    let library = Library {
        project: path.parent().unwrap_or(Path::new("")).to_owned(),
        inside: loaded.models(),
        cache: get("cache").map(Into::into),
        ..Default::default()
    };
    if get("parts") != Some("0") {
        on_card.load(&gpu.device, library, || {});
    }
    while on_card.progress().waiting > 0 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let done = on_card.progress();
    println!(
        "{} models in {:?}, {} failed",
        done.loaded,
        start.elapsed(),
        done.failed.len()
    );

    let size = pair("size").map_or([1600, 1000], |(w, h)| [w as u32, h as u32]);
    let face = match get("from") {
        Some("top") => Face::Top,
        Some("bottom") => Face::Bottom,
        Some("front") => Face::Front,
        Some("back") => Face::Back,
        Some("left") => Face::Left,
        Some("right") => Face::Right,
        _ => Face::Corner,
    };
    let lens = if has("flat") { 0.0 } else { LENS };
    let mut camera = Camera::fit(&scene.volume(), face, size, 40.0, lens);
    let mut middle = camera.centre;
    if let Some((x, y)) = pair("at") {
        middle = [x * 1e6, y * 1e6, scene.faces()[0]];
        camera.centre = middle;
    }
    if let Some((round, tilt)) = pair("turn") {
        camera.look(round.to_radians(), tilt.to_radians(), middle);
    }
    if let Some(w) = get("width") {
        camera.scale = size[0] as f64 / (number(w) * 1e6);
    }
    let board = &scene.flat.board;
    let mut view = View::new(&scene, camera);
    view.pixel_ratio = get("ratio").map_or(1.0, |r| number(r) as f32);
    let layer = |name: &str| {
        let i = board
            .layers
            .iter()
            .position(|l| &*l.name == name)
            .expect("no such layer");
        LayerId(i as u8)
    };
    if let Some(l) = get("layer") {
        view.active = layer(l);
    }
    if has("only") {
        view.mode = LayerMode::Only;
    }
    if let Some(l) = get("show") {
        view.visible = l.split(',').map(layer).collect();
    }
    if has("light-theme") {
        view.theme = Arc::new(Theme::light(board));
    }
    view.mask = get("mask").map(|m| rgb(u32::from_str_radix(m, 16).expect("a colour")));
    view.parts = get("parts").map_or(1.0, |p| number(p) as f32);
    view.not_placed = has("not-placed");
    view.blocks = has("blocks");
    view.paste = has("paste");
    view.spread = get("spread").map_or(0.0, |s| number(s) * 1e6);
    if let Some((axis, at)) = get("cut").and_then(|c| c.split_once(',')) {
        view.cut = Some(Cut {
            axis: if axis == "x" { Axis::X } else { Axis::Y },
            at: mm(number(at)),
        });
    }
    if has("low") {
        view.quality = Quality::Low;
    }
    let named = |r: &str| {
        board
            .footprints
            .iter()
            .position(|f| f.reference() == r)
            .map(|i| Item::Footprint(i as u32))
    };
    if let Some(s) = get("select") {
        view.selected = Arc::new(s.split(',').filter_map(named).collect());
    }
    view.hovered = get("hover").and_then(named);
    if let Some(name) = get("net") {
        let net = board.nets.iter().position(|n| &*n.name == name).expect("no such net");
        let from = pair("start").map(|(x, y)| Point::mm(x, y));
        view.light = Some(Arc::new(scene.flat.light(&[NetId(net as u32)], from)));
    }
    if let Some(what) = get("results") {
        view.painting = Some(Arc::new(results::paint(path, &scene.flat, what)));
    }
    let mut renderer = gpu.renderer_3d();
    gpu.draw_3d(&mut renderer, &on_card, &view, size)
        .save(Path::new(&args[1]));
}
