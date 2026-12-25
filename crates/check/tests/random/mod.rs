//! Small boards full of copper laid at random, on which much is too near or touches. Some pads and vias look different
//! on some layers or are drilled out again on others, some vias keep their net, and some parts join nets or pads.

use std::sync::Arc;

use ecad_model::*;

use crate::dice::Dice;
use crate::sketch::Files;

/// Parts of one pad each, in every shape, turned and not, and with holes and copper off the middle.
pub const PADS: [&str; 12] = [
    "smd circle (at 0 0) (size 1 1)",
    "smd rect (at 0 0) (size 1.2 0.4)",
    "smd rect (at 0.3 -0.2 30) (size 0.5 1.1)",
    "smd oval (at 0 0 75) (size 1.4 0.5)",
    "smd roundrect (at 0 0 10) (size 1.3 0.6) (roundrect_rratio 0.25)",
    "smd trapezoid (at 0 0) (size 1 0.8) (rect_delta 0 0.3)",
    "smd roundrect (at 0 0 200) (size 1 1) (roundrect_rratio 0.1) (chamfer_ratio 0.3) (chamfer top_left bottom_right)",
    "thru_hole oval (at 0 0 45) (size 1.6 1) (drill oval 0.9 0.4 (offset 0.2 0))",
    "thru_hole circle (at 0 0) (size 1 1) (drill 0.5)",
    "thru_hole circle (at 0 0) (size 1 1) (drill 0.5) (padstack (mode front_inner_back)
        (layer \"Inner\" (shape roundrect) (size 1.4 0.6) (roundrect_rratio 0.2))
        (layer \"B.Cu\" (shape rect) (size 0.8 1.3) (offset 0.2 0.1)))",
    "thru_hole rect (at 0 0 20) (size 1.2 0.8) (drill 0.4 (offset 0.1 0)) (padstack (mode custom)
        (layer \"In2.Cu\" (shape circle) (size 0.7 0.7)))",
    "smd custom (at 0 0 15) (size 0.3 0.3) (options (clearance outline) (anchor circle)) (primitives
        (gr_poly (pts (xy 0 0) (xy 1 0.2) (xy 0.4 0.4) (xy 0.5 1.1) (xy -0.2 0.6)) (width 0.1) (fill yes))
        (gr_arc (start -0.1 0) (mid -0.6 -0.3) (end -0.4 -0.9) (width 0.2)))",
];

/// Parts of several pads: one that ties two nets together, one that joins its pads inside, and one that does so with
/// pads of one number.
const PARTS: [(&str, [&str; 3]); 3] = [
    (
        "(net_tie_pad_groups \"1, 2\") (fp_poly (pts (xy -0.7 -0.1) (xy 0 -0.1) (xy 0 0.1) (xy -0.7 0.1))
            (stroke (width 0) (type solid)) (fill yes) (layer \"F.Cu\"))",
        ["1", "2", "3"],
    ),
    ("(jumper_pad_groups (\"1\" \"3\"))", ["1", "2", "3"]),
    ("(duplicate_pad_numbers_are_jumpers yes)", ["1", "2", "1"]),
];

/// The nets, layers and parts that boards are made from.
pub fn parts() -> (Board, DesignSettings) {
    let part = |(n, pad): (usize, &&str)| {
        let layers = if pad.starts_with("thru") { "*.Cu" } else { "F.Cu" };
        let pad = pad.replacen("(size", &format!("(layers \"{layers}\") (net 1 \"A\") (size"), 1);
        format!("(footprint \"P{n}\" (layer \"F.Cu\") (at 0 0) (pad \"1\" {pad}))\n")
    };
    let pads: String = PADS.iter().enumerate().map(part).collect();
    let several = |(n, (words, numbers)): (usize, &(&str, [&str; 3]))| {
        let pad = |(place, number): (usize, &&str)| {
            let x = place as f64 * 0.7 - 0.7;
            format!("(pad \"{number}\" smd rect (at {x} 0) (size 0.5 0.6) (layers \"F.Cu\") (net 1 \"A\"))")
        };
        let pads: String = numbers.iter().enumerate().map(pad).collect();
        format!("(footprint \"S{n}\" (layer \"F.Cu\") (at 0 0) {words} {pads})\n")
    };
    let several: String = PARTS.iter().enumerate().map(several).collect();
    Files::new("random", &(pads + &several), "", "", "[]").load()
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
            if pad.drill.is_some() {
                pad.machining = machining(&copper, dice);
            }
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
    let others = match dice.below(3) {
        0 => vec![(
            [copper[1], copper[last]].into_iter().collect(),
            [350_000, 950_000][dice.below(2)],
        )],
        _ => Vec::new(),
    };
    Via {
        at: spot(centre, dice),
        size: [400_000, 600_000, 801_234][dice.below(3)],
        others,
        drill: 300_000,
        machining: machining(copper, dice).filter(|_| kind == ViaKind::Through),
        kind,
        span: (copper[first], copper[last]),
        pads,
        net: net(dice),
        free: dice.below(3) == 0,
        ..Via::default()
    }
}

/// A hole that is drilled out again from the bottom, or that has a wide mouth at the top. Mostly none.
fn machining(copper: &[LayerId], dice: &mut Dice) -> Option<Box<Machining>> {
    let last = copper.len() - 1;
    let machining = match dice.below(6) {
        0 => Machining {
            back_drills: [
                None,
                Some(BackDrill {
                    width: [550_000, 1_100_000][dice.below(2)],
                    span: (copper[last], copper[1 + dice.below(last)]),
                }),
            ],
            ..Machining::default()
        },
        1 => Machining {
            recesses: [
                Some(Recess {
                    width: 1_500_000,
                    depth: 700_000,
                    cone: [None, Some(90.0)][dice.below(2)],
                }),
                None,
            ],
            ..Machining::default()
        },
        _ => return None,
    };
    Some(Box::new(machining))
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
