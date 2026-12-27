//! Placing a test point. A pad on one side needs the room of the end of a track as wide, and one with a hole that of a
//! via.

use std::fmt;
use std::sync::Arc;

use ecad_edit::{Command, Error, New, TestPoint};
use ecad_model::{Board, Cover, LayerSet, NetId, Nm, Point, Side, ViaKind};
use ecad_rules::ItemId;

use crate::clash::{Clash, ClashKind};
use crate::place::place_with_room;
use crate::room::Room;
use crate::route::{Laid, Look, Mode, find};
use crate::shape::Corners;
use crate::tool::{Drill, Pen, Tool};
use crate::world::World;

/// What test point to place, and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TestPointOptions {
    pub point: TestPoint,
    /// `None` takes the net of what is under the pointer.
    pub net: Option<NetId>,
    /// The side to probe from.
    pub side: Side,
    /// As for a via: marking lets it go anywhere on the board.
    pub mode: Mode,
    /// How far from a thing the pointer may be and still mean it.
    pub reach: Nm,
}

/// A test point as it would be placed.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedTestPoint {
    pub point: TestPoint,
    pub net: NetId,
    pub side: Side,
    pub at: Point,
    /// What it joins.
    pub on: Option<ItemId>,
    /// What it is too close to, the worst first. Empty unless it is only marked.
    pub clashes: Vec<Clash>,
    tool: Tool,
}

impl PlacedTestPoint {
    /// Places it, as one step.
    pub fn command(&self, board: &Board) -> Result<Command, Error> {
        let new = New::test_point(board, self.point, self.net, self.side, self.at)?;
        Ok(Command::Add(vec![new]))
    }

    /// Copper of the same shape, to draw it with.
    pub fn laid(&self) -> Laid {
        match self.tool {
            Tool::Track(pen) => Laid {
                tracks: vec![pen.leg(self.at, self.at)],
                ..Laid::default()
            },
            Tool::Via(drill) => Laid {
                vias: vec![drill.via(self.at)],
                ..Laid::default()
            },
        }
    }
}

/// Why a test point cannot be placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoTestPoint {
    /// It would join nothing, and no net was chosen for it.
    NoNet,
    /// It would cover a pad of its own net.
    OverPad,
    NoRoom(Option<Clash>),
}

impl fmt::Display for NoTestPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoNet => "Click a track, via or copper area, or select a net first.",
            Self::OverPad => "Overlaps a pad. Click further along the track.",
            Self::NoRoom(Some(clash)) if clash.kind == ClashKind::Outside => "Outside the board.",
            Self::NoRoom(_) => "No room for a test point here.",
        })
    }
}

impl std::error::Error for NoTestPoint {}

/// The test point for a place of the pointer: on the middle line of a track, in the middle of a via or on an area of
/// its net when one is there on that side. The board stays as it is.
pub fn place_test_point(
    world: &Arc<World>,
    pointer: Point,
    options: &TestPointOptions,
) -> Result<PlacedTestPoint, NoTestPoint> {
    let copper = world.copper();
    let outer = match options.side {
        Side::Bottom => copper.iter().last(),
        _ => copper.iter().next(),
    };
    let outer = outer.ok_or(NoTestPoint::NoRoom(None))?;
    let layers: LayerSet = match options.point.hole {
        Some(_) => copper,
        None => std::iter::once(outer).collect(),
    };
    let look_for = |at, reach, net| find(world, Look { at, reach, layers, net });
    let spot = look_for(pointer, options.reach, options.net);
    let net = options.net.or(spot.map(|spot| spot.net));
    let net = net.filter(|&net| net != NetId::NONE).ok_or(NoTestPoint::NoNet)?;
    let size = options.point.size;
    let tool = match options.point.hole {
        None => Tool::Track(Pen {
            net,
            width: size,
            layer: outer,
        }),
        Some(hole) => Tool::Via(Drill {
            net,
            size,
            hole,
            kind: ViaKind::Through,
            span: copper.iter().next().zip(copper.iter().last()).unwrap_or((outer, outer)),
            on: copper,
            is_cut: false,
            cover: Cover::default(),
        }),
    };
    let covers_pad = |at| {
        let under = look_for(at, size / 2, Some(net));
        matches!(under.map(|spot| spot.item), Some(ItemId::Pad(..)))
    };
    let wanted = spot.map_or(pointer, |spot| spot.at);
    if covers_pad(wanted) {
        return Err(NoTestPoint::OverPad);
    }
    let mut room = Room::new(world.clone(), tool, Corners::FortyFive);
    let is_right = |at| !world.is_outside(at) && !covers_pad(at);
    let at = place_with_room(&mut room, wanted, options.mode, is_right).map_err(NoTestPoint::NoRoom)?;
    let mut clashes = room.clashes(at, at);
    // The width of a track is nothing to a pad.
    clashes.retain(|clash| !matches!(clash.kind, ClashKind::TooNarrow | ClashKind::TooWide));
    Ok(PlacedTestPoint {
        point: options.point,
        net,
        side: options.side,
        at,
        on: look_for(at, 0, Some(net)).map(|spot| spot.item),
        clashes,
        tool,
    })
}
