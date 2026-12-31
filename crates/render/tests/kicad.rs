//! Compares real boards with what KiCad itself draws, layer by layer.
//!
//! Needs the corpus from `scripts/corpus.sh` and `kicad-cli`, whose place `$KICAD_CLI` can give.
//! `cargo test --release -p ecad-render --test kicad -- --ignored --nocapture` prints how much differs.

use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

use ecad_model::*;
use ecad_render::*;
use resvg::{tiny_skia, usvg};

#[path = "support/gpu.rs"]
mod gpu;
#[path = "support/reader.rs"]
#[allow(dead_code)]
mod reader;

const WIDTH: u32 = 3000;

/// A board, its layers, and the largest share of pixels that may differ.
const BOARDS: [(&str, &[&str], f64); 7] = [
    (
        "demos/video/video.kicad_pcb",
        &["F.Cu", "B.Cu", "F.SilkS", "F.Mask"],
        0.002,
    ),
    // Its lettering is in FreeMono. KiCad swaps that where it is not installed, and we use the outlines in the file.
    (
        "demos/tiny_tapeout/tinytapeout-demo.kicad_pcb",
        &["F.Cu", "In1.Cu", "B.Cu", "F.SilkS", "B.SilkS", "F.Mask", "F.Paste"],
        0.008,
    ),
    (
        "demos/cm5_minima/CM5_MINIMA_3.kicad_pcb",
        &["F.Cu", "B.Cu", "F.SilkS", "F.Fab"],
        0.002,
    ),
    (
        "demos/openair-max/One-Air-Max.kicad_pcb",
        &["F.Cu", "B.Cu", "F.SilkS"],
        0.002,
    ),
    (
        "demos/jetson-agx-thor-baseboard/jetson-agx-thor-baseboard.kicad_pcb",
        &["F.Cu", "In4.Cu", "F.SilkS", "F.Fab", "User.9"],
        0.002,
    ),
    (
        "demos/vme-wren/vme-wren.kicad_pcb",
        &["F.Cu", "In2.Cu", "B.Cu", "F.SilkS"],
        0.002,
    ),
    ("qa/data/pcbnew/issue24649.kicad_pcb", &["F.Cu", "F.SilkS"], 0.002),
];

fn kicad_cli() -> PathBuf {
    let usual = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
    std::env::var_os("KICAD_CLI").map_or_else(
        || {
            if Path::new(usual).exists() {
                usual.into()
            } else {
                "kicad-cli".into()
            }
        },
        PathBuf::from,
    )
}

/// KiCad's drawing of one layer as strengths from 0 to 1, over the same place as `camera` sees.
fn theirs(board: &Path, layer: &str, camera: &Camera, size: [u32; 2]) -> Vec<f32> {
    let out = board.with_extension(format!("{layer}.svg"));
    let run = Command::new(kicad_cli())
        .args([
            "pcb",
            "export",
            "svg",
            "--mode-single",
            "--page-size-mode",
            "0",
            "--exclude-drawing-sheet",
        ])
        .args(["--black-and-white", "--drill-shape-opt", "0", "-l", layer, "-o"])
        .args([&out, board])
        .output()
        .expect("kicad-cli does not run");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let tree = usvg::Tree::from_data(&std::fs::read(&out).unwrap(), &Default::default(), &Default::default()).unwrap();
    let mut picture = tiny_skia::Pixmap::new(size[0], size[1]).unwrap();
    picture.fill(tiny_skia::Color::WHITE);
    // The page has the board's own millimetres, and the reader makes 96 pixels of each inch.
    let scale = (camera.scale * 1e6 * 25.4 / 96.0) as f32;
    let at = |i: usize| (size[i] as f64 / 2.0 - camera.centre[i] * camera.scale) as f32;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, at(0), at(1)),
        &mut picture.as_mut(),
    );
    picture.pixels().iter().map(|p| 1.0 - p.red() as f32 / 255.0).collect()
}

/// The same from us: one layer in white, with nothing else.
fn ours(gpu: &mut gpu::Gpu, scene: &GpuScene, layer: LayerId, camera: Camera, size: [u32; 2]) -> Vec<f32> {
    let board = &scene.scene.board;
    let mut view = View::new(board, camera);
    let (white, black) = (rgb(0xffffff), rgb(0));
    let edge = |l: &Layer| if l.kind == LayerKind::Edge { [0.0; 4] } else { white };
    view.theme = Arc::new(Theme {
        // KiCad draws holes on every layer or on none, so they are left out.
        hole: [0.0; 4],
        via_hole: [0.0; 4],
        ground: [0.0; 4],
        board: black,
        via_rim: [0.0; 4],
        ring: white,
        via: Some(white),
        faint: black,
        layers: board.layers.iter().map(edge).collect(),
        ..Theme::dark(board)
    });
    view.active = layer;
    view.mode = LayerMode::Only;
    view.exact = true;
    view.strengths = Strengths {
        areas: 1.0,
        outlines: 0.0,
        ..Default::default()
    };
    (view.names, view.part_names) = (false, false);
    gpu.draw(scene, &view, size)
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[0] as f32 / 255.0)
        .collect()
}

#[test]
#[ignore = "needs the corpus and kicad-cli"]
fn real_boards_look_as_in_kicad() {
    let corpus = std::env::var_os("ECAD_CORPUS").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"),
        PathBuf::from,
    );
    let mut gpu = gpu::Gpu::open().expect("no graphics card");
    // KiCad may write beside a board, so it only ever sees a copy.
    let work = std::env::temp_dir().join(format!("ecad-compare-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    println!("pixels that differ by more than half, as a share of all and of those with anything on them");
    let mut over = vec![];
    for (path, layers, limit) in BOARDS {
        let from = corpus.join("kicad").join(path);
        let to = work.join(from.file_name().unwrap());
        std::fs::copy(&from, &to).unwrap();
        let board = reader::read(&to);
        let scene = gpu.upload(Scene::build(&board));
        let area = scene.scene.outline;
        let (w, h) = ((area.max.x - area.min.x) as f64, (area.max.y - area.min.y) as f64);
        let size = [WIDTH, (WIDTH as f64 * h / w) as u32];
        let camera = Camera::fit(area, size, 0.0, false);
        for name in layers {
            let layer = LayerId(board.layers.iter().position(|l| &*l.name == *name).expect(name) as u8);
            let (a, b) = (
                ours(&mut gpu, &scene, layer, camera, size),
                theirs(&to, name, &camera, size),
            );
            let wrong = a.iter().zip(&b).filter(|(a, b)| (*a - *b).abs() > 0.5).count() as f64;
            let drawn = b.iter().filter(|b| **b > 0.5).count().max(1) as f64;
            let share = wrong / a.len() as f64;
            println!(
                "{:<28} {name:<8} {:.3}%  {:.2}%",
                to.file_stem().unwrap().to_string_lossy(),
                share * 100.0,
                wrong / drawn * 100.0
            );
            if share > limit {
                over.push(format!("{path} {name}"));
            }
            // Red is only ours, green only theirs.
            let data = a
                .iter()
                .zip(&b)
                .flat_map(|(a, b)| [*a, *b, a.min(*b), 1.0].map(|v| (v * 255.0) as u8))
                .collect();
            gpu::Picture { size, data }.save(&to.with_extension(format!("{name}.png")));
        }
    }
    println!("the pictures are in {}", work.display());
    assert!(over.is_empty(), "too much differs in {over:?}");
}
