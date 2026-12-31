//! Which small parts belong in front of the pins of a connector: those that its signals go through, and those that guard
//! or hold them.

use std::collections::HashSet;

use ecad_edit::{Item, body};
use ecad_model::{Board, Footprint, MM, NetId, Nm, Pad, Point, Rect, Schematic};
use ecad_needs::{Ask, Circuit, Kind, Need, Sure, part_with};
use ecad_nets::is_ground;
use ecad_place::{Need as Wanted, PadRef, Row, Wish, is_connector};
use ecad_rules::BoardEdge;

use super::facing::facing;

/// Larger parts aren't there for one pin.
const LARGEST: Nm = 4 * MM;
/// What a row of them takes.
const ONE_ROW: Nm = 2 * MM;
/// A net with more pads than this isn't the connector's own.
const MOST_PADS: usize = 5;

/// For each connector the rows of parts in front of its pins: what goes to ground first, so that a pulse gets to it
/// before anything else, then what goes to a supply, and then what the lines go through.
pub(super) fn fronts(board: &Board, schematic: &Schematic, needs: &[Need]) -> Vec<Wish> {
    let nets = || (1..board.nets.len() as u32).map(NetId);
    let circuit = Circuit::read(board, schematic);
    let supplies = circuit.supply_nets(circuit.rails(nets()).into_iter().map(|rail| rail.net));
    let mut pads = vec![0; board.nets.len()];
    let all = board.footprints.iter().flat_map(|part| &part.pads);
    all.for_each(|pad| pads[pad.net.0 as usize] += 1);
    let is_signal = |net: NetId| net != NetId::NONE && !supplies.contains(&net) && pads[net.0 as usize] <= MOST_PADS;
    let edge = BoardEdge::new(board);
    let outline = edge.bounds();
    let middle = Point::new((outline.min.x + outline.max.x) / 2, (outline.min.y + outline.max.y) / 2);
    let mut taken = wanted_elsewhere(board, needs);
    let mut found = Vec::new();
    for (n, connector) in (0..).zip(board.footprints.iter()) {
        if !is_connector(connector) {
            continue;
        }
        let is_there = edge.contains(connector.place.at) == Some(true);
        let middle = is_there.then_some(middle);
        let Some(faces) = to_parts(board, connector, middle) else {
            continue;
        };
        let own: HashSet<NetId> = connector
            .pads
            .iter()
            .map(|pad| pad.net)
            .filter(|net| is_signal(*net))
            .collect();
        let has_room = !is_there || edge.contains(before(connector, faces)) != Some(false);
        let is_before = has_room && are_at_front(connector, &own, faces);
        let faces = match is_before {
            true => faces,
            false => to_end(connector, faces, middle),
        };
        let mut rows = [Vec::new(), Vec::new(), Vec::new()];
        for (part, f) in (0..).zip(board.footprints.iter()) {
            let is_near = |pad: &Pad| own.contains(&pad.net);
            let Some(pad) = f.pads.iter().position(is_near).filter(|_| f.side == connector.side) else {
                continue;
            };
            if part == n || !is_small(board, part, f) || !taken.insert(part) {
                continue;
            }
            let other = f.pads[1 - pad].net;
            let row = match other {
                _ if is_ground(&board.nets[other.0 as usize].name) => 0,
                _ if supplies.contains(&other) => 1,
                _ => 2,
            };
            rows[row].push(PadRef { part, pad: pad as u32 });
        }
        let row = |(n, parts)| Row {
            parts,
            // At the end of the pins the lines come one after the other, too close for parts across them.
            is_beside: n < 2 && is_before,
        };
        let rows = rows.into_iter().enumerate().map(row);
        let rows: Vec<Row> = rows.filter(|row| !row.parts.is_empty()).collect();
        if !rows.is_empty() {
            found.push(Wish {
                need: Wanted::InFront { part: n, faces, rows },
                weight: 1.0,
            });
        }
    }
    found
}

fn is_small(board: &Board, part: u32, f: &Footprint) -> bool {
    let size = body(board, Item::Footprint(part));
    let size = size.max - size.min;
    f.pads.len() == 2 && size.x.max(size.y) <= LARGEST && !is_connector(f)
}

