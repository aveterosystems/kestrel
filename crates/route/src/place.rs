//! Placing a via alone.

use std::fmt;
use std::sync::Arc;

use ecad_edit::{Command, Laying, New};
use ecad_model::{LayerId, NetId, Nm, Point, Via, ViaKind};
use ecad_rules::ItemId;

use crate::clash::{Clash, ClashKind};
use crate::room::{Room, nearest_where};
use crate::route::{Mode, drill, look_for};
use crate::shape::Corners;
use crate::tool::Tool;
use crate::world::World;

/// What via to place, and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViaOptions {
    /// `None` takes the net of what is under the pointer.
    pub net: Option<NetId>,
    pub kind: ViaKind,
    /// The first and the last layer. A through via goes through all of them whatever is said here.
    pub span: (LayerId, LayerId),
    /// Size and hole. `None` takes what the rules prefer.
    pub size: Option<(Nm, Nm)>,
    /// Marking lets it go anywhere, stopping only where the pointer is, and walking to the nearest place with room.
    /// Neither of the last two places it beside the board.
    pub mode: Mode,
    /// How far from a thing the pointer may be and still mean it.
    pub reach: Nm,
}

/// A via as it would be placed.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedVia {
    pub via: Via,
    /// What it joins.
    pub on: Option<ItemId>,
    /// What it is too close to, the worst first. Empty unless it is only marked.
    pub clashes: Vec<Clash>,
}

impl PlacedVia {
    /// Places it, as one step.
    pub fn command(&self) -> Command {
        Command::Route {
            what: Laying::Via,
            remove: Vec::new(),
            add: vec![New::Via(self.via.clone())],
        }
    }
}

/// Why a via cannot be placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoVia {
    /// It would join nothing, and no net was chosen for it.
    NoNet,
    NoRoom(Option<Clash>),
}

impl fmt::Display for NoVia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoNet => "Choose a net for the via, or place it on a net.",
            Self::NoRoom(Some(clash)) if clash.kind == ClashKind::Outside => "Outside the board.",
            Self::NoRoom(Some(clash)) if clash.kind == ClashKind::InPad => "Via-in-pad isn't allowed here.",
            Self::NoRoom(_) => "No room for a via here.",
        })
    }
}

impl std::error::Error for NoVia {}

/// The via for a place of the pointer: in the middle of a pad or on the middle line of a track of its net when
/// one is there. The board stays as it is.
pub fn place_via(world: &Arc<World>, pointer: Point, options: &ViaOptions) -> Result<PlacedVia, NoVia> {
    let on = look_for(world, pointer, options.reach, options.net);
    let net = options.net.or(on.map(|spot| spot.net)).ok_or(NoVia::NoNet)?;
    let layers = world.copper();
    let span = match options.kind {
        ViaKind::Through => layers.iter().next().zip(layers.iter().last()).unwrap_or(options.span),
        _ => options.span,
    };
    let wanted = on.map_or(pointer, |spot| spot.at);
    let is_on_board = |at| !world.is_outside(at);
    // Where it ends up another size may be asked for, and that then holds.
    let mut at = wanted;
    for _ in 0..2 {
        let drill = drill(world, net, at, options.kind, span, options.size);
        let mut room = Room::new(world.clone(), Tool::Via(drill), Corners::FortyFive);
        at = place_with_room(&mut room, wanted, options.mode, is_on_board).map_err(NoVia::NoRoom)?;
        if drill == crate::route::drill(world, net, at, options.kind, span, options.size) {
            let on = if at == wanted {
                on
            } else {
                look_for(world, at, 0, Some(net))
            };
            let on = on.map(|spot| spot.item);
            // An area or nothing at all gives it no net when the board is opened again, so it has to keep its own.
            let is_free = net != NetId::NONE && matches!(on, None | Some(ItemId::Zone(_)));
            return Ok(PlacedVia {
                via: Via {
                    free: is_free,
                    ..drill.via(at)
                },
                on,
                clashes: if options.mode == Mode::Mark {
                    room.clashes(at, at)
                } else {
                    Vec::new()
                },
            });
        }
    }
    Err(NoVia::NoRoom(None))
}

/// Where something goes that is wanted at a place, by what is done about things in the way. The error is what keeps it
/// from there.
pub(crate) fn place_with_room(
    room: &mut Room,
    wanted: Point,
    mode: Mode,
    is_right: impl Fn(Point) -> bool,
) -> Result<Point, Option<Clash>> {
    let found = match mode {
        Mode::Mark => Some(wanted).filter(|&at| is_right(at)),
        Mode::Stop => Some(wanted).filter(|&at| is_right(at) && room.is_clear(at, at)),
        Mode::WalkAround | Mode::Push => nearest_where(&mut [room], wanted, is_right),
    };
    found.ok_or_else(|| {
        let clashes = room.clashes(wanted, wanted);
        let outside = clashes.iter().find(|clash| clash.kind == ClashKind::Outside);
        outside.or(clashes.first()).copied()
    })
}
