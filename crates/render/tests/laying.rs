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
        ..Default::default()
    };
    let laying = Laying {
        tracks: vec![
            track(0, [(4.0, 4.0), (8.0, 8.0)]),
            track(0, [(8.0, 8.0), (22.0, 8.0)]),
            track(3, [(22.0, 8.0), (22.0, 16.0)]),
        ],
        vias: vec![via],
        gap: MM / 2,
        ..Laying::default()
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
    check("laying-ahead", PADS, [480, 300], |_, v| {
        let mut laying = Laying {
            gap: 0,
            ..laying.clone()
        };
        laying.ahead.extend(laying.tracks.pop());
        laying.coming.extend(laying.tracks.pop());
        // One that runs the way that stripes lean.
        laying.coming.push(track(0, [(22.0, 8.0), (26.0, 4.0)]));
        v.laying = Some(Arc::new(laying));
    });
    check("laying-held", PADS, [480, 300], |_, v| {
        v.laying = Some(Arc::new(Laying {
            gap: 0,
            held_by: Some((Item::Pad(0, 7), MM / 2)),
            ..laying.clone()
        }));
        v.marks = vec![Mark::Gap(Point::mm(18.0, 8.5), Point::mm(18.0, 9.0), Tone::Gold)];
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

/// The pads of `PADS` on the top copper, each with half a millimetre round it, and a rule area.
fn asked_for() -> Shading {
    let line = |a: (f64, f64), b: (f64, f64), wide: f64| Solid::Line {
        a: Point::mm(a.0, a.1),
        b: Point::mm(b.0, b.1),
        r: wide * MM as f64 / 2.0,
    };
    let area = [(1.0, 16.0), (9.0, 16.0), (9.0, 23.0), (1.0, 23.0)];
    let arc = Arc3 {
        start: Point::mm(24.0, 14.0),
        mid: Point::mm(26.0, 16.0),
        end: Point::mm(28.0, 14.0),
    };
    let mut solids = vec![
        (line((4.0, 4.0), (4.0, 4.0), 5.0), 0.5 * MM as f64),
        // These two overlap.
        (line((30.0, 12.0), (30.0, 12.0), 5.0), 1.5 * MM as f64),
        (line((37.0, 11.0), (37.0, 13.0), 4.0), 1.5 * MM as f64),
        // The edge of the board, which asks for room on both sides of it.
        (line((0.0, 24.0), (40.0, 24.0), 0.0), MM as f64),
        (Solid::Poly(vec![area.map(|(x, y)| Point::mm(x, y)).to_vec()]), 0.0),
    ];
    solids.extend(
        Solid::arc(&arc, 0.3 * MM as f64)
            .into_iter()
            .map(|solid| (solid, 0.5 * MM as f64)),
    );
    Shading::new(Point::mm(20.0, 12.0), solids)
}

#[test]
fn the_room_that_things_ask_for_is_shaded_under_their_copper() {
    let room = Arc::new(asked_for());
    let shade = |near| {
        Some(Shade {
            room: room.clone(),
            near,
            strength: 0.36,
        })
    };
    check("shading", PADS, [480, 300], |_, v| v.shading = shade(None));
    check("shading-near", PADS, [480, 300], |_, v| {
        v.shading = shade(Some((Point::mm(32.0, 12.0), 130.0)));
        v.camera.flipped = true;
    });
    with_gpu(|gpu| {
        let size = [480, 300];
        let scene = gpu.upload(Scene::build(&board(PADS)));
        let mut v = view(&scene.scene, size, false);
        let camera = v.camera;
        let mut draw = |shading| {
            v.shading = shading;
            gpu.draw(&scene, &v, size).data
        };
        let (plain, shaded) = (draw(None), draw(shade(None)));
        let at = |picture: &[u8], x: f64, y: f64| {
            let [x, y] = camera.to_pixel(Point::mm(x, y), size).map(|v| v as usize);
            let at = (y * size[0] as usize + x) * 4;
            picture[at..at + 4].to_vec()
        };
        let same = |x, y| at(&plain, x, y) == at(&shaded, x, y);
        assert!(same(4.0, 4.0), "copper stays as it is");
        assert!(same(9.0, 9.0), "and so does the board further away");
        assert!(!same(1.8, 17.2), "a rule area is shaded inside");
        assert!(same(20.0, 24.4), "nothing is shaded off the board");
        assert_eq!(
            at(&shaded, 33.75, 12.0),
            at(&shaded, 1.8, 17.2),
            "overlaps don't add up"
        );
        assert_eq!(plain, draw(None), "nothing of it is left behind");
    });
}
