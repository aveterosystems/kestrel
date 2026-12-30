//! What the circuit needs, as the placer takes it.

use std::collections::{BTreeSet, HashMap};

use ecad_model::{Board, Nm, Pad};
use ecad_needs::{Ask, Kind, Need, PinName, Spot, Sure, part_id};
use ecad_place::{Need as Wanted, PadRef, Run, Thing, Wish};

use super::facing::facing;

/// How much each sort of need counts, in millimetres of wire for each millimetre it is off. Rules of thumb: a part
/// next to its pin and a connector at its edge are worth a detour of other nets, and a group is only tidy.
const NEAR: f64 = 5.0;
const EDGE: f64 = 5.0;
const LOOP: f64 = 3.0;
const APART: f64 = 3.0;
/// A part that leaves its room alone is no longer near the others of its circuit. More than they can hold it by.
const WITHIN: f64 = 50.0;
const PREFERRED: f64 = 5.0;
const ORDER: f64 = 1.0;
const TOGETHER: f64 = 0.3;

/// From a centimetre on, a limit in a data sheet says what no layout may pass, and not what a good one has. The part is
/// drawn to its pin inside it as well.
const FAR: Nm = 10_000_000;

/// So close a capacitor is drawn to its supply pin, however much further its limit is. Anywhere inside that, those of
/// one supply crowd round one pin and leave another without.
const CLOSE: Nm = 1_000_000;

/// Parts by their ids, with the places they have on a board.
struct Parts<'a> {
    board: &'a Board,
    by_id: HashMap<std::sync::Arc<str>, u32>,
}

/// The needs as wishes. What names a part or a pin that the board lacks is left out.
pub(super) fn wishes(board: &Board, needs: &[Need]) -> Vec<Wish> {
    let ids = board.footprints.iter().map(|part| part_id(part)).zip(0..);
    let parts = Parts {
        board,
        by_id: ids.collect(),
    };
    let wishes = needs.iter().flat_map(|need| {
        let share = if need.sure == Sure::Unsure { 0.5 } else { 1.0 };
        let wanted = parts.wanted(need).unwrap_or_default();
        wanted.into_iter().map(move |(need, weight)| Wish {
            need,
            weight: weight * share,
        })
    });
    wishes.collect()
}

/// The pad of a pin of the board.
pub(super) fn pad(board: &Board, pin: &PinName) -> Option<PadRef> {
    let part = board.footprints.iter().position(|part| part_id(part) == pin.part)?;
    let pad = board.footprints[part]
        .pads
        .iter()
        .position(|pad| *pad.number == *pin.number)?;
    Some(PadRef {
        part: part as u32,
        pad: pad as u32,
    })
}

