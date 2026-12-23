//! Draws small boards and compares them with the stored pictures in `tests/pictures`.
//!
//! `PICTURES=write cargo test -p ecad-render --test pictures` stores new ones. Look at them before committing.
//! Without a graphics card these tests say so and pass.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use ecad_model::*;
use ecad_render::*;
use gpu::{Gpu, Picture};

#[path = "support/gpu.rs"]
mod gpu;
#[path = "support/reader.rs"]
#[allow(dead_code)]
mod reader;

const LAYERS: &str = r#"(layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (13 "F.Paste" user)
    (5 "F.SilkS" user) (7 "B.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user) (35 "F.Fab" user) (31 "F.CrtYd" user) (39 "User.1" user))"#;

fn board(items: &str) -> Board {
    let nets = r#"(net 0 "") (net 1 "GND") (net 2 "~{RST}")"#;
    reader::parse_board(&format!(
        r#"(kicad_pcb (version 20241229) {LAYERS} {nets} (title_block (rev "C")) {items})"#
    ))
}

/// One card for all tests, since some drivers dislike many at once.
fn with_gpu(f: impl FnOnce(&mut Gpu)) {
    static GPU: Mutex<Option<Option<Gpu>>> = Mutex::new(None);
    let mut gpu = GPU.lock().unwrap_or_else(PoisonError::into_inner);
    match gpu.get_or_insert_with(Gpu::open) {
        Some(gpu) => f(gpu),
        None => eprintln!("There is no graphics card here, so nothing was drawn."),
    }
}

fn view(scene: &Scene, size: [u32; 2], flipped: bool) -> View {
    View::new(&scene.board, Camera::fit(scene.outline, size, 6.0, flipped))
}

/// Cards round differently, so a pixel may differ a little anywhere, and a lot in a few places along edges.
fn compare(name: &str, new: &Picture) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/pictures")
        .join(name)
        .with_extension("png");
    if std::env::var("PICTURES").is_ok_and(|v| v == "write") {
        new.save(&path);
        return;
    }
    let old = Picture::load(&path).unwrap_or_else(|| panic!("{} is missing", path.display()));
    assert_eq!(old.size, new.size, "{name}");
    let far = |(a, b): (&[u8; 4], &[u8; 4])| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
    let all: Vec<u8> = old
        .data
        .as_chunks()
        .0
        .iter()
        .zip(new.data.as_chunks().0)
        .map(far)
        .collect();
    let share = |least: u8| all.iter().filter(|&&d| d > least).count() as f64 / all.len() as f64;
    if share(8) > 0.01 || share(48) > 0.001 {
        let out = std::env::temp_dir().join(format!("{name}.png"));
        new.save(&out);
        panic!(
            "{name}: {:.2}% of pixels differ, {:.2}% by a lot. The new one is {}",
            share(8) * 100.0,
            share(48) * 100.0,
            out.display()
        );
    }
}

fn check(name: &str, items: &str, size: [u32; 2], change: impl FnOnce(&Scene, &mut View)) {
    with_gpu(|gpu| {
        let scene = gpu.upload(Scene::build(&board(items)));
        let mut v = view(&scene.scene, size, false);
        change(&scene.scene, &mut v);
        compare(name, &gpu.draw(&scene, &v, size));
    });
}

