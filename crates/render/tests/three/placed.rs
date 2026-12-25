//! Parts that are marked "Do not place" are not there, or see-through when asked for.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::{Item, three::*};

use crate::{
    board::{board, pixel, ready_as},
    gpu::with_gpu,
};

fn part(board: &mut Board, n: usize) -> &mut Footprint {
    Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[n])
}

#[test]
fn a_part_that_is_not_placed_leaves_its_pads_bare_until_asked_for() {
    with_gpu(|gpu| {
        let size = [420, 280];
        let mut renderer = gpu.renderer_3d();
        let mut fitted = board();
        // The two parts have the same model, so that they are drawn together where both are placed.
        let models = fitted.footprints[0].models.clone();
        part(&mut fitted, 1).models = models;
        let mut marked = fitted.clone();
        part(&mut marked, 0).flags.do_not_fit = true;
        // What it must look like: the board without the model at all.
        let mut bare = fitted.clone();
        part(&mut bare, 0).models = Default::default();
        let mut draw = |board, face, not_placed, lit: bool| {
            let (scene, on_card) = ready_as(gpu, board);
            let mut view = View::new(&scene, Camera::fit(&scene.volume(), face, size, 24.0, LENS));
            view.not_placed = not_placed;
            if lit {
                view.selected = Arc::new(vec![Item::Footprint(0)]);
            }
            let above = view.camera.to_pixel([4e6, 3e6, 3.8e6], size).unwrap();
            let hit = on_card.pick(&view, above, size, 0.0);
            (
                gpu.draw_3d(&mut renderer, &on_card, &view, size),
                above,
                hit.map(|hit| hit.item),
            )
        };
        for face in [Face::Corner, Face::Bottom] {
            for lit in [false, true] {
                let (is, ..) = draw(&marked, face, false, lit);
                let (wanted, ..) = draw(&bare, face, false, lit);
                assert!(is.data == wanted.data, "{face:?}, selected: {lit}");
            }
        }
        let (solid, at, on_top) = draw(&fitted, Face::Corner, true, false);
        let (none, _, bare) = draw(&marked, Face::Corner, false, false);
        let (ghost, _, through) = draw(&marked, Face::Corner, true, false);
        assert_eq!(on_top, Some(Some(Item::Footprint(0))));
        assert!(bare != on_top && through == bare, "{bare:?} {through:?}");
        let [solid, none, ghost] = [solid, none, ghost].map(|p| pixel(&p, at[0] as usize, at[1] as usize));
        let far = |a: [i32; 3], b: [i32; 3]| a.iter().zip(b).map(|(a, b)| (a - b).abs()).max().unwrap();
        assert!(
            far(ghost, none) > 8 && far(ghost, solid) > 8,
            "{solid:?} {none:?} {ghost:?}"
        );
        assert!(far(ghost, none) < far(solid, none), "{solid:?} {none:?} {ghost:?}");
    });
}
