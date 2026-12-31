//! A circuit at each connector of a row looks the same at all of them.

mod made;

use std::sync::Arc;

use ecad_model::*;
use ecad_place::*;
use made::*;

const COUNT: u32 = 5;

/// Connectors 7 mm apart along the top, and for each a transistor, a diode and a capacitor. All share net 1, and a chip
/// drives each transistor.
fn channels() -> (Board, Vec<Vec<u32>>) {
    let own = |n: u32| (10 + n, 20 + n);
    let mut parts: Vec<Footprint> = (0..COUNT)
        .map(|n| part(&format!("J{n}"), (3.0, 4.0), &[(0.0, 0.0, own(n).0)]))
        .collect();
    let mut all = Vec::new();
    for n in 0..COUNT {
        let (out, gate) = own(n);
        all.push((0..3).map(|k| parts.len() as u32 + k).collect());
        parts.push(part(
            &format!("Q{n}"),
            (6.0, 5.0),
            &[(0.0, -2.0, out), (0.0, 2.0, gate)],
        ));
        parts.push(small(&format!("D{n}"), out, 1));
        parts.push(small(&format!("C{n}"), out, 1));
    }
    let gates: Vec<_> = (0..COUNT).map(|n| (f64::from(n) - 2.0, 0.0, own(n).1)).collect();
    parts.push(part("U1", (8.0, 8.0), &gates));
    let mut board = board((60.0, 40.0), parts);
    for n in 0..COUNT as usize {
        made::put(&mut board, n, 10.0 + 7.0 * n as f64, 4.0);
    }
    (board, all)
}

#[test]
fn each_connector_of_a_row_has_its_channel_in_front_of_it() {
    let (board, channels) = channels();
    let (_, after) = placed(&board, vec![wish(Need::Alike(channels.clone()))]);
    let at = |part: u32| after.footprints[part as usize].place;
    for (n, channel) in channels.iter().enumerate() {
        for (one, first) in channel.iter().zip(&channels[0]) {
            assert_eq!(at(*one).at - at(*first).at, Point::mm(7.0 * n as f64, 0.0));
            assert_eq!(at(*one).angle, at(*first).angle);
        }
    }
}

#[test]
fn channels_that_do_not_fit_between_their_connectors_are_placed_all_the_same() {
    let (mut board, channels) = channels();
    for n in 0..COUNT as usize {
        made::put(&mut board, n, 10.0 + 4.0 * n as f64, 4.0);
    }
    placed(&board, vec![wish(Need::Alike(channels.clone()))]);
    // The same where one of them has something in its way.
    let (mut board, channels) = self::channels();
    board.zones = Arc::new(vec![Arc::new(made::keepout((21.0, 7.0), (27.0, 40.0)))]);
    let (_, after) = placed(&board, vec![wish(Need::Alike(channels.clone()))]);
    let blocked = Rect::around([Point::mm(21.0, 7.0), Point::mm(27.0, 40.0)]);
    let parts = channels.iter().flatten();
    assert!(
        parts
            .into_iter()
            .all(|&part| !overlap(&blocked, &around(&after, part as usize)))
    );
}

#[test]
fn each_pin_of_a_strip_has_its_channel_in_front_of_it() {
    let own = |n: u32| 10 + n;
    let pins: Vec<_> = (0..COUNT).map(|n| (5.0 * (f64::from(n) - 2.0), 0.0, own(n))).collect();
    let mut parts = vec![part("J1", (30.0, 4.0), &pins)];
    let mut channels = Vec::new();
    for n in 0..COUNT {
        channels.push(vec![parts.len() as u32, parts.len() as u32 + 1]);
        parts.push(small(&format!("R{n}"), own(n), 20 + n));
        parts.push(small(&format!("D{n}"), 20 + n, 1));
    }
    let mut board = board((60.0, 40.0), parts);
    made::put(&mut board, 0, 30.0, 4.0);
    // No wish says that they are the same.
    let (_, after) = placed(&board, vec![]);
    let at = |part: u32| after.footprints[part as usize].place;
    for (n, channel) in channels.iter().enumerate() {
        for (one, first) in channel.iter().zip(&channels[0]) {
            assert_eq!(at(*one).at - at(*first).at, Point::mm(5.0 * n as f64, 0.0));
        }
    }
}
