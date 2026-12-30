//! What makes a board easier to read than its exact shapes would, and the ways of seeing past its front layer.

#[path = "support/gpu.rs"]
mod gpu;
#[path = "support/reader.rs"]
#[allow(dead_code)]
mod reader;
#[path = "support/small.rs"]
mod small;

use std::sync::Arc;

use ecad_model::NetId;
use ecad_render::*;
use small::{PADS, board, check, view};

/// Pads long and short, a via, a small pad with a hole, areas on two layers, and printing.
const NAMED: &str = r#"
    (gr_rect (start 0 0) (end 16 10) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (footprint "named" (layer "F.Cu") (at 0 0)
      (pad "1" smd roundrect (at 3 1.5) (size 4 1) (layers "F.Cu") (roundrect_rratio 0.25) (net 1 "GND"))
      (pad "2" smd roundrect (at 3 4) (size 2.4 2.2) (layers "F.Cu") (roundrect_rratio 0.25) (net 2 "~{RST}"))
      (pad "3" smd roundrect (at 1.5 7.5) (size 1 4) (layers "F.Cu") (roundrect_rratio 0.25) (net 1 "GND"))
      (pad "4" smd rect (at 7 3) (size 3 3) (layers "F.Cu") (net 1 "GND"))
      (pad "4" thru_hole circle (at 6.2 2.2) (size 0.6 0.6) (drill 0.3) (layers "*.Cu") (net 1 "GND"))
      (pad "4" thru_hole circle (at 7.8 3.8) (size 0.6 0.6) (drill 0.3) (layers "*.Cu") (net 1 "GND"))
      (fp_line (start 5 1) (end 9 1) (stroke (width 0.3) (type solid)) (layer "F.SilkS"))
      (fp_line (start 5 5) (end 9 5) (stroke (width 0.3) (type solid)) (layer "F.SilkS")))
    (segment (start 3 9) (end 15 9) (width 0.6) (layer "In1.Cu") (net 2))
    (segment (start 12 1) (end 15 7) (width 0.6) (layer "B.Cu") (net 2))
    (segment (start 11 7) (end 14 7) (width 0.6) (layer "F.Cu") (net 1))
    (via (at 11 7) (size 2) (drill 0.7) (layers "F.Cu" "B.Cu") (net 1))
    (zone (net 1) (net_name "GND") (layer "F.Cu") (polygon (pts (xy 9 2) (xy 15 2) (xy 15 9.5) (xy 9 9.5)))
      (filled_polygon (layer "F.Cu") (pts (xy 9 2) (xy 15 2) (xy 15 9.5) (xy 9 9.5))))"#;
const SIZE: [u32; 2] = [640, 400];

#[test]
fn rounded_pads_are_square_unless_shapes_are_exact() {
    check("pads-exact", PADS, [320, 200], |_, v| {
        (v.names, v.exact) = (false, true)
    });
}

#[test]
fn names_have_a_line_or_two_and_vias_say_their_layers() {
    check("names", NAMED, SIZE, |_, _| {});
    check("names-light", NAMED, SIZE, |scene, v| {
        v.theme = Arc::new(Theme::light(&scene.board));
    });
}

/// How much of a row across a printed line shows it.
fn printed(gpu: &mut gpu::Gpu, exact: bool, scale: f64) -> f64 {
    let scene = gpu.upload(Scene::build(&board(NAMED)));
    let mut v = view(&scene.scene, [64, 64], false);
    (v.camera.centre, v.camera.scale) = ([5.2e6, 5e6], scale);
    (v.exact, v.names) = (exact, false);
    let picture = gpu.draw(&scene, &v, [64, 64]);
    let column: Vec<f64> = (0..64).map(|y| f64::from(picture.data[(y * 64 + 32) * 4])).collect();
    let (least, most) = column.iter().fold((f64::MAX, 0f64), |(a, b), &v| (a.min(v), b.max(v)));
    column.iter().map(|v| (v - least) / (most - least)).sum::<f64>() / (0.3e6 * scale)
}

#[test]
fn printed_lines_are_thin_from_afar_and_true_close_up() {
    gpu::with_gpu(|gpu| {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.05, "{a} is not {b}");
        near(printed(gpu, false, 20e-6), 0.65);
        near(printed(gpu, true, 20e-6), 1.0);
        near(printed(gpu, false, 120e-6), 1.0);
    });
}

#[test]
fn other_layers_go_grey_or_take_one_tone() {
    for (name, mode) in [
        ("layers-grey", LayerMode::Grey(0.26)),
        ("layers-mono", LayerMode::Mono(0.26)),
    ] {
        check(name, NAMED, SIZE, |_, v| v.mode = mode);
    }
}

#[test]
fn what_is_under_the_front_layer_shows_through_it() {
    check("see-through", NAMED, SIZE, |_, v| v.front = 0.6);
}

/// The rest loses its colour, and the lit net keeps its own.
#[test]
fn the_rest_of_the_board_goes_grey_beside_a_lit_net() {
    check("rest-grey", NAMED, SIZE, |scene, v| {
        v.light = Some(Arc::new(scene.light(&[NetId(2)], None)));
        v.rest = Rest { grey: true, by: 0.4 };
        v.traced = vec![NetId(2)];
    });
}

#[test]
fn a_line_goes_round_a_whole_net() {
    check("traced", NAMED, SIZE, |_, v| {
        (v.traced, v.hovered) = (vec![NetId(1)], Some(Item::Via(0)));
    });
}

#[test]
fn parts_can_do_without_their_name() {
    gpu::with_gpu(|gpu| {
        let named = NAMED.replacen(
            "(at 0 0)",
            r#"(at 0 0) (uuid "one") (property "Reference" "U1" (at 0 0) (layer "F.Fab"))"#,
            1,
        );
        let scene = gpu.upload(Scene::build(&board(&named)));
        let mut draw = |change: &dyn Fn(&mut View)| {
            let mut v = view(&scene.scene, SIZE, false);
            change(&mut v);
            gpu.draw(&scene, &v, SIZE).data
        };
        let none = draw(&|v| v.part_names = false);
        assert!(draw(&|_| {}) != none);
        assert!(draw(&|v| v.unnamed = Arc::new(["other".into()].into())) != none);
        assert!(draw(&|v| v.unnamed = Arc::new(["one".into()].into())) == none);
    });
}
