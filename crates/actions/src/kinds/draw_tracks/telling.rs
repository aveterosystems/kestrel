//! What came of each track.

use ecad_connect::{Connectivity, End as Open, ItemId as Joined};
use ecad_model::{Board, LayerId, NetId, Nm, Point, to_mm};
use ecad_route::{Clash, ClashKind};
use ecad_rules::ItemId;

use super::{Drawing, End, Step, drawing::Laid};
use crate::{
    names::net_name,
    words::{counted, listed, mm, trimmed},
};

/// Such as "U1.3 to C4.1".
pub(super) fn name(drawing: &Drawing, board: &Board) -> String {
    let end = |end: &End| match end {
        End::Place(place) => at(*place),
        End::Pads { part, pads } => pad(board, *part, pads[0]),
    };
    let last = drawing.way.iter().rev().find_map(|step| match step {
        Step::To(to) => Some(end(to)),
        Step::Nearest => Some("nearest".to_owned()),
        Step::Layer(_) => None,
    });
    format!("{} to {}", end(&drawing.from), last.unwrap_or_default())
}

/// Such as "SDA, 12.4 mm (9.8 straight), 1 via."
pub(super) fn drawn(laid: &Laid, board: &Board) -> String {
    let short = |length: f64| mm(length as Nm / 10_000 * 10_000);
    let mut text = format!(
        "{}, {} ({} straight), {}.",
        net_name(board, laid.net),
        short(laid.length),
        short(laid.straight),
        counted(laid.vias, "via")
    );
    if let Some(end) = laid.open_end {
        text += &format!(" It ends free at {}.", at(end));
    }
    text
}

/// What is still open of each net, once, at the last of its tracks.
pub(super) fn add_open(lines: &mut [String], drawn: &[(usize, NetId)], board: &Board) {
    let connected = Connectivity::new(board);
    for (n, (line, net)) in drawn.iter().enumerate() {
        if drawn[n + 1..].iter().any(|(_, later)| later == net) {
            continue;
        }
        let open = connected.lines_of(*net);
        let open = open.map(|line| format!("{} to {}", open_end(line.from, board), open_end(line.to, board)));
        let open: Vec<String> = open.collect();
        lines[*line] += &match open.is_empty() {
            true => " All of the net is joined.".to_owned(),
            false => format!(" Still open on it: {}.", listed(open, 6)),
        };
    }
}

/// Why it didn't get to a place.
pub(super) fn stopped(end: Point, to: Point, on: LayerId, blocking: &[Clash], board: &Board) -> String {
    let what: Vec<String> = blocking.iter().map(|clash| in_the_way(clash, board)).collect();
    let why = match what.is_empty() {
        true => "No way there on this layer: something lies across it".to_owned(),
        false => format!("At {}: {}", at(to), listed(what, 3)),
    };
    format!("It got to {} on {}. {why}.", at(end), layer(board, on))
}

fn in_the_way(clash: &Clash, board: &Board) -> String {
    let (found, wanted) = (mm(clash.found.max(0)), mm(clash.wanted));
    let to = |what: String| format!("{found} to {what}, needs {wanted}");
    match clash.kind {
        ClashKind::Copper => to(thing(clash.item, board)),
        ClashKind::Hole => to(format!("the hole of {}", thing(clash.item, board))),
        ClashKind::Holes => format!("{found} between holes, needs {wanted}"),
        ClashKind::Edge => to("the board edge".into()),
        ClashKind::Outside => "outside the board".into(),
        ClashKind::Forbidden => "a rule area forbids it".into(),
        ClashKind::InPad => "no via in a pad".into(),
        ClashKind::TooNarrow => format!("{found} wide, minimum {wanted}"),
        ClashKind::TooWide => format!("{found} wide, maximum {wanted}"),
    }
}

/// Such as "U1.4 (GND)" or "a track of SDA".
fn thing(item: Option<ItemId>, board: &Board) -> String {
    let of = |what: &str, net| format!("{what} of {}", net_name(board, net));
    match item {
        Some(ItemId::Pad(part, n)) => {
            let net = board.footprints[part as usize].pads[n as usize].net;
            format!("{} ({})", pad(board, part as usize, n as usize), net_name(board, net))
        }
        Some(ItemId::Track(n)) => of("a track", board.tracks[n as usize].net),
        Some(ItemId::Via(n)) => of("a via", board.vias[n as usize].net),
        Some(ItemId::Zone(n)) => of("an area", board.zones[n as usize].net),
        _ => "a drawing".into(),
    }
}

fn open_end(end: Open, board: &Board) -> String {
    match end.item {
        Joined::Pad { footprint, pad: n } => pad(board, footprint, n),
        _ => format!("copper at {}", at(end.at)),
    }
}

fn pad(board: &Board, part: usize, pad: usize) -> String {
    let part = &board.footprints[part];
    format!("{}.{}", part.reference(), part.pads[pad].number)
}

pub(super) fn layer(board: &Board, layer: LayerId) -> &str {
    &board.layers[layer.0 as usize].name
}

/// Such as "12.35, 40.1".
pub(super) fn at(place: Point) -> String {
    let figure = |length| trimmed(to_mm(length), 2);
    format!("{}, {}", figure(place.x), figure(place.y))
}
