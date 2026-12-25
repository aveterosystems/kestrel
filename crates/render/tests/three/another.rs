//! One board after another with the same renderer, as in the part browser.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::three::*;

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
