//! What everything on a layer asks of tracks that are to pass it, to show it before they get there.

use std::sync::Arc;

use ecad_edit::Item as Gone;
use ecad_model::{LayerId, NetId, Nm, Point, Rect};
use ecad_rules::shape::{self, Outline};
use ecad_rules::{Constraint, Item, ItemId, Reason};

use super::{NOWHERE, Room, demand::Demand};
use crate::clash::ClashKind;
use crate::route::Laid;
use crate::shape::Corners;
use crate::tool::{Pen, Tool};
use crate::world::World;

/// The tracks that ask: of one net, of both of a pair, or of several that go side by side.
#[derive(Clone, Debug, PartialEq)]
pub struct Asking {
    pub nets: Vec<NetId>,
    pub width: Nm,
    pub layer: LayerId,
}

/// Copper, a hole, an edge or a rule area, and how far the copper of the tracks has to stay from it.
#[derive(Clone, Debug)]
pub struct Kept {
    pub outline: Outline,
    pub gap: Nm,
    /// What it is. `None` for what is pushed aside, which isn't on the board where it comes to be.
    pub item: Option<ItemId>,
    pub kind: ClashKind,
    /// Who asks for the gap.
    pub reason: Reason,
}

/// Everything that tracks have to stay away from on their layer. What they push aside is not where it was: `gone` is
/// what goes, and `pushed` is where it comes. This looks at the whole layer, so it belongs on a background thread.
// shortcut: where a rule of the project looks into an area, a thing is asked about at its middle. Split it at the
// edge of the area if long tracks that cross one look wrong.
// shortcut: the pads of a net tie are shown as if it were none, though the router lets a track in between them.
pub fn kept_clear(world: &Arc<World>, asking: &Asking, gone: &[Gone], pushed: &Laid) -> Vec<Kept> {
    let Some((&net, mates)) = asking.nets.split_first() else {
        return Vec::new();
    };
    let (width, layer) = (asking.width, asking.layer);
    let pen = Pen { net, width, layer };
    let room = Room::new(world.clone(), Tool::Track(pen), Corners::default()).with_mates(mates.iter().copied());
    let mut kept = Vec::new();
    for n in 0..world.len() as u32 {
        let thing = world.thing(n);
        if thing.layers.contains(layer) && !gone.iter().any(|&gone| is_same(gone, thing.id)) {
            room.add_kept(n, &mut kept);
        }
    }
    let probe = pen.leg(NOWHERE, NOWHERE);
    let tracks = pushed.tracks.iter().filter(|track| track.layer == layer);
    let tracks = tracks.map(|track| (Item::Track(track), shape::track(track)));
    let vias = pushed.vias.iter().filter(|via| via.pads.contains(layer));
    let vias = vias.map(|via| (Item::Via(via), shape::via(via, layer)));
    kept.extend(tracks.chain(vias).filter_map(|(item, outline)| {
        let on = std::iter::once(layer).collect();
        let asked = room.ask(Constraint::Clearance, Item::Track(&probe), item, on)?;
        Some(Kept {
            outline,
            gap: asked.least().max(0),
            item: None,
            kind: ClashKind::Copper,
            reason: asked.reason,
        })
    }));
    kept
}

impl Room {
    fn add_kept(&self, thing: u32, kept: &mut Vec<Kept>) {
        let world = &self.world;
        let bounds = world.thing(thing).bounds;
        // Elsewhere the answer is the same wherever the track is.
        let is_watched = world.watched().has(bounds.min, bounds.max, self.reach);
        let at = if is_watched { middle(bounds) } else { NOWHERE };
        let demands = self.demands(thing, at, at);
        let most = |of_hole: bool| {
            let asked = demands.iter().flatten().filter(|demand| demand.of_hole == of_hole);
            asked.max_by_key(|demand| demand.wanted).copied()
        };
        let body = world.thing(thing).body(world.board());
        let id = world.thing(thing).id;
        let mut add = |outline: &Outline, most: Option<Demand>| {
            let outline = outline.clone();
            kept.extend(most.map(|demand| Kept {
                outline,
                gap: demand.wanted,
                item: Some(id),
                kind: demand.kind,
                reason: demand.reason,
            }));
        };
        add(&body.copper, most(false));
        if let Some(hole) = &body.hole {
            add(hole, most(true));
        }
    }
}

fn middle(bounds: Rect) -> Point {
    Point::new(bounds.min.x.midpoint(bounds.max.x), bounds.min.y.midpoint(bounds.max.y))
}

/// Whether what the board calls `gone` is the thing that the rules call `id`.
fn is_same(gone: Gone, id: ItemId) -> bool {
    match (gone, id) {
        (Gone::Track(a), ItemId::Track(b)) | (Gone::Via(a), ItemId::Via(b)) => a == b,
        _ => false,
    }
}