impl Parts<'_> {
    fn wanted(&self, need: &Need) -> Option<Vec<(Wanted, f64)>> {
        Some(match &need.ask {
            Ask::Near {
                what,
                to,
                limit,
                weight,
            } => {
                let near = |limit: Nm| Some((self.near(what, to, limit)?, ecad_place::zz("near", NEAR) * weight));
                let closest = match limit {
                    Some(_) if need.kind == Kind::Decoupling => {
                        (ecad_place::zz("close", CLOSE as f64 / 1e6) * 1e6) as Nm
                    }
                    Some(limit) if *limit < FAR => *limit,
                    _ => 0,
                };
                let furthest = limit.filter(|limit| *limit > closest);
                let near = std::iter::once(closest).chain(furthest).map(near);
                near.collect::<Option<_>>()?
            }
            Ask::Loop { pads } => vec![(Wanted::Loop(self.pads(pads)?), LOOP)],
            Ask::Order { pads } => vec![(self.line(pads)?, ORDER)],
            Ask::Together { parts } => vec![(Wanted::Together(self.all(parts)?), TOGETHER)],
            Ask::Edge { part } => vec![(self.edge(self.part(part)?, need.kind == Kind::Antenna), EDGE)],
            // About copper. Its place at the edge and its courtyard see to the parts.
            Ask::Apart { .. } if need.kind == Kind::Antenna => vec![],
            Ask::Apart { part, from, least } => self.apart(self.part(part)?, from.as_deref(), *least)?,
            Ask::SameSide { parts } => vec![(Wanted::SameSide(self.all(parts)?), 1.0)],
            Ask::Within { parts, area, firm } => {
                let (parts, area, firm) = (self.all(parts)?, *area, *firm);
                let weight = if firm { WITHIN } else { PREFERRED };
                vec![(Wanted::Within { parts, area, firm }, weight)]
            }
        })
    }

    fn part(&self, id: &str) -> Option<u32> {
        self.by_id.get(id).copied()
    }

    fn all(&self, ids: &[std::sync::Arc<str>]) -> Option<Vec<u32>> {
        ids.iter().map(|id| self.part(id)).collect()
    }

    fn pads(&self, pins: &[PinName]) -> Option<Vec<PadRef>> {
        pins.iter().map(|pin| self.pad(pin)).collect()
    }

    fn pad(&self, pin: &PinName) -> Option<PadRef> {
        let part = self.part(&pin.part)?;
        let pads = &self.board.footprints[part as usize].pads;
        let pad = pads.iter().position(|pad| *pad.number == *pin.number)?;
        Some(PadRef { part, pad: pad as u32 })
    }

    fn of(&self, at: PadRef) -> &Pad {
        &self.board.footprints[at.part as usize].pads[at.pad as usize]
    }

    /// The need goes from edge to edge and the wish from middle to middle. Each pad has a circle as wide as its short
    /// side inside, so pads whose circles are close enough are so themselves.
    fn near(&self, what: &Spot, to: &PinName, limit: Nm) -> Option<Wanted> {
        let to = self.pad(to)?;
        let inside = |at: PadRef| {
            let (width, height) = self.of(at).size;
            width.min(height) / 2
        };
        let own = match what {
            Spot::Pin(pin) => Some(self.pad(pin)?),
            Spot::Part(id) => {
                let part = self.part(id)?;
                let pads = &self.board.footprints[part as usize].pads;
                let joined = pads.iter().position(|pad| pad.net == self.of(to).net);
                joined.map(|pad| PadRef { part, pad: pad as u32 })
            }
        };
        let (thing, distance) = match own {
            Some(pad) => (Thing::Pad(pad), limit + inside(pad) + inside(to)),
            None => (Thing::Part(self.part(what.part())?), limit + inside(to)),
        };
        Some(Wanted::Near { thing, to, distance })
    }

    fn line(&self, pads: &[PinName]) -> Option<Wanted> {
        let mut parts: Vec<u32> = self.pads(pads)?.iter().map(|pad| pad.part).collect();
        parts.dedup();
        let different: BTreeSet<&u32> = parts.iter().collect();
        // Two are in a line wherever they are, and one that comes back is in none.
        (parts.len() > 2 && different.len() == parts.len()).then_some(Wanted::Line { parts, run: Run::Any })
    }

    /// The placer puts the courtyard at the edge. An antenna is to be there itself, or a part by its line for the edge.
    fn edge(&self, part: u32, is_antenna: bool) -> Wanted {
        let facing = facing(self.board, &self.board.footprints[part as usize]);
        let over = match is_antenna || facing.edge.is_some() {
            true => facing.courtyard - facing.to_edge(self.board),
            false => 0,
        };
        Wanted::Edge {
            part,
            faces: facing.angle,
            overhang: over.max(0),
        }
    }

    fn apart(&self, part: u32, from: Option<&str>, distance: Nm) -> Option<Vec<(Wanted, f64)>> {
        let others = match from {
            Some(other) => vec![self.part(other)?],
            None => (0..self.board.footprints.len() as u32)
                .filter(|other| *other != part)
                .collect(),
        };
        let wanted = others
            .into_iter()
            .map(|b| (Wanted::Apart { a: part, b, distance }, APART));
        Some(wanted.collect())
    }
}