/// The way from the pins of a connector to the parts in front of them, in its own drawing: away from the edge that it
/// opens to. A pin header opens up, and there it is across its rows and to the middle of the board, if it has its place
/// there already. `None` where the pins stand one behind the other that way.
fn to_parts(board: &Board, part: &Footprint, middle: Option<Point>) -> Option<f64> {
    let own = facing(board, part);
    let is_level = pins_along(part, |at| at.x) >= pins_along(part, |at| at.y);
    if own.opens {
        let faces = own.angle + 180.0;
        return (is_level == ((faces.rem_euclid(180.0) - 90.0).abs() < 45.0)).then_some(faces);
    }
    let to = match middle {
        Some(middle) => (middle - part.place.at).rotated(-part.place.angle),
        // It will have this side at the edge.
        None => Point::new(-MM, 0).rotated(own.angle),
    };
    Some(match is_level {
        true if to.y > 0 => 270.0,
        true => 90.0,
        false if to.x > 0 => 0.0,
        false => 180.0,
    })
}

/// Whether the pins of these nets are in the half of a connector that the parts would be at. A card socket may have
/// them at its other end, and its body between them and the parts. Then those stand at the end of the row of pins.
fn are_at_front(f: &Footprint, nets: &HashSet<NetId>, faces: f64) -> bool {
    let whole = Rect::around(f.pads.iter().map(|pad| pad.at));
    let middle = Point::new((whole.min.x + whole.max.x) / 2, (whole.min.y + whole.max.y) / 2);
    let pins = f.pads.iter().filter(|pad| nets.contains(&pad.net));
    let ahead = |pad: &Pad| (pad.at - middle).rotated(-faces).x;
    let (sum, count) = pins.map(ahead).fold((0, 0), |(sum, count), x| (sum + x, count + 1));
    sum >= -count * MM / 2
}

/// Where the first row would end in front of the middle of a connector.
fn before(f: &Footprint, faces: f64) -> Point {
    let ends = f.pads.iter().map(|pad| {
        let half = pad.size.0.max(pad.size.1) / 2;
        pad.at.rotated(-faces).x + half
    });
    let out = Point::new(ends.max().unwrap_or(0) + ONE_ROW, 0);
    f.place.apply(out.rotated(faces))
}

/// The way to one end of a row of pins that its body or the edge of the board keeps parts from, the end nearer to the middle of the board.
fn to_end(f: &Footprint, faces: f64, middle: Option<Point>) -> f64 {
    let to_middle = middle.map_or(Point::default(), |middle| (middle - f.place.at).rotated(-f.place.angle));
    let ahead = |turn: f64| to_middle.rotated(-faces - turn).x;
    faces + if ahead(90.0) >= ahead(-90.0) { 90.0 } else { -90.0 }
}

/// How many places its pads have along one way.
fn pins_along(part: &Footprint, along: impl Fn(Point) -> Nm) -> usize {
    let places: HashSet<Nm> = part.pads.iter().map(|pad| along(pad.at)).collect();
    places.len()
}

