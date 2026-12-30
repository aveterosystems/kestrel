//! Copper that is being laid and is not on the board yet.

use ecad_model::*;

use super::Item;

/// Tracks and vias in progress, over everything that is there. Changing them is cheap.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laying {
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    /// Tracks that the next click lays, which are striped until then.
    pub coming: Vec<Track>,
    /// Tracks that it will not lay yet, which are drawn hollow.
    pub ahead: Vec<Track>,
    /// The distance they ask others to keep, which a thin line shows.
    pub gap: Nm,
    /// Things that are in the way, each with the distance they ask for.
    pub in_the_way: Vec<(Item, Nm)>,
    /// What holds it where it is, and the distance that it keeps to that.
    pub held_by: Option<(Item, Nm)>,
}
