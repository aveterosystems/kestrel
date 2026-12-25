//! Draws copper that is being laid, and compares it with the stored pictures as `pictures.rs` does.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::*;
use small::{PADS, board, check, view};

#[path = "support/gpu.rs"]
mod gpu;
use gpu::with_gpu;
#[path = "support/reader.rs"]
#[allow(dead_code)]
mod reader;
#[path = "support/small.rs"]
mod small;

#[test]
fn copper_that_is_being_laid_goes_over_the_rest() {
    let track = |layer, points: [(f64, f64); 2]| Track {
        shape: TrackShape::Line {
            start: Point::mm(points[0].0, points[0].1),
            end: Point::mm(points[1].0, points[1].1),
        },
        width: MM,
        layer: LayerId(layer),
        net: NetId(1),
        locked: false,
        src: None,
    };
    let via = Via {
        at: Point::mm(22.0, 8.0),
        size: 2 * MM,
        drill: MM,
        kind: ViaKind::Through,
        span: (LayerId(0), LayerId(3)),
        pads: LayerSet(15),
        net: NetId(1),
        locked: false,
        src: None,
    };
    let laying = Laying {
        tracks: vec![
            track(0, [(4.0, 4.0), (8.0, 8.0)]),
            track(0, [(8.0, 8.0), (22.0, 8.0)]),
            track(3, [(22.0, 8.0), (22.0, 16.0)]),
        ],
        vias: vec![via],
        gap: MM / 2,
        in_the_way: vec![],
    };
    check("laying", PADS, [480, 300], |_, v| {
        v.laying = Some(Arc::new(laying.clone()));
        v.marks = vec![
            Mark::Target(Point::mm(30.0, 12.0), Some(Point::mm(22.0, 16.0))),
            Mark::Dot(Point::mm(22.0, 16.0), Tone::Gold),
        ];
    });
    check("laying-too-close", PADS, [480, 300], |_, v| {
        let in_the_way = vec![(Item::Pad(0, 1), MM / 2), (Item::Pad(0, 7), MM / 2)];
        v.laying = Some(Arc::new(Laying {
            in_the_way,
            ..laying.clone()
        }));
    });
    with_gpu(|gpu| {
        let size = [480, 300];
        let scene = gpu.upload(Scene::build(&board(PADS)));
        let mut v = view(&scene.scene, size, false);
        v.laying = Some(Arc::new(laying));
        let mut on_the_track = || {
            let picture = gpu.draw(&scene, &v, size);
            let [x, y] = v.camera.to_pixel(Point::mm(15.0, 8.0), size).map(|v| v as usize);
            let at = (y * size[0] as usize + x) * 4;
            v.light = Some(Arc::new(scene.scene.light(&[NetId(1)], None)));
            picture.data[at..at + 4].to_vec()
        };
        assert_eq!(on_the_track(), on_the_track(), "it does not step back beside a lit net");
    });
}
