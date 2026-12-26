//! How the hole of a via is closed, with what it leaves to the board, and the types of IPC-4761.
//!
//! The types and the settings each stands for are those of KiCad's `pcbnew/via_protection_ui_mixin.h`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Board, Cover, Via};

use crate::Rules;

/// One way of closing a hole that IPC-4761 names, or none, with everything it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ipc4761 {
    /// In words, such as `Type VII, filled and capped`.
    pub name: &'static str,
    pub cover: Cover,
}

/// What KiCad takes when neither the via nor the board says: mask runs over it, and nothing else is done.
const USUAL: Cover = Cover {
    tented: BOTH,
    covered: NO,
    plugged: NO,
    filled: Some(false),
    capped: Some(false),
};

const NO: [Option<bool>; 2] = [Some(false), Some(false)];
const TOP: [Option<bool>; 2] = [Some(true), Some(false)];
const BOTTOM: [Option<bool>; 2] = [Some(false), Some(true)];
const BOTH: [Option<bool>; 2] = [Some(true), Some(true)];

type Sides = [Option<bool>; 2];

const fn kind(
    name: &'static str,
    tented: Sides,
    covered: Sides,
    plugged: Sides,
    filled: bool,
    capped: bool,
) -> Ipc4761 {
    Ipc4761 {
        name,
        cover: Cover {
            tented,
            covered,
            plugged,
            filled: Some(filled),
            capped: Some(capped),
        },
    }
}

/// Every type, in KiCad's order, after "None". What leaves all to the board is not among them.
pub const IPC_4761: [Ipc4761; 18] = [
    kind("None", NO, NO, NO, false, false),
    kind("Type I-a, tented top", TOP, NO, NO, false, false),
    kind("Type I-b, tented both sides", BOTH, NO, NO, false, false),
    kind("Type I-a, tented bottom", BOTTOM, NO, NO, false, false),
    kind("Type II-a, covered and tented top", TOP, TOP, NO, false, false),
    kind("Type II-b, covered and tented both sides", BOTH, BOTH, NO, false, false),
    kind("Type II-a, covered and tented bottom", BOTTOM, BOTTOM, NO, false, false),
    kind("Type III-a, plugged top", NO, NO, TOP, false, false),
    kind("Type III-b, plugged both sides", NO, NO, BOTH, false, false),
    kind("Type III-a, plugged bottom", NO, NO, BOTTOM, false, false),
    kind("Type IV-a, plugged and tented top", TOP, NO, TOP, false, false),
    kind("Type IV-b, plugged and tented both sides", BOTH, NO, BOTH, false, false),
    kind("Type IV-a, plugged and tented bottom", BOTTOM, NO, BOTTOM, false, false),
    kind("Type V, filled", NO, NO, NO, true, false),
    kind("Type VI-a, filled and tented top", TOP, NO, NO, true, false),
    kind("Type VI-b, filled and tented both sides", BOTH, NO, NO, true, false),
    kind("Type VI-a, filled and tented bottom", BOTTOM, NO, NO, true, false),
    kind("Type VII, filled and capped", NO, NO, NO, true, true),
];

impl Ipc4761 {
    /// The type that says exactly this. `None` when it leaves something to the board or mixes types.
    pub fn of(cover: &Cover) -> Option<&'static Self> {
        IPC_4761.iter().find(|kind| kind.cover == *cover)
    }

    /// The name of how a via says its hole is closed, also when that is not one of the types.
    pub fn name_of(cover: &Cover) -> &'static str {
        match Self::of(cover) {
            Some(kind) => kind.name,
            None if *cover == Cover::default() => "From board setup",
            None => "Custom",
        }
    }
}

/// Whether the hole is filled and plated over, IPC-4761 type VII, which is what a via in a pad needs.
pub fn is_filled_and_capped(cover: &Cover) -> bool {
    cover.filled == Some(true) && cover.capped == Some(true)
}

impl Rules {
    /// How the hole of a via is closed, with what it leaves to the board, and all of it said.
    pub fn cover(&self, via: &Via) -> Cover {
        cover_of(self.board(), via)
    }
}

/// How the hole of a via on a board is closed, all of it said, for those that have no [`Rules`] at hand.
pub fn cover_of(board: &Board, via: &Via) -> Cover {
    via.cover.or(board.cover).or(USUAL)
}
