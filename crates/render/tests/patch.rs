//! What has changed since a scene was made has to look, and to be found, as in a scene made anew.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::*;
use gpu::{Picture, with_gpu};

#[path = "support/gpu.rs"]
mod gpu;
#[path = "support/reader.rs"]
#[allow(dead_code)]
mod reader;

const SIZE: [u32; 2] = [400, 260];
const BY: Point = Point::new(4_100_000, 3_300_000);

fn board() -> Board {
    reader::parse_board(
        r#"(kicad_pcb (version 20241229)
        (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (1 "F.Mask" user)
          (25 "Edge.Cuts" user) (35 "F.Fab" user))
        (net 0 "") (net 1 "GND") (net 2 "~{RST}")
        (gr_rect (start 0 0) (end 40 26) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        (gr_line (start 3 24) (end 12 24) (stroke (width 0.3) (type solid)) (layer "F.SilkS"))
        (gr_line (start 12 24) (end 20 22) (stroke (width 0.3) (type solid)) (layer "F.SilkS"))
        (footprint "R" (layer "F.Cu") (at 8 8 30)
          (property "Reference" "R1" (at 0 -3 30) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))
          (fp_line (start -3 -2) (end 3 -2) (stroke (width 0.2) (type solid)) (layer "F.SilkS"))
          (pad "1" smd rect (at -2 0 30) (size 2 3) (layers "F.Cu" "F.Mask") (net 1 "GND"))
          (pad "2" thru_hole circle (at 2 0 30) (size 3 3) (drill 1.4) (layers "*.Cu") (net 2 "~{RST}")))
        (footprint "R" (layer "F.Cu") (at 28 10)
          (property "Reference" "R2" (at 0 -3) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))
          (pad "1" smd rect (at -2 0) (size 2 3) (layers "F.Cu" "F.Mask") (net 1 "GND"))
          (pad "2" smd rect (at 2 0) (size 2 3) (layers "F.Cu" "F.Mask") (net 2 "~{RST}")))
        (segment (start 8 16) (end 24 16) (width 1.5) (layer "F.Cu") (net 2))
        (segment (start 4 4) (end 24 20) (width 0.8) (layer "B.Cu") (net 1))
        (via (at 22 5) (size 3) (drill 1.5) (layers "F.Cu" "B.Cu") (net 1))
        (via blind (at 34 20) (size 3) (drill 1.2) (layers "F.Cu" "In1.Cu") (net 2))
        (zone (net 1) (net_name "GND") (layer "F.Cu") (polygon (pts (xy 20 12) (xy 38 12) (xy 38 24) (xy 20 24)))
          (filled_polygon (layer "F.Cu") (pts (xy 20 12) (xy 38 12) (xy 38 24) (xy 20 24)))))"#,
    )
}

/// The board after a part, a track, a via and a drawing have moved.
fn moved(board: &Board) -> Board {
    let mut out = board.clone();
    Arc::make_mut(&mut Arc::make_mut(&mut out.footprints)[0]).place.at = board.footprints[0].place.at + BY;
    let track = &mut Arc::make_mut(&mut out.tracks)[0];
    if let TrackShape::Line { start, end } = track.shape {
        track.shape = TrackShape::Line {
            start: start + BY,
            end: end + BY,
        };
    }
    Arc::make_mut(&mut out.vias)[1].at = board.vias[1].at - BY;
    if let ShapeKind::Line { start, .. } = &mut Arc::make_mut(&mut out.shapes)[1].kind {
        *start = *start - Point::new(0, 6_000_000);
    }
    out
}

const PART: [Item; 2] = [Item::Footprint(0), Item::Track(0)];
const REST: [Item; 2] = [Item::Via(1), Item::Shape(1)];

/// How many pixels are far from what they should be.
fn off(one: &Picture, other: &Picture) -> usize {
    let far = |(a, b): (&[u8; 4], &[u8; 4])| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 24);
    let pairs = one.data.as_chunks().0.iter().zip(other.data.as_chunks().0);
    pairs.filter(|&pair| far(pair)).count()
}

fn view(board: &Board) -> View {
    let area = Rect::around([Point::ZERO, Point::new(40_000_000, 26_000_000)]);
    let mut view = View::new(board, Camera::fit(area, SIZE, 6.0, false));
    view.mode = LayerMode::All;
    view
}

