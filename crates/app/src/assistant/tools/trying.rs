//! `try_places`: several ways to place parts, each looked at and none kept. It answers what one would otherwise turn and
//! measure in one's head: where the pins come to lie, which nets cross, and what overlaps.

use std::collections::BTreeMap;

use ecad_assist::{StepWords, Tool};
use ecad_model::{Footprint, MM, NetId, Nm, Point};
use ecad_nets::is_ground;
use ecad_rules::shape::pad_centre;
use serde_json::{Value, json};

use super::{Known, writing::listed};

pub(super) const NAME: &str = "try_places";
/// More ways than this at once are too many pictures.
const MOST: usize = 4;
/// Pads this near a line lie on it.
const IN_LINE: Nm = MM / 10;

pub(super) fn tool() -> Tool {
    let moving = ecad_actions::find("move_parts").map(|kind| (kind.takes)());
    let parts = moving.map_or(Value::Null, |takes| takes["parts"].clone());
    Tool {
        name: NAME,
        about: "Looks at up to four ways to place or turn parts, and keeps none. For each it answers on which side the \
                pins of each part come to lie and with which nets, which nets cross which, the estimated tracks, what \
                overlaps, which layout needs aren't met, and a picture of the top. Use it in place of turning parts in your head. \
                Then give the best to move_parts.",
        takes: json!({ "ways": { "type": "array", "maxItems": MOST, "items": parts } }),
        needs: &["ways"],
        changes: false,
        words: StepWords {
            running: "Trying",
            done: "Tried",
            failed: "Couldn't try",
            what: |_| "places for parts".to_owned(),
        },
    }
}

/// The ways, each as what `move_parts` takes.
pub(super) fn ways(given: &Value) -> Result<Vec<Value>, String> {
    let ways = given["ways"].as_array().filter(|ways| !ways.is_empty());
    let ways = ways.ok_or("ways has to be a list, with a list of parts for each way.")?;
    if ways.len() > MOST {
        return Err(format!("Try at most {MOST} ways at once."));
    }
    Ok(ways.iter().map(|parts| json!({ "parts": parts })).collect())
}

/// What came of a way, for the agent.
pub(super) fn in_words(known: &Known, said: &str, given: &Value) -> String {
    let board = &known.design.board;
    let names = given["parts"].as_array().into_iter().flatten();
    let names: Vec<&str> = names.filter_map(|part| part["part"].as_str()).collect();
    let moved = board.footprints.iter().filter(|part| names.contains(&part.reference()));
    let mut out = vec![said.to_owned()];
    out.extend(moved.filter_map(|part| {
        let sides = sides(part, |net| known.net_name(net));
        (!sides.is_empty()).then(|| format!("{} {}", part.reference(), sides.join("; ")))
    }));
    out.push(match crossed(known) {
        crossed if crossed.is_empty() => "No straight lines between pads cross, ground aside.".to_owned(),
        crossed => format!(
            "Straight lines between pads that cross, ground aside: {}",
            crossed.join("; ")
        ),
    });
    out.join("\n")
}

