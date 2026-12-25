//! Which holes go in which drill file.
//!
//! The split follows GENDRILL_WRITER_BASE::buildHolesList in KiCad's
//! pcbnew/exporters/gendrill_writer_base.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::BTreeMap;

use ecad_model::{Board, LayerId, Machining, Nm, PadKind, PadUse, Point, Recess};

/// The holes one pass of the drill makes, from one copper layer to another.
pub(crate) struct Pass {
    /// Numbers of the copper layers it goes between, where the top one is 1. A back-drill goes from the
    /// outer one inwards.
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
    /// Drills plated holes out again.
    Back,
}

/// One drill bit and all it makes.
pub(crate) struct Tool {
    pub width: Nm,
    pub made_for: MadeFor,
    pub holes: Vec<Hole>,
}

/// A hole, or a slot when its ends differ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hole {
    pub start: Point,
    pub end: Point,
    /// What is cut into its mouth at the top and at the bottom.
    pub recesses: [Option<Recess>; 2],
}

/// What a hole is part of, in the order of the bits for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MadeFor {
    Via,
    Pin,
    /// The edge of the board cuts through it.
    Castellation,
    PressFit,
}

/// Holes by the bit that makes them: its width, and what they are part of.
type Bits = BTreeMap<(Nm, MadeFor), Vec<Hole>>;

/// Holes that go only part of the way, by the numbers of the layers at their ends.
type Partial = BTreeMap<(usize, usize), Bits>;

/// Every pass. The two through the whole board are always there, even with nothing to do.
pub(crate) fn passes(board: &Board) -> Vec<Pass> {
    let copper: Vec<LayerId> = board.copper().collect();
    let last = copper.len().max(1);
    let number = |layer: LayerId| copper.iter().position(|&l| l == layer).map(|i| i + 1);
    let mut through = Bits::default();
    let mut unplated = Bits::default();
    let (mut partial, mut back) = (Partial::new(), Partial::new());
    let mut drill_back = |machining: &Option<Box<Machining>>, at: Point, made_for: MadeFor| {
        for drill in machining.iter().flat_map(|m| m.back_drills).flatten() {
            if let (Some(from), Some(to)) = (number(drill.span.0), number(drill.span.1)) {
                let bits = back.entry((from, to)).or_default();
                bits.entry((drill.width, made_for)).or_default().push(round(at, &None));
            }
        }
    };
    for via in board.vias.iter().filter(|v| v.drill > 0) {
        let ends = (number(via.span.0).unwrap_or(1), number(via.span.1).unwrap_or(last));
        let ends = (ends.0.min(ends.1), ends.0.max(ends.1));
        let bits = if ends == (1, last) {
            &mut through
        } else {
            partial.entry(ends).or_default()
        };
        bits.entry((via.drill, MadeFor::Via))
            .or_default()
            .push(round(via.at, &via.machining));
        drill_back(&via.machining, via.at, MadeFor::Via);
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
            let made_for = match pad.used_as {
                PadUse::Castellated => MadeFor::Castellation,
                PadUse::PressFit => MadeFor::PressFit,
                _ => MadeFor::Pin,
            };
            let at = part.place.apply(pad.at);
            let hole = Hole {
                recesses: round(at, &pad.machining).recesses,
                ..slot(at, size, pad.angle)
            };
            bits.entry((size.0.min(size.1), made_for)).or_default().push(hole);
            // KiCad says nothing of these for pads, though its checks and fills count on them.
            drill_back(&pad.machining, at, made_for);
        }
    }
    let whole = [(through, PassKind::Plated), (unplated, PassKind::Unplated)];
    let whole = whole.into_iter().map(|(bits, kind)| pass((1, last), kind, bits));
    let partial = partial.into_iter().map(|(ends, bits)| {
        let outer = ends.0 == 1 || ends.1 == last;
        pass(ends, if outer { PassKind::Blind } else { PassKind::Buried }, bits)
    });
    let back = back.into_iter().map(|(ends, bits)| pass(ends, PassKind::Back, bits));
    whole.chain(partial).chain(back).collect()
}

