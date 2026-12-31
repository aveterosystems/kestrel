//! What the copper needs: supplies that one area can join, and free ways for differential pairs.

mod made;

use ecad_model::*;
use ecad_place::*;
use made::*;

#[test]
fn chips_turn_the_pads_of_a_supply_to_each_other() {
    // Two signals between them pull the other sides together.
    let chip = |name: &str| part(name, (6.0, 6.0), &[(-2.8, 0.0, 1), (2.8, -1.0, 2), (2.8, 1.0, 3)]);
    let parts = vec![chip("U1"), chip("U2")];
    let supply = (0..2).map(|part| PadRef { part, pad: 0 }).collect();
    let apart = |wishes: Vec<Wish>| {
        let (_, after) = placed(&board((30.0, 30.0), parts.clone()), wishes);
        pad(&after, 0, 0).distance(pad(&after, 1, 0)) * 1e-6
    };
    let joined = Wish {
        need: Need::OneArea(supply),
        weight: 4.0,
    };
    let (without, with) = (apart(vec![]), apart(vec![joined]));
    assert!(without > 6.0 && with < 4.0, "{without} mm, then {with} mm");
}

#[test]
fn others_leave_the_way_of_a_pair() {
    let ends = [(0.0, -0.5, 1), (0.0, 0.5, 2)];
    let mut parts = vec![part("U1", (6.0, 6.0), &ends.map(|(_, y, net)| (3.0, y, net)))];
    parts.push(part("J1", (6.0, 6.0), &ends.map(|(_, y, net)| (-3.0, y, net))));
    // Each would stand on the straight way between the two, as it hangs on both halves.
    parts.extend((0..4).map(|n| small(&format!("R{n}"), 1, 2)));
    let pins = |part| [PadRef { part, pad: 0 }, PadRef { part, pad: 1 }];
    let lane = Wish {
        need: Need::Lane {
            from: pins(0),
            to: pins(1),
            through: vec![],
        },
        weight: 4.0,
    };
    let apart = Wish {
        need: Need::Apart {
            a: 0,
            b: 1,
            distance: mm(12.0),
        },
        weight: 5.0,
    };
    let blocked = |wishes: Vec<Wish>| {
        let (_, after) = placed(&board((40.0, 30.0), parts.clone()), wishes);
        let middle = |part| {
            let [a, b] = [0, 1].map(|n| pad(&after, part, n));
            Point::new((a.x + b.x) / 2, (a.y + b.y) / 2)
        };
        let way = Rect::around([middle(0), middle(1)]);
        (2..6).filter(|&n| around(&after, n).intersects(&way)).count()
    };
    assert!(blocked(vec![apart.clone()]) > 0);
    assert_eq!(blocked(vec![apart, lane]), 0);
}