/// The pins of a part side by side, such as "right, top to bottom: 1 +5V, 2 SDA". Nothing for parts of two or three.
fn sides(part: &Footprint, net: impl Fn(NetId) -> String) -> Vec<String> {
    let pads: Vec<(Point, String)> = part
        .pads
        .iter()
        .filter(|pad| !pad.number.is_empty() && pad.net != NetId::NONE)
        .map(|pad| {
            let name = net(pad.net);
            let name = if name.starts_with("unconnected") { "free" } else { &name };
            (pad_centre(pad, &part.place), format!("{} {name}", pad.number))
        })
        .collect();
    if pads.len() < 4 {
        return vec![];
    }
    let lines: [(&str, fn(&Point) -> Nm, bool); 4] = [
        ("left, top to bottom", |at| at.x, false),
        ("right, top to bottom", |at| at.x, true),
        ("top, left to right", |at| at.y, false),
        ("bottom, left to right", |at| at.y, true),
    ];
    // Which pads lie on each side of the part.
    let on = lines.map(|(_, across, is_far)| {
        let all = pads.iter().map(|(at, _)| across(at));
        let edge = if is_far { all.max() } else { all.min() }.unwrap_or(0);
        let near = |at: &Point| (across(at) - edge).abs() <= IN_LINE;
        pads.iter().map(|(at, _)| near(at)).collect::<Vec<bool>>()
    });
    let count = |side: usize| on[side].iter().filter(|is_on| **is_on).count();
    // A pad at a corner belongs to the longer of its two rows.
    let side_of = |pad: usize| {
        (0..4)
            .filter(|side| on[*side][pad])
            .rev()
            .max_by_key(|side| count(*side))
    };
    let mut said = vec![];
    for (side, (name, ..)) in lines.iter().enumerate() {
        let its = (0..pads.len()).filter(|pad| side_of(*pad) == Some(side));
        let mut its: Vec<&(Point, String)> = its.map(|pad| &pads[pad]).collect();
        its.sort_by_key(|(at, _)| if side < 2 { at.y } else { at.x });
        if !its.is_empty() {
            let its: Vec<&str> = its.iter().map(|(_, name)| name.as_str()).collect();
            said.push(format!("{name}: {}", its.join(", ")));
        }
    }
    said
}

/// Which nets cross which, by the straight lines still to be joined. Ground goes by its area, so it is left out.
fn crossed(known: &Known) -> Vec<String> {
    let nets = &known.design.board.nets;
    let lines = known.connections.iter().flat_map(|all| all.state.lines());
    let lines: Vec<(NetId, Point, Point)> = lines
        .filter(|line| nets.get(line.net.0 as usize).is_none_or(|net| !is_ground(&net.name)))
        .map(|line| (line.net, line.from.at, line.to.at))
        .collect();
    let mut with: BTreeMap<NetId, Vec<NetId>> = BTreeMap::new();
    for (n, (net, a, b)) in lines.iter().enumerate() {
        for (other, c, d) in &lines[n + 1..] {
            if net != other && is_crossing((*a, *b), (*c, *d)) {
                with.entry(*net).or_default().push(*other);
                with.entry(*other).or_default().push(*net);
            }
        }
    }
    // Each pair once, under the net that crosses the most.
    let mut left: Vec<(NetId, Vec<NetId>)> = with.into_iter().collect();
    let mut said = vec![];
    loop {
        left.iter_mut().for_each(|(_, others)| {
            others.sort_unstable();
            others.dedup();
        });
        let Some((net, others)) = left.iter().max_by_key(|(_, others)| others.len()).cloned() else {
            break;
        };
        if others.is_empty() {
            break;
        }
        let names = others.iter().map(|other| known.net_name(*other));
        said.push(format!("{} with {}", known.net_name(net), listed(names, 12)));
        left.retain(|(one, _)| *one != net);
        left.iter_mut()
            .for_each(|(_, others)| others.retain(|other| *other != net));
    }
    said
}

/// Whether two lines cross between their ends.
fn is_crossing((a, b): (Point, Point), (c, d): (Point, Point)) -> bool {
    let side = |from: Point, to: Point, at: Point| {
        let (along, off) = (to - from, at - from);
        (i128::from(along.x) * i128::from(off.y) - i128::from(along.y) * i128::from(off.x)).signum()
    };
    side(a, b, c) * side(a, b, d) < 0 && side(c, d, a) * side(c, d, b) < 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_cross_only_between_their_ends() {
        let at = |x, y| Point::mm(x, y);
        assert!(is_crossing((at(0., 0.), at(4., 4.)), (at(0., 4.), at(4., 0.))));
        assert!(!is_crossing((at(0., 0.), at(1., 1.)), (at(0., 4.), at(4., 0.))));
        assert!(!is_crossing((at(0., 0.), at(4., 4.)), (at(2., 2.), at(4., 0.))));
    }
}
