//! Where each part of a row stands, and which way round.

use std::collections::HashMap;

use ecad_edit::PartPlace;
use ecad_model::*;
use ecad_rules::Rules;
use ecad_rules::shape::pad_centre;

use super::beside::{Wide, beside_each_other, ways_round};
use crate::scene::{Body, moved, reach, way};
use crate::wish::{PadRef, Row};

/// Between the connector and the parts, and between two rows of them.
const GAP: f64 = 100_000.0;
/// Further than this from its line, a part that stands beside it is turned along it after all, as more of those fit.
const FURTHEST: f64 = 2_500_000.0;

/// How far apart lines go round to the end of a row of pins, where nothing stands beside them.
const LINES_APART: f64 = 1_000_000.0;
/// Between two parts beside lines like that, for the via of the first. A via of 0.5 mm and 0.2 mm on both sides of it.
const FOR_VIA: f64 = 900_000.0;

/// The way out of the connector, and the way along its rows.
struct Ways {
    out: (f64, f64),
    along: (f64, f64),
}

/// A pin, by its place along the rows and on the way out.
struct Line {
    along: f64,
    out: f64,
    /// Whether it is in a row of pins that stand one behind the other.
    is_in_column: bool,
}

/// A part as it is to be turned, with its place at the origin.
#[derive(Clone, Copy)]
struct Standing {
    part: u32,
    net: NetId,
    angle: f64,
    wide: Wide,
    middle: Point,
    /// Its pad from its middle, along the row.
    pad: f64,
    /// Half its size away from the connector.
    deep: f64,
}

/// The parts of each row beside each other, each as close to its line as the others let it. Lines that go round to the end
/// of a row of pins go `aside` further than they have to.
pub(super) fn in_front(rules: &Rules, connector: u32, faces: f64, rows: &[Row], aside: f64) -> Vec<PartPlace> {
    let own = &rules.board().footprints[connector as usize];
    let out = way(faces + own.place.angle);
    let ways = Ways {
        out,
        along: (-out.1, out.0),
    };
    let front = yard(rules, connector);
    let mut depth = on(middle_of(&front), out) + reach(&front, out);
    let mut lines = lines(own, &ways);
    let has_part = |net: &NetId| {
        rows.iter()
            .any(|row| row.parts.iter().any(|pad| net_of(rules, *pad) == Some(*net)))
    };
    let to_middle = on(middle_of(&front), ways.along);
    lines.retain(|net, _| has_part(net));
    let beside_lines = rows.iter().filter(|row| row.is_beside).flat_map(|row| &row.parts);
    let widest = beside_lines.map(|pad| longest(&yard(rules, pad.part))).max();
    let apart = widest.map(|widest| widest as f64 + FOR_VIA);
    let to_pins = lines.values().map(|line| line.along - to_middle).sum::<f64>().signum();
    let mut lines = spread(lines, to_middle, aside, apart);
    let mut places = Vec::new();
    for row in rows {
        let both = row
            .parts
            .iter()
            .filter_map(|pad| both_ways(rules, *pad, &lines, &ways, to_pins));
        let mut both: Vec<[Standing; 4]> = both.collect();
        both.sort_by(|a, b| lines[&a[0].net].total_cmp(&lines[&b[0].net]));
        let along: Vec<Standing> = both.iter().map(|turns| turns[0]).collect();
        let standing = match row.is_beside {
            true => beside(&both).unwrap_or(along),
            false => along,
        };
        let wide: Vec<Wide> = standing.iter().map(|one| one.wide).collect();
        let at = beside_each_other(&wide);
        let off = wide.iter().zip(&at).map(|(one, at)| (one.wants - at).abs());
        // The lines need as much room to get to their parts, as they turn by 45 degrees.
        depth += off.fold(GAP, f64::max);
        let deepest = standing.iter().map(|one| one.deep).fold(0.0, f64::max);
        for (one, at) in standing.iter().zip(at) {
            lines.insert(one.net, at + one.pad);
            // Their near sides are in line.
            let to = (at - on(one.middle, ways.along), depth + one.deep - on(one.middle, out));
            places.push(PartPlace {
                part: one.part,
                place: Placement {
                    at: ways.point(to),
                    angle: one.angle,
                },
                side: own.side,
            });
        }
        depth += 2.0 * deepest;
    }
    places
}

impl Ways {
    fn point(&self, (along, out): (f64, f64)) -> Point {
        let at = |a: f64, b: f64| (along * a + out * b).round() as Nm;
        Point::new(at(self.along.0, self.out.0), at(self.along.1, self.out.1))
    }
}

