//! A circuit that is there several times, each time at the next connector of a row or the next pin of one. It is laid out
//! once, no wider than the row has room for each, and repeated at every one, so that whoever knows one knows them all.
//!
//! Designers copy the layout of one channel for the others in the same way, and KiCad has a plugin for that: Replicate
//! Layout by Mitja Nemec (<https://github.com/MitjaNemec/ReplicateLayout>).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use ecad_edit::{Command, PartPlace};
use ecad_model::*;
use ecad_rules::{BoardEdge, Rules};

use crate::request::{Error, Request};
use crate::scene::{Kind, Scene, Spare, Unit, Want, moved};
use crate::steps::alike::copied;
use crate::steps::channels::channels;
use crate::steps::circuits::{COMPACT, FINER, WITHIN};
use crate::steps::floor_plan::{Alike, Places, places};
use crate::steps::parts::{Limit, tries};
use crate::wish::{Need, Wish};

/// Two may as well be on either side of the board.
const LEAST: usize = 3;
/// So far from one line the pads of a row may be.
const IN_LINE: Nm = 100_000;
/// How many times one is laid out.
const SHAPES: usize = 16;

/// Whether it goes down the board, what the connectors on it are, how they are turned, which of their pads for the same
/// channel it is, and where the line is.
type Line<'a> = (bool, &'a str, i64, usize, Nm);

/// The channels along one row of pads.
struct Repeats {
    channels: Alike,
    /// Where the pad for each is.
    at: Vec<Point>,
    /// What there is for the first of them.
    strip: Rect,
}

/// The board with these channels at their connectors, where they stay from then on, and their places.
pub(crate) fn stand(
    request: &Request,
    rules: Rules,
    units: &mut Vec<Unit>,
    limit: &Limit,
) -> Result<(Rules, Vec<PartPlace>), Error> {
    let (mut rules, mut stay) = (rules, Vec::new());
    let wished = request.wishes.iter().filter_map(|wish| match &wish.need {
        Need::Alike(channels) => Some(channels.clone()),
        _ => None,
    });
    let found = channels(rules.board(), units, LEAST);
    for channels in wished.chain(found) {
        for repeats in rows(request, rules.board(), units, &channels) {
            // They have their places at another row already.
            if !repeats.channels.iter().flatten().all(|&part| is_free(units, part)) {
                continue;
            }
            let Some((after, places)) = laid_out(request, &rules, units, &repeats, limit)? else {
                continue;
            };
            rules = after;
            stay.extend(places);
            units.retain(|unit| !repeats.channels.iter().flatten().any(|part| unit.parts == [*part]));
            units.extend(repeats.channels.into_iter().map(|parts| Unit {
                parts,
                moves: false,
                turns: false,
                shapes: Vec::new(),
            }));
        }
    }
    Ok((rules, stay))
}

/// The rows of pads of what stays, each on a net to a channel that no other has. Those with the most channels come
/// first, and of these the ones with the most room for each.
fn rows(request: &Request, board: &Board, units: &[Unit], channels: &Alike) -> Vec<Repeats> {
    let is_free = |part: &u32| is_free(units, *part);
    let nets = |parts: &[u32]| -> BTreeSet<NetId> {
        let pads = parts
            .iter()
            .flat_map(|&part| board.footprints[part as usize].pads.iter());
        pads.map(|pad| pad.net).filter(|net| *net != NetId::NONE).collect()
    };
    let of: Vec<BTreeSet<NetId>> = channels.iter().map(|channel| nets(channel)).collect();
    let staying = || units.iter().filter(|unit| !unit.moves).flat_map(|unit| &unit.parts);
    let mut rows: BTreeMap<Line, Vec<(Point, Vec<u32>)>> = BTreeMap::new();
    for (n, channel) in channels.iter().enumerate() {
        let is_own =
            |net: &NetId| of[n].contains(net) && !(0..of.len()).any(|other| other != n && of[other].contains(net));
        for part in staying().map(|&part| &board.footprints[part as usize]) {
            let own = part.pads.iter().filter(|pad| is_own(&pad.net));
            let mut own: Vec<Point> = own.map(|pad| part.place.apply(pad.at)).collect();
            own.sort_by_key(|at| (at.x, at.y));
            for (nth, at) in own.into_iter().enumerate() {
                for (is_down, line) in [(false, at.y), (true, at.x)] {
                    let key = (
                        is_down,
                        &*part.library,
                        part.place.angle.round() as i64,
                        nth,
                        line / IN_LINE,
                    );
                    rows.entry(key).or_default().push((at, channel.clone()));
                }
            }
        }
    }
    let mut repeats: Vec<(usize, Nm, Repeats)> = rows
        .into_iter()
        .filter(|(_, row)| row.len() >= LEAST)
        .filter_map(|((is_down, ..), mut row)| {
            let along = |at: Point| if is_down { at.y } else { at.x };
            row.sort_by_key(|(at, _)| along(*at));
            let each = row.windows(2).map(|two| along(two[1].0) - along(two[0].0)).min()? - request.spacing.max(1);
            let far = 1_000 * MM;
            let half = if is_down {
                Point::new(far, each / 2)
            } else {
                Point::new(each / 2, far)
            };
            let strip = Rect::around([row[0].0 - half, row[0].0 + half]);
            // What stays in one of them is left out of all.
            let free = |n: &usize| row.iter().all(|(_, channel)| is_free(&channel[*n]));
            let kept: Vec<usize> = (0..row[0].1.len()).filter(free).collect();
            let (at, channels): (Vec<Point>, Alike) = row
                .into_iter()
                .map(|(at, channel)| (at, kept.iter().map(|&n| channel[n]).collect()))
                .unzip();
            let is_row = !kept.is_empty() && each > 0;
            is_row.then_some((at.len(), each, Repeats { channels, at, strip }))
        })
        .collect();
    repeats.sort_by_key(|(count, each, _)| Reverse((*count, *each)));
    repeats.into_iter().map(|(.., repeats)| repeats).collect()
}

