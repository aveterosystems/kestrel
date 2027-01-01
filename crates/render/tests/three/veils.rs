//! What stands in the air over the board: where it is, what hides it, and that it goes again.

use std::sync::Arc;

use ecad_render::{RAMP, three::*};

use crate::{
    board::{pixel, ready},
    gpu::with_gpu,
};

const SIZE: [u32; 2] = [800, 480];
/// Samples in a millimetre.
const FINE: f64 = 4.0;

pub struct Field {
    values: Vec<f32>,
}

/// Strongest over the middle of the board, and nothing 8 mm from there.
pub fn field() -> Field {
    let one = |i: usize| {
        let (x, y) = ((i % 81) as f64 / FINE, (i / 81) as f64 / FINE);
        (1.0 - (x - 10.0).hypot(y - 6.0) / 8.0).max(0.0) as f32
    };
    Field {
        values: (0..81 * 49).map(one).collect(),
    }
}

impl Field {
    pub fn sheet(&self, height: f64, below: bool) -> FieldSheet<'_> {
        FieldSheet {
            corner: [0.0; 2],
            step: 1e6 / FINE,
            columns: 81,
            values: &self.values,
            height,
            below,
            contour: 0.2,
        }
    }
}

pub fn doughnut() -> Doughnut {
    Doughnut {
        middle: [10e6, 6e6],
        axis: [0.2, 0.1, 1.0],
        radius: 14e6,
    }
}

fn differ(a: [i32; 3], b: [i32; 3]) -> i32 {
    (0..3).map(|k| (a[k] - b[k]).abs()).max().unwrap()
}

#[test]
fn a_field_lies_at_its_height_on_its_side_and_the_board_shows_through() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let mut renderer = gpu.renderer_3d();
        let samples = field();
        let [top, bottom] = scene.stack.lands().map(|z| z * 1e6);
        let mut v = View::new(&scene, Camera::fit(&scene.volume(), Face::Corner, SIZE, 60.0, LENS));
        v.camera.scale *= 0.6;
        let plain = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        v.veils = Some(Arc::new(Veils::new(&scene.flat, Some(samples.sheet(6e6, false)), None)));
        let over = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        let at = |x: f64, y: f64, z: f64, v: &View| {
            let p = v.camera.to_pixel([x * 1e6, y * 1e6, z], SIZE).unwrap();
            [p[0] as usize, p[1] as usize]
        };
        // Where it is strongest it has the last colour of the scale, but for what shows through.
        let [x, y] = at(10.0, 6.0, top + 6e6, &v);
        let hot = [0, 1, 2].map(|k| (RAMP[4][k] * 255.0) as i32);
        let [was, is] = [pixel(&plain, x, y), pixel(&over, x, y)];
        assert!(differ(is, hot) < 60 && differ(is, hot) > 3, "{was:?} {is:?} {hot:?}");
        // Where there is no field, nothing is drawn.
        let [x, y] = at(19.5, 0.5, top + 6e6, &v);
        assert_eq!(pixel(&plain, x, y), pixel(&over, x, y));

        // Under the board, seen from above, the board hides it.
        v.veils = Some(Arc::new(Veils::new(&scene.flat, Some(samples.sheet(2e6, true)), None)));
        let under = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        let [x, y] = at(10.0, 9.0, bottom - 2e6, &v);
        assert_eq!(pixel(&plain, x, y), pixel(&under, x, y));
        // With the layers apart it stays as far below the last of them.
        v.camera.look(0.4, 2.4, v.camera.centre);
        v.spread = 1e6;
        let apart = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        v.veils = None;
        let gone = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        let [x, y] = at(10.0, 6.0, bottom - 1.5e6 - 2e6, &v);
        assert!(differ(pixel(&apart, x, y), pixel(&gone, x, y)) > 40);
    });
}

#[test]
fn a_doughnut_round_the_board_is_not_cut_off() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let mut renderer = gpu.renderer_3d();
        let mut v = View::new(&scene, Camera::fit(&scene.volume(), Face::Front, SIZE, 60.0, LENS));
        v.camera.scale *= 0.35;
        let plain = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        let veils = Veils::new(&scene.flat, None, Some(doughnut()));
        let room = veils.volume;
        // Wider than it is high, by as much as a doughnut is.
        let [wide, high] = [0, 2].map(|k| room.max[k] - room.min[k]);
        assert!(wide > 26e6 && (13e6..18e6).contains(&high), "{wide} {high}");
        v.veils = Some(Arc::new(veils));
        let with = gpu.draw_3d(&mut renderer, &on_card, &v, SIZE);
        // Its rim shows at both ends, far past the board.
        for x in [room.min[0] + 1e6, room.max[0] - 1e6] {
            let z = if x < 10e6 { 0.2 * 14e6 } else { -0.2 * 14e6 };
            let p = v.camera.to_pixel([x, 6e6, z], SIZE).unwrap().map(|v| v as usize);
            assert!(differ(pixel(&plain, p[0], p[1]), pixel(&with, p[0], p[1])) > 8, "{x}");
        }
    });
}
