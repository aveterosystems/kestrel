//! Test points placed on the board alone, made as the footprints of KiCad's `TestPoint` library are: a round pad with
//! no solder paste, a ring round it on the silkscreen and a courtyard.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;

use super::hole::PadLook;
use super::{Error, New};
use crate::motion::{Motion, Sides, move_part};

/// A pad for a probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestPoint {
    /// How wide the pad is.
    pub size: Nm,
    /// The plated hole through it. `None` for a pad on one side.
    pub hole: Option<Nm>,
}

/// The widest pad, so that it stays on a board.
const LARGEST: Nm = 20 * MM;

impl TestPoint {
    /// Why it cannot be made. `None` when it can.
    pub fn fault(&self) -> Option<&'static str> {
        if !(MM / 10..=LARGEST).contains(&self.size) {
            return Some("The test point must be 0.1 to 20 mm wide.");
        }
        let fits = self.hole.is_none_or(|hole| (1..self.size).contains(&hole));
        (!fits).then_some("The hole must be smaller than the pad.")
    }

    /// What KiCad's library calls it, such as `TestPoint_THTPad_D1.5mm_Drill0.7mm`.
    fn name(&self) -> String {
        // The library always has a decimal, as in 1.0.
        let size = to_mm(self.size);
        match self.hole {
            None => format!("TestPoint_Pad_D{size:?}mm"),
            Some(hole) => format!("TestPoint_THTPad_D{size:?}mm_Drill{:?}mm", to_mm(hole)),
        }
    }
}

impl New {
    /// A test point of a net on one side of the board, with the next free reference that starts with TP. It is marked
    /// as not in the schematic, so that an update from there leaves it.
    pub fn test_point(board: &Board, point: TestPoint, net: NetId, side: Side, at: Point) -> Result<Self, Error> {
        if let Some(why) = point.fault() {
            return Err(Error::Unfit(why));
        }
        let edge = point.size / 2;
        let kind = if point.hole.is_some() { "THT" } else { "SMD" };
        let look = PadLook {
            library: "TestPoint",
            name: point.name(),
            about: format!("{kind} pad as test Point, diameter {:?}mm", to_mm(point.size)),
            letters: "TP",
            // To the micrometre, as KiCad's check finds any other place different from its library.
            words_at: [-(edge + 948_000), edge + 1_050_000, -(edge + 950_000)],
            rings: [
                (edge + MM / 5, MM * 12 / 100, "F.SilkS"),
                (edge + MM / 2, MM / 20, "F.CrtYd"),
            ],
        };
        let mut part = look.part(board, pad(board, point, net), at);
        part.flags.board_only = true;
        if side == Side::Bottom {
            move_part(&mut part, &HashSet::new(), Motion::Over(at), &Sides::of(board));
        }
        Ok(Self::Footprint(Arc::new(part)))
    }
}

fn pad(board: &Board, point: TestPoint, net: NetId) -> Pad {
    let masks = |names: &'static [&str]| names.iter().filter_map(|name| board.layer(name));
    let (kind, layers) = match point.hole {
        Some(_) => (
            PadKind::Through,
            board.copper().chain(masks(&["F.Mask", "B.Mask"])).collect(),
        ),
        None => (PadKind::Smd, board.copper().take(1).chain(masks(&["F.Mask"])).collect()),
    };
    Pad {
        number: "1".into(),
        kind,
        shape: PadShape::Circle,
        size: (point.size, point.size),
        drill: point.hole.map(|hole| (hole, hole)),
        layers,
        net,
        used_as: PadUse::TestPoint,
        ..Pad::default()
    }
}
