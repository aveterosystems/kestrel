//! What a track or via is too close to, for the user.

use ecad_model::{Nm, Point};
use ecad_rules::{ItemId, Reason};

/// Something that a rule does not allow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clash {
    pub kind: ClashKind,
    /// What it is about, if that is a thing on the board.
    pub item: Option<ItemId>,
    /// Where on the track or via it is.
    pub at: Point,
    /// What there is: the gap, or the width of the track.
    pub found: Nm,
    /// What the rule asks for.
    pub wanted: Nm,
    /// Who asks for it. [`Rules::explain`](ecad_rules::Rules::explain) puts it into words.
    pub reason: Reason,
}

/// What kind of rule it breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClashKind {
    /// Copper of another net is too close.
    Copper,
    /// A hole and copper are too close.
    Hole,
    /// Two holes are too close.
    Holes,
    /// The edge of the board is too close.
    Edge,
    /// It is outside the board or crosses its edge.
    Outside,
    /// A rule area or a rule forbids it there.
    Forbidden,
    /// The board does not allow a via in this pad, or not as the via's hole is closed.
    InPad,
    /// The track is narrower than is allowed there.
    TooNarrow,
    /// The track is wider than is allowed there.
    TooWide,
}

/// Each thing once, by the leg that is closest to it, the worst first.
pub(crate) fn worst_of_each(mut clashes: Vec<Clash>) -> Vec<Clash> {
    clashes.sort_by_key(|clash| std::cmp::Reverse(clash.wanted - clash.found));
    let mut each: Vec<Clash> = Vec::new();
    for clash in clashes {
        if !each.iter().any(|c| c.item == clash.item && c.kind == clash.kind) {
            each.push(clash);
        }
    }
    each
}
