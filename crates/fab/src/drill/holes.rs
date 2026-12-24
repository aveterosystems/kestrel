//! Which holes go in which drill file.
//!
//! The split follows GENDRILL_WRITER_BASE::buildHolesList in KiCad's
//! pcbnew/exporters/gendrill_writer_base.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::BTreeMap;

use ecad_model::{Board, LayerId, Nm, PadKind, Point};

/// The holes one pass of the drill makes, from one copper layer to another.
pub(crate) struct Pass {
    /// Numbers of the copper layers it goes between, where the top one is 1.
    pub from: usize,
    pub to: usize,
    pub kind: PassKind,
    /// Sorted by width, with vias first.
    pub tools: Vec<Tool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PassKind {
    Plated,
    Unplated,
    Blind,
    Buried,
}

/// One drill bit and all it makes.
pub(crate) struct Tool {
    pub width: Nm,
    pub via: bool,
    pub holes: Vec<Hole>,
}

/// A hole, or a slot when its ends differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Hole {
    pub start: Point,
    pub end: Point,
}

/// Holes by the bit that makes them: its width, and whether it does not make vias.
type Bits = BTreeMap<(Nm, bool), Vec<Hole>>;

/// Every pass. The two through the whole board are always there, even with nothing to do.
pub(crate) fn passes(board: &Board) -> Vec<Pass> {
    let copper: Vec<LayerId> = board.copper().collect();
    let last = copper.len().max(1);
    let number = |layer: LayerId| copper.iter().position(|&l| l == layer).map(|i| i + 1);
    let mut through = Bits::default();
    let mut unplated = Bits::default();
    let mut partial: BTreeMap<(usize, usize), Bits> = BTreeMap::new();
    for via in board.vias.iter().filter(|v| v.drill > 0) {
        let ends = (number(via.span.0).unwrap_or(1), number(via.span.1).unwrap_or(last));
        let ends = (ends.0.min(ends.1), ends.0.max(ends.1));
        let bits = if ends == (1, last) {
            &mut through
        } else {
            partial.entry(ends).or_default()
        };
        let hole = Hole {
            start: via.at,
            end: via.at,
        };
        bits.entry((via.drill, false)).or_default().push(hole);
    }
    for part in board.footprints.iter() {
        for pad in &part.pads {
            let Some(size) = pad.drill.filter(|d| d.0 > 0 && d.1 > 0) else {
                continue;
            };
            let bits = if pad.kind == PadKind::Unplated {
                &mut unplated
            } else {
                &mut through
            };
            let hole = slot(part.place.apply(pad.at), size, pad.angle);
            bits.entry((size.0.min(size.1), true)).or_default().push(hole);
        }
    }
    let whole = [(through, PassKind::Plated), (unplated, PassKind::Unplated)];
    let whole = whole.into_iter().map(|(bits, kind)| pass((1, last), kind, bits));
    let partial = partial.into_iter().map(|(ends, bits)| {
        let outer = ends.0 == 1 || ends.1 == last;
        pass(ends, if outer { PassKind::Blind } else { PassKind::Buried }, bits)
    });
    whole.chain(partial).collect()
}

fn pass((from, to): (usize, usize), kind: PassKind, bits: Bits) -> Pass {
    let tools = bits.into_iter().map(|((width, other), mut holes)| {
        holes.sort();
        Tool {
            width,
            via: !other,
            holes,
        }
    });
    Pass {
        from,
        to,
        kind,
        tools: tools.collect(),
    }
}

fn slot(at: Point, (w, h): (Nm, Nm), angle: f64) -> Hole {
    let half = Point::new((w - h).max(0) / 2, (h - w).max(0) / 2).rotated(angle);
    Hole {
        start: at - half,
        end: at + half,
    }
}

impl Pass {
    /// The part of the file's name that tells the passes apart.
    pub(crate) fn name(&self) -> String {
        match self.kind {
            PassKind::Plated => "PTH".to_owned(),
            PassKind::Unplated => "NPTH".to_owned(),
            kind => format!("{kind:?}-L{}-L{}", self.from, self.to),
        }
    }

    /// What it holds, in a few words.
    pub(crate) fn about(&self) -> String {
        match self.kind {
            PassKind::Plated => "Plated holes".to_owned(),
            PassKind::Unplated => "Unplated holes".to_owned(),
            kind => format!("{kind:?} holes from copper layer {} to {}", self.from, self.to),
        }
    }

    /// What the file is for, as Gerber X2 names it.
    pub(crate) fn function(&self) -> String {
        let (plating, reach) = match self.kind {
            PassKind::Plated => ("Plated", "PTH"),
            PassKind::Unplated => ("NonPlated", "NPTH"),
            PassKind::Blind => ("Plated", "Blind"),
            PassKind::Buried => ("Plated", "Buried"),
        };
        format!("{plating},{},{},{reach}", self.from, self.to)
    }

    /// What a bit is for, as Gerber X2 names it.
    pub(crate) fn tool_function(&self, tool: &Tool) -> &'static str {
        match (self.kind, tool.via) {
            (PassKind::Unplated, _) => "NonPlated,NPTH,ComponentDrill",
            (PassKind::Plated, true) => "Plated,PTH,ViaDrill",
            (PassKind::Plated, false) => "Plated,PTH,ComponentDrill",
            (PassKind::Blind, _) => "Plated,Blind,ViaDrill",
            (PassKind::Buried, _) => "Plated,Buried,ViaDrill",
        }
    }
}

impl Hole {
    pub(crate) fn is_slot(&self) -> bool {
        self.start != self.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_lies_along_its_longer_side() {
        let at = Point::mm(10.0, 10.0);
        let upright = slot(at, (1_000_000, 3_000_000), 0.0);
        assert_eq!(
            (upright.start, upright.end),
            (Point::mm(10.0, 9.0), Point::mm(10.0, 11.0))
        );
        let turned = slot(at, (1_000_000, 3_000_000), 90.0);
        assert_eq!((turned.start.y, turned.end.y), (at.y, at.y));
        assert!(!slot(at, (500_000, 500_000), 45.0).is_slot());
    }
}
