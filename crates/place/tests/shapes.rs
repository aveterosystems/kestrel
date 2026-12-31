//! A chip with its small parts takes the shape that there is room for.

mod made;

use made::*;

use ecad_place::*;

/// A chip with pins on all four sides, and a small part at a pin of each.
fn chip() -> Vec<ecad_model::Footprint> {
    let pins = [(0.0, -3.5, 1), (3.5, 0.0, 2), (0.0, 3.5, 3), (-3.5, 0.0, 4)];
    let mut parts = vec![part("U1", (8.0, 8.0), &pins)];
    parts.extend((1..=4).map(|n| small(&format!("C{n}"), n, 5)));
    parts
}

#[test]
fn a_circuit_goes_round_its_chip_where_it_can_and_beside_it_in_a_narrow_place() {
    let near = |n: u32| {
        let at = |part, pad| PadRef { part, pad };
        wish(Need::Near {
            thing: Thing::Pad(at(n, 0)),
            to: at(0, n - 1),
            distance: 0,
        })
    };
    let module = || -> Vec<Wish> {
        let own = wish(Need::Module((0..5).collect()));
        std::iter::once(own).chain((1..=4).map(near)).collect()
    };
    let height = |size| {
        let (_, after) = placed(&board(size, chip()), module());
        let all = (0..5).fold(ecad_model::Rect::EMPTY, |all, n| all.union(around(&after, n)));
        ecad_model::to_mm((all.max.y - all.min.y).min(all.max.x - all.min.x))
    };
    let open = height((40.0, 40.0));
    assert!(open > 9.0, "{open}");
    let narrow = height((40.0, 9.0));
    assert!(narrow < 9.0, "{narrow}");
}
