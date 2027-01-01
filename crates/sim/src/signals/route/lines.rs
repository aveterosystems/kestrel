//! From tracks and barrels to lines: the stretches between two places where copper meets, one after the other.

use std::collections::{HashMap, HashSet};

use ecad_model::{LayerId, Point};

use super::strands::Strand;
use super::touching::{Way, Web};
use super::{Line, NoRoute, Stretch};
use crate::impedance::{LIGHT, Piece, Stackup};

/// What a stretch without a figure of its own is given: ohms, and seconds per nanometre.
type Figures = (f64, f64);

/// The lines between the places that are `fixed` and those where not two ways meet but one, or more.
pub(super) fn lines(
    strands: &[Strand],
    web: &mut Web,
    stack: &Stackup,
    fixed: &HashSet<usize>,
) -> Result<Vec<Line>, NoRoute> {
    let ways: Vec<(Way, [usize; 2])> = web.ways.clone();
    let ways = ways
        .into_iter()
        .map(|(way, ends)| (way, ends.map(|end| web.place(end))));
    let ways: Vec<Line> = once(strands, ways)
        .into_iter()
        .map(|(way, ends)| Line {
            ends,
            stretches: stretches(strands, way, stack),
        })
        .collect();
    let mut all = in_rows(&ways, fixed);
    fill_in(&mut all)?;
    Ok(all)
}

/// Leaves out tracks that lie on top of others, as that is the same copper drawn twice.
fn once(strands: &[Strand], ways: impl Iterator<Item = (Way, [usize; 2])>) -> Vec<(Way, [usize; 2])> {
    let mut seen: HashMap<([usize; 2], LayerId), Vec<Point>> = HashMap::new();
    let is_new = |(way, [a, b]): &(Way, [usize; 2])| {
        let Way::Strand(strand, from, to) = *way else {
            return true;
        };
        let strand = &strands[strand];
        let middle = strand.at(f64::midpoint(from, to));
        let others = seen.entry(([*a.min(b), *a.max(b)], strand.layer)).or_default();
        let is_new = others.iter().all(|other| other.distance(middle) > strand.half);
        others.push(middle);
        is_new
    };
    let mut ways: Vec<_> = ways.collect();
    ways.retain(is_new);
    ways
}

/// What is not known yet has no ohms.
fn stretches(strands: &[Strand], way: Way, stack: &Stackup) -> Vec<Stretch> {
    match way {
        Way::Strand(strand, from, to) => {
            let of_piece = |piece: Piece| {
                let known = piece.impedance.zip(piece.delay);
                let length = piece.from.distance(piece.to);
                Stretch {
                    layers: [piece.layer; 2],
                    from: piece.from,
                    to: piece.to,
                    width: piece.width,
                    delay: known.map_or(0.0, |(_, delay)| delay * length * 1e-9),
                    ohms: known.map_or(0.0, |(ohms, _)| ohms),
                    resistance: match (known, piece.resistance) {
                        (Some(_), Some(per_metre)) => per_metre.map(|ohms| ohms * length * 1e-9),
                        _ => [0.0; 4],
                    },
                    is_assumed: known.is_none(),
                }
            };
            strands[strand].part(from, to).map(of_piece).collect()
        }
        Way::Barrel(at, layers) => {
            // A wave down the barrel goes at the speed of light in what is around it.
            let between = stack.between(layers[0], layers[1]);
            vec![Stretch {
                layers,
                from: at,
                to: at,
                width: 0,
                delay: between.map_or(0.0, |(height, permittivity)| height * permittivity.sqrt() / LIGHT),
                ohms: 0.0,
                resistance: [0.0; 4],
                is_assumed: true,
            }]
        }
    }
}

/// Joins ways that meet at a place where nothing else does.
fn in_rows(ways: &[Line], fixed: &HashSet<usize>) -> Vec<Line> {
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, way) in ways.iter().enumerate() {
        way.ends.iter().for_each(|end| at.entry(*end).or_default().push(i));
    }
    let stops = |place: usize| fixed.contains(&place) || at[&place].len() != 2;
    let mut seen = vec![false; ways.len()];
    let mut out = vec![];
    for first in 0..ways.len() {
        for side in [0, 1] {
            if seen[first] || !stops(ways[first].ends[side]) {
                continue;
            }
            let start = ways[first].ends[side];
            let mut line = Line {
                ends: [start; 2],
                stretches: vec![],
            };
            let mut next = Some(first);
            while let Some(way) = next {
                seen[way] = true;
                let turned = ways[way].ends[0] != line.ends[1];
                extend(&mut line, &ways[way], turned);
                let end = line.ends[1];
                next = (!stops(end))
                    .then(|| at[&end].iter().copied().find(|w| !seen[*w]))
                    .flatten();
            }
            out.push(line);
        }
    }
    out
}

fn extend(line: &mut Line, way: &Line, turned: bool) {
    if turned {
        line.ends[1] = way.ends[0];
        line.stretches.extend(way.stretches.iter().rev().map(|s| Stretch {
            layers: [s.layers[1], s.layers[0]],
            from: s.to,
            to: s.from,
            ..*s
        }));
    } else {
        line.ends[1] = way.ends[1];
        line.stretches.extend(&way.stretches);
    }
}

/// Gives what has no figures those of the copper on both sides of it.
fn fill_in(lines: &mut [Line]) -> Result<(), NoRoute> {
    let known = |s: &Stretch| (!s.is_assumed).then(|| (s.ohms, s.delay / s.length().max(1.0)));
    let tracks = || lines.iter().flat_map(|l| &l.stretches).filter(|s| s.width > 0);
    let missing: f64 = tracks().filter(|s| s.is_assumed).map(|s| s.length()).sum();
    let Some(any) = tracks().find_map(known) else {
        // There may be nothing but pads.
        return if missing > 0.0 {
            Err(NoRoute::NoReturn(missing))
        } else {
            Ok(())
        };
    };
    // For each place the figures of the first stretch that has any, down every line from there.
    let mut around: HashMap<usize, Vec<Figures>> = HashMap::new();
    for line in lines.iter() {
        let down = line.stretches.iter().find_map(known);
        let up = line.stretches.iter().rev().find_map(known);
        for (end, figures) in line.ends.iter().zip([down, up]) {
            around.entry(*end).or_default().extend(figures);
        }
    }
    let at = |place: usize| around.get(&place).and_then(|all| mean(all));
    for line in lines.iter_mut() {
        let before: Vec<Option<Figures>> = line.stretches.iter().map(known).collect();
        for (i, stretch) in line.stretches.iter_mut().enumerate().filter(|(_, s)| s.is_assumed) {
            let earlier = before[..i].iter().rev().find_map(|f| *f).or_else(|| at(line.ends[0]));
            let later = before[i..].iter().find_map(|f| *f).or_else(|| at(line.ends[1]));
            let both: Vec<Figures> = earlier.into_iter().chain(later).collect();
            let (ohms, slowness) = mean(&both).unwrap_or(any);
            stretch.ohms = ohms;
            if stretch.width > 0 {
                stretch.delay = slowness * stretch.length();
            }
        }
    }
    Ok(())
}

/// Between two impedances the one that sends back equally little to both is their geometric mean.
fn mean(all: &[Figures]) -> Option<Figures> {
    let count = all.len() as f64;
    let ohms = all.iter().map(|f| f.0.ln()).sum::<f64>() / count;
    let slowness = all.iter().map(|f| f.1).sum::<f64>() / count;
    (count > 0.0).then_some((ohms.exp(), slowness))
}
