//! What makes a layout look tidy: blocks that stand by themselves, and a grid.

mod made;

use ecad_model::*;
use ecad_place::*;
use made::*;

/// Two rows of resistors, each row one circuit, and every one of them also joined to one of the other row.
fn two_circuits() -> (Board, Vec<Vec<u32>>) {
    let resistor = |n: u32| {
        let (row, place) = (n / 6, n % 6);
        small(&format!("R{n}"), 1 + place, 10 + row)
    };
    let board = board((60.0, 40.0), (0..12).map(resistor).collect());
    (board, vec![(0..6).collect(), (6..12).collect()])
}

fn around_all(board: &Board, parts: &[u32]) -> Rect {
    let boxes = parts.iter().map(|&part| around(board, part as usize));
    boxes.fold(Rect::EMPTY, Rect::union)
}

#[test]
fn blocks_stand_apart_from_each_other() {
    let (board, blocks) = two_circuits();
    let gap = |after: &Board| {
        let [one, other] = [0, 1].map(|n| around_all(after, &blocks[n]));
        let across = (one.min.x - other.max.x).max(other.min.x - one.max.x);
        to_mm(across.max((one.min.y - other.max.y).max(other.min.y - one.max.y)))
    };
    let (_, mixed) = placed(&board, vec![]);
    assert!(gap(&mixed) < 0.0, "they come apart by themselves, which tests nothing");
    let wishes = blocks.iter().cloned().map(|parts| Wish {
        need: Need::Block(parts),
        weight: 12.0,
    });
    let (_, after) = placed(&board, wishes.collect());
    assert!(gap(&after) > 2.0, "{} mm", gap(&after));
}

#[test]
fn parts_are_on_the_grid_and_on_a_finer_one_where_they_have_to_be_close() {
    let mut parts = vec![part("U1", (8.0, 8.0), &[(-3.0, -3.5, 1), (3.0, 3.5, 2)])];
    parts.extend((0..6).map(|n| small(&format!("R{n}"), n % 2 + 1, n + 3)));
    let board = board((40.0, 30.0), parts);
    let near = Need::Near {
        thing: Thing::Pad(PadRef { part: 1, pad: 0 }),
        to: PadRef { part: 0, pad: 0 },
        distance: mm(2.0),
    };
    let (_, after) = placed(&board, vec![wish(near)]);
    let grid = |part: usize| if part == 1 { mm(0.25) } else { mm(0.5) };
    for (n, f) in after.footprints.iter().enumerate() {
        let Point { x, y } = f.place.at;
        assert_eq!((x % grid(n), y % grid(n)), (0, 0), "part {n} at {:?}", f.place.at);
    }
}

#[test]
fn a_board_too_full_for_the_grid_gets_a_finer_one() {
    // Ten of 1.5 mm one above the other fit in 16.4 mm, but not at 2 mm each.
    let parts = (0..10).map(|n| small(&format!("R{n}"), n + 1, n + 2)).collect();
    let (layout, _) = placed(&board((3.4, 16.4), parts), vec![]);
    assert_eq!(layout.places.len(), 10);
}

/// Channels of a chip with a resistor and a capacitor between two of its pins.
fn channels(count: u32) -> (Board, Vec<Vec<u32>>) {
    let channel = |n: u32| {
        let net = |of: u32| 10 * n + of;
        let pads = [(-2.0, 0.0, net(1)), (2.0, 0.0, net(2)), (0.0, 2.0, 90)];
        [
            part("U", (5.0, 5.0), &pads),
            small("R", net(1), net(3)),
            small("C", net(2), net(3)),
        ]
    };
    let board = board((60.0, 40.0), (0..count).flat_map(channel).collect());
    (board, (0..count).map(|n| vec![3 * n, 3 * n + 1, 3 * n + 2]).collect())
}

/// Where the parts of a channel are from its first, and how each is turned.
fn shape(board: &Board, channel: &[u32]) -> Vec<(Point, f64)> {
    let first = board.footprints[channel[0] as usize].place.at;
    let places = channel.iter().map(|&part| board.footprints[part as usize].place);
    places.map(|place| (place.at - first, place.angle)).collect()
}

#[test]
fn channels_are_alike() {
    let (board, channels) = channels(3);
    let (_, after) = placed(&board, vec![wish(Need::Alike(channels.clone()))]);
    let shapes: Vec<_> = channels.iter().map(|channel| shape(&after, channel)).collect();
    assert_eq!(shapes[0], shapes[1]);
    assert_eq!(shapes[0], shapes[2]);
}

#[test]
fn channels_are_alike_but_for_a_part_that_stays() {
    let (mut board, channels) = channels(2);
    put(&mut board, 1, 50.0, 5.0);
    change(&mut board, 1, |resistor| resistor.locked = true);
    let (_, after) = placed(&board, vec![wish(Need::Alike(channels.clone()))]);
    assert_eq!(after.footprints[1].place.at, Point::mm(50.0, 5.0));
    let [one, other] = [0, 1].map(|n| shape(&after, &channels[n]));
    assert_eq!((one[0], one[2]), (other[0], other[2]));
}
