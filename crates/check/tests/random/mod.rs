//! Small boards full of copper laid at random, on which much is too near or touches.

use std::sync::Arc;

use ecad_model::*;

use crate::dice::Dice;
use crate::sketch::Files;

/// Parts of one pad each, in every shape, turned and not, and with holes and copper off the middle.
pub const PADS: [&str; 10] = [
    "smd circle (at 0 0) (size 1 1)",
    "smd rect (at 0 0) (size 1.2 0.4)",
    "smd rect (at 0.3 -0.2 30) (size 0.5 1.1)",
    "smd oval (at 0 0 75) (size 1.4 0.5)",
    "smd roundrect (at 0 0 10) (size 1.3 0.6) (roundrect_rratio 0.25)",
    "smd trapezoid (at 0 0) (size 1 0.8) (rect_delta 0 0.3)",
    "smd roundrect (at 0 0 200) (size 1 1) (roundrect_rratio 0.1) (chamfer_ratio 0.3) (chamfer top_left bottom_right)",
    "thru_hole oval (at 0 0 45) (size 1.6 1) (drill oval 0.9 0.4 (offset 0.2 0))",
    "thru_hole circle (at 0 0) (size 1 1) (drill 0.5)",
    "smd custom (at 0 0 15) (size 0.3 0.3) (options (clearance outline) (anchor circle)) (primitives
        (gr_poly (pts (xy 0 0) (xy 1 0.2) (xy 0.4 0.4) (xy 0.5 1.1) (xy -0.2 0.6)) (width 0.1) (fill yes))
        (gr_arc (start -0.1 0) (mid -0.6 -0.3) (end -0.4 -0.9) (width 0.2)))",
];

/// The nets, layers and parts that boards are made from.
pub fn parts() -> (Board, DesignSettings) {
    let part = |(n, pad): (usize, &&str)| {
        let layers = if pad.starts_with("thru") { "*.Cu" } else { "F.Cu" };
        let pad = pad.replacen("(size", &format!("(layers \"{layers}\") (net 1 \"A\") (size"), 1);
        format!("(footprint \"P{n}\" (layer \"F.Cu\") (at 0 0) (pad \"1\" {pad}))\n")
    };
    let body: String = PADS.iter().enumerate().map(part).collect();
    Files::new("random", &body, "", "", "[]").load()
}

/// `parts` is what [`parts`] gives. All lies within a few millimetres of `centre`.
pub fn board(parts: &Board, centre: Point, dice: &mut Dice) -> Board {
    let mut board = parts.clone();
    let copper: Vec<LayerId> = board.copper().collect();
    board.tracks = Arc::new((0..30).map(|_| track(centre, &copper, dice)).collect());
    board.vias = Arc::new((0..10).map(|_| via(centre, &copper, dice)).collect());
    board.zones = Arc::new((0..4).map(|n| Arc::new(zone(centre, copper[n], dice))).collect());
    for footprint in Arc::make_mut(&mut board.footprints) {
        let footprint = Arc::make_mut(footprint);
        footprint.place.at = spot(centre, dice);
        for pad in &mut footprint.pads {
            pad.angle += [0.0, 90.0, 33.0, 211.7][dice.below(4)];
            pad.net = net(dice);
        }
    }
    board
}

/// The same copper all on one net, so that what touches is joined and nothing is a short.
pub fn on_one_net(board: &Board) -> Board {
    let (mut board, net) = (board.clone(), NetId(1));
    Arc::make_mut(&mut board.tracks).iter_mut().for_each(|t| t.net = net);
    Arc::make_mut(&mut board.vias).iter_mut().for_each(|v| v.net = net);
    for zone in Arc::make_mut(&mut board.zones) {
        Arc::make_mut(zone).net = net;
    }
    for footprint in Arc::make_mut(&mut board.footprints) {
        Arc::make_mut(footprint).pads.iter_mut().for_each(|pad| pad.net = net);
    }
    board
}

fn net(dice: &mut Dice) -> NetId {
    NetId(dice.below(5) as u32)
}

/// Half of all places are on a coarse grid, so that things often meet exactly.
fn spot(centre: Point, dice: &mut Dice) -> Point {
    let away = dice.step(4_000_000);
    centre
        + match dice.below(2) {
            0 => Point::new(away.x / 500_000 * 500_000, away.y / 500_000 * 500_000),
            _ => away,
        }
}

pub fn track(centre: Point, copper: &[LayerId], dice: &mut Dice) -> Track {
    let (start, away) = (spot(centre, dice), dice.step(2_000_000));
    let end = start + Point::new(away.x / 100_000 * 100_000, away.y / 100_000 * 100_000);
    let bend = dice.step(900_000);
    let mid = Point::new((start.x + end.x) / 2, (start.y + end.y) / 2) + bend;
    let shape = match dice.below(3) {
        0 => TrackShape::Arc(Arc3 { start, mid, end }),
        _ => TrackShape::Line { start, end },
    };
    Track {
        shape,
        width: [100_000, 200_000, 250_000, 512_345][dice.below(4)],
        layer: copper[dice.below(copper.len())],
        net: net(dice),
        locked: false,
        src: None,
    }
}

fn via(centre: Point, copper: &[LayerId], dice: &mut Dice) -> Via {
    let (kind, first, last) = [
        (ViaKind::Through, 0, 3),
        (ViaKind::Blind, 0, 1),
        (ViaKind::Buried, 1, 2),
        (ViaKind::Micro, 2, 3),
    ][dice.below(4)];
    let mut pads: LayerSet = copper[first..=last].iter().copied().collect();
    if first + 2 < last && dice.below(2) == 0 {
        // Without a ring on the inner layers.
        pads = [copper[first], copper[last]].into_iter().collect();
    }
    Via {
        at: spot(centre, dice),
        size: [400_000, 600_000, 801_234][dice.below(3)],
        drill: 300_000,
        kind,
        span: (copper[first], copper[last]),
        pads,
        net: net(dice),
        locked: false,
        src: None,
    }
}

/// A star with its corners at random distances, filled up to its edge.
fn zone(centre: Point, layer: LayerId, dice: &mut Dice) -> Zone {
    let middle = spot(centre, dice);
    let corners = 5 + dice.below(8);
    let corner = |n: usize| {
        let away = 300_000.0 + dice.below(2_500_000) as f64;
        let (sin, cos) = (std::f64::consts::TAU * n as f64 / corners as f64).sin_cos();
        middle + Point::new((away * cos) as Nm, (away * sin) as Nm)
    };
    let outline: Vec<Point> = (0..corners).map(corner).collect();
    Zone {
        name: None,
        net: net(dice),
        layers: std::iter::once(layer).collect(),
        fills: vec![ZoneFill {
            layer,
            outline: outline.clone(),
            island: false,
        }],
        outline: vec![outline],
        priority: 0,
        pour: Default::default(),
        uuid: 0,
        clearance: [0, 200_000, 350_000][dice.below(3)],
        min_width: 100_000,
        join: PadJoin::Solid,
        spoke_gap: 500_000,
        spoke_width: 500_000,
        keepout: None,
        teardrop: false,
        locked: false,
        src: None,
    }
}
