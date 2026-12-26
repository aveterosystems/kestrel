//! The copper of the fifteen boards.

use super::{Layout, Package};
use crate::*;

const IN: NetId = A;
const OUT: NetId = NetId::NONE;
const IN1: LayerId = LayerId(1);
const IN2: LayerId = LayerId(2);
const BELOW: LayerId = LayerId(3);
/// What the planes cover: left, top, right and bottom.
const WHOLE: [f64; 4] = [1.0, 1.0, 75.2, 75.2];

/// Millimetres from the top left corner. The board of the SOT-23 is drawn upside down in the note.
pub(super) fn drawn(package: Package, layout: Layout) -> Board {
    let mut b = board(4, 70.0, 1.43);
    gaps(&mut b, &[0.36, 0.71, 0.36]);
    edge(&mut b, slab(0.0, 0.0, 76.2, 76.2));
    add_part(&mut b, package);
    if layout == Layout::AllCopper {
        flood(&mut b, package);
    } else {
        tracks(&mut b, package);
    }
    if matches!(layout, Layout::Enhanced | Layout::AllCopper) {
        patch_on_top(&mut b, package);
    }
    vias(&mut b, package, layout);
    planes(&mut b, package, layout);
    b
}

fn fill(b: &mut Board, net: NetId, layer: LayerId, [x0, y0, x1, y1]: [f64; 4]) {
    if x1 > x0 && y1 > y0 {
        copper(b, net, layer, vec![slab(x0, y0, x1, y1)]);
    }
}

/// Copper everywhere but in a hole.
fn fill_around(b: &mut Board, net: NetId, layer: LayerId, all: [f64; 4], hole: [f64; 4]) {
    let hole = [
        hole[0].max(all[0]),
        hole[1].max(all[1]),
        hole[2].min(all[2]),
        hole[3].min(all[3]),
    ];
    if hole[0] >= hole[2] || hole[1] >= hole[3] {
        return fill(b, net, layer, all);
    }
    fill(b, net, layer, [all[0], all[1], all[2], hole[1]]);
    fill(b, net, layer, [all[0], hole[3], all[2], all[3]]);
    fill(b, net, layer, [all[0], hole[1], hole[0], hole[3]]);
    fill(b, net, layer, [hole[2], hole[1], all[2], hole[3]]);
}

fn add_part(b: &mut Board, package: Package) {
    let pad = |n: &str, x, y, w, h, net| smd(n, Point::mm(x, y), PadShape::Rect, w, h, net, F);
    let (pads, body) = match package {
        Package::Wson => (
            vec![
                pad("1", 36.9, 38.75, 0.5, 0.35, IN),
                pad("2", 36.9, 38.1, 0.5, 0.35, NetId(3)),
                pad("3", 36.9, 37.45, 0.5, 0.35, NetId(4)),
                pad("4", 39.3, 37.45, 0.5, 0.35, NetId(5)),
                pad("5", 39.3, 38.1, 0.5, 0.35, NetId(6)),
                pad("6", 39.3, 38.75, 0.5, 0.35, OUT),
                pad("7", 38.1, 38.1, 1.06, 1.7, GND),
            ],
            slab(37.1, 37.1, 39.1, 39.1),
        ),
        Package::To252 => (
            vec![
                pad("1", 35.9, 42.4, 0.82, 2.8, IN),
                pad("2", 37.0, 42.4, 0.82, 2.8, NetId(3)),
                pad("4", 39.3, 42.4, 0.82, 2.8, NetId(4)),
                pad("5", 40.5, 42.4, 0.82, 2.8, OUT),
                pad("3", 38.17, 35.48, 5.7, 6.0, GND),
            ],
            slab(34.9, 33.9, 41.4, 40.0),
        ),
        Package::Sot23 => (
            vec![
                pad("1", 37.0, 38.75, 1.1, 0.7, IN),
                pad("2", 37.0, 37.7, 1.1, 0.7, GND),
                pad("3", 37.0, 36.75, 1.1, 0.7, NetId(3)),
                pad("4", 39.85, 36.75, 1.1, 0.7, NetId(4)),
                pad("5", 39.85, 38.75, 1.1, 0.7, OUT),
            ],
            slab(37.6, 36.3, 39.2, 39.2),
        ),
    };
    let u = with_body(b, part("U", Point::ZERO, pads), package.name(), body);
    add(b, u);
}

