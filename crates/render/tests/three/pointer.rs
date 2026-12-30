//! What lies under the pointer, on the board and in a cut.

use ecad_model::*;
use ecad_render::{Item, three::*};

use crate::{board::ready, gpu::with_gpu};

#[test]
fn the_pointer_finds_parts_pads_tracks_vias_and_the_board() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let size = [1000, 800];
        let top = scene.faces()[0];
        let view = |face, lens| View::new(&scene, Camera::fit(&scene.volume(), face, size, 40.0, lens));
        for (face, lens) in [(Face::Top, 0.0), (Face::Corner, LENS), (Face::Corner, 0.0)] {
            let mut v = view(face, lens);
            let at = |v: &View, x: f64, y: f64, z: f64| {
                let pixel = v.camera.to_pixel([x * 1e6, y * 1e6, z * 1e6], size).unwrap();
                on_card.pick(v, pixel, size, 3.0)
            };
            let top = top / 1e6;
            let on = |h: Option<Hit>, item: Option<Item>, z: f64| {
                let h = h.unwrap_or_else(|| panic!("nothing for {item:?}"));
                assert_eq!(h.item, item);
                assert!((h.at[2] / 1e6 - z).abs() < 0.01, "{h:?}");
            };
            on(at(&v, 2.0, 3.0, top), Some(Item::Pad(0, 0)), top);
            // The can stands on copper, below the mask, and is 3 mm high.
            on(at(&v, 4.0, 3.0, 3.8), Some(Item::Footprint(0)), 3.8);
            on(at(&v, 5.6, 6.0, top), Some(Item::Track(0)), top);
            on(at(&v, 10.0, 9.3, top), Some(Item::Via(0)), top);
            on(at(&v, 19.5, 4.5, top), None, top);
            assert_eq!(at(&v, 40.0, 4.5, top), None);
            v.parts = 0.0;
            on(at(&v, 4.0, 3.0, top), Some(Item::Footprint(0)), top);
            // Pulled apart by 2 mm for each layer, the track below shows through the glass.
            v.spread = 2e6;
            on(at(&v, 7.0, 5.0, -3.8), Some(Item::Track(1)), -3.75);
        }
        // The can is 3 mm high and stands on copper, 20 um below the mask. The one below is half as large.
        for (part, high) in [(0, Some(2.98)), (1, Some(1.48)), (2, None), (99, None)] {
            let is = on_card.height(part).map(|h| (h / 1e4).round() / 100.0);
            assert_eq!(is, high, "part {part}");
        }
        // Its box is as high, and stands over the middle of the part.
        let boxes = on_card.boxes();
        let room = boxes[0].unwrap();
        assert!((room.max[2] - top - on_card.height(0).unwrap()).abs() < 1e4, "{room:?}");
        let middle = [0, 1].map(|i| (room.min[i] + room.max[i]) / 2e6);
        assert!(
            (middle[0] - 4.0).abs() < 0.6 && (middle[1] - 3.0).abs() < 0.6,
            "{room:?}"
        );
        assert!(boxes[1].unwrap().min[2] < scene.faces()[1] && boxes[2].is_none());
        // From the side it is the edge of the board, and with a cut the layers.
        let mut v = view(Face::Front, 0.0);
        let hit = |v: &View, x: f64, z: f64| {
            let pixel = v.camera.to_pixel([x * 1e6, 0.0, z * 1e6], size).unwrap();
            on_card.pick(v, pixel, size, 0.0).unwrap()
        };
        let edge = hit(&v, 7.0, 0.2);
        assert!(edge.item.is_none() && (edge.at[1] - 12e6).abs() < 1.0, "{edge:?}");
        v.cut = Some(Cut {
            axis: Axis::Y,
            at: mm(9.0),
        });
        v.camera.scale = 1e-4;
        let cut = hit(&v, 7.0, 0.53);
        assert!(
            cut.item == Some(Item::Zone(1)) && (cut.at[1] - 9e6).abs() < 1.0,
            "{cut:?}"
        );
        assert_eq!(hit(&v, 7.0, 0.2).item, None);
        assert_eq!(hit(&v, 9.74, 0.2).item, Some(Item::Via(0)));
    });
}
