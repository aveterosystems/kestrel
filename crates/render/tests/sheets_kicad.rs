//! Compares sheets with what KiCad itself draws of them, in black and white.
//!
//! Needs the corpus from `scripts/corpus.sh` and KiCad.
//! `cargo test --release -p ecad-render --test sheets_kicad -- --ignored --nocapture` prints how much differs.
//! `ONLY` takes the projects with that in their name, `KICAD_SVGS` names a folder that keeps KiCad's drawings for the
//! next time, and `PICTURES` one for pictures of what differs: red is only ours, and blue only KiCad's.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use ecad_model::*;
use ecad_nets::{Nets, Page};
use ecad_render::*;
use resvg::{tiny_skia, usvg};
use sheets::common::{Folder, corpus, files, kicad};

#[path = "support/gpu.rs"]
mod gpu;
#[path = "support/sheets.rs"]
mod sheets;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let to = to.join(path.file_name().unwrap());
        let is = |e: &str| path.extension().is_some_and(|x| x == e);
        if path.is_dir() {
            copy(&path, &to);
        } else if is("kicad_pro") {
            // These settings are not read yet, so KiCad draws with its usual ones too.
            let usual = [
                ("page_layout_descr_file", "\"\""),
                ("text_offset_ratio", "0.15"),
                ("label_size_ratio", "0.375"),
                ("overbar_offset_ratio", "1.23"),
                ("pin_symbol_size", "25.0"),
                ("default_line_thickness", "6.0"),
                ("junction_size_choice", "3"),
            ];
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            let line = |l: &str| {
                let set = usual
                    .iter()
                    .find(|u| l.trim_start().starts_with(&format!("\"{}\":", u.0)));
                let end = if l.trim_end().ends_with(',') { "," } else { "" };
                set.map_or(l.to_owned(), |(name, value)| format!("\"{name}\": {value}{end}"))
            };
            let joined = text.lines().map(line).collect::<Vec<_>>().join("\n");
            std::fs::write(&to, joined).unwrap();
        } else if is("kicad_sch") || is("kicad_sym") {
            std::fs::copy(&path, &to).unwrap();
        }
    }
}

/// How dark KiCad's drawing is at each pixel, from 0 to 1.
fn theirs(svg: &Path, scale: f64, size: [u32; 2]) -> Option<Vec<f32>> {
    let tree = usvg::Tree::from_data(&std::fs::read(svg).ok()?, &Default::default(), &Default::default()).ok()?;
    let mut picture = tiny_skia::Pixmap::new(size[0], size[1])?;
    picture.fill(tiny_skia::Color::WHITE);
    // The page is in millimetres, and the reader makes 96 pixels of each inch.
    let scale = (scale * 25.4 / 96.0) as f32;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut picture.as_mut(),
    );
    Some(picture.pixels().iter().map(|p| 1.0 - p.red() as f32 / 255.0).collect())
}

/// The same of ours, with every colour made black.
fn ours(gpu: &mut gpu::Gpu, scene: SheetScene, scale: f64, size: [u32; 2]) -> Vec<f32> {
    let page = scene.page;
    let sheet = gpu.upload_sheet(scene);
    let mut view = SheetView::new(Camera {
        centre: [size[0] as f64 / 2.0 / scale * 1e6, size[1] as f64 / 2.0 / scale * 1e6],
        ..Camera::fit(page, size, 0.0, false)
    });
    view.camera.scale = scale / 1e6;
    let (ink, none) = (rgb(0), rgb(0xffffff));
    view.theme = Arc::new(SheetTheme {
        ground: none,
        grid: none,
        frame: ink,
        zone: ink,
        ink,
        quiet: ink,
        graphic: ink,
        line: ink,
        body: none,
        wire: ink,
        bus: ink,
        supply: ink,
        earth: ink,
        gold: ink,
        error: ink,
        warning: ink,
        action: ink,
        added: ink,
    });
    let picture = gpu.draw_sheet(&sheet, &view, size);
    picture
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| 1.0 - p[0] as f32 / 255.0)
        .collect()
}

/// Black and white has no colours of one's own, and nothing that is faded.
fn plain(s: &mut Schematic) {
    let shape = |s: &mut SchShape| {
        s.colour = None;
        if matches!(s.fill, SchFill::Colour(_)) {
            s.fill = SchFill::Background;
        }
    };
    for sheet in Arc::make_mut(&mut s.sheets) {
        let sheet = Arc::make_mut(sheet);
        Arc::make_mut(&mut sheet.shapes).iter_mut().for_each(shape);
        Arc::make_mut(&mut sheet.wires).iter_mut().for_each(|w| w.colour = None);
    }
}

struct Share {
    name: String,
    all: f64,
    inked: f64,
}

