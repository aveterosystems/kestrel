//! Small boards from their text, and the pictures that they are compared with.
#![allow(dead_code)]

use ecad_model::Board;
use ecad_render::{Camera, Scene, View};

use crate::{gpu, reader};

const LAYERS: &str = r#"(layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (13 "F.Paste" user)
    (5 "F.SilkS" user) (7 "B.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user) (35 "F.Fab" user) (31 "F.CrtYd" user) (39 "User.1" user))"#;

pub fn board(items: &str) -> Board {
    let nets = r#"(net 0 "") (net 1 "GND") (net 2 "~{RST}")"#;
    reader::parse_board(&format!(
        r#"(kicad_pcb (version 20241229) {LAYERS} {nets} (title_block (rev "C")) {items})"#
    ))
}

pub fn view(scene: &Scene, size: [u32; 2], flipped: bool) -> View {
    View::new(&scene.board, Camera::fit(scene.outline, size, 6.0, flipped))
}

pub fn check(name: &str, items: &str, size: [u32; 2], change: impl FnOnce(&Scene, &mut View)) {
    gpu::with_gpu(|gpu| {
        let scene = gpu.upload(Scene::build(&board(items)));
        let mut v = view(&scene.scene, size, false);
        change(&scene.scene, &mut v);
        gpu::compare(name, &gpu.draw(&scene, &v, size));
    });
}

pub const PADS: &str = r#"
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