const PADS: &str = r#"
    (gr_rect (start 0 0) (end 40 24) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (footprint "pads" (layer "F.Cu") (at 0 0)
      (pad "1" smd circle (at 4 4) (size 5 5) (layers "F.Cu"))
      (pad "2" smd rect (at 12 4 20) (size 6 3) (layers "F.Cu"))
      (pad "3" smd oval (at 20 4 90) (size 6 3) (layers "F.Cu"))
      (pad "4" smd roundrect (at 28 4) (size 6 5) (layers "F.Cu") (roundrect_rratio 0.25))
      (pad "5" smd roundrect (at 36 4) (size 6 5) (layers "F.Cu") (roundrect_rratio 0) (chamfer_ratio 0.3) (chamfer top_left bottom_right))
      (pad "6" smd trapezoid (at 4 12) (size 5 5) (rect_delta 0 2) (layers "F.Cu"))
      (pad "7" smd roundrect (at 12 12 30) (size 6 5) (layers "F.Cu") (roundrect_rratio 0.2) (chamfer_ratio 0.3) (chamfer top_right))
      (pad "8" smd custom (at 21 12) (size 1 1) (layers "F.Cu") (options (clearance outline) (anchor circle))
        (primitives (gr_poly (pts (xy -3 -3) (xy 3 -3) (xy 3 0) (xy 0 0) (xy 0 3) (xy -3 3)) (width 0.2) (fill yes))
          (gr_arc (start 1 3) (mid 2.4 2.4) (end 3 1) (width 0.6))))
      (pad "9" thru_hole circle (at 30 12) (size 5 5) (drill 2.5) (layers "*.Cu" "*.Mask"))
      (pad "10" thru_hole oval (at 37 12) (size 4 6) (drill oval 1.6 3.6) (layers "*.Cu" "*.Mask"))
      (pad "11" thru_hole rect (at 5 20 45) (size 4 4) (drill 1.5 (offset 0.6 0)) (layers "*.Cu" "*.Mask"))
      (pad "" np_thru_hole circle (at 14 20) (size 4 4) (drill 4) (layers "*.Cu" "*.Mask"))
      (pad "12" smd roundrect (at 24 20) (size 8 4) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.5) (solder_mask_margin 0.6) (solder_paste_margin -0.5))
      (pad "13" smd rect (at 35 20) (size 5 5) (layers "B.Cu")))"#;

#[test]
fn every_pad_shape() {
    check("pads", PADS, [320, 200], |_, v| v.names = false);
    check("pads-mask-and-paste", PADS, [320, 200], |scene, v| {
        v.names = false;
        v.visible = (0..scene.board.layers.len()).map(|i| LayerId(i as u8)).collect();
    });
}

#[test]
fn pads_seen_from_below() {
    check("pads-below", PADS, [320, 200], |scene, v| {
        *v = view(scene, [320, 200], true)
    });
}

