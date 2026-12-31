//! The planes of a supply: where its copper and that of ground face each other across one sheet of insulation.

use ecad_model::{Board, LayerId, NetId, Point, StackKind, to_mm};
use i_overlay::core::overlay_rule::OverlayRule;

use super::cavity::{COPPER, Cavity, Port};
use crate::copper::{self, Outlines};
use crate::stack::Stack;

/// KiCad's figures for FR-4 where the stackup gives none.
const USUAL_PERMITTIVITY: f64 = 4.5;
const USUAL_LOSS_TANGENT: f64 = 0.02;
/// Planes that fill this much of the box around them are taken as that box. Our own choice: the cavity of a box is
/// exact for a box, and how far notches and holes move its resonances isn't checked.
const SQUARE_ENOUGH: f64 = 0.9;

/// Facing copper of a supply and of ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Planes {
    pub layers: [LayerId; 2],
    /// Square metres of copper that face each other.
    pub area: f64,
    /// Metres of insulation between them.
    pub apart: f64,
    pub permittivity: f64,
    pub loss_tangent: f64,
    /// The stackup gave no permittivity or loss tangent, and FR-4 was taken.
    pub assumed: bool,
    /// When the copper is as good as a rectangle: the cavity and where the load is on it.
    pub cavity: Option<(Cavity, Port)>,
    /// The planes' first resonance as a box, for planes that aren't.
    pub box_resonance: f64,
}

impl Planes {
    /// What the planes hold between them, from their real area.
    pub fn farads(&self) -> f64 {
        crate::impedance::ELECTRIC * self.permittivity * self.area / self.apart
    }
}

/// The largest planes of `supply` against `ground` on neighbouring layers, if there are any. `load` is where the load
/// meets them, and `side` its port.
pub(crate) fn planes(
    board: &Board,
    stack: &Stack,
    [supply, ground]: [NetId; 2],
    load: Point,
    side: f64,
) -> Option<Planes> {
    let mut best: Option<Planes> = None;
    for (n, two) in stack.copper.windows(2).enumerate() {
        let apart = stack.gaps[n];
        for (first, second) in [(supply, ground), (ground, supply)] {
            let facing = facing(board, [two[0].id, two[1].id], [first, second]);
            let area = copper::area(&facing);
            if area <= 0.0 || best.as_ref().is_some_and(|b| b.area / b.apart >= area / apart) {
                continue;
            }
            let (permittivity, loss_tangent, assumed) = insulation(board, [two[0].id, two[1].id]);
            let mut found = Planes {
                layers: [two[0].id, two[1].id],
                area,
                apart,
                permittivity,
                loss_tangent,
                assumed,
                cavity: None,
                box_resonance: 0.0,
            };
            shape(&mut found, &facing, load, side);
            best = Some(found);
        }
    }
    best
}

/// What copper of the first net on the first layer and of the second net on the second have in common.
fn facing(board: &Board, layers: [LayerId; 2], nets: [NetId; 2]) -> Outlines {
    let one = copper::on_layer(board, layers[0], Some(nets[0]));
    let other = copper::on_layer(board, layers[1], Some(nets[1]));
    copper::combined(&one, &other, OverlayRule::Intersect)
}

/// The box of the planes, which is their cavity when they fill it.
fn shape(planes: &mut Planes, facing: &Outlines, load: Point, side: f64) {
    let (min, max) = facing
        .iter()
        .flatten()
        .fold(([i64::MAX; 2], [i64::MIN; 2]), |(lo, hi), p| {
            ([lo[0].min(p.x), lo[1].min(p.y)], [hi[0].max(p.x), hi[1].max(p.y)])
        });
    let metres = |nm: i64| to_mm(nm) * 1e-3;
    let cavity = Cavity {
        a: metres(max[0] - min[0]),
        b: metres(max[1] - min[1]),
        d: planes.apart,
        permittivity: planes.permittivity,
        loss_tangent: planes.loss_tangent,
        conductivity: COPPER,
    };
    planes.box_resonance = cavity.first_resonance();
    let port = Port {
        x: metres(load.x - min[0]).clamp(0.0, cavity.a),
        y: metres(load.y - min[1]).clamp(0.0, cavity.b),
        side,
    };
    if planes.area >= SQUARE_ENOUGH * cavity.a * cavity.b {
        planes.cavity = Some((cavity, port));
    }
}

/// The permittivity and loss tangent between two copper layers, and whether they were assumed.
fn insulation(board: &Board, layers: [LayerId; 2]) -> (f64, f64, bool) {
    let at = |id: LayerId| board.stackup.iter().position(|s| s.kind == StackKind::Copper(id));
    let (Some(a), Some(b)) = (at(layers[0]), at(layers[1])) else {
        return (USUAL_PERMITTIVITY, USUAL_LOSS_TANGENT, true);
    };
    let between = &board.stackup[a.min(b) + 1..a.max(b)];
    let sheets = between
        .iter()
        .filter(|s| matches!(s.kind, StackKind::Core | StackKind::Prepreg));
    let (mut thick, mut over, mut lossy, mut assumed) = (0.0, 0.0, 0.0, false);
    for sheet in sheets {
        let t = sheet.thickness as f64;
        let e = sheet.permittivity.unwrap_or(USUAL_PERMITTIVITY);
        assumed |= sheet.permittivity.is_none() || sheet.loss_tangent.is_none();
        thick += t;
        // Sheets one over the other are capacitors in a row.
        over += t / e;
        lossy += t * sheet.loss_tangent.unwrap_or(USUAL_LOSS_TANGENT);
    }
    if thick <= 0.0 {
        return (USUAL_PERMITTIVITY, USUAL_LOSS_TANGENT, true);
    }
    (thick / over, lossy / thick, assumed)
}
