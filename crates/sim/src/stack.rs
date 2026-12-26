//! The board's cross-section, checked and in metres.

use std::sync::Arc;

use ecad_model::{Board, LayerId, NetId, StackKind, Via, mm, to_mm};

use crate::Problem;
use crate::setup::{OuterCopper, Setup};

#[derive(Clone, Debug)]
pub(crate) struct CopperLayer {
    pub id: LayerId,
    pub name: String,
    pub thickness: f64,
    /// Metres that may lie on top of that, because nobody said whether the plating is in it.
    pub more: f64,
    /// Depth of its middle below the top of the board.
    pub depth: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Stack {
    pub copper: Vec<CopperLayer>,
    /// Laminate thickness between each copper layer and the next.
    pub gaps: Vec<f64>,
    /// Bare laminate above the first copper layer and below the last.
    pub bare: [f64; 2],
}

impl Stack {
    pub(crate) fn new(board: &Board, setup: &Setup) -> Result<Self, Vec<Problem>> {
        if board.stackup.is_empty() {
            return Err(vec![Problem::new(
                "This board has no physical stackup, so the copper thickness is not known. Set it in the board setup, \
                 then run again.",
            )]);
        }
        let mut problems = Vec::new();
        let stack = Self::read(board, setup, &mut problems);
        problems.extend(stack.differences(board, setup));
        if problems.is_empty() { Ok(stack) } else { Err(problems) }
    }

    /// Goes down through the stackup, and notes what has no thickness.
    fn read(board: &Board, setup: &Setup, problems: &mut Vec<Problem>) -> Self {
        let mut stack = Self {
            copper: vec![],
            gaps: vec![],
            bare: [0.0; 2],
        };
        let (mut depth, mut gap) = (0.0, 0.0);
        let sheets = board.stackup.iter().filter_map(|s| match s.kind {
            StackKind::Copper(id) => Some(id),
            _ => None,
        });
        let sheets: Vec<LayerId> = sheets.collect();
        let plating = setup.copper.plating_um * 1e-6;
        for s in board.stackup.iter() {
            let mut thickness = to_mm(s.thickness) * 1e-3;
            match s.kind {
                StackKind::Finish => {}
                StackKind::Core | StackKind::Prepreg => {
                    if thickness <= 0.0 {
                        problems.push(Problem::new(format!(
                            "{} in the stackup has no thickness. Set it in the board setup.",
                            s.name
                        )));
                    }
                    gap += thickness;
                    depth += thickness;
                }
                StackKind::Copper(id) => {
                    let name = board.layers.get(id.0 as usize).map_or(&s.name, |l| &l.name).to_string();
                    let mut more = 0.0;
                    // A board with copper on one side alone has no plated holes.
                    let plated = sheets.len() > 1 && [sheets.first(), sheets.last()].contains(&Some(&id));
                    match (setup.copper.thickness_um.get(&name), setup.copper.outer) {
                        (Some(um), _) => thickness = um * 1e-6,
                        (None, None) if plated => more = plating,
                        (None, Some(OuterCopper::Foil)) if plated && thickness > 0.0 => thickness += plating,
                        _ => {}
                    }
                    if thickness <= 0.0 {
                        problems.push(Problem::new(format!(
                            "The copper on {name} has no thickness. Set it in the board setup."
                        )));
                    }
                    match stack.copper.is_empty() {
                        true => stack.bare[0] = gap,
                        false => stack.gaps.push(gap),
                    }
                    gap = 0.0;
                    stack.copper.push(CopperLayer {
                        id,
                        name,
                        thickness,
                        more,
                        depth: depth + thickness / 2.0,
                    });
                    depth += thickness;
                }
            }
        }
        stack.bare[1] = gap;
        stack
    }

    /// Copper layers that only the board has, or only the setup.
    fn differences(&self, board: &Board, setup: &Setup) -> Vec<Problem> {
        let missing = board.copper().filter(|&id| !self.copper.iter().any(|c| c.id == id));
        let missing = missing.map(|id| {
            Problem::new(format!(
                "{} is not in the stackup. Add it in the board setup.",
                board.layers[id.0 as usize].name
            ))
        });
        let given = setup.copper.thickness_um.keys();
        let unknown = given.filter(|name| !self.copper.iter().any(|c| c.name == **name));
        let unknown = unknown.map(|name| {
            Problem::new(format!(
                "The setup gives a copper thickness for {name}, which this board does not have."
            ))
        });
        missing.chain(unknown).collect()
    }