fn pass((from, to): (usize, usize), kind: PassKind, bits: Bits) -> Pass {
    let tools = bits.into_iter().map(|((width, made_for), mut holes)| {
        holes.sort_by_key(|hole| (hole.start, hole.end));
        Tool { width, made_for, holes }
    });
    Pass {
        from,
        to,
        kind,
        tools: tools.collect(),
    }
}

fn round(at: Point, machining: &Option<Box<Machining>>) -> Hole {
    Hole {
        start: at,
        end: at,
        recesses: machining.as_ref().map_or([None; 2], |machining| machining.recesses),
    }
}

fn slot(at: Point, (w, h): (Nm, Nm), angle: f64) -> Hole {
    let half = Point::new((w - h).max(0) / 2, (h - w).max(0) / 2).rotated(angle);
    Hole {
        start: at - half,
        end: at + half,
        recesses: [None; 2],
    }
}

impl Pass {
    /// The part of the file's name that tells the passes apart.
    pub(crate) fn name(&self) -> String {
        match self.kind {
            PassKind::Plated => "PTH".to_owned(),
            PassKind::Unplated => "NPTH".to_owned(),
            PassKind::Back => format!("Backdrill-L{}-L{}", self.from, self.to),
            kind => format!("{kind:?}-L{}-L{}", self.from, self.to),
        }
    }

    /// What it holds, in a few words.
    pub(crate) fn about(&self) -> String {
        match self.kind {
            PassKind::Plated => "Plated holes".to_owned(),
            PassKind::Unplated => "Unplated holes".to_owned(),
            PassKind::Back => format!("Back-drills from copper layer {} to {}", self.from, self.to),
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
            PassKind::Back => ("NonPlated", "Blind"),
        };
        let (upper, lower) = (self.from.min(self.to), self.from.max(self.to));
        format!("{plating},{upper},{lower},{reach}")
    }

    /// What a bit is for, as Gerber X2 names it.
    pub(crate) fn tool_function(&self, tool: &Tool) -> &'static str {
        match (self.kind, tool.made_for) {
            (PassKind::Back, _) => "NonPlated,BackDrill",
            (PassKind::Unplated, _) => "NonPlated,NPTH,ComponentDrill",
            (PassKind::Plated, MadeFor::Via) => "Plated,PTH,ViaDrill",
            (PassKind::Plated, MadeFor::Pin) => "Plated,PTH,ComponentDrill",
            (PassKind::Plated, MadeFor::Castellation) => "Plated,PTH,CastellatedDrill",
            (PassKind::Plated, MadeFor::PressFit) => "Plated,PTH,ComponentDrill,PressFit",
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
    use std::sync::Arc;

    use ecad_model::{BackDrill, CopperUse, Layer, LayerKind, Side, Via};

    use super::*;

    #[test]
    fn what_is_drilled_out_again_has_passes_of_its_own() {
        let layer = |n: u8| Layer {
            name: format!("L{n}").into(),
            title: None,
            kind: LayerKind::Copper(CopperUse::Signal),
            side: Side::Inner,
        };
        let drill = |from, to| BackDrill {
            width: 500_000,
            span: (LayerId(from), LayerId(to)),
        };
        let machining = Machining {
            back_drills: [Some(drill(0, 1)), Some(drill(3, 2))],
            ..Machining::default()
        };
        let via = Via {
            drill: 300_000,
            span: (LayerId(0), LayerId(3)),
            machining: Some(machining.into()),
            ..Via::default()
        };
        let board = Board {
            layers: Arc::new((0..4).map(layer).collect()),
            vias: Arc::new(vec![via]),
            ..Board::default()
        };
        let passes = passes(&board);
        let made: Vec<_> = passes[2..].iter().map(|p| (p.name(), p.function())).collect();
        let wanted = [
            ("Backdrill-L1-L2", "NonPlated,1,2,Blind"),
            ("Backdrill-L4-L3", "NonPlated,3,4,Blind"),
        ];
        assert_eq!(
            made,
            wanted.map(|(name, function)| (name.to_owned(), function.to_owned()))
        );
        assert_eq!(passes[2].tools[0].width, 500_000);
        assert_eq!(passes[0].tools[0].holes.len(), 1);
    }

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
