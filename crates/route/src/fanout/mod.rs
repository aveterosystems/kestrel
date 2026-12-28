//! Fanning out a part: a short track and a via for each pad that has a net, and then, if asked, a track on another
//! layer from each via to the outside of the part, which is how the balls of a BGA are got out from under it.
//!
//! KiCad has no such tool. What the choices are follows Altium's: which pads, which way, which via, and the layers
//! to escape on. Every via and track is placed by the router's own checks of room, so every rule holds, and all
//! of it lands as one step.
//!
//! - `part`: the part's pads as a field, and whether they stand in a grid
//! - `pads`: which pads are fanned out, and why the others are not
//! - `spots`: where the via of a pad goes
//! - `rounds`: laying many things in rounds, so that the router sees what each round laid
//! - `escape`: carrying the nets out from under the part

mod escape;
mod pads;
mod part;
pub(crate) mod rounds;
mod spots;

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;

use ecad_edit::{Command, Laying, New};
use ecad_model::{LayerId, NetId, Nm, Point, ViaSpan};

use crate::route::Laid;
use crate::world::World;
use escape::Exit;
use part::Field;
use rounds::Rounds;

/// What to fan out, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct FanoutOptions {
    /// The numbers of the pads to fan out. Empty takes all that have a net.
    pub pads: Vec<Arc<str>>,
    pub direction: Direction,
    pub pattern: Pattern,
    /// The via to use, from the spans of the board's stack.
    pub via: ViaSpan,
    /// Size and hole of the via. `None` takes what the rules prefer; what they do not allow becomes the nearest
    /// that they do, so `(0, 0)` takes the smallest.
    pub size: Option<(Nm, Nm)>,
    /// The layers to carry the nets out on, the first tried first. Empty for no escape.
    pub escape: Vec<LayerId>,
}

/// Which way from each pad its via goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    /// Away from the middle of the part, in the quarter that the pad is in.
    #[default]
    Outward,
    /// Towards the middle.
    Inward,
}

/// Where the via of a pad goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pattern {
    /// Beside the pad at the end of a short track: between four balls of a BGA, or straight out from other pads.
    #[default]
    DogBone,
    /// In the pad itself, where the board's via rules allow it, and beside it where they do not.
    InPad,
}

/// What became of the pads of a part, and what is to be laid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fanout {
    /// Each pad that was asked for, in the order of the part.
    pub pads: Vec<PadFanout>,
    /// All the new tracks and vias.
    pub laid: Laid,
}

/// What became of one pad.
#[derive(Clone, Debug, PartialEq)]
pub struct PadFanout {
    pub number: Arc<str>,
    pub net: NetId,
    pub outcome: Result<Fanned, NotFanned>,
}

/// A pad that got its via.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fanned {
    pub via: Point,
    pub in_pad: bool,
    /// The layer it was carried out on, or why not. `None` when no escape was asked for.
    pub escape: Option<Result<LayerId, NotEscaped>>,
}

/// Why a pad was not fanned out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NotFanned {
    NoNet,
    /// Its net has no other pad, so there is nothing to join it to.
    AloneOnNet,
    /// It goes through the board already.
    HasHole,
    /// The chosen via does not reach the layer the pad is on.
    ViaMissesPad,
    /// A track or via touches it already.
    Joined,
    /// No place round it has room for a via and a track to it.
    NoRoom,
}

/// Why a fanned-out pad was not carried out from under the part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NotEscaped {
    /// Its net has an area, which is where it goes, as power and ground do.
    ToArea,
    /// Other pads of the part are on its net as well, and are joined under it.
    SharedOnPart,
    /// It is half of a differential pair, whose halves have to go out together with the pair router.
    Paired,
    /// There is no way out on any of the chosen layers.
    NoWay,
}

/// Why a part cannot be fanned out at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoFanout {
    NoPart,
}

impl fmt::Display for NoFanout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("That part isn't on the board.")
    }
}

impl std::error::Error for NoFanout {}

/// In words that follow a number, such as "5 without room for a via".
impl fmt::Display for NotFanned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoNet => "without a net",
            Self::AloneOnNet => "on single-pin nets",
            Self::HasHole => "through holes",
            Self::ViaMissesPad => "out of the via's reach",
            Self::Joined => "already connected",
            Self::NoRoom => "without room for a via",
        })
    }
}

