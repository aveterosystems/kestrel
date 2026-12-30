//! Draws one use of a sheet to a PNG: `sheet top.kicad_sch out.png [key=value]...`
//! Keys: sheet=number or name, at=x,y (mm), width=mm, light, net=name, from=x,y, grid=mm, lines, size=w,h, ratio,
//! theme=light, power (its colours), elsewhere (where labels go on), kicad (its letters), symbols=european or us, select=R1, hover=R1, time=seconds, page

use std::{path::Path, sync::Arc, time::Instant};

use ecad_model::*;
use ecad_nets::{Item, Nets, Page};
use ecad_render::*;

#[path = "../tests/support/gpu.rs"]
mod gpu;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |key: &str| args.iter().skip(2).find_map(|a| a.strip_prefix(key)?.strip_prefix('='));
    let has = |key: &str| args.iter().any(|a| a == key);
    let pair = |key: &str| {
        get(key)
            .and_then(|v| v.split_once(','))
            .map(|(x, y)| (x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap()))
    };

    let schematic = ecad_kicad::load_schematic(Path::new(&args[0])).unwrap().schematic;
    let start = Instant::now();
    let nets = Arc::new(Nets::build(&schematic));
    println!("nets {:?}", start.elapsed());
    let named = |n: &str| schematic.instances.iter().position(|i| &*i.name == n);
    let instance = get("sheet").map_or(0, |s| s.parse().ok().or_else(|| named(s)).expect("no such sheet"));
    let start = Instant::now();
    let lettering = if has("kicad") {
        Lettering::KiCad
    } else {
        Lettering::Plex
    };
    let symbols = match get("symbols") {
        Some("european") => SymbolStyle::European,
        Some("us") => SymbolStyle::American,
        _ => SymbolStyle::AsDrawn,
    };
    let style = SheetStyle {
        lettering,
        symbols,
        variant: None,
        power: has("power"),
        elsewhere: has("elsewhere"),
        ..Default::default()
    };
    let scene = SheetScene::styled(&schematic, instance, &nets, style).expect("no such sheet");
    println!(
        "scene {:?}, {:?}, on it {:?}",
        start.elapsed(),
        scene.counts(),
        scene.bounds
    );
    let size = pair("size").map_or([1728, 1117], |(w, h)| [w as u32, h as u32]);
    let ratio: f32 = get("ratio").map_or(1.0, |r| r.parse().unwrap());
    let area = if has("page") { scene.page } else { scene.bounds };
    let mut camera = Camera::fit(area, size, 40.0 * ratio as f64, false);
    if let Some((x, y)) = pair("at") {
        camera.centre = [x * 1e6, y * 1e6];
    }
    if let Some(w) = get("width") {
        camera.scale = size[0] as f64 / (w.parse::<f64>().unwrap() * 1e6);
    }
    let mut view = SheetView::new(camera);
    view.pixel_ratio = ratio;
    if get("theme") == Some("light") {
        view.theme = Arc::new(SheetTheme::light());
    }
    if let Some(g) = get("grid") {
        view.grid = Some(ecad_render::Grid {
            step: mm(g.parse().unwrap()),
            origin: Point::ZERO,
            lines: has("lines"),
        });
    }
    let page = Page::new(&schematic, instance).unwrap();
    let part = |r: &str| {
        let i = page.sheet().symbols.iter().position(|s| page.reference(s) == r);
        Item::Symbol(i.expect("no such part") as u32)
    };
    view.selected = Arc::new(get("select").map_or(vec![], |s| s.split(',').map(part).collect()));
    view.hovered = get("hover").map(part);
    if has("light") || get("net").is_some() {
        let from = pair("from").map(|(x, y)| Point::mm(x, y));
        let picked = |at| scene.pick(&view, at, 5.0).into_iter().find_map(|i| scene.net(i));
        let net = get("net")
            .and_then(|n| nets.named(n))
            .or(from.and_then(picked))
            .expect("no net there");
        let start = Instant::now();
        let light = scene.light(&[net], from);
        println!(
            "light {} {:?}, reach {:.1} mm",
            nets.name(net),
            start.elapsed(),
            light.reach / 1e6
        );
        view.light = Some(Arc::new(light));
    }
    let mut gpu = gpu::Gpu::open().expect("no graphics card");
    let scene = gpu.upload_sheet(scene);
    if let Some(t) = get("time") {
        view.time = Some(0.0);
        gpu.draw_sheet(&scene, &view, size);
        view.time = Some(t.parse().unwrap());
    }
    gpu.draw_sheet(&scene, &view, size).save(Path::new(&args[1]));
}
