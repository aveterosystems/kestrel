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
const ALL_ROWS: Nm = 3 * ONE_ROW;
/// A net with more pads than this isn't the connector's own.
const MOST_PADS: usize = 5;
/// So many lines are shared out between both ends of a row of pins.
const TWO_ENDS: usize = 4;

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
        // Not every drawing says which side opens. One that stands with that side to the board has its parts at the other.
        let back = before(connector, faces + 180.0, ALL_ROWS);
        let has_back = edge.contains(back) == Some(true) && !body(board, Item::Footprint(n)).contains(back);
        let has_ahead = edge.contains(before(connector, faces, ALL_ROWS)) != Some(false);
        let faces = match is_there && !has_ahead && has_back {
            true => faces + 180.0,
            false => faces,
        };
        let own: HashSet<NetId> = connector
            .pads
            .iter()
            .map(|pad| pad.net)
            .filter(|net| is_signal(*net))
            .collect();
        let has_room = !is_there || edge.contains(before(connector, faces, ONE_ROW)) != Some(false);
        let is_before = has_room && are_at_front(connector, &own, faces);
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
        if !is_before {
            join_the_second(board, &mut rows);
        }
        let row = |(n, parts)| Row {
            parts,
            is_beside: n < 2,
        };
        let rows: Vec<Row> = rows.into_iter().enumerate().map(row).collect();
        let sides = match is_before {
            true => vec![(faces, rows)],
            false => at_ends(board, connector, rows, faces, middle, |at| {
                !is_there || edge.contains(at) != Some(false)
            }),
        };
        for (faces, mut rows) in sides {
            rows.retain(|row| !row.parts.is_empty());
            if !rows.is_empty() {
                found.push(Wish {
                    need: Wanted::InFront { part: n, faces, rows },
                    weight: 1.0,
                });
            }
        }
    }
    found
}

/// At the end of the pins there is little room, so what a line goes through stands in the second row where the line has
/// nothing there.
fn join_the_second(board: &Board, rows: &mut [Vec<PadRef>; 3]) {
    let net = |pad: &PadRef| board.footprints[pad.part as usize].pads[pad.pad as usize].net;
    let [_, second, third] = rows;
    let taken: HashSet<NetId> = second.iter().map(net).collect();
    second.extend(third.extract_if(.., |pad| !taken.contains(&net(pad))));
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

/// So far in front of the pads of a connector, on the line through its place.
fn before(f: &Footprint, faces: f64, by: Nm) -> Point {
    let ends = f.pads.iter().map(|pad| {
        let half = pad.size.0.max(pad.size.1) / 2;
        pad.at.rotated(-faces).x + half
    });
    let out = Point::new(ends.max().unwrap_or(0) + by, 0);
    f.place.apply(out.rotated(faces))
}

/// The rows for the ends of a row of pins that its body or the edge of the board keeps parts from. Each line goes
/// to the end that its pin is nearer to, as on the boards of Phil's Lab. Few of them, and those of a connector without
/// room at both ends by `has_room`, all go to the end nearer to the middle of the board.
fn at_ends(
    board: &Board,
    f: &Footprint,
    rows: Vec<Row>,
    faces: f64,
    middle: Option<Point>,
    has_room: impl Fn(Point) -> bool,
) -> Vec<(f64, Vec<Row>)> {
    let to_middle = middle.map_or(Point::default(), |middle| (middle - f.place.at).rotated(-f.place.angle));
    let ahead = |turn: f64| to_middle.rotated(-faces - turn).x;
    let mut ends = [faces + 90.0, faces - 90.0];
    if ahead(90.0) < ahead(-90.0) {
        ends.reverse();
    }
    let net = |pad: &PadRef| board.footprints[pad.part as usize].pads[pad.pad as usize].net;
    let has_part = |of: NetId| rows.iter().any(|row| row.parts.iter().any(|pad| net(pad) == of));
    let along = |pad: &Pad| pad.at.rotated(-ends[0]).x;
    let whole = f.pads.iter().map(|pad| (along(pad), along(pad)));
    let whole = whole.reduce(|all, one| (all.0.min(one.0), all.1.max(one.1)));
    let is_nearer = |pad: &Pad| whole.is_some_and(|(least, most)| 2 * along(pad) >= least + most);
    let pins: Vec<&Pad> = f.pads.iter().filter(|pad| has_part(pad.net)).collect();
    let lines: HashSet<NetId> = pins.iter().map(|pad| pad.net).collect();
    if lines.len() < TWO_ENDS || !ends.iter().all(|end| has_room(before(f, *end, ONE_ROW))) {
        return vec![(ends[0], rows)];
    }
    let nearer: HashSet<NetId> = pins.iter().filter(|pad| is_nearer(pad)).map(|pad| pad.net).collect();
    let of = |is_nearer: bool| {
        let row = |row: &Row| Row {
            parts: row
                .parts
                .iter()
                .copied()
                .filter(|pad| nearer.contains(&net(pad)) == is_nearer)
                .collect(),
            ..*row
        };
        rows.iter().map(row).collect()
    };
    vec![(ends[0], of(true)), (ends[1], of(false))]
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
mod tests;