impl fmt::Display for NotEscaped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ToArea => "connected to an area",
            Self::SharedOnPart => "shared with other pads",
            Self::Paired => "in differential pairs",
            Self::NoWay => "with no escape route",
        })
    }
}

impl Fanout {
    /// Lays it all, as one step. `None` when nothing could be fanned out.
    pub fn command(&self) -> Option<Command> {
        if self.laid == Laid::default() {
            return None;
        }
        let tracks = self.laid.tracks.iter().cloned().map(New::Track);
        let vias = self.laid.vias.iter().cloned().map(New::Via);
        Some(Command::Route {
            what: Laying::FanOut,
            remove: Vec::new(),
            add: tracks.chain(vias).collect(),
        })
    }

    /// How many pads got a via.
    pub fn fanned(&self) -> usize {
        self.pads.iter().filter(|pad| pad.outcome.is_ok()).count()
    }

    /// How many were carried out from under the part.
    pub fn escaped(&self) -> usize {
        let escaped = |pad: &&PadFanout| {
            matches!(
                pad.outcome,
                Ok(Fanned {
                    escape: Some(Ok(_)),
                    ..
                })
            )
        };
        self.pads.iter().filter(escaped).count()
    }
}

/// Fans out a part of the board, the `footprint`th in its list. The board stays as it is.
pub fn fan_out(world: &Arc<World>, footprint: usize, options: &FanoutOptions) -> Result<Fanout, NoFanout> {
    let part = world
        .board()
        .footprints
        .get(footprint)
        .cloned()
        .ok_or(NoFanout::NoPart)?;
    let field = Field::of(&part);
    let mut rounds = Rounds::new(world.clone());
    let asked = pads::choose(world, &part, &options.pads, options.via);
    let (chosen, refused): (Vec<_>, Vec<_>) = asked.into_iter().partition(|(_, result)| result.is_ok());
    let chosen: Vec<pads::Chosen> = chosen.into_iter().filter_map(|(_, result)| result.ok()).collect();
    let placed = rounds.run(chosen, |world, pad| {
        spots::place(world, &field, part.place, pad, options)
    });
    let mut outcomes: BTreeMap<usize, Result<Fanned, NotFanned>> = BTreeMap::new();
    outcomes.extend(
        refused
            .into_iter()
            .filter_map(|(n, result)| Some((n, Err(result.err()?)))),
    );
    let mut exits = Vec::new();
    let shared = nets_on_part(&placed);
    for (pad, result) in &placed {
        let fanned = result.as_ref().map(|laid| {
            let via = laid.vias.first().map_or(pad.at, |via| via.at);
            let escape = (!options.escape.is_empty()).then(|| {
                let reason = why_not_escaped(world, pad.net, &shared);
                if reason.is_none() {
                    exits.push(Exit::new(pad.pad, via, &field, part.place));
                }
                // Those that are tried get their answer below.
                Err(reason.unwrap_or(NotEscaped::NoWay))
            });
            Fanned {
                via,
                in_pad: laid.tracks.is_empty(),
                escape,
            }
        });
        outcomes.insert(pad.pad, fanned.map_err(|why| *why));
    }
    for (pad, escape) in escape::escape(&mut rounds, exits, &options.escape) {
        if let Some(Ok(fanned)) = outcomes.get_mut(&pad) {
            fanned.escape = Some(escape);
        }
    }
    let pads = outcomes
        .into_iter()
        .map(|(n, outcome)| PadFanout {
            number: part.pads[n].number.clone(),
            net: part.pads[n].net,
            outcome,
        })
        .collect();
    Ok(Fanout {
        pads,
        laid: rounds.laid,
    })
}

/// How many fanned-out pads of the part each net has.
fn nets_on_part<T>(placed: &[(pads::Chosen, T)]) -> HashMap<NetId, usize> {
    let mut count = HashMap::new();
    for (pad, _) in placed {
        *count.entry(pad.net).or_insert(0) += 1;
    }
    count
}

fn why_not_escaped(world: &World, net: NetId, shared: &HashMap<NetId, usize>) -> Option<NotEscaped> {
    if world.board().zones.iter().any(|zone| zone.net == net) {
        Some(NotEscaped::ToArea)
    } else if shared.get(&net).copied().unwrap_or(0) > 1 {
        Some(NotEscaped::SharedOnPart)
    } else if world.rules().pair(net).is_some() {
        Some(NotEscaped::Paired)
    } else {
        None
    }
}