    /// The copper layers from one to another, both ends included, whichever comes first.
    pub(crate) fn span(&self, a: LayerId, b: LayerId) -> std::ops::Range<usize> {
        let at = |id| self.copper.iter().position(|c| c.id == id).unwrap_or(0);
        let (a, b) = (at(a), at(b));
        a.min(b)..a.max(b) + 1
    }
}

/// An outer layer of copper, as it counts.
#[derive(Clone, Debug, PartialEq)]
pub struct OuterLayer {
    pub name: String,
    pub um: f64,
    /// Nobody said whether the plating is in it.
    pub unsure: bool,
}

/// The copper on the outside of the board, as it counts with this setup. Nothing when the stackup is not whole.
pub fn outer_copper(board: &Board, setup: &Setup) -> Vec<OuterLayer> {
    let Ok(stack) = Stack::new(board, setup) else {
        return vec![];
    };
    let last = stack.copper.len().saturating_sub(1);
    let outer = stack
        .copper
        .into_iter()
        .enumerate()
        .filter(|&(i, _)| i == 0 || i == last);
    let one = |(_, c): (usize, CopperLayer)| OuterLayer {
        name: c.name,
        um: c.thickness * 1e6,
        unsure: c.more > 0.0,
    };
    outer.map(one).collect()
}

/// The hole cannot be real. Some files hold a stand-in for a missing size.
pub fn odd_hole(v: &Via) -> bool {
    v.drill < 50_000 || v.drill > v.widest()
}

/// The board with holes that cannot be real made the size the setup says.
pub(crate) fn with_holes(board: &Board, setup: &Setup) -> Board {
    let mut out = board.clone();
    if let Some(size) = setup.copper.unset_hole_mm
        && board.vias.iter().any(odd_hole)
    {
        let vias = Arc::make_mut(&mut out.vias).iter_mut();
        vias.filter(|v| odd_hole(v)).for_each(|v| v.drill = mm(size));
    }
    out
}

/// Holes that cannot be real, on one net or on all.
pub(crate) fn odd_holes(board: &Board, net: Option<NetId>) -> Option<Problem> {
    let ours = |n: NetId| net.is_none_or(|want| want == n);
    let mut odd = board.vias.iter().filter(|v| ours(v.net) && odd_hole(v));
    let first = odd.next()?;
    let on = net.map_or(String::new(), |n| {
        format!(" on {}", board.nets.get(n.0 as usize).map_or("", |n| &n.name))
    });
    Some(Problem {
        text: format!(
            "{} via(s){on} have a hole of {:.3} mm, which cannot be made. Set the hole size, then run again.",
            1 + odd.count(),
            to_mm(first.drill)
        ),
        at: Some(first.at),
    })
}

/// Zones that were never filled, on one net or on all. Their copper is not known.
pub(crate) fn unfilled(board: &Board, net: Option<NetId>) -> Vec<Problem> {
    let zones = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
    let empty = zones.filter(|z| z.keepout.is_none() && z.fills.is_empty() && !z.outline.is_empty());
    empty
        .filter(|z| net.map_or(z.net != NetId::NONE, |n| n == z.net))
        .map(|z| {
            let name = board.nets.get(z.net.0 as usize).map_or("", |n| &n.name);
            let which = z.name.as_ref().map_or(String::new(), |n| format!(" “{n}”"));
            Problem {
                text: format!("A copper area{which} on {name} has never been filled. Fill all areas, then run again."),
                at: z.outline.first().and_then(|o| o.first()).copied(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small_boards::board;

    #[test]
    fn plating_lies_on_the_outside_when_the_stackup_gives_the_foil() {
        let um = |layers: usize, setup: &Setup| -> Vec<(i64, bool)> {
            let stack = Stack::new(&board(layers, 35.0, 1.6), setup).unwrap();
            let one = |c: &CopperLayer| ((c.thickness * 1e6).round() as i64, c.more > 0.0);
            stack.copper.iter().map(one).collect()
        };
        let mut setup = Setup::default();
        assert_eq!(um(4, &setup), [(35, true), (35, false), (35, false), (35, true)]);
        setup.copper.outer = Some(OuterCopper::Finished);
        assert_eq!(um(4, &setup), [(35, false); 4]);
        setup.copper.outer = Some(OuterCopper::Foil);
        assert_eq!(um(4, &setup), [(55, false), (35, false), (35, false), (55, false)]);
        assert_eq!(um(1, &setup), [(35, false)]);
        // A thickness that was measured is what is there.
        setup.copper.thickness_um.insert("F.Cu".into(), 41.0);
        assert_eq!(um(2, &setup), [(41, false), (55, false)]);
    }
}