/// The parts that belong at a pin of something else: there is a limit to how far off they are, they tell a chip how to
/// work, they are in a loop of current, or they are known to be at an output, whose edges they slow down.
fn wanted_elsewhere(board: &Board, needs: &[Need]) -> HashSet<u32> {
    let part = |id: &str| part_with(board, id).map(|part| part as u32);
    let is_plug = |id: &str| part_with(board, id).is_some_and(|part| is_connector(&board.footprints[part]));
    let mut parts = HashSet::new();
    for need in needs {
        match &need.ask {
            Ask::Near { what, to, limit, .. } if !is_plug(&to.part) => {
                let is_driven = need.kind == Kind::Series && need.sure == Sure::Certain;
                if limit.is_some() || is_driven || need.kind == Kind::Setting {
                    parts.extend(part(what.part()));
                }
            }
            Ask::Loop { pads } => parts.extend(pads.iter().filter_map(|pad| part(&pad.part))),
            _ => {}
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::*;

    use super::*;

    /// A part whose pads are 2 mm apart from top to bottom, each on a net.
    fn part(reference: &str, nets: &[u32]) -> Arc<Footprint> {
        let pad = |(n, &net): (usize, &u32)| Pad {
            number: (n + 1).to_string().into(),
            at: Point::mm(0.0, 2.0 * n as f64),
            size: (MM, MM),
            net: NetId(net),
            ..Pad::default()
        };
        let reference = Property {
            name: "Reference".into(),
            value: reference.into(),
            text: None,
        };
        Arc::new(Footprint {
            properties: vec![reference],
            pads: nets.iter().enumerate().map(pad).collect(),
            ..Footprint::default()
        })
    }

    #[test]
    fn what_guards_a_line_comes_first_then_what_it_goes_through_and_supplies_have_none() {
        let names = ["", "GND", "+3V3", "SDA", "SCL", "SDA_MCU", "BUS"];
        let net = |name: &str| Net {
            name: name.into(),
            class: 0,
        };
        let parts = [
            part("J1", &[1, 2, 3, 4, 6]),
            part("R1", &[5, 3]),
            part("D1", &[4, 1]),
            part("C1", &[2, 1]),
            part("U1", &[5, 4, 1, 2, 6]),
            // Six parts on a net are no longer there for the connector.
            part("R2", &[6, 0]),
            part("R3", &[6, 0]),
            part("R4", &[6, 0]),
            part("R5", &[6, 0]),
        ];
        let board = Board {
            nets: Arc::new(names.map(net).to_vec()),
            footprints: Arc::new(parts.to_vec()),
            ..Board::default()
        };
        let needs = |board: &Board| -> Vec<Wanted> {
            let wishes = fronts(board, &Schematic::default(), &[]);
            wishes.into_iter().map(|wish| wish.need).collect()
        };
        let [Wanted::InFront { part: 0, rows, .. }] = &needs(&board)[..] else {
            panic!("{:?}", needs(&board))
        };
        let row = |part, pad, is_beside| Row {
            parts: vec![PadRef { part, pad }],
            is_beside,
        };
        assert_eq!(rows[..], [row(2, 0, true), row(1, 1, false)]);
    }

    #[test]
    fn parts_stand_at_the_end_of_pins_that_the_edge_of_the_board_is_before() {
        let names = ["", "GND", "CLK", "DAT"];
        let nets = names.map(|name| Net {
            name: name.into(),
            class: 0,
        });
        let layer = |name: &str, kind| Layer {
            name: name.into(),
            title: None,
            kind,
            side: Side::Top,
        };
        let layers = [layer("Edge.Cuts", LayerKind::Edge), layer("F.Fab", LayerKind::Fab)];
        let drawn = |layer, from: (f64, f64), to: (f64, f64)| Shape {
            kind: ShapeKind::Rect {
                a: Point::mm(from.0, from.1),
                b: Point::mm(to.0, to.1),
                radius: 0,
            },
            layer: LayerId(layer),
            width: MM / 10,
            style: LineStyle::Solid,
            fill: Fill::None,
            net: NetId::NONE,
            src: None,
        };
        let faces = |x: f64| {
            // It opens to the left, as its body reaches out over its pins there.
            let mut socket = part("J1", &[2, 3, 1]);
            let own = Arc::make_mut(&mut socket);
            own.place.at = Point::mm(x, 20.0);
            own.shapes = vec![drawn(1, (-10.0, -1.0), (1.0, 5.0))];
            let board = Board {
                nets: Arc::new(nets.to_vec()),
                layers: Arc::new(layers.to_vec()),
                shapes: Arc::new(vec![drawn(0, (0.0, 0.0), (40.0, 40.0))]),
                footprints: Arc::new(vec![socket, part("R1", &[2, 1])]),
                ..Board::default()
            };
            let wishes = fronts(&board, &Schematic::default(), &[]);
            let Some(Wanted::InFront { faces, .. }) = wishes.first().map(|wish| &wish.need) else {
                panic!("{wishes:?}")
            };
            faces.rem_euclid(360.0)
        };
        assert_eq!((faces(30.0), faces(39.0) % 180.0), (0.0, 90.0));
    }

    #[test]
    fn parts_stand_at_the_end_of_the_pins_of_a_socket_whose_body_is_before_them() {
        let socket = |ends: f64| {
            let mut socket = part("J1", &[2, 3, 4, 1, 1]);
            for tab in &mut Arc::make_mut(&mut socket).pads[3..] {
                tab.at.x = (ends * MM as f64) as Nm;
            }
            socket
        };
        let found = |ends: f64| {
            let names = ["", "GND", "CLK", "DAT", "CMD"];
            let nets = names.map(|name| Net {
                name: name.into(),
                class: 0,
            });
            let board = Board {
                nets: Arc::new(nets.to_vec()),
                footprints: Arc::new(vec![socket(ends), part("R1", &[2, 1])]),
                ..Board::default()
            };
            let wishes = fronts(&board, &Schematic::default(), &[]);
            let [Wanted::InFront { faces, .. }] = wishes.iter().map(|wish| &wish.need).collect::<Vec<_>>()[..] else {
                panic!("{wishes:?}")
            };
            *faces
        };
        assert_eq!((found(-12.0) - found(12.0)).abs(), 90.0);
    }
}
