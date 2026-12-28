//! The checks, one idea in each file.

mod annular_width;
mod aspect_ratio;
mod assertions;
mod back_drills;
mod copper;
pub(super) mod coupling;
mod courtyards;
mod disabled_layers;
mod edge;
mod folds;
mod footprints;
mod forbidden;
mod hole_size;
mod hole_to_hole;
mod isolated_copper;
mod lengths;
mod loose;
mod machined;
mod mask;
mod microvia_stacks;
mod neck_downs;
mod necks;
mod net_copper;
mod net_tie;
mod off_centre;
mod outline;
mod pads;
mod pairs;
mod physical;
mod silk;
mod slivers;
mod spokes;
mod test_points;
mod texts;
mod thermal_vias;
mod track_angle;
mod track_size;
mod tuning_profiles;
mod variables;
mod via_in_pad;
mod via_spans;
mod zones;

use ecad_model::{NetId, Nm, Point, Rect};
use ecad_rules::{Answer, Change, Item, ItemId};

pub(super) use copper::is_free;
pub(super) use edge::silk_edge;
pub(super) use silk::clashes;

use super::creepage::CREEPAGE;
use super::library::LIBRARY;
use super::scene::Tile;
use super::signals::{CHANGES, CROSSTALK, GAPS};
use super::{Finding, Kind, Limit, Scene};

/// What a check looks at in one go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Subject {
    Item(ItemId),
    /// An item and its net, when all that the net joins to it counts.
    Joined(ItemId, NetId),
    Net(NetId),
    Tile(Tile),
    Board,
}

impl Subject {
    /// The same after a change, if it is still there.
    pub fn now(self, change: &Change) -> Option<Self> {
        Some(match self {
            Self::Item(id) => Self::Item(change.now(id)?),
            Self::Joined(id, net) => Self::Joined(change.now(id)?, net),
            Self::Net(_) | Self::Tile(_) | Self::Board => self,
        })
    }
}

/// One check. After an edit only the subjects near it are looked at again, so what a check finds
/// for a subject must depend on nothing that is further away than `reach`.
pub(super) struct Check {
    pub kinds: &'static [Kind],
    pub subjects: fn(&Scene) -> Vec<Subject>,
    pub reach: fn(&Scene) -> Nm,
    pub run: fn(&Scene, Subject, &mut Vec<Finding>),
}

pub(super) const ALL: &[Check] = &[
    copper::ITEMS,
    CREEPAGE,
    zones::PAIRS,
    zones::CUT_OUT_TEXTS,
    hole_size::HOLE_SIZE,
    hole_to_hole::HOLE_TO_HOLE,
    annular_width::ANNULAR_WIDTH,
    track_size::TRACK_WIDTH,
    neck_downs::NECK_DOWNS,
    track_size::SEGMENT_LENGTH,
    track_size::VIA_DIAMETER,
    track_angle::TRACK_ANGLE,
    off_centre::OFF_CENTRE,
    loose::LOOSE,
    machined::MACHINED,
    back_drills::BACK_DRILLS,
    isolated_copper::ISOLATED,
    spokes::STARVED,
    net_copper::NET_COPPER,
    pairs::PAIRS,
    lengths::LENGTHS,
    physical::BETWEEN,
    folds::WITHIN,
    edge::EDGE,
    outline::OUTLINE,
    courtyards::DRAWN,
    courtyards::OVERLAPS,
    courtyards::HOLES,
    silk::SILK,
    mask::BRIDGES,
    texts::TEXTS,
    disabled_layers::DISABLED_LAYERS,
    tuning_profiles::TUNING_PROFILES,
    forbidden::FORBIDDEN,
    forbidden::TEXT_ON_EDGE,
    pads::PADS,
    footprints::FOOTPRINTS,
    LIBRARY,
    variables::VARIABLES,
    via_spans::VIA_SPANS,
    via_in_pad::VIA_IN_PAD,
    thermal_vias::THERMAL_VIAS,
    microvia_stacks::MICROVIA_STACKS,
    aspect_ratio::ASPECT_RATIO,
    assertions::ASSERTIONS,
    test_points::UNTESTED,
    test_points::APART,
    test_points::CLEAR_OF_PARTS,
    GAPS,
    CHANGES,
    CROSSTALK,
];

/// The items to look at that `wanted` accepts, as subjects.
pub(super) fn items(scene: &Scene, wanted: fn(&Scene, Item) -> bool) -> Vec<Subject> {
    let all = scene.to_check.iter().copied();
    let wanted = all.filter(|id| scene.item(*id).is_some_and(|item| wanted(scene, item)));
    wanted.map(Subject::Item).collect()
}

/// The item a subject is, for checks of items.
pub(super) fn item_of<'a>(scene: &Scene<'a>, subject: Subject) -> Option<(ItemId, Item<'a>)> {
    let (Subject::Item(id) | Subject::Joined(id, _)) = subject else {
        return None;
    };
    Some((id, scene.item(id)?))
}

/// Where to point when an item as a whole is at fault.
fn position(item: Item) -> Point {
    let place = item.placement();
    match item {
        Item::Track(t) => track_size::middle(t),
        Item::Via(v) | Item::ViaHole(v) => v.at,
        Item::Pad(_, p) | Item::PadHole(_, p) => place.apply(p.at),
        Item::Text(t, _) => place.apply(t.at),
        Item::Footprint(f) => f.place.at,
        Item::Zone(z, _) => z.outline.first().and_then(|r| r.first()).copied().unwrap_or_default(),
        Item::Shape(s, _) => {
            let parts = ecad_rules::shape::drawing(s, &place);
            let bounds = parts.iter().fold(Rect::EMPTY, |all, p| all.union(p.bounds()));
            Point::new((bounds.min.x + bounds.max.x) / 2, (bounds.min.y + bounds.max.y) / 2)
        }
    }
}

/// What is exactly at the limit is allowed, and so is a little less. This is `m_DRCEpsilon` of
/// KiCad.
const TOLERANCE: Nm = 500;

/// How near two things have to be to break a clearance. Things that touch always do.
fn too_near(clearance: Nm) -> f64 {
    (clearance - TOLERANCE).max(1) as f64
}

/// The reach of a check that looks at one thing alone.
pub(super) fn never_near(_: &Scene) -> Nm {
    0
}

/// What there is of something. The two differ for things with a short and a long side.
struct Measured {
    short: f64,
    long: f64,
}

impl Measured {
    fn one(found: f64) -> Self {
        Self {
            short: found,
            long: found,
        }
    }
}

/// A finding if something is smaller than the least or larger than the most that is asked for.
fn out_of_range(kind: Kind, items: Vec<ItemId>, at: Point, asked: &Answer, found: Measured) -> Option<Finding> {
    let too_small = asked.min.filter(|&min| found.short < min as f64);
    let too_large = asked.max.filter(|&max| found.long > max as f64);
    let (limit, found) = match (too_small, too_large) {
        (Some(min), _) => (Limit::AtLeast(min), found.short),
        (None, Some(max)) => (Limit::AtMost(max), found.long),
        (None, None) => return None,
    };
    Some(Finding::new(kind, items, at).because(asked).measured(limit, found))
}
