//! Picking and lighting, on small boards where the right answer can be worked out by hand.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::*;

#[path = "support/reader.rs"]
#[allow(dead_code)]
mod reader;

const LAYERS: &str = r#"(layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (3 "B.Mask" user) (25 "Edge.Cuts" user))"#;

fn board(items: &str) -> Board {
    let nets = r#"(net 0 "") (net 1 "A") (net 2 "B")"#;
    reader::parse_board(&format!("(kicad_pcb (version 20241229) {LAYERS} {nets} {items})"))
}

fn view(scene: &Scene) -> View {
    View::new(&scene.board, Camera::fit(scene.bounds, [1000, 1000], 0.0, false))
}

fn close(reach: f64, wanted: f64) {
    assert!((reach / 1e6 - wanted).abs() < 0.01, "{} is not {wanted}", reach / 1e6);
}

#[test]
fn light_follows_the_copper_and_not_the_air() {
    // Out along the top, through a via and back underneath: 10 + 10 mm, though the ends are 1 mm apart.
    let b = board(
        r#"(segment (start 0 0) (end 10 0) (width 0.2) (layer "F.Cu") (net 1))
           (via (at 10 0) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 1))
           (segment (start 10 0) (end 0 0) (width 0.2) (layer "B.Cu") (net 1))
           (segment (start 0 5) (end 90 5) (width 0.2) (layer "B.Cu") (net 2))"#,
    );
    let scene = Scene::build(&b);
    close(scene.light(&[NetId(1)], Some(Point::ZERO)).reach, 20.0);
    // From the middle of a track it goes both ways, so 4 mm is as far as the short way.
    close(scene.light(&[NetId(1)], Some(Point::mm(4.0, 0.0))).reach, 16.0);
    // Nothing breaks where there is nothing.
    assert_eq!(scene.light(&[NetId::NONE, NetId(99)], None).nets.len(), 2);
}

#[test]
fn light_goes_round_a_gap_in_a_plane() {
    // A U: the ends of its arms are 6 mm apart, but the copper goes 18 mm down and back.
    let zone = |points: &str| {
        format!(
            r#"(zone (net 1) (net_name "A") (layer "F.Cu") (hatch edge 0.5) (polygon (pts {points})) (filled_polygon (layer "F.Cu") (pts {points})))"#
        )
    };
    let u = zone("(xy 0 0) (xy 2 0) (xy 2 18) (xy 6 18) (xy 6 0) (xy 8 0) (xy 8 20) (xy 0 20)");
    let scene = Scene::build(&board(&u));
    let reach = scene.light(&[NetId(1)], Some(Point::mm(1.0, 0.5))).reach / 1e6;
    // Going by squares is up to 8% longer than the straightest way, which is 41.5 mm to the far corner.
    assert!((39.0..46.0).contains(&reach), "{reach}");
}

#[test]
fn a_click_finds_what_was_meant() {
    let b = board(
        r#"(footprint "x" (layer "F.Cu") (at 5 5)
             (property "Reference" "R1" (at 0 -3 0) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))
             (pad "1" smd rect (at 0 0) (size 2 2) (layers "F.Cu") (net 1 "A"))
             (pad "2" smd rect (at 8 0) (size 2 2) (layers "F.Cu") (net 2 "B")))
           (segment (start 5 5) (end 5 20) (width 0.2) (layer "F.Cu") (net 1))
           (segment (start 0 9) (end 20 9) (width 0.2) (layer "B.Cu") (net 2))
           (via (at 5 15) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 1))
           (zone (net 1) (net_name "A") (layer "B.Cu") (hatch edge 0.5) (polygon (pts (xy 0 0) (xy 30 0) (xy 30 30) (xy 0 30)))
             (filled_polygon (layer "B.Cu") (pts (xy 0 0) (xy 30 0) (xy 30 30) (xy 0 30))))"#,
    );
    let scene = Scene::build(&b);
    let mut v = view(&scene);
    let first = |v: &View, x, y| scene.pick(v, Point::mm(x, y), 3.0).first().copied();
    assert_eq!(first(&v, 5.0, 5.0), Some(Item::Pad(0, 0)));
    assert_eq!(first(&v, 9.0, 5.0), Some(Item::Footprint(0)));
    assert_eq!(first(&v, 5.0, 2.0), Some(Item::Property(0, 0)));
    assert_eq!(first(&v, 5.0, 15.0), Some(Item::Via(0)));
    assert_eq!(first(&v, 25.0, 25.0), Some(Item::Zone(0)));
    assert_eq!(first(&v, 50.0, 50.0), None);
    // Where two tracks cross, the one on the active layer.
    assert_eq!(first(&v, 5.0, 9.0), Some(Item::Track(0)));
    v.active = LayerId(b.layers.iter().position(|l| &*l.name == "B.Cu").unwrap() as u8);
    assert_eq!(first(&v, 5.0, 9.0), Some(Item::Track(1)));
    // The tolerance is in pixels: 3 of them reach a track 0.07 mm away here, and not one 1 mm away.
    assert!(3.0 / v.camera.scale > 0.05e6 && 3.0 / v.camera.scale < 0.5e6);
    assert_eq!(first(&v, 5.13, 12.0), Some(Item::Track(0)));
    assert_eq!(first(&v, 6.1, 12.0), Some(Item::Zone(0)));
    // Hidden things cannot be picked.
    v.visible = LayerSet::default();
    assert_eq!(first(&v, 5.0, 2.0), Some(Item::Zone(0)));
}

