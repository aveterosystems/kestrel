//! Results have the colours of their scale and of the 2D canvas, from any side and while they come and go.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::{Item, LayerMode, Painting, RAMP, Through, three::*};

use crate::{
    board::{pixel, ready, squares},
    gpu::with_gpu,
};

const SIZE: [u32; 2] = [800, 480];

fn near(a: [i32; 3], b: [i32; 3], by: i32) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= by)
}

/// A colour of the scale, from zero to 255.
fn ramp(i: usize) -> [i32; 3] {
    [0, 1, 2].map(|k| (RAMP[i][k] * 255.0).round() as i32)
}

/// From left to right on the top, and from right to left on the first inner layer.
fn across(scene: &Scene) -> Arc<Painting> {
    let [top, inner] = ["F.Cu", "In1.Cu"].map(|name| scene.flat.board.layer(name).unwrap());
    let layers = vec![
        (top, Through::Nets, squares(|x, _| x)),
        (inner, Through::Nets, squares(|x, _| 1.0 - x)),
    ];
    Arc::new(scene.flat.paint(&[NetId(1)], layers, 0.0))
}

/// The pixel over a place on a layer.
fn over(scene: &Scene, view: &View, layer: LayerId, x: f64, y: f64) -> [usize; 2] {
    let z = scene.height_of(layer, view.spread).unwrap();
    let p = view.camera.to_pixel([x * 1e6, y * 1e6, z], SIZE).unwrap();
    [p[0] as usize, p[1] as usize]
}

/// Whether a place, in halves of a millimetre, is away from holes, their rings and the cut-out.
fn clear(x: i32, y: i32) -> bool {
    let hole = [(10., 9., 0.8), (9., 5., 1.1), (12., 5., 0.8)]
        .iter()
        .any(|h| (x as f64 / 2.0 - h.0).hypot(y as f64 / 2.0 - h.1) < h.2);
    !hole && !((29..=37).contains(&x) && (1..=7).contains(&y))
}

#[test]
fn straight_on_they_look_as_on_the_2d_canvas() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let board = &scene.flat.board;
        let [top, bottom] = ["F.Cu", "B.Cu"].map(|name| board.layer(name).unwrap());
        let flat = ecad_render::GpuScene::new(&gpu.device, &gpu.queue, scene.flat.clone()).unwrap();
        let mut renderer = gpu.renderer_3d();
        let slope = || squares(|x, y| x * 0.8 + y * 0.2);
        let warm = |by: f64| squares(move |x, y| by - ((x - 0.4).powi(2) + (y - 0.6).powi(2)).sqrt());
        let heat = |l| vec![(l, Through::Board, warm(0.9)), (l, Through::Copper, warm(1.0))];
        let on_net = |l| (l, true, vec![(l, Through::Nets, slope())], 3);
        // In 2D a tenth of what lies below shows through temperature, and for copper alone that is its own colour.
        for (l, on_plane, layers, by) in [
            on_net(top),
            on_net(bottom),
            (top, false, heat(top), 3),
            (bottom, false, heat(bottom), 3),
            (top, true, vec![(top, Through::Copper, slope())], 26),
        ] {
            let nets: &[NetId] = if layers[0].1 == Through::Nets { &[NetId(1)] } else { &[] };
            let painting = Some(Arc::new(scene.flat.paint(nets, layers, 0.0)));
            let below = l == bottom;
            let camera = ecad_render::Camera {
                centre: [10e6, 6e6],
                scale: 3.6e-5,
                flipped: below,
            };
            let mut two = ecad_render::View::new(board, camera);
            (two.visible, two.active, two.names) = ([l].into_iter().collect(), l, false);
            two.part_names = false;
            two.painting = painting.clone();
            let two_d = gpu.draw(&flat, &two, SIZE);
            let mut three = View::new(&scene, Camera::over(&camera, scene.faces()[below as usize], 0.0));
            (three.visible, three.parts, three.active) = (two.visible, 0.0, l);
            three.painting = painting;
            for mode in [LayerMode::All, LayerMode::Only] {
                three.mode = mode;
                let three_d = gpu.draw_3d(&mut renderer, &on_card, &three, SIZE);
                // All of the plane, or with heat all of the board, but for holes, their rings and the edges of copper.
                let rows = if on_plane { 15..22 } else { 1..22 };
                for (x, y) in rows
                    .flat_map(|y| (3..37).map(move |x| (x, y)))
                    .filter(|p| clear(p.0, p.1))
                {
                    let p = Point::mm(x as f64 / 2.0 + 0.13, y as f64 / 2.0 + 0.13);
                    let [px, py] = camera.to_pixel(p, SIZE).map(|v| v as usize);
                    let (a, b) = (pixel(&two_d, px, py), pixel(&three_d, px, py));
                    assert!(near(a, b, by), "{mode:?} {p:?} in 2D {a:?}, in 3D {b:?}");
                }
            }
        }
    });
}