/// The pin of each net that its line leaves from. Of several pins with a net it is the one in front.
fn lines(connector: &Footprint, ways: &Ways) -> HashMap<NetId, Line> {
    let mut front: HashMap<NetId, Point> = HashMap::new();
    for pin in &connector.pads {
        let at = pad_centre(pin, &connector.place);
        let known = front.entry(pin.net).or_insert(at);
        if on(at, ways.out) >= on(*known, ways.out) {
            *known = at;
        }
    }
    let along = |at| on(at, ways.along);
    let is_behind = |at: Point, pin: &&Pad| (along(pad_centre(pin, &connector.place)) - along(at)).abs() < 1.0;
    let line = |at| Line {
        along: along(at),
        out: on(at, ways.out),
        // Two are those of a header with two rows, whose lines come out between its pins.
        is_in_column: connector.pads.iter().filter(|pin| is_behind(at, pin)).count() > 2,
    };
    front.into_iter().map(|(net, at)| (net, line(at))).collect()
}

/// Where each line comes to the rows. From pins that stand one behind the other the lines go to the side first, to where
/// the connector has its body, and the pin nearest to the rows turns first. So none crosses another. With parts beside
/// them the lines are so far `apart` that each has its parts to itself, and the first is as far from the pins.
fn spread(lines: HashMap<NetId, Line>, to_middle: f64, aside: f64, apart: Option<f64>) -> HashMap<NetId, f64> {
    let is_behind = |a: &Line, b: &Line| (a.along - b.along).abs() < 1.0;
    let at = |line: &Line| {
        let column = lines.values().filter(|other| is_behind(line, other));
        let nearer = column.filter(|other| other.out > line.out).count();
        let off = match line.is_in_column {
            true => aside + apart.map_or(LINES_APART * nearer as f64, |apart| apart * (nearer + 1) as f64),
            false => 0.0,
        };
        line.along + off.copysign(to_middle - line.along)
    };
    lines.iter().map(|(net, line)| (*net, at(line))).collect()
}

/// A part after each quarter turn: along its line with the pad towards the pin first, then with its other pad to one
/// side and to the other, and last the wrong way round.
fn both_ways(
    rules: &Rules,
    pad: PadRef,
    lines: &HashMap<NetId, f64>,
    ways: &Ways,
    to_pins: f64,
) -> Option<[Standing; 4]> {
    let f = &rules.board().footprints[pad.part as usize];
    let near = f.pads.get(pad.pad as usize)?;
    let far = f.pads.iter().enumerate().find(|(n, _)| *n != pad.pad as usize)?.1;
    let line = *lines.get(&near.net)?;
    let (net, near) = (near.net, pad_centre(near, &f.place));
    let runs = pad_centre(far, &f.place) - near;
    let own = yard(rules, pad.part);
    let mut turns = [0.0, 90.0, 180.0, 270.0].map(|turn| {
        let seen = |p: Point| (p - f.place.at).rotated(turn);
        let yard = Rect::around([seen(own.min), seen(own.max)]);
        let middle = middle_of(&yard);
        let to_pad = on(seen(near), ways.along) - on(middle, ways.along);
        let standing = Standing {
            part: pad.part,
            net,
            angle: (f.place.angle + turn).rem_euclid(360.0),
            wide: Wide {
                wants: line - to_pad,
                half: reach(&yard, ways.along),
            },
            middle,
            pad: to_pad,
            deep: reach(&yard, ways.out),
        };
        (on(runs.rotated(turn), ways.out), standing)
    });
    // Of the two across the line, first the one with its other pad to the middle of the connector, in every row.
    let outward = |standing: &Standing| standing.pad * to_pins;
    turns.sort_by(|a, b| {
        let first = b.0.round().total_cmp(&a.0.round());
        first.then(outward(&b.1).total_cmp(&outward(&a.1)))
    });
    Some(turns.map(|(_, standing)| standing))
}

/// Each with its pad beside its line and the other one off to one side, so that the lines run on straight past them.
/// `None` where one would be too far from its line.
fn beside(turns: &[[Standing; 4]]) -> Option<Vec<Standing>> {
    let sides: Vec<[Standing; 2]> = turns.iter().map(|turns| [turns[1], turns[2]]).collect();
    let wide: Vec<[Wide; 2]> = sides.iter().map(|sides| sides.map(|side| side.wide)).collect();
    let ways = ways_round(&wide);
    let chosen: Vec<Standing> = sides.iter().zip(ways).map(|(sides, way)| sides[way]).collect();
    let row: Vec<Wide> = chosen.iter().map(|one| one.wide).collect();
    let places = beside_each_other(&row);
    let is_near = |(one, at): (&Wide, &f64)| (one.wants - at).abs() <= FURTHEST;
    row.iter().zip(&places).all(is_near).then_some(chosen)
}

fn net_of(rules: &Rules, pad: PadRef) -> Option<NetId> {
    let f = rules.board().footprints.get(pad.part as usize)?;
    f.pads.get(pad.pad as usize).map(|pad| pad.net)
}

fn yard(rules: &Rules, part: u32) -> Rect {
    let body = Body::new(rules, &[part], true, true);
    moved(&body.poses[0].yard, body.start.at)
}

fn longest(r: &Rect) -> Nm {
    (r.max.x - r.min.x).max(r.max.y - r.min.y)
}

fn middle_of(r: &Rect) -> Point {
    Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2)
}

fn on(p: Point, way: (f64, f64)) -> f64 {
    p.x as f64 * way.0 + p.y as f64 * way.1
}
