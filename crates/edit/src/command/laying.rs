//! What laying tracks and vias is called, which is how its steps are known.

use super::teardrops;

/// What was done to lay tracks and vias, which is what the step is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Laying {
    Route,
    Pair,
    /// The tracks of several nets side by side, by hand.
    Bus,
    Via,
    DragTrack,
    DragVia,
    /// Vias of one net on a grid over an area.
    Stitch,
    /// Rows of vias either side of a track.
    Shield,
    /// What is spare of tracks and vias taken away, and what goes on in a line joined.
    Tidy,
    /// Tracks laid again without needless corners.
    Smooth,
    /// A short track and a via for each pad of a part, with the ways that carry them out from under it.
    FanOut,
    /// Tracks and vias for several nets at once.
    Nets,
    /// A corner put into a track, which stays joined.
    Break,
    /// Arcs put into corners, or given another radius.
    Round,
    /// Short tracks from pads into their areas, where spokes were missing.
    Spokes,
    /// A via for each pad with an area on another layer, and a grid of them under chips.
    PadVias,
}

impl Laying {
    const ALL: [Self; 16] = [
        Self::Route,
        Self::Pair,
        Self::Bus,
        Self::Via,
        Self::DragTrack,
        Self::DragVia,
        Self::Stitch,
        Self::Shield,
        Self::Tidy,
        Self::Smooth,
        Self::FanOut,
        Self::Nets,
        Self::Break,
        Self::Round,
        Self::Spokes,
        Self::PadVias,
    ];

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Route => "Route track",
            Self::Pair => "Route pair",
            Self::Bus => "Route nets together",
            Self::Via => "Place via",
            Self::DragTrack => "Drag track",
            Self::DragVia => "Drag via",
            Self::Stitch => "Stitch with vias",
            Self::Shield => "Shield with vias",
            Self::Tidy => "Tidy tracks",
            Self::Smooth => "Smooth tracks",
            Self::FanOut => "Fan out",
            Self::Nets => "Route nets",
            Self::Break => "Break track",
            Self::Round => "Round corners",
            // As the command is called, so that a search for it finds the command before undoing it.
            Self::Spokes => "Add missing thermal spokes",
            Self::PadVias => "Add vias at pads",
        }
    }

    /// Whether a step of this name is one of them, or of teardrops, which are known by what was done as well.
    pub(crate) fn is_name(name: &str) -> bool {
        Self::ALL.iter().any(|what| what.name() == name) || [true, false].iter().any(|&a| teardrops::name(a) == name)
    }
}
