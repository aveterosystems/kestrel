//! A cut shows every layer at its depth, and lit copper in gold.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::three::*;

use crate::{
    board::{pixel, ready},
    gpu::with_gpu,
};

#[test]
fn a_cut_shows_every_layer_at_its_depth() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let size = [900, 720];
        // From the front, 400 pixels to the millimetre, through the middle of the via.
        let mut camera = Camera::fit(&scene.volume(), Face::Front, size, 0.0, 0.0);
        camera.scale = 4e-4;
        camera.centre = [10.4e6, 9e6, 0.0];
        let mut view = View::new(&scene, camera);
        view.cut = Some(Cut {
            axis: Axis::Y,
            at: mm(9.0),
        });
        let p = gpu.draw_3d(&mut gpu.renderer_3d(), &on_card, &view, size);
        // Copper is much redder than laminate, mask or shadow.
        let copper = |x: usize, y: usize| {
            let [r, g, _] = pixel(&p, x, y);
            r > 120 && r * 10 > g * 13
        };
        let runs = |x: usize| {
            let mut out: Vec<[f64; 2]> = vec![];
            for y in 1..size[1] as usize {
                match (copper(x, y - 1), copper(x, y)) {
                    (false, true) => out.push([360.0 - y as f64, 0.0].map(|v| v / 400.0)),
                    (true, false) => {
                        if let Some(l) = out.last_mut() {
                            l[1] = (360.0 - y as f64) / 400.0;
                        }
                    }
                    _ => {}
                }
            }
            out
        };
        // Laminate with inner copper is 1.5 mm thick, and its middle is at zero.
        let want = [[0.8, 0.75], [0.55, 0.51], [-0.41, -0.45], [-0.75, -0.8]];
        let got = runs(700);
        assert_eq!(got.len(), 4, "{got:?}");
        for (a, b) in got.iter().zip(want) {
            assert!((a[0] - b[0]).abs() < 0.004 && (a[1] - b[1]).abs() < 0.004, "{got:?}");
        }
        // Half way down only the barrel is copper: 25 um on both sides of a hole 0.5 mm wide.
        let across: Vec<usize> = (0..size[0] as usize).filter(|x| copper(*x, 360)).collect();
        let edges: Vec<f64> = across
            .iter()
            .enumerate()
            .filter(|(i, x)| *i == 0 || across[i - 1] + 1 != **x)
            .map(|(_, x)| (*x as f64 - 450.0) / 400.0 + 10.4)
            .collect();
        assert_eq!(edges.len(), 2, "{edges:?}");
        assert!(
            (edges[0] - 9.725).abs() < 0.004 && (edges[1] - 10.25).abs() < 0.004,
            "{edges:?}"
        );
        assert!((across.len() as i32 - 20).abs() <= 2, "{}", across.len());

        // With its net lit the same copper turns to gold, the barrel too, and a net that is not cut leaves it alone.
        let gold = |net: u32, x: usize, y: usize| {
            let mut view = view.clone();
            view.light = Some(Arc::new(scene.flat.light(&[NetId(net)], None)));
            let p = gpu.draw_3d(&mut gpu.renderer_3d(), &on_card, &view, size);
            let gold = view.theme.gold.map(|v| (v * 255.0) as i32);
            (0..3).all(|k| (pixel(&p, x, y)[k] - gold[k]).abs() < 12)
        };
        let copper = (360.0 - 0.53 * 400.0) as usize;
        assert!(gold(1, 700, copper) && gold(1, across[4], 360) && !gold(1, 700, 360));
        assert!(!gold(2, 700, copper) && !gold(2, across[4], 360));
    });
}
