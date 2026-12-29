//! What no layout of a board can give.

use ecad_model::{Footprint, Nm, Pad, Rect, Side};
use ecad_needs::{Ask, Spot, part_with};
use ecad_rules::{Rules, shape};

use crate::kinds::outline;

/// Refuses what no layout can give: two pads closer than the courtyards of their parts let them, two parts further apart
/// than the board is large, or an area that its parts don't fit in.
pub(crate) fn possible(rules: &Rules, ask: &Ask, length: &dyn Fn(Nm) -> String) -> Result<(), String> {
    let board = rules.board();
    let with = |id: &str| part_with(board, id).map(|at| &*board.footprints[at]);
    match ask {
        Ask::Near {
            what,
            to,
            limit: Some(limit),
            ..
        } => {
            let (Some(one), Some(other)) = (with(what.part()), with(&to.part)) else {
                return Ok(());
            };
            // On the two sides of the board one can lie under the other.
            if one.side != other.side {
                return Ok(());
            }
            let at = |pad: &&Pad| pad.number == to.number;
            let net = other.pads.iter().find(at).map(|pad| pad.net);
            let own = |pad: &&Pad| match what {
                Spot::Pin(pin) => pad.number == pin.number,
                Spot::Part(_) => Some(pad.net) == net,
            };
            let least = inside(rules, one, own) + inside(rules, other, at);
            if *limit < least {
                return Err(format!(
                    "{} can't come closer to {}.{} than {}: that far their pads lie inside the courtyards. Ask for that \
                     or more.",
                    one.reference(),
                    other.reference(),
                    to.number,
                    length(round_up(least))
                ));
            }
            Ok(())
        }
        Ask::Apart { least, .. } => {
            let Some(edge) = outline::edge(board) else {
                return Ok(());
            };
            let across = edge.min.distance(edge.max) as Nm;
            match *least > across {
                true => Err(format!(
                    "The board is only {} across.",
                    length(across / 100_000 * 100_000)
                )),
                false => Ok(()),
            }
        }
        Ask::Within { parts, area, .. } => fits(rules, parts.iter().filter_map(|id| with(id)), area, length),
        _ => Ok(()),
    }
}

/// Whether the part of an area that is on the board has room for the courtyards of some parts, on each side.
fn fits<'a>(
    rules: &Rules,
    parts: impl Iterator<Item = &'a Footprint>,
    area: &Rect,
    length: &dyn Fn(Nm) -> String,
) -> Result<(), String> {
    let edge = outline::edge(rules.board()).unwrap_or(*area);
    let size = |low: Nm, high: Nm| (high - low).max(0);
    let across = size(area.min.x.max(edge.min.x), area.max.x.min(edge.max.x));
    let down = size(area.min.y.max(edge.min.y), area.max.y.min(edge.max.y));
    if across == 0 || down == 0 {
        return Err("The area is off the board.".into());
    }
    let mut taken = [0.0; 2];
    for part in parts {
        if let Some(own) = rules.courtyards(part).on(part.side).map(|outline| outline.bounds) {
            let room = (own.max.x - own.min.x) as f64 * (own.max.y - own.min.y) as f64;
            taken[usize::from(part.side == Side::Bottom)] += room;
        }
    }
    if taken[0].max(taken[1]) > across as f64 * down as f64 {
        return Err(format!(
            "The parts don't fit in {} by {}. Make the area larger.",
            length(across),
            length(down)
        ));
    }
    Ok(())
}

/// How far the outermost of some pads of a part lies inside its courtyard. Nothing for a part that isn't square to the
/// board or has no courtyard.
fn inside(rules: &Rules, part: &Footprint, which: impl Fn(&&Pad) -> bool) -> Nm {
    if part.place.angle.rem_euclid(90.0) > 0.01 {
        return 0;
    }
    let courtyards = rules.courtyards(part);
    let Some(around) = courtyards.on(part.side).map(|outline| outline.bounds) else {
        return 0;
    };
    let depth = |pad: &Pad| {
        let covered = shape::pad(pad, &part.place, 0)
            .into_iter()
            .fold(Rect::EMPTY, |all, piece| all.union(piece.bounds()));
        let sides = [
            covered.min.x - around.min.x,
            covered.min.y - around.min.y,
            around.max.x - covered.max.x,
            around.max.y - covered.max.y,
        ];
        sides.into_iter().min().unwrap_or(0).max(0)
    };
    part.pads.iter().filter(which).map(depth).min().unwrap_or(0)
}

/// To a tenth of a millimetre, which is as fine as parts are placed.
fn round_up(length: Nm) -> Nm {
    (length + 99_999) / 100_000 * 100_000
}
