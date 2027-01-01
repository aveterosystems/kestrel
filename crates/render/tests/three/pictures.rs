//! Compares with stored pictures, which are looked at before they are committed.

use std::{f64::consts::PI, sync::Arc};

use ecad_model::*;
use ecad_render::{Item, LayerMode, Through, three::*};

use crate::{
    board::{ready, squares},
    gpu::{difference, with_gpu},
    veils::{doughnut, field},
};

/// Cards round differently, so a pixel may differ a little anywhere, and a lot in a few places along edges.
#[test]
fn pictures() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let size = [420, 280];
        let mut renderer = gpu.renderer_3d();
        let mut wrong = vec![];
        let mut check = |name: &str, face: Face, change: &dyn Fn(&mut View)| {
            let mut v = View::new(&scene, Camera::fit(&scene.volume(), face, size, 24.0, LENS));
            change(&mut v);
            let new = gpu.draw_3d(&mut renderer, &on_card, &v, size);
            wrong.extend(difference(name, &new, [(10, 0.02), (60, 0.003)]));
        };
        check("3d-corner", Face::Corner, &|v| {
            v.selected = Arc::new(vec![Item::Footprint(0)])
        });
        check("3d-below", Face::Bottom, &|v| {
            v.camera.orbit(0.3, -0.6, v.camera.centre);
            v.camera.scale *= 0.8;
        });
        check("3d-cut", Face::Corner, &|v| {
            v.cut = Some(Cut {
                axis: Axis::Y,
                at: mm(9.0),
            })
        });
        check("3d-apart", Face::Corner, &|v| {
            v.spread = 1.5e6;
            v.camera.look(-0.5, PI / 3.0, v.camera.centre);
            v.camera.scale *= 0.8;
        });
        check("3d-light", Face::Corner, &|v| {
            v.light = Some(Arc::new(scene.flat.light(&[NetId(2)], None)));
        });
        let warm = |by: f64| squares(move |x, y| by - ((x - 0.4).powi(2) + (y - 0.6).powi(2)).sqrt());
        let top = LayerId(0);
        let heat = vec![(top, Through::Board, warm(0.9)), (top, Through::Copper, warm(1.0))];
        let heat = Arc::new(scene.flat.paint(&[], heat, 0.1));
        check("3d-results", Face::Corner, &|v| v.painting = Some(heat.clone()));
        check("3d-only", Face::Corner, &|v| {
            v.mode = LayerMode::Only;
            v.active = scene.flat.board.layer("In1.Cu").unwrap();
        });
        check("3d-low", Face::Corner, &|v| {
            v.quality = Quality::Low;
            v.pixel_ratio = 2.0;
            v.paste = true;
            v.mask = Some([0.1, 0.1, 0.1, 1.0]);
        });
        check("3d-field", Face::Corner, &|v| {
            let samples = field();
            v.veils = Some(Arc::new(Veils::new(&scene.flat, Some(samples.sheet(4e6, false)), None)));
        });
        check("3d-doughnut", Face::Corner, &|v| {
            v.veils = Some(Arc::new(Veils::new(&scene.flat, None, Some(doughnut()))));
            v.camera.scale *= 0.7;
        });
        assert!(wrong.is_empty(), "on {}:\n{}", gpu.name, wrong.join("\n"));
    });
}
