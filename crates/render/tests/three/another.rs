//! One board after another with the same renderer, as in the part browser.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::{Through, three::*};

use crate::{
    board::{board, ready_as},
    gpu::with_gpu,
};

#[test]
fn nothing_is_left_of_a_board_that_is_gone() {
    with_gpu(|gpu| {
        let size = [300, 200];
        let mut renderer = gpu.renderer_3d();
        for n in 0..12 {
            // Each board goes before the next is made, which may then lie in the same place in memory.
            let mut board = board();
            let can = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
            can.place.at = Point::new(mm([4., 8., 12.][n % 3]), mm(3.));
            let (scene, on_card) = ready_as(gpu, &board);
            let camera = Camera::fit(&scene.volume(), Face::Corner, size, 10., LENS);
            let view = View::new(&scene, camera);
            let after = gpu.draw_3d(&mut renderer, &on_card, &view, size);
            let alone = gpu.draw_3d(&mut gpu.renderer_3d(), &on_card, &view, size);
            assert!(after.data == alone.data, "board {n} shows something of the one before");
        }
    });
}

#[test]
fn what_fades_away_is_no_trouble_over_a_board_without_its_areas() {
    with_gpu(|gpu| {
        let size = [300, 200];
        let mut without = board();
        without.zones = Default::default();
        let [old, new] = [&board(), &without].map(|board| ready_as(gpu, board));
        let flat = &old.0.flat;
        let top = without.layer("F.Cu").unwrap();
        let light = Arc::new(flat.light(&[NetId(1)], None));
        let results = Arc::new(flat.paint(&[NetId(1)], vec![(top, Through::Nets, vec![])], 0.0));
        for (light, painting) in [(Some(light), None), (None, Some(results))] {
            let mut renderer = gpu.renderer_3d();
            let camera = Camera::fit(&old.0.volume(), Face::Corner, size, 10., LENS);
            let mut view = View::new(&old.0, camera);
            (view.light, view.painting) = (light, painting);
            for time in [0.0, 1.0] {
                view.time = Some(time);
                gpu.draw_3d(&mut renderer, &old.1, &view, size);
            }
            (view.light, view.painting, view.time) = (None, None, Some(1.02));
            gpu.draw_3d(&mut renderer, &new.1, &view, size);
        }
    });
}

#[test]
fn a_board_with_nothing_on_it_shows_nothing() {
    with_gpu(|gpu| {
        let size = [300, 200];
        let flat = Arc::new(ecad_render::Scene::build(&Board::default()));
        let scene = Arc::new(Scene::build(flat.clone()));
        let flat = Arc::new(ecad_render::GpuScene::new(&gpu.device, &gpu.queue, flat).unwrap());
        let on_card = GpuScene::new(&gpu.device, scene.clone(), flat);
        let view = View::new(&scene, Camera::fit(&scene.volume(), Face::Corner, size, 10., LENS));
        let shown = gpu.draw_3d(&mut gpu.renderer_3d(), &on_card, &view, size);
        assert!(shown.data.iter().all(|value| *value == 0));
    });
}