#[test]
fn a_click_on_the_edge_of_an_area_inside_a_part_finds_the_area() {
    // A keep-out has no fill, and this one lies wholly over a part, as KiCad lets one.
    let b = board(
        r#"(footprint "x" (layer "F.Cu") (at 5 5)
             (pad "1" smd rect (at 0 0) (size 2 2) (layers "F.Cu") (net 1 "A"))
             (pad "2" smd rect (at 8 0) (size 2 2) (layers "F.Cu") (net 2 "B")))
           (zone (net 0) (net_name "") (layer "F.Cu") (hatch edge 0.5)
             (keepout (tracks not_allowed) (vias not_allowed) (pads not_allowed) (copperpour not_allowed) (footprints allowed))
             (polygon (pts (xy 7 4.5) (xy 11 4.5) (xy 11 5.5) (xy 7 5.5))))"#,
    );
    let scene = Scene::build(&b);
    let v = view(&scene);
    let first = |x, y| scene.pick(&v, Point::mm(x, y), 3.0).first().copied();
    assert_eq!(first(9.0, 4.5), Some(Item::Zone(0)));
    assert_eq!(first(9.0, 4.52), Some(Item::Zone(0)));
    // Well inside it the part is still what is meant.
    assert_eq!(first(9.0, 5.0), Some(Item::Footprint(0)));
}

#[test]
fn a_click_on_the_edge_of_the_board_finds_the_outline_before_a_plane_that_ends_on_it() {
    let b = board(
        r#"(gr_rect (start 0 0) (end 40 25) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts"))
           (zone (net 1) (net_name "GND") (layer "F.Cu") (hatch edge 0.5) (fill yes)
             (polygon (pts (xy 0 0) (xy 40 0) (xy 40 25) (xy 0 25)))
             (filled_polygon (layer "F.Cu") (pts (xy 0.5 0.5) (xy 39.5 0.5) (xy 39.5 24.5) (xy 0.5 24.5))))"#,
    );
    let scene = Scene::build(&b);
    let v = view(&scene);
    let first = |x, y| scene.pick(&v, Point::mm(x, y), 3.0).first().copied();
    assert_eq!(first(20.0, 25.0), Some(Item::Shape(0)));
    assert_eq!(first(20.0, 25.1), Some(Item::Shape(0)));
    assert_eq!(first(20.0, 12.0), Some(Item::Zone(0)));
}

#[test]
fn a_box_takes_what_is_inside_or_what_it_touches() {
    let b = board(
        r#"(segment (start 0 0) (end 10 0) (width 0.2) (layer "F.Cu") (net 1))
           (segment (start 1 -5) (end 1 5) (width 0.2) (layer "F.Cu") (net 1))
           (segment (start 3 3) (end 20 20) (width 0.2) (layer "F.Cu") (net 1))"#,
    );
    let scene = Scene::build(&b);
    let v = view(&scene);
    let area = Rect::around([Point::mm(-1.0, -1.0), Point::mm(11.0, 1.0)]);
    assert_eq!(scene.pick_box(&v, area, false), [Item::Track(0)]);
    assert_eq!(scene.pick_box(&v, area, true), [Item::Track(0), Item::Track(1)]);
    // The corner of this one is inside the bounds of the slanted track, and far from its copper.
    let corner = Rect::around([Point::mm(15.0, 4.0), Point::mm(19.0, 8.0)]);
    assert_eq!(scene.pick_box(&v, corner, true), []);
}

#[test]
fn an_empty_or_broken_board_is_no_trouble() {
    let scene = Arc::new(Scene::build(&Board::default()));
    assert!(scene.pick(&view(&scene), Point::ZERO, 5.0).is_empty());
    // A part with nothing to see takes no room.
    let shown = r#"(segment (start 0 0) (end 4 0) (width 1) (layer "F.Cu") (net 1))"#;
    let bare = board(&format!(r#"{shown} (footprint "a:b" (layer "F.Cu") (at 90 90))"#));
    assert_eq!(Scene::build(&bare).outline, Scene::build(&board(shown)).outline);
    // Layers, nets and sizes that make no sense.
    let mut b = board(r#"(segment (start 0 0) (end 0 0) (width 0) (layer "F.Cu") (net 1))"#);
    let usual = b.tracks[0];
    let tracks = Arc::make_mut(&mut b.tracks);
    tracks.push(Track {
        layer: LayerId(250),
        net: NetId(9999),
        width: -5,
        ..usual
    });
    tracks.push(Track {
        shape: TrackShape::Line {
            start: Point::new(i64::MIN / 4, 0),
            end: Point::new(i64::MAX / 4, 0),
        },
        ..usual
    });
    let scene = Scene::build(&b);
    scene.light(&[NetId(1), NetId(9999)], None);
    scene.pick(&view(&scene), Point::ZERO, 5.0);
}

#[test]
fn an_area_in_a_part_is_where_the_file_says() {
    // Files give it by its place on the board, wherever the part is.
    let b = board(
        r#"(footprint "a:b" (layer "F.Cu") (at 50 50 90)
            (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu"))
            (zone (net 0) (layer "F.Cu") (hatch edge 0.5) (keepout (tracks not_allowed) (vias not_allowed)
                (pads allowed) (copperpour not_allowed) (footprints allowed))
                (polygon (pts (xy 48 49) (xy 52 49) (xy 52 53) (xy 48 53)))))"#,
    );
    let there = Rect {
        min: Point::mm(48.0, 49.0),
        max: Point::mm(52.0, 53.0),
    };
    assert_eq!(Item::PartZone(0, 0).bounds(&b), there);
    let drawn = Scene::build(&b).bounds;
    assert!(drawn.max.x < 60 * MM && drawn.max.y < 60 * MM, "{drawn:?}");
}
