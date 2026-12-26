//! Copper and connections in the colours of their nets.
//!
//! `PICTURES=write cargo test -p ecad-render --test net_colours` stores new pictures. Look at them before committing.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::*;
use small::{board, view};

#[path = "support/gpu.rs"]
#[allow(dead_code)]
mod gpu;
#[path = "support/reader.rs"]
#[allow(dead_code)]
mod reader;
#[path = "support/small.rs"]
mod small;

/// Copper of every kind on four layers. GND is net 1 and RST is net 2.
const COPPER: &str = r#"
    (gr_rect (start 0 0) (end 40 24) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (segment (start 2 2) (end 14 2) (width 1) (layer "F.Cu") (net 1))
    (arc (start 14 2) (mid 17.5355 3.4645) (end 19 7) (width 1) (layer "F.Cu") (net 1))
    (segment (start 2 5) (end 14 5) (width 1) (layer "F.Cu") (net 2))
    (segment (start 2 8) (end 14 8) (width 1) (layer "F.Cu"))
    (segment (start 4 1) (end 14 13) (width 0.6) (layer "In1.Cu") (net 2))
    (segment (start 14 1) (end 4 13) (width 1.4) (layer "B.Cu") (net 1))
    (via (at 19 12) (size 3) (drill 1.5) (layers "F.Cu" "B.Cu") (net 1))
    (via blind (at 24 12) (size 3) (drill 1) (layers "F.Cu" "In1.Cu") (net 2))
    (footprint "pads" (layer "F.Cu") (at 0 0)
      (pad "1" smd rect (at 24 4) (size 5 4) (layers "F.Cu" "F.Mask") (net 1 "GND"))
      (pad "2" thru_hole circle (at 31 4) (size 5 5) (drill 2.5) (layers "*.Cu" "*.Mask") (net 2 "~{RST}"))
      (pad "3" smd custom (at 36 10) (size 1 1) (layers "F.Cu") (net 2 "~{RST}") (options (clearance outline) (anchor circle))
        (primitives (gr_poly (pts (xy -3 -3) (xy 3 -3) (xy 3 0) (xy 0 0) (xy 0 3) (xy -3 3)) (width 0.2) (fill yes)))))
    (zone (net 1) (net_name "GND") (layer "F.Cu") (polygon (pts (xy 2 15) (xy 38 15) (xy 38 22) (xy 2 22)))
      (filled_polygon (layer "F.Cu") (pts (xy 2 15) (xy 38 15) (xy 38 22) (xy 2 22))))"#;

const SIZE: [u32; 2] = [400, 240];
const ORANGE: u32 = 0xff7a1a;

fn colours(of: [Option<u32>; 3], on_copper: bool) -> Option<NetColours> {
    let of = Arc::new(of.to_vec());
    Some(NetColours { of, on_copper })
}

#[test]
fn copper_takes_the_colours_of_its_nets() {
    let own = colours([None, Some(ORANGE), Some(0x46c8f0)], true);
    small::check("net-colours", COPPER, SIZE, |_, v| {
        v.net_colours = own.clone();
        v.mode = LayerMode::All;
    });
    small::check("net-colours-dim", COPPER, SIZE, |scene, v| {
        v.net_colours = own.clone();
        v.theme = Arc::new(Theme::light(&scene.board));
    });
    small::check("net-colours-lit", COPPER, SIZE, |scene, v| {
        v.net_colours = own.clone();
        v.light = Some(Arc::new(scene.light(&[NetId(1)], None)));
    });
}

/// Without a colour, and with colours for connections alone, every pixel of copper is as it always was.
#[test]
fn nothing_changes_without_colours() {
    gpu::with_gpu(|gpu| {
        let scene = gpu.upload(Scene::build(&board(COPPER)));
        for light in [false, true] {
            let mut draw = |net_colours: Option<NetColours>| {
                let mut v = view(&scene.scene, SIZE, false);
                v.net_colours = net_colours;
                v.light = light.then(|| Arc::new(scene.scene.light(&[NetId(1)], None)));
                gpu.draw(&scene, &v, SIZE).data
            };
            let plain = draw(None);
            assert!(plain == draw(colours([None; 3], true)), "lit: {light}");
            assert!(
                plain == draw(colours([None, Some(ORANGE), None], false)),
                "lit: {light}"
            );
            assert!(plain != draw(colours([None, Some(ORANGE), None], true)), "lit: {light}");
            assert!(plain == draw(None), "lit: {light}");
        }
    });
}

/// A result has colours that mean something, so the copper under it keeps those of its layers.
#[test]
fn copper_under_a_result_keeps_its_colours() {
    gpu::with_gpu(|gpu| {
        let scene = gpu.upload(Scene::build(&board(COPPER)));
        let mut draw = |net_colours: Option<NetColours>| {
            let mut v = view(&scene.scene, SIZE, false);
            v.net_colours = net_colours;
            v.painting = Some(Arc::new(scene.scene.paint(&[NetId(1)], vec![], 0.0)));
            gpu.draw(&scene, &v, SIZE).data
        };
        assert!(draw(None) == draw(colours([None, Some(ORANGE), Some(ORANGE)], true)));
    });
}

/// Connections take the colours in both modes, and only those of the nets that have one.
#[test]
fn connections_take_the_colours_of_their_nets() {
    let lines = vec![
        (NetId(1), Point::mm(4.0, 11.0), Point::mm(36.0, 13.0)),
        (NetId(2), Point::mm(4.0, 13.0), Point::mm(36.0, 11.0)),
    ];
    small::check("net-colours-ratsnest", COPPER, SIZE, |_, v| {
        v.ratsnest = Arc::new(Ratsnest::new(lines));
        v.net_colours = colours([None, Some(ORANGE), None], false);
    });
}