const TRACKS: &str = r#"
    (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (segment (start 2 2) (end 14 2) (width 1) (layer "F.Cu") (net 1))
    (arc (start 14 2) (mid 17.5355 3.4645) (end 19 7) (width 1) (layer "F.Cu") (net 1))
    (segment (start 19 7) (end 19 14) (width 1) (layer "F.Cu") (net 1))
    (arc (start 24 10) (mid 31.242641 7) (end 24 4) (width 0.6) (layer "F.Cu") (net 2))
    (segment (start 4 6) (end 14 16) (width 0.4) (layer "In1.Cu") (net 2))
    (segment (start 14 6) (end 4 16) (width 1.4) (layer "B.Cu") (net 1))
    (via (at 19 14) (size 3) (drill 1.5) (layers "F.Cu" "B.Cu") (net 1))
    (via blind (at 33 5) (size 5) (drill 2) (layers "F.Cu" "In1.Cu") (net 1))
    (via buried (at 33 12) (size 5) (drill 2) (layers "In1.Cu" "In2.Cu") (net 1))
    (via micro (at 26 16) (size 4) (drill 1.6) (layers "In2.Cu" "B.Cu") (net 1))"#;

#[test]
fn arcs_vias_and_every_layer_mode() {
    let size = [320, 170];
    for (name, mode) in [
        ("tracks-all", LayerMode::All),
        ("tracks-dim", LayerMode::Dim(0.26)),
        ("tracks-only", LayerMode::Only),
    ] {
        check(name, TRACKS, size, |_, v| v.mode = mode);
    }
    check("tracks-below", TRACKS, size, |scene, v| *v = view(scene, size, true));
}

const TEXT: &str = r#"
    (gr_rect (start 0 0) (end 44 26) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (gr_text "Ωμ ~{RST}_{2}^{n} äg" (at 2 4 0) (layer "F.SilkS") (effects (font (size 3 3) (thickness 0.4)) (justify left)))
    (gr_text "Rev ${REVISION}" (at 14 10 0) (layer "F.SilkS" knockout) (effects (font (size 3 3) (thickness 0.5) (bold yes))))
    (gr_text "two\nlines" (at 40 14 90) (layer "F.SilkS") (effects (font (size 3 2.4) (thickness 0.3) (italic yes)) (justify right)))
    (gr_text "below" (at 14 16 0) (layer "B.SilkS") (effects (font (size 3 3) (thickness 0.3)) (justify mirror)))
    (footprint "x:y" (layer "F.Cu") (at 14 22 0)
      (property "Reference" "U7" (at 0 0 0) (layer "F.SilkS") (hide yes) (effects (font (size 1 1) (thickness 0.15))))
      (fp_text user "${REFERENCE}" (at 0 0 0) (layer "F.SilkS") (effects (font (size 4 4) (thickness 0.6)))))"#;

#[test]
fn text_of_every_kind() {
    check("text", TEXT, [360, 220], |scene, v| {
        v.visible.insert(LayerId(
            scene.board.layers.iter().position(|l| &*l.name == "B.SilkS").unwrap() as u8,
        ));
        v.mode = LayerMode::All;
    });
}

const SHAPES: &str = r#"
    (gr_rect (start 0 0) (end 40 24) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (gr_line (start 2 2) (end 20 2) (stroke (width 0.4) (type dash)) (layer "F.SilkS"))
    (gr_line (start 2 4) (end 20 4) (stroke (width 0.4) (type dot)) (layer "F.SilkS"))
    (gr_line (start 2 6) (end 20 6) (stroke (width 0.4) (type dash_dot)) (layer "F.SilkS"))
    (gr_circle (center 28 5) (end 32 5) (stroke (width 0.4) (type solid)) (fill solid) (layer "F.SilkS"))
    (gr_circle (center 36 5) (end 38 5) (stroke (width 0.3) (type dash)) (fill no) (layer "F.SilkS"))
    (gr_poly (pts (xy 2 9) (xy 12 9) (xy 7 14) (xy 12 20) (xy 2 20)) (stroke (width 0.3) (type solid)) (fill solid) (layer "F.SilkS"))
    (gr_curve (pts (xy 14 20) (xy 16 6) (xy 22 26) (xy 24 10)) (stroke (width 0.5) (type solid)) (layer "F.SilkS"))
    (gr_rect (start 26 11) (end 38 21) (stroke (width 0.2) (type solid)) (fill hatch) (layer "F.SilkS"))"#;

#[test]
fn shapes_and_line_styles() {
    check("shapes", SHAPES, [320, 200], |scene, v| {
        v.active = LayerId(scene.board.layers.iter().position(|l| &*l.name == "F.SilkS").unwrap() as u8);
    });
}

fn zone(net: u32, layer: &str, points: &str) -> String {
    format!(
        r#"(zone (net {net}) (net_name "") (layer "{layer}") (hatch edge 0.5) (polygon (pts {points})) (filled_polygon (layer "{layer}") (pts {points})))"#
    )
}

fn planes() -> String {
    let edge = r#"(gr_rect (start 0 0) (end 40 24) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))"#;
    // The first holds a hole joined to its outside by a cut, the way KiCad writes them.
    let first = zone(
        1,
        "F.Cu",
        "(xy 2 2) (xy 26 2) (xy 26 22) (xy 2 22) (xy 2 12) (xy 6 12) (xy 6 18) (xy 12 18) (xy 12 6) (xy 6 6) (xy 6 12) (xy 2 12)",
    );
    let second = zone(2, "F.Cu", "(xy 18 4) (xy 38 4) (xy 38 20) (xy 18 20)");
    let below = zone(1, "B.Cu", "(xy 10 1) (xy 30 1) (xy 30 23) (xy 10 23)");
    let keepout = r#"(zone (net 0) (net_name "") (layer "F.Cu") (hatch full 0.5) (keepout (tracks not_allowed) (vias not_allowed) (pads allowed) (copperpour allowed) (footprints allowed))
        (polygon (pts (xy 30 8) (xy 36 8) (xy 36 16) (xy 30 16))))"#;
    let track = r#"(segment (start 4 4) (end 36 20) (width 1) (layer "F.Cu") (net 1)) (segment (start 4 4) (end 36 12) (width 1) (layer "F.Cu") (net 1))
        (via (at 9 12) (size 3) (drill 1.4) (layers "F.Cu" "B.Cu") (net 1)) (via (at 28 16) (size 2) (drill 1) (layers "F.Cu" "B.Cu") (net 1))"#;
    [edge, &first, &second, &below, keepout, track].concat()
}

#[test]
fn overlaps_do_not_darken() {
    let size = [320, 200];
    check("areas", &planes(), size, |_, v| v.mode = LayerMode::All);
    with_gpu(|gpu| {
        let scene = gpu.upload(Scene::build(&board(&planes())));
        let mut v = view(&scene.scene, size, false);
        v.visible = LayerSet::default();
        let picture = gpu.draw(&scene, &v, size);
        let pixel = |x: f64, y: f64| {
            let [x, y] = v.camera.to_pixel(Point::mm(x, y), size).map(|v| v as usize);
            let at = (y * size[0] as usize + x) * 4;
            picture.data[at..at + 4].to_vec()
        };
        // In the first area, in the second, and where both lie.
        assert_eq!(pixel(16.0, 20.5), pixel(22.0, 18.5));
        assert_eq!(pixel(22.0, 18.5), pixel(28.0, 18.5));
        assert_ne!(pixel(22.0, 18.5), pixel(39.0, 18.5));
    });
}

#[test]
fn light_on_its_way_and_arrived() {
    let size = [320, 200];
    with_gpu(|gpu| {
        let scene = gpu.upload(Scene::build(&board(&planes())));
        let mut v = view(&scene.scene, size, false);
        v.light = Some(Arc::new(scene.scene.light(&[NetId(1)], Some(Point::mm(4.0, 4.0)))));
        v.time = Some(10.0);
        gpu.draw(&scene, &v, size);
        v.time = Some(10.35);
        compare("light-half-way", &gpu.draw(&scene, &v, size));
        v.time = None;
        compare("light", &gpu.draw(&scene, &v, size));
    });
}

#[test]
fn marks_grid_and_names() {
    let items = [
        PADS,
        r#"(segment (start 2 22.5) (end 34 22.5) (width 1.4) (layer "F.Cu") (net 2))"#,
    ]
    .concat();
    check("marks", &items, [480, 300], |_, v| {
        v.grid = Some(Grid {
            step: MM,
            origin: Point::ZERO,
            lines: false,
        });
        v.selected = Arc::new(vec![Item::Pad(0, 1), Item::Pad(0, 7), Item::Track(0)]);
        v.hovered = Some(Item::Pad(0, 3));
        v.ratsnest = Arc::new(vec![(Point::mm(4.0, 4.0), Point::mm(30.0, 12.0))]);
        v.marks = vec![
            Mark::Measure(Point::mm(12.0, 20.0), Point::mm(24.0, 16.0)),
            Mark::Box {
                area: Rect::around([Point::mm(25.0, 9.0), Point::mm(39.0, 23.0)]),
                touching: true,
            },
            Mark::Ring(Point::mm(4.0, 12.0), 3 * MM, Tone::Error),
        ];
    });
}

#[test]
fn lines_are_exact_at_the_closest_zoom_and_never_vanish_at_the_furthest() {
    with_gpu(|gpu| {
        // A slanted track 500 mm long, seen at 4 nm for each pixel.
        let b = board(r#"(segment (start -200 -100) (end 280 40) (width 0.0002) (layer "F.Cu") (net 0))"#);
        let scene = gpu.upload(Scene::build(&b));
        let size = [256, 256];
        let mut v = view(&scene.scene, size, false);
        v.mode = LayerMode::Only;
        // This place is on the middle line: 480 across for 140 down.
        v.camera = Camera {
            centre: [184e6, 12e6],
            scale: 0.25,
            flipped: false,
        };
        let red = |p: &Picture, x: usize, y: usize| p.data[(y * size[0] as usize + x) * 4];
        let p = gpu.draw(&scene, &v, size);
        // 200 nm is 50 pixels, or 52.08 straight down through the slant.
        for x in [0, 128, 255] {
            let middle = 128.0 + (x as f64 + 0.5 - 128.0) * 140.0 / 480.0;
            let covered: f64 = (0..256)
                .map(|y| {
                    (red(&p, x, y) as f64 - red(&p, x, 0).min(red(&p, x, 255)) as f64) / (0xe2 as f64 - 0x12 as f64)
                })
                .sum();
            let weighed: f64 = (0..256)
                .map(|y| (red(&p, x, y) as f64 - 0x12 as f64) / (0xe2 as f64 - 0x12 as f64) * (y as f64 + 0.5))
                .sum();
            assert!((covered - 52.08).abs() < 0.5, "{covered} pixels at {x}");
            assert!(
                (weighed / covered - middle).abs() < 0.5,
                "{} is not {middle}",
                weighed / covered
            );
        }
        // Far enough away that the track is a thousandth of a pixel wide, every column still has some of it.
        v.camera = Camera::fit(scene.scene.bounds, size, 0.0, false);
        let p = gpu.draw(&scene, &v, size);
        for x in 1..255 {
            let sum: i32 = (0..256).map(|y| red(&p, x, y) as i32 - 0x12).sum();
            assert!((60..130).contains(&sum), "{sum} at {x}");
        }
    });
}
