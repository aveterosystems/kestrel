//! Straight down, 3D shows everything where 2D does.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::three::*;

use crate::{
    board::{pixel, ready},
    gpu::{Picture, with_gpu},
};

#[test]
fn straight_down_everything_is_where_the_2d_canvas_draws_it() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let board = &scene.flat.board;
        let size = [600, 400];
        // Only printing, so that both pictures show the same thing on something even.
        let silk = board.layer("F.SilkS").unwrap();
        let only: LayerSet = [silk].into_iter().collect();
        let mut renderer = gpu.renderer_3d();
        for lens in [0.0, LENS] {
            let camera = ecad_render::Camera {
                centre: [9.37e6, 2.11e6],
                scale: 8.13e-5,
                flipped: false,
            };
            let flat = gpu.upload(ecad_render::Scene::build(board));
            let mut two = ecad_render::View::new(board, camera);
            (two.visible, two.active, two.names) = (only, silk, false);
            // As white as the printing in 3D.
            Arc::make_mut(&mut two.theme).layers[silk.0 as usize] = [1.0; 4];
            let two = gpu.draw(&flat, &two, size);
            let mut three = View::new(&scene, Camera::over(&camera, scene.faces()[0], lens));
            (three.visible, three.parts) = (only, 0.0);
            let three = gpu.draw_3d(&mut renderer, &on_card, &three, size);
            // The middle of the letters, and how many pixels they have. 2D mixes colours as they are written, 3D as light.
            let letters = |p: &Picture, power: f64, view: &str| {
                let value = |x: usize, y: usize| (pixel(p, x, y)[2] as f64 / 255.0).powf(power);
                let [plain, white] = [value(100, 250), value(207, 150)];
                assert!(
                    white - plain > 0.1,
                    "{} drew no letters in {view}: {white} on {plain}",
                    gpu.name
                );
                let mut sum = [0.0; 3];
                for (x, y) in (60..280).flat_map(|y| (0..size[0] as usize).map(move |x| (x, y))) {
                    let w = (value(x, y) - plain) / (white - plain);
                    // The board is not lit quite evenly in 3D.
                    let w = ((w - 0.1) / 0.8).clamp(0.0, 1.0);
                    sum = [sum[0] + w, sum[1] + w * x as f64, sum[2] + w * y as f64];
                }
                [sum[0], sum[1] / sum[0], sum[2] / sum[0]]
            };
            let (a, b) = (letters(&two, 1.0, "2D"), letters(&three, 2.2, "3D"));
            assert!(a[0] > 10_000.0 && (a[0] / b[0] - 1.0).abs() < 0.02, "{a:?} {b:?}");
            assert!((a[1] - b[1]).abs() < 0.1 && (a[2] - b[2]).abs() < 0.1, "{a:?} {b:?}");
        }
    });
}
