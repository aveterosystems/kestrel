//! Draws the results of a simulation on small boards: on the copper they belong to, and as glass over the board.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::*;
use gpu::{Picture, compare, with_gpu};
use small::{board, view};

#[path = "support/gpu.rs"]
mod gpu;
#[path = "support/reader.rs"]
#[allow(dead_code)]
mod reader;
#[path = "support/small.rs"]
mod small;

/// Even squares of 1 mm over a rectangle, with a value for each place.
fn squares(w: u32, h: u32, value: impl Fn(f64, f64) -> f64) -> Vec<Square> {
    let one = |i: u32| {
        let (x, y) = (f64::from(i % w), f64::from(i / w));
        let at = |dx: f64, dy: f64| value((x + dx) / f64::from(w), (y + dy) / f64::from(h)) as f32;
        Square {
            min: [x * 1e6, y * 1e6],
            side: 1e6,
            values: [at(0., 0.), at(1., 0.), at(0., 1.), at(1., 1.)],
        }
    };
    (0..w * h).map(one).collect()
}

#[test]
fn results_show_only_on_the_copper_they_belong_to() {
    let size = [400, 200];
    let items = r#"(gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        (segment (start 2 5) (end 38 5) (width 4) (layer "F.Cu") (net 1))
        (segment (start 2 15) (end 38 15) (width 4) (layer "B.Cu") (net 1))
        (segment (start 2 10) (end 38 10) (width 2) (layer "F.Cu") (net 2))
        (footprint "x" (layer "F.Cu") (at 0 0)
          (pad "1" smd custom (at 30 15) (size 1 1) (layers "F.Cu") (net 1 "GND") (options (clearance outline) (anchor circle))
            (primitives (gr_poly (pts (xy -1 -2) (xy 1 -2) (xy 1 2) (xy -1 2)) (width 0) (fill yes)))))"#;
    with_gpu(|gpu| {
        let scene = gpu.upload(Scene::build(&board(items)));
        let across = || squares(40, 20, |x, _| x);
        let layers = vec![(LayerId(0), Through::Nets, across())];
        let mut v = view(&scene.scene, size, false);
        v.names = false;
        v.part_names = false;
        let plain = gpu.draw(&scene, &v, size);
        v.painting = Some(Arc::new(scene.scene.paint(&[NetId(1)], layers, 0.0)));
        let picture = gpu.draw(&scene, &v, size);
        let at = |p: &Picture, x: f64, y: f64| {
            let [x, y] = v.camera.to_pixel(Point::mm(x, y), size).map(|v| v as usize);
            let i = (y * size[0] as usize + x) * 4;
            [0, 1, 2].map(|k| f32::from(p.data[i + k]) / 255.0)
        };
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 0.02);
        for (x, wanted) in [(10.0, RAMP[1]), (20.0, RAMP[2]), (30.0, RAMP[3])] {
            let is = at(&picture, x, 5.0);
            assert!(
                near(is, [wanted[0], wanted[1], wanted[2]]),
                "{is:?} at {x} is not {wanted:?}"
            );
        }
        assert!(
            near(at(&picture, 30.0, 16.5), at(&picture, 30.0, 5.0)),
            "a pad of an odd shape"
        );
        // Results can bring colours of their own.
        let turned = std::array::from_fn(|i| RAMP[4 - i]);
        let layers = vec![(LayerId(0), Through::Nets, across())];
        let plan = scene.scene.paint(&[NetId(1)], layers, 0.0).in_colours(turned);
        let mut other = v.clone();
        other.painting = Some(Arc::new(plan));
        let is = at(&gpu.draw(&scene, &other, size), 10.0, 5.0);
        assert!(near(is, [RAMP[3][0], RAMP[3][1], RAMP[3][2]]), "{is:?}");
        // The other net, and the same net on a layer without results, are only dimmed.
        for y in [10.0, 15.0] {
            let (was, is) = (at(&plain, 20.0, y), at(&picture, 20.0, y));
            let bare = v.theme.board;
            let wanted = [0, 1, 2].map(|k| was[k] + (bare[k] - was[k]) * 0.8);
            assert!(near(is, wanted), "{is:?} at {y} is not {wanted:?}");
        }
        // A layer that is hidden hides its results.
        v.active = LayerId(2);
        v.visible = [LayerId(2)].into_iter().collect();
        assert!(!near(
            at(&gpu.draw(&scene, &v, size), 20.0, 5.0),
            [RAMP[2][0], RAMP[2][1], RAMP[2][2]]
        ));

        // Temperature covers the board and stops at its edge, with a line every fifth of the way.
        let mut v = view(&scene.scene, size, false);
        let warm = squares(44, 22, |x, y| 1.0 - ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt());
        let layers = vec![(LayerId(0), Through::Board, warm)];
        v.painting = Some(Arc::new(scene.scene.paint(&[], layers, 0.2)));
        compare("heat", &gpu.draw(&scene, &v, size));
    });
}