/// Every sheet of one project.
fn project(gpu: &mut gpu::Gpu, name: &str, top: &Path, out: &mut Vec<Share>) {
    let flat = name.replace('/', "~");
    let mut folder = top.with_extension("svgs");
    if let Some(kept) = std::env::var_os("KICAD_SVGS") {
        folder = PathBuf::from(kept).join(&flat);
    }
    if !folder.exists() {
        std::fs::create_dir_all(&folder).unwrap();
        let args = ["sch", "export", "svg", "-b", "-n", "--default-font", "KiCad Font", "-o"];
        kicad(&[&args[..], &[folder.to_str().unwrap(), top.to_str().unwrap()]].concat());
    }
    let Ok(read) = ecad_kicad::load_schematic(top) else {
        println!("{name}: not read");
        return;
    };
    let mut schematic = read.schematic;
    plain(&mut schematic);
    let nets = Arc::new(Nets::build(&schematic));
    let stem = top.file_stem().unwrap().to_string_lossy().into_owned();
    for i in 0..schematic.instances.len() {
        let path = Page::new(&schematic, i).unwrap().path();
        let path = path.trim_end_matches('/');
        let svg = folder.join(format!("{stem}{}.svg", path.replace('/', "-")));
        let style = SheetStyle {
            lettering: Lettering::KiCad,
            ..Default::default()
        };
        let scene = SheetScene::styled(&schematic, i, &nets, style).unwrap();
        let (w, h) = (scene.page.max.x as f64 / 1e6, scene.page.max.y as f64 / 1e6);
        let scale = (8000.0 / w.max(h)).min(20.0);
        let size = [w, h].map(|l| (l * scale).ceil() as u32);
        let Some(b) = theirs(&svg, scale, size) else {
            println!("{name} {path}/: no drawing from KiCad at {}", svg.display());
            continue;
        };
        let a = ours(gpu, scene, scale, size);
        let off = a.iter().zip(&b).filter(|(a, b)| (*a - *b).abs() > 0.5).count() as f64;
        let ink = a.iter().zip(&b).filter(|(a, b)| a.max(**b) > 0.5).count().max(1) as f64;
        let all = off / a.len() as f64;
        println!("{:.4} % {:.2} % {name} {path}/", all * 100.0, off / ink * 100.0);
        if let Some(to) = std::env::var_os("PICTURES") {
            let pixel = |(a, b): (&f32, &f32)| [1.0 - b, 1.0 - a.max(*b), 1.0 - a, 1.0].map(|v| (v * 255.0) as u8);
            let data = a.iter().zip(&b).flat_map(pixel).collect();
            let file = format!("{flat}{}.png", path.replace('/', "~"));
            gpu::Picture { size, data }.save(&Path::new(&to).join(file));
        }
        out.push(Share {
            name: format!("{name} {path}/"),
            all,
            inked: off / ink,
        });
    }
}

#[test]
#[ignore = "needs KiCad"]
fn small_sheets_look_as_in_kicad() {
    let mut gpu = gpu::Gpu::open().expect("no graphics card");
    let mut out = vec![];
    for (name, text) in sheets::all() {
        let folder = Folder::new("small-sheet");
        project(&mut gpu, name, &sheets::write(&folder, &text), &mut out);
    }
    for s in out {
        assert!(s.all < 0.001, "{}: {:.3} %", s.name, s.all * 100.0);
    }
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn real_sheets_look_as_in_kicad() {
    let mut gpu = gpu::Gpu::open().expect("no graphics card");
    let roots = [corpus().join("demos"), corpus().join("qa/data")];
    let mut tops = files(&roots, |n| n.ends_with(".kicad_sch"));
    tops.retain(|p| p.with_extension("kicad_pro").exists());
    if let Ok(only) = std::env::var("ONLY") {
        tops.retain(|p| p.to_string_lossy().contains(&only));
    }
    let mut out = vec![];
    for top in &tops {
        let name = top.strip_prefix(corpus()).unwrap().with_extension("");
        let folder = Folder::new("sheets");
        copy(top.parent().unwrap(), &folder.0);
        let here = folder.0.join(top.file_name().unwrap());
        project(&mut gpu, &name.display().to_string(), &here, &mut out);
    }
    out.sort_by(|a, b| b.all.total_cmp(&a.all));
    println!("the most, as a share of all pixels and of those with anything on them");
    for s in out.iter().take(30) {
        println!("{:.4} % {:.2} % {}", s.all * 100.0, s.inked * 100.0, s.name);
    }
    let middle = out.get(out.len() / 2).map_or(0.0, |s| s.all);
    println!("{} sheets, the middle one {:.4} %", out.len(), middle * 100.0);
    // Text in outline fonts, other functions of a pin and parts that are not fitted make up the most of what is left.
    assert!(out.first().is_some_and(|s| s.all < 0.015) && middle < 0.0005);
}