/// The top of the boards without a flood: lands for wires, and the tracks to them.
fn tracks(b: &mut Board, package: Package) {
    let (rail, width) = package.rail();
    for (x0, x1) in [(0.7, 8.9), (67.4, 75.6)] {
        fill(b, GND, F, [x0, 25.8, x1, 31.5]);
    }
    let mut line = |net, width, points: &[(f64, f64)]| {
        for p in points.windows(2) {
            track(b, net, F, width, Point::mm(p[0].0, p[0].1), Point::mm(p[1].0, p[1].1));
        }
    };
    line(GND, 0.6, &[(8.0, 28.6), (68.0, 28.6)]);
    line(GND, 0.3, &[(38.1, 28.6), (38.1, 37.7)]);
    let turn = 47.6 - rail;
    let lead = if package == Package::Wson { 37.0 } else { 36.0 };
    line(
        IN,
        width,
        &[(8.0, 47.6), (12.5, 47.6), (12.5 + turn, rail), (lead, rail)],
    );
    line(
        OUT,
        width,
        &[(68.2, 47.6), (63.7, 47.6), (63.7 - turn, rail), (76.2 - lead, rail)],
    );
    line(IN, 0.3, &[(36.0, rail), (36.0, 62.0), (30.6, 67.4), (30.6, 71.0)]);
    line(OUT, 0.3, &[(40.4, rail), (40.4, 62.0), (45.8, 67.4), (45.8, 71.0)]);
    if package == Package::Sot23 {
        line(GND, 0.3, &[(35.0, 37.7), (41.9, 37.7)]);
    }
    for (net, x0) in [(IN, 0.7), (OUT, 67.4)] {
        fill(b, net, F, [x0, 44.8, x0 + 8.2, 50.4]);
    }
    for (net, x0) in [(IN, 28.2), (OUT, 43.4)] {
        fill(b, net, F, [x0, 69.9, x0 + 4.8, 73.4]);
    }
}

/// The top that is copper all over: ground above, the input and the output beside the part, and ground below.
fn flood(b: &mut Board, package: Package) {
    let (rail, width) = package.rail();
    let (upper, lower) = (rail - width / 2.0 - 0.3, rail + width / 2.0 + 0.3);
    let part = package.patch();
    fill_around(
        b,
        GND,
        F,
        [1.0, 1.0, 75.2, upper],
        [part[0] - 6.2, part[1], part[2] + 6.2, upper],
    );
    let mirrored = |x: f64, right: bool| if right { 76.2 - x } else { x };
    for (net, right) in [(IN, false), (OUT, true)] {
        let wedge = [
            (1.0, upper + 0.3),
            (36.6, upper + 0.3),
            (36.6, lower - 0.3),
            (18.5, 50.4),
            (1.0, 50.4),
        ];
        copper(
            b,
            net,
            F,
            vec![wedge.map(|(x, y)| Point::mm(mirrored(x, right), y)).to_vec()],
        );
    }
    let below = [
        (1.0, 50.8),
        (18.5, 50.8),
        (36.6, lower + 0.1),
        (39.6, lower + 0.1),
        (57.7, 50.8),
        (75.2, 50.8),
        (75.2, 75.2),
        (1.0, 75.2),
    ];
    copper(b, GND, F, vec![below.map(|(x, y)| Point::mm(x, y)).to_vec()]);
}

/// Ground around the part, cut by its tracks.
fn patch_on_top(b: &mut Board, package: Package) {
    let pieces: &[[f64; 4]] = match package {
        Package::Wson => &[
            [29.4, 33.9, 47.4, 37.0],
            [29.4, 39.9, 47.4, 42.9],
            [37.6, 37.0, 38.6, 39.9],
        ],
        Package::To252 => &[[31.4, 30.8, 45.4, 40.6]],
        Package::Sot23 => &[
            [29.4, 33.3, 47.4, 36.1],
            [29.4, 36.1, 36.1, 38.1],
            [36.1, 37.4, 37.8, 38.1],
            [37.8, 36.1, 39.0, 39.4],
            [40.7, 36.1, 47.4, 38.1],
            [29.4, 39.4, 47.4, 42.3],
        ],
    };
    for &p in pieces {
        fill(b, GND, F, p);
    }
}

