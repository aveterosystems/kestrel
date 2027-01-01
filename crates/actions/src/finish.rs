//! What makes the layout look unfinished, of the parts that are on the board already.

use ecad_check::finish::{self, Fault, Unfinished};
use ecad_edit::{Command, PartPlace};
use ecad_model::{Board, DesignSettings, Schematic, to_mm};
use ecad_place::{Wish, measure};
use ecad_rules::Rules;

use crate::{
    kinds::{outline, placing::wishes::wishes},
    needs::needs_of,
};

/// What to mend, the worst of each kind first. On a board without an outline every part counts.
pub fn unfinished(board: &Board, schematic: &Schematic) -> Vec<Unfinished> {
    let on_board = outline::parts_on(board);
    let mut all = finish::unfinished(board, |part| on_board.as_ref().is_none_or(|on| on.contains(&part)));
    let is_turn = |one: &Unfinished| !matches!(one.what, Fault::OutOfLine { .. });
    if all.iter().any(is_turn) {
        let wishes = wishes(board, &needs_of(board, schematic));
        let now = off(board, &wishes);
        all.retain(|one| !is_turn(one) || is_worth_it(one, board, &wishes, now));
    }
    all
}

/// Whether a turn saves more than the layout needs lose by it. A capacitor has its supply at the pin that it is there for,
/// and a connector faces out of the board, whatever else they are joined to.
fn is_worth_it(one: &Unfinished, board: &Board, wishes: &[Wish], now: Option<f64>) -> bool {
    let (Fault::Turned { saves, .. } | Fault::Facing { saves, .. }) = one.what else {
        return true;
    };
    let turned = one.turned(board).into_iter().map(|(part, place)| PartPlace {
        part: part as u32,
        place,
        side: board.footprints[part].side,
    });
    let then = Command::Place(turned.collect())
        .on(board)
        .ok()
        .and_then(|edited| off(&edited.board, wishes));
    now.zip(then).is_none_or(|(now, then)| then - now < to_mm(saves))
}

/// How far off all the needs are together, in millimetres of wire.
fn off(board: &Board, wishes: &[Wish]) -> Option<f64> {
    let met = measure(
        &Rules::new(board, &DesignSettings::default(), crate::strokes_of),
        wishes,
    )
    .ok()?
    .wishes;
    Some(met.iter().map(|met| wishes[met.wish].weight * to_mm(met.off)).sum())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::*;

    use super::*;

    /// A part with two pads 5 mm apart whose nets lead to pads further apart behind it, each on the other side. It
    /// stands at the lower edge of the board with its body towards that.
    fn board(library: &str, name: &str) -> Board {
        let layer = |name: &str, kind| Layer {
            name: name.into(),
            kind,
            title: None,
            side: Side::Top,
        };
        let layers = vec![
            layer("F.Cu", LayerKind::Copper(CopperUse::Signal)),
            layer("F.Fab", LayerKind::Fab),
            layer("Edge.Cuts", LayerKind::Edge),
        ];
        let rect = |(left, top): (f64, f64), (right, bottom): (f64, f64), layer: u8| Shape {
            kind: ShapeKind::Rect {
                a: Point::mm(left, top),
                b: Point::mm(right, bottom),
                radius: 0,
            },
            width: 0,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(layer),
            net: NetId(0),
            src: None,
        };
        let pad = |x: f64, net: u32| Pad {
            number: net.to_string().into(),
            at: Point::mm(x, 0.0),
            size: (MM, MM),
            layers: LayerSet::from_iter([LayerId(0)]),
            net: NetId(net),
            ..Pad::default()
        };
        let part = |library: &str, name: &str, at: (f64, f64), pads: Vec<Pad>, shapes: Vec<Shape>| {
            let reference = Property {
                name: "Reference".into(),
                value: name.into(),
                text: None,
            };
            Arc::new(Footprint {
                uuid: name.into(),
                library: library.into(),
                properties: vec![reference],
                place: Placement {
                    at: Point::mm(at.0, at.1),
                    angle: 0.0,
                },
                pads,
                shapes,
                ..Footprint::default()
            })
        };
        let body = rect((-2.0, -4.0), (7.0, 5.0), 1);
        Board {
            layers: Arc::new(layers),
            nets: Arc::new(
                ["", "MOTOR_A", "MOTOR_B"]
                    .map(|name| Net {
                        name: name.into(),
                        class: 0,
                    })
                    .into(),
            ),
            footprints: Arc::new(vec![
                part(library, name, (17.5, 35.0), vec![pad(0.0, 1), pad(5.0, 2)], vec![body]),
                part(
                    "Test:Pads",
                    "U1",
                    (10.0, 10.0),
                    vec![pad(0.0, 2), pad(20.0, 1)],
                    Vec::new(),
                ),
            ]),
            shapes: Arc::new(vec![rect((0.0, 0.0), (40.0, 40.0), 2)]),
            ..Board::default()
        }
    }

    #[test]
    fn a_connector_at_the_edge_is_not_to_be_turned_into_the_board() {
        let named = |library, name| {
            let all = unfinished(&board(library, name), &Schematic::default());
            all.iter().any(|one| matches!(one.what, Fault::Turned { part: 0, .. }))
        };
        assert!(named("Test:Inductor", "L1"));
        assert!(!named("TerminalBlock:TerminalBlock_1x02", "J1"));
    }
}