#[test]
fn a_patched_scene_looks_as_one_made_anew() {
    with_gpu(|gpu| {
        let (old, new) = (board(), moved(&board()));
        let still = gpu.upload(Scene::build(&old));
        let whole = gpu.upload(Scene::build(&new));
        let mut v = view(&old);
        v.selected = Arc::new(PART.to_vec());
        let (before, after) = (gpu.draw(&still, &v, SIZE), gpu.draw(&whole, &v, SIZE));
        assert!(off(&before, &after) > 4_000);

        let all = [PART, REST].concat();
        let upload = |patch: Patch| GpuPatch::new(&gpu.device, &gpu.queue, Arc::new(patch)).unwrap();
        // Everything is where it belongs.
        let dropped = upload(Patch::new(&still.scene, &new, &all, &all, &[]));
        // The part and its track are on their way, and drawn from the board as it was.
        let mut half = new.clone();
        (half.footprints, half.tracks) = (old.footprints.clone(), old.tracks.clone());
        let dragged = upload(Patch::new(&still.scene, &half, &all, &REST, &PART));
        for (patch, by) in [(dropped, Point::ZERO), (dragged, BY)] {
            (v.patch, v.moved) = (Some(Arc::new(patch)), by);
            let picture = gpu.draw(&still, &v, SIZE);
            assert!(off(&picture, &after) < 40, "{} pixels differ", off(&picture, &after));
        }
    });
}

#[test]
fn what_is_gone_is_neither_drawn_nor_found() {
    let old = board();
    let scene = Scene::build(&old);
    let mut new = old.clone();
    Arc::make_mut(&mut new.footprints).remove(0);
    let patch = Patch::new(&scene, &new, &[Item::Footprint(0)], &[], &[]);
    let now = |item| match item {
        Item::Footprint(0) => None,
        Item::Footprint(n) => Some(Item::Footprint(n - 1)),
        _ => Some(item),
    };
    let v = view(&old);
    let [gone, kept] = [0, 1].map(|n: usize| old.footprints[n].place.apply(old.footprints[n].pads[0].at));
    assert_eq!(scene.pick(&v, gone, 1.0)[0], Item::Pad(0, 0));
    assert!(
        !patch
            .pick(&scene, now, &v, gone, 1.0)
            .iter()
            .any(|i| matches!(i, Item::Pad(..)))
    );
    assert_eq!(patch.pick(&scene, now, &v, kept, 1.0)[0], Item::Pad(0, 0));
}

#[test]
fn what_moved_is_found_in_its_new_place_alone() {
    let (old, new) = (board(), moved(&board()));
    let scene = Scene::build(&old);
    let all = [PART, REST].concat();
    let patch = Patch::new(&scene, &new, &all, &all, &[]);
    let v = view(&old);
    let found = |at| patch.pick(&scene, Some, &v, at, 1.0).first().copied();
    assert_eq!(found(new.vias[1].at), Some(Item::Via(1)));
    assert_ne!(found(old.vias[1].at), Some(Item::Via(1)));
    let everything = Rect::around([Point::new(-1, -1), Point::new(41_000_000, 41_000_000)]);
    let boxed = patch.pick_box(&scene, Some, &v, everything, false);
    assert_eq!(boxed, Scene::build(&new).pick_box(&v, everything, false));
}

#[test]
fn connections_follow_what_is_moved() {
    with_gpu(|gpu| {
        let scene = gpu.upload(Scene::build(&board()));
        let mut v = view(&scene.scene.board);
        let [still, pulled] = [Point::mm(30.0, 20.0), Point::mm(6.0, 7.0)];
        let mut draw = |line: Option<Point>, by| {
            let ends = |end| Pulled {
                net: NetId(1),
                ends: [(still, false), (end, true)],
            };
            v.ratsnest = Arc::new(Ratsnest::default().with_pulled(line.map(ends).into_iter().collect()));
            v.pulled = by;
            gpu.draw(&scene, &v, SIZE)
        };
        let none = draw(None, Point::ZERO);
        let there = draw(Some(pulled + BY), Point::ZERO);
        assert!(off(&none, &there) > 200);
        assert_eq!(off(&draw(Some(pulled), BY), &there), 0);
        assert!(off(&draw(Some(pulled), Point::ZERO), &there) > 200);
    });
}

#[test]
fn what_fades_away_is_no_trouble_over_a_board_without_its_areas() {
    with_gpu(|gpu| {
        let old = gpu.upload(Scene::build(&board()));
        let mut without = board();
        without.zones = Default::default();
        let new = gpu.upload(Scene::build(&without));
        let top = without.layer("F.Cu").unwrap();
        let light = Arc::new(old.scene.light(&[NetId(1)], None));
        let results = Arc::new(old.scene.paint(&[NetId(1)], vec![(top, Through::Nets, vec![])], 0.0));
        for (light, painting) in [(Some(light), None), (None, Some(results))] {
            let mut v = view(&without);
            (v.light, v.painting) = (light, painting);
            for time in [0.0, 1.0] {
                v.time = Some(time);
                gpu.draw(&old, &v, SIZE);
            }
            (v.light, v.painting, v.time) = (None, None, Some(1.02));
            let fading = gpu.draw(&new, &v, SIZE);
            v.time = Some(9.0);
            assert!(off(&fading, &gpu.draw(&new, &v, SIZE)) > 200);
        }
    });
}