fn vias(b: &mut Board, package: Package, layout: Layout) {
    let mut field = |x: f64, y: f64, wide: usize, high: usize| {
        for i in 0..wide * high {
            let at = Point::mm(x + 0.762 * (i % wide) as f64, y + 0.762 * (i / wide) as f64);
            via(b, GND, at, 0.51, 0.25);
        }
    };
    let more = matches!(layout, Layout::Enhanced | Layout::AllCopper);
    match package {
        Package::Wson => field(38.1, 37.72, 1, 2),
        Package::To252 if more => field(35.9, 31.3, 7, 10),
        Package::To252 => field(35.9, 32.8, 7, 8),
        Package::Sot23 if layout == Layout::PlanesApart => field(38.1, 37.7, 1, 1),
        Package::Sot23 => {
            field(35.0, 37.7, 1, 1);
            field(41.9, 37.7, 1, 1);
        }
    }
    if more && package != Package::To252 {
        let first = if package == Package::Wson { 35.0 } else { 33.8 };
        field(36.2, first, 6, 3);
        field(37.0, 40.0, 4, 3);
    }
    if layout == Layout::AllCopper {
        for row in 0..12 {
            for column in 0..12 {
                let x = 1.6 + 6.35 * column as f64 + if row % 2 == 1 { 3.2 } else { 0.0 };
                let y = 1.0 + 6.35 * row as f64;
                let beside_part = y > 30.0 && y < 52.0;
                if x < 75.0 && !beside_part {
                    field(x, y, 1, 1);
                }
            }
        }
    }
}

fn planes(b: &mut Board, package: Package, layout: Layout) {
    let patch = package.patch();
    let medium = [21.8, 21.8, 54.6, 54.4];
    // A plane that is not joined keeps clear of the vias.
    let clear = match package {
        Package::Wson => [37.6, 37.2, 38.6, 39.0],
        Package::To252 => [35.4, 32.3, 41.0, 38.7],
        Package::Sot23 => [0.0; 4],
    };
    match layout {
        Layout::TracksOnly => {}
        Layout::PlanesApart => {
            for layer in [IN1, IN2] {
                for i in 0..16 {
                    let (x, y) = (1.0 + 9.3 * (i % 8) as f64, [1.0, 38.2][i / 8]);
                    let clear = if package == Package::Sot23 {
                        [37.7, 37.3, 38.5, 38.1]
                    } else {
                        clear
                    };
                    let net = NetId(10 + i as u32);
                    fill_around(b, net, layer, [x, y, x + 9.1, y + 37.0], clear);
                }
            }
            fill(b, GND, BELOW, patch);
        }
        Layout::PlaneJoined => {
            fill(b, GND, IN1, WHOLE);
            match package {
                // Its vias are single, and each has its own hole.
                Package::Sot23 => {
                    fill_around(b, OUT, IN2, [1.0, 1.0, 38.1, 75.2], [34.6, 37.3, 35.4, 38.1]);
                    fill_around(b, OUT, IN2, [38.1, 1.0, 75.2, 75.2], [41.5, 37.3, 42.3, 38.1]);
                }
                _ => fill_around(b, OUT, IN2, WHOLE, clear),
            }
            fill(b, GND, BELOW, medium);
        }
        Layout::Enhanced => {
            fill(b, GND, IN1, patch);
            let around = [patch[0] - 0.2, patch[1] - 0.2, patch[2] + 0.2, patch[3] + 0.2];
            fill_around(b, NetId(10), IN1, [1.0, 1.0, 38.0, 75.2], around);
            fill_around(b, NetId(11), IN1, [38.2, 1.0, 75.2, 75.2], around);
            fill(b, GND, IN2, WHOLE);
            fill(b, GND, BELOW, medium);
        }
        Layout::AllCopper => {
            for layer in [IN1, IN2, BELOW] {
                fill(b, GND, layer, WHOLE);
            }
        }
    }
}