#[test]
fn at_an_angle_they_have_the_colours_of_the_scale() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let [top, inner, bottom] = ["F.Cu", "In1.Cu", "B.Cu"].map(|name| scene.flat.board.layer(name).unwrap());
        let mut renderer = gpu.renderer_3d();
        // At an angle, pulled apart or not, and with parts, a quarter of the way is still the second colour.
        let mut v = View::new(&scene, Camera::fit(&scene.volume(), Face::Corner, SIZE, 20.0, LENS));
        v.painting = Some(across(&scene));
        for spread in [0.0, 1e6] {
            v.spread = spread;
            let p = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
            for i in 1..4 {
                let [x, y] = over(&scene, &v, top, i as f64 * 5.0, 10.0);
                assert!(near(pixel(&p, x, y), ramp(i), 3), "{:?} {:?}", pixel(&p, x, y), ramp(i));
            }
        }
        // Results can bring colours of their own.
        let turned = std::array::from_fn(|i| RAMP[4 - i]);
        let layers = vec![(top, Through::Nets, squares(|x, _| x))];
        v.painting = Some(Arc::new(scene.flat.paint(&[NetId(1)], layers, 0.0).in_colours(turned)));
        let p = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        let [x, y] = over(&scene, &v, top, 5.0, 10.0);
        assert!(near(pixel(&p, x, y), ramp(3), 3), "{:?}", pixel(&p, x, y));
        v.painting = Some(across(&scene));
        // The part has turned to glass: the pad below it, which is of the net, can be seen and picked.
        v.spread = 0.0;
        let p = over(&scene, &v, top, 5.2, 3.0);
        let hit = on_card.pick(&v, p.map(|v| v as f64 + 0.5), SIZE, 0.0).unwrap();
        assert_eq!(hit.item, Some(Item::Pad(0, 1)));

        // One layer alone shows its own results, and one without any shows none.
        v.mode = LayerMode::Only;
        v.active = inner;
        let p = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        let [x, y] = over(&scene, &v, inner, 5.0, 10.0);
        assert!(near(pixel(&p, x, y), ramp(3), 3), "{:?}", pixel(&p, x, y));
        v.active = bottom;
        let p = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        assert!(!near(pixel(&p, x, y), ramp(3), 40), "{:?}", pixel(&p, x, y));
    });
}

#[test]
fn they_come_and_go_softly_and_change_at_once() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let top = scene.flat.board.layer("F.Cu").unwrap();
        let mut renderer = gpu.renderer_3d();
        let mut v = View::new(&scene, Camera::fit(&scene.volume(), Face::Corner, SIZE, 20.0, LENS));
        // It comes softly, another takes its place at once, and it leaves nothing behind.
        v.time = Some(0.0);
        let plain = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        let [x, y] = over(&scene, &v, top, 5.0, 10.0);
        let mut later = |painting, time| {
            (v.painting, v.time) = (painting, Some(time));
            pixel(&gpu.draw_3d(&mut renderer, &on_card, &v, SIZE), x, y)
        };
        let first = Some(across(&scene));
        let coming = later(first.clone(), 0.02);
        assert!(
            !near(coming, ramp(1), 8) && !near(coming, pixel(&plain, x, y), 8),
            "{coming:?}"
        );
        assert!(near(later(first, 1.0), ramp(1), 3));
        let turned = vec![(top, Through::Nets, squares(|x, _| 1.0 - x))];
        let turned = Some(Arc::new(scene.flat.paint(&[NetId(1)], turned, 0.0)));
        let turned = later(turned, 1.001);
        assert!(near(turned, ramp(3), 3), "{turned:?}");
        let going = later(None, 1.02);
        assert!(!near(going, pixel(&plain, x, y), 8), "{going:?}");
        assert_eq!(later(None, 3.0), pixel(&plain, x, y));
    });
}

#[test]
fn they_can_let_the_board_through() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let top = scene.flat.board.layer("F.Cu").unwrap();
        let mut renderer = gpu.renderer_3d();
        let mut v = View::new(&scene, Camera::fit(&scene.volume(), Face::Corner, SIZE, 20.0, LENS));
        (v.parts, v.active) = (0.0, top);
        let ends = [[0.0, 0.0, 1.0, 1.0], [1.0, 0.0, 0.0, 1.0]];
        let ramp = [ends[0], ends[0], [0.5, 0.5, 0.5, 0.0], ends[1], ends[1]];
        // On the plane, and beside it where there is only laminate.
        let places = [(5.0, 10.0), (5.0, 5.0)].map(|(x, y)| over(&scene, &v, top, x, y));
        let mut seen = |value: f64| {
            v.painting = Some(Arc::new(scene.flat.paint_over(squares(|_, _| value), ramp)));
            let p = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
            places.map(|[x, y]| pixel(&p, x, y))
        };
        let (low, none, high) = (seen(0.0), seen(0.5), seen(1.0));
        // A tenth of the board shows through anything that covers all of it.
        for k in 0..2 {
            assert!(
                near(low[k], [0, 0, 255], 26) && near(high[k], [255, 0, 0], 26),
                "{low:?} {high:?}"
            );
        }
        assert!(!near(none[0], none[1], 8), "{none:?}");
    });
}