#[test]
fn results_can_let_the_board_through() {
    let size = [400, 200];
    let items = r#"(gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        (segment (start 2 5) (end 38 5) (width 4) (layer "F.Cu") (net 1))"#;
    with_gpu(|gpu| {
        let scene = gpu.upload(Scene::build(&board(items)));
        let mut v = view(&scene.scene, size, false);
        v.names = false;
        let ends = [[0.0, 0.0, 1.0, 1.0], [1.0, 0.0, 0.0, 1.0]];
        let clear = [0.5, 0.5, 0.5, 0.0];
        let ramp = [ends[0], ends[0], clear, ends[1], ends[1]];
        let painted = |value: f64| Some(Arc::new(scene.scene.paint_over(squares(40, 20, |_, _| value), ramp)));
        let middle = |p: &Picture| {
            let [x, y] = v.camera.to_pixel(Point::mm(20.0, 5.0), size).map(|v| v as usize);
            let i = (y * size[0] as usize + x) * 4;
            [0, 1, 2].map(|k| f32::from(p.data[i + k]) / 255.0)
        };
        let mut seen = vec![];
        // On whichever layer is the active one.
        for (layer, value) in [(0, 0.0), (0, 0.5), (0, 1.0), (2, 1.0)] {
            let mut v = v.clone();
            (v.active, v.painting) = (LayerId(layer), painted(value));
            seen.push(middle(&gpu.draw(&scene, &v, size)));
        }
        let [low, none, high, below] = seen[..] else {
            unreachable!()
        };
        assert!(low[2] > 0.85 && low[0] < 0.15, "{low:?}");
        assert!(
            high[0] > 0.85 && high[2] < 0.15 && below[0] > 0.85,
            "{high:?} {below:?}"
        );
        // Halfway to clear, a colour still has its own hue and no grey in it.
        let half = {
            let mut v = v.clone();
            v.painting = painted(0.375);
            middle(&gpu.draw(&scene, &v, size))
        };
        let wanted = std::array::from_fn::<f32, 3, _>(|k| (none[k] + low[k]) / 2.0);
        assert!(
            (0..3).all(|k| (half[k] - wanted[k]).abs() < 0.03),
            "{half:?} for {wanted:?}"
        );
        // A net stays lit below them.
        v.light = Some(Arc::new(scene.scene.light(&[NetId(1)], None)));
        let lit = middle(&gpu.draw(&scene, &v, size));
        v.painting = painted(0.5);
        assert_eq!(middle(&gpu.draw(&scene, &v, size)), lit);
        (v.light, v.painting) = (None, None);
        // The copper is still there where there is nothing to show, but steps back.
        let (plain, bare) = (middle(&gpu.draw(&scene, &v, size)), v.theme.board);
        for k in 0..3 {
            let wanted = plain[k] + (bare[k] - plain[k]) * 0.8;
            assert!((none[k] - wanted).abs() < 0.02, "{none:?} for {plain:?}");
        }
    });
}