/// Whether a part goes anywhere by itself.
fn is_free(units: &[Unit], part: u32) -> bool {
    units.iter().any(|unit| unit.moves && unit.parts == [part])
}

/// The best layout of the first that fits at every connector.
fn laid_out(
    request: &Request,
    rules: &Rules,
    units: &[Unit],
    repeats: &Repeats,
    limit: &Limit,
) -> Result<Option<(Rules, Places)>, Error> {
    let first = &repeats.channels[0];
    let mut own = Request {
        grid: request.grid / FINER,
        ..request.clone()
    };
    own.wishes.push(Wish {
        need: Need::Together(first.clone()),
        weight: COMPACT,
    });
    own.wishes.push(Wish {
        need: Need::Within {
            parts: first.clone(),
            area: repeats.strip,
            firm: true,
        },
        weight: WITHIN,
    });
    let with = |parts: &[u32]| -> Vec<Unit> {
        let is_there = |unit: &&Unit| !unit.moves || parts.contains(&unit.parts[0]);
        units.iter().filter(is_there).cloned().collect()
    };
    let mut scene = Scene::new(&own, rules, &with(first), Some(BoardEdge::new(rules.board())));
    scene.spare = Spare::in_module(&scene);
    keep_off_what_is_at_the_others(&mut scene, &repeats.at);
    let all = with(&repeats.channels.concat());
    for found in tries(&scene, request.seed, SHAPES, &[], limit, |_| ()) {
        let is_wide = |want: &Want| matches!(want.kind, Kind::Within { .. }) && want.is_missed(&scene, &found.spots);
        if scene.wants.iter().any(is_wide) {
            continue;
        }
        let one = places(&scene, &found.spots, rules.board());
        let mut every = Places::new();
        for (channel, at) in repeats.channels.iter().zip(&repeats.at) {
            let by = *at - repeats.at[0];
            let there = copied(&one, &vec![first.clone(), channel.clone()]);
            let own = there.into_iter().filter(|place| channel.contains(&place.part));
            every.extend(own.map(|mut place| {
                place.place.at = place.place.at + by;
                place
            }));
        }
        every.sort_by_key(|place| place.part);
        every.dedup_by_key(|place| place.part);
        let after = rules.after(&Command::Place(every.clone()).on(rules.board())?.board);
        if fits(request, &after, &all) {
            return Ok(Some((after, every)));
        }
    }
    Ok(None)
}

/// Has the first channel keep off all that is in the way of any other, as each of them stands where it does.
fn keep_off_what_is_at_the_others(scene: &mut Scene, at: &[Point]) {
    for side in 0..2 {
        let staying = scene.bodies.iter().filter(|body| !body.moves);
        let boxes = staying.flat_map(|body| body.poses[0].boxes[side].iter().map(|r| moved(r, body.start.at)));
        let there: Vec<Rect> = boxes.chain(scene.ground.walls[side].iter().copied()).collect();
        for other in &at[1..] {
            let as_seen = there.iter().map(|r| moved(r, at[0] - *other));
            scene.ground.walls[side].extend(as_seen);
        }
    }
}

/// Whether all that moves can be where it is.
fn fits(request: &Request, rules: &Rules, units: &[Unit]) -> bool {
    let scene = Scene::new(request, rules, units, Some(BoardEdge::new(rules.board())));
    let spots = scene.starts();
    scene
        .movable
        .iter()
        .all(|&b| scene.fits(b, spots[b], &spots, 0..scene.bodies.len()))
}
