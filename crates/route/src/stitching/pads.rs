//! Vias at the pads whose net has a copper area on another layer, so that their current and heat go straight down to
//! it: a grid of them in the pad under a chip, and one beside every other pad that has none near.
//!
//! The way from a capacitor to its plane adds inductance to it. A via through a 1.6 mm board has about 1.3 nH, by
//! `5.08 h (ln(4h/d) + 1)` with the lengths in inches (Johnson and Graham, *High-Speed Digital Design*, 1993, section
//! 7.1), and a millimetre of track about half of that. So a via up to 1 mm from the pad counts as its own.
//! The vias under a chip stand 1.0 to 1.2 mm apart, as Texas Instruments has them in *PowerPAD Thermally Enhanced
//! Package* (SLMA002), section 4.

use std::sync::Arc;

use ecad_model::{Board, Footprint, LayerId, NetId, Nm, Pad, PadKind, Point, Via, ViaKind};
use ecad_rules::is_under_part;
use ecad_rules::shape::{self, Core, Outline, Part};

use super::placing::{keeps_planes_whole, touches_own_copper};
use crate::fanout::rounds::Rounds;
use crate::room::Room;
use crate::route::{Laid, drill, widths};
use crate::shape::Corners;
use crate::tool::{Drill, Pen, Tool};
use crate::world::World;

/// How far from a pad a via may be and still be its own.
pub const NEAR: Nm = 1_000_000;
/// The least and the most between two vias under a chip.
const APART: (Nm, Nm) = (1_000_000, 1_200_000);
/// The least between two in a pad that is too small for that, so that it has two all the same.
const IN_SMALL: Nm = 600_000;
/// How far apart the places tried beside a pad are.
const STEP: Nm = 100_000;
/// How far apart the places are at which the copper between a pad and its via is looked at.
const STEP_ALONG: f64 = 50_000.0;

/// What pads got of vias of their own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PadVias {
    pub laid: Laid,
    /// The pads that got one or more, and those where none had room, by their part and their place in it.
    pub given: Vec<(u32, u32)>,
    pub no_room: Vec<(u32, u32)>,
    /// How many of the vias are in pads under chips.
    pub under: usize,
}

/// Gives vias to the pads of these nets, or of all nets if there are none. The areas of the world have to be filled.
pub fn pad_vias(world: &Arc<World>, nets: &[NetId]) -> PadVias {
    vias(world, nets, &[true, false])
}

/// The same for the pads under chips alone.
pub fn vias_under_chips(world: &Arc<World>) -> PadVias {
    vias(world, &[], &[true])
}

fn vias(world: &Arc<World>, nets: &[NetId], under: &[bool]) -> PadVias {
    let mut done = PadVias::default();
    let mut rounds = Rounds::new(world.clone());
    for &under in under {
        let jobs = jobs(&rounds.world, nets, under);
        let whole = if under { without_grids(&rounds.world) } else { None };
        for (job, result) in rounds.run(jobs, |world, job| job.lay(world, whole.as_ref().unwrap_or(world))) {
            match result {
                Ok(_) => {
                    done.under += usize::from(under);
                    if !done.given.contains(&job.pad) {
                        done.given.push(job.pad);
                    }
                }
                Err(NoRoom) if !under => done.no_room.push(job.pad),
                Err(NoRoom) => {}
            }
        }
        if under {
            // A track under a chip may leave room for some of its vias. A pad without any is told of.
            let missing = self::jobs(&rounds.world, nets, true).into_iter().map(|job| job.pad);
            let mut missing: Vec<_> = missing.filter(|pad| !has_via_in(&rounds.world, *pad)).collect();
            missing.dedup();
            done.no_room.append(&mut missing);
        }
    }
    done.laid = rounds.laid;
    done
}

/// The same with no vias of its own net in any pad under a chip, where there are some. What a grid has already would
/// make the planes below look too narrow for the rest of it.
fn without_grids(world: &Arc<World>) -> Option<Arc<World>> {
    let mut board = Board::clone(world.board());
    let parts = world.board().footprints.iter();
    let pads = parts.flat_map(|part| {
        part.pads
            .iter()
            .filter(|pad| is_under_part(part, pad))
            .map(move |pad| (part, pad))
    });
    let pads: Vec<_> = pads
        .map(|(part, pad)| (pad.net, Outline::new(shape::pad(pad, &part.place, 0))))
        .collect();
    let is_in_grid = |via: &Via| {
        pads.iter()
            .any(|(net, copper)| *net == via.net && copper.contains(via.at))
    };
    Arc::make_mut(&mut board.vias).retain(|via| !is_in_grid(via));
    match board.vias.len() == world.board().vias.len() {
        true => None,
        false => world.filled(&board, None),
    }
}

struct NoRoom;

/// One pad that wants a via beside it, or one place for a via in the pad under a chip.
struct Job {
    pad: (u32, u32),
    net: NetId,
    layer: LayerId,
    /// The places to try, each with the end of its track in the pad. In the pad itself there is no track.
    spots: Vec<(Point, Option<Point>)>,
}

impl Job {
    /// `whole` is the board whose planes have to stay whole.
    fn lay(&self, world: &Arc<World>, whole: &World) -> Result<Laid, NoRoom> {
        let mut room: Option<Room> = None;
        for &(at, from) in &self.spots {
            if world.is_outside(at) || !leads_to_area(world, at, self.net, self.layer) {
                continue;
            }
            let Some(drill) = through(world, self.net, at) else {
                return Err(NoRoom);
            };
            if room.as_ref().is_none_or(|room| *room.tool() != Tool::Via(drill)) {
                room = Some(Room::new(world.clone(), Tool::Via(drill), Corners::FortyFive));
            }
            let via = drill.via(at);
            let is_clear = room.as_mut().is_some_and(|room| room.is_clear(at, at));
            if !is_clear || !keeps_planes_whole(whole, &via) {
                continue;
            }
            let Some(from) = from else {
                return Ok(Laid {
                    tracks: Vec::new(),
                    vias: vec![via],
                });
            };
            if touches_own_copper(world, &via, false) || !world.rules().pads_of_via(&via).is_empty() {
                continue;
            }
            let pen = Pen {
                net: self.net,
                width: widths(world, self.net, self.layer, from).usual,
                layer: self.layer,
            };
            let mut track = Room::new(world.clone(), Tool::Track(pen), Corners::FortyFive);
            if track.is_clear(from, at) {
                let needs_track = !is_joined_solid(world, self.pad, &pen, from, at);
                return Ok(Laid {
                    tracks: needs_track.then(|| pen.leg(from, at)).into_iter().collect(),
                    vias: vec![via],
                });
            }
        }
        Err(NoRoom)
    }
}

/// What there is to do for the pads under chips, or for all others.
fn jobs(world: &World, nets: &[NetId], under: bool) -> Vec<Job> {
    let board = world.board();
    let mut jobs = Vec::new();
    for (n, part) in (0..).zip(board.footprints.iter()) {
        for (p, pad) in (0..).zip(&part.pads) {
            let is_wanted = pad.net != NetId::NONE && (nets.is_empty() || nets.contains(&pad.net));
            if !is_wanted || !is_surface(pad) || is_under_part(part, pad) != under {
                continue;
            }
            let Some(layer) = pad.layers.iter().find(|&layer| world.copper().contains(layer)) else {
                continue;
            };
            if !has_area_below(world, pad.net, layer) {
                continue;
            }
            let job = |spots| Job {
                pad: (n, p),
                net: pad.net,
                layer,
                spots,
            };
            let Some(via) = through(world, pad.net, shape::pad_centre(pad, &part.place)) else {
                continue;
            };
            if under {
                let places = under_part(world, part, pad, via.size);
                jobs.extend(places.into_iter().map(|at| job(vec![(at, None)])));
            } else if holes(world, pad.net).all(|hole| !is_near(part, pad, hole, NEAR + via.size / 2)) {
                jobs.push(job(beside(part, pad, via.size)));
            }
        }
    }
    jobs
}

/// The places of a grid in the pad where no hole of its net is yet. A pad too small for the usual distance gets two
/// along its longer side if they fit, as one alone would carry all the heat and current.
fn under_part(world: &World, part: &Footprint, pad: &Pad, via: Nm) -> Vec<Point> {
    let copper = Outline::new(shape::pad(pad, &part.place, 0));
    let room = |side: Nm| (side - via).max(0);
    let longer = room(pad.size.0.max(pad.size.1));
    let least = match longer {
        // Side by side with copper between them.
        longer if longer < APART.0 && longer >= IN_SMALL.max(via + STEP) => longer,
        _ => APART.0,
    };
    let along = |side: Nm, least: Nm| {
        let steps = room(side) / least;
        let apart = if steps == 0 {
            0
        } else {
            (room(side) / steps).min(APART.1)
        };
        (0..=steps).map(move |n| (2 * n - steps) * apart / 2)
    };
    let mut places = Vec::new();
    let is_wide = pad.size.0 >= pad.size.1;
    let (across, down) = if is_wide { (least, APART.0) } else { (APART.0, least) };
    for x in along(pad.size.0, across) {
        for y in along(pad.size.1, down) {
            let at = shape::pad_centre(pad, &part.place) + Point::new(x, y).rotated(pad.angle);
            let is_taken = holes(world, pad.net).any(|hole| hole.distance(at) < (least - STEP) as f64);
            if copper.contains(at) && !is_taken {
                places.push(at);
            }
        }
    }
    places
}

/// The places straight out from each side of a pad, from its middle and its corners, the nearest first.
fn beside(part: &Footprint, pad: &Pad, via: Nm) -> Vec<(Point, Option<Point>)> {
    let (half_x, half_y) = (pad.size.0 / 2, pad.size.1 / 2);
    let mut places = Vec::new();
    for n in 0..=NEAR / STEP {
        for (dx, dy, out, side) in [(1, 0, half_x, half_y), (0, 1, half_y, half_x)] {
            let shift = (side - via / 2).max(0);
            for sign in [1, -1] {
                for along in [0, shift, -shift] {
                    let out = sign * (out + via / 2 + n * STEP);
                    let from = Point::new(dy * along, dx * along);
                    places.push((Point::new(dx * out, dy * out) + from, from));
                }
            }
        }
    }
    places.sort_by_key(|(at, _)| at.x * at.x + at.y * at.y);
    let on_board = |at: Point| shape::pad_centre(pad, &part.place) + at.rotated(pad.angle);
    places
        .into_iter()
        .map(|(at, from)| (on_board(at), Some(on_board(from))))
        .collect()
}

fn is_surface(pad: &Pad) -> bool {
    pad.kind == PadKind::Smd && !pad.number.is_empty() && pad.size.0 > 0 && pad.size.1 > 0
}

fn through(world: &World, net: NetId, at: Point) -> Option<Drill> {
    let span = world.board().through_span()?;
    Some(drill(world, net, at, ViaKind::Through, span.layers, None))
}

/// Where a net goes through the whole board already.
fn holes(world: &World, net: NetId) -> impl Iterator<Item = Point> + '_ {
    let board = world.board();
    let vias = board
        .vias
        .iter()
        .filter(move |via| via.net == net && via.kind == ViaKind::Through)
        .map(|via| via.at);
    let pads = board.footprints.iter().flat_map(move |part| {
        let plated = part
            .pads
            .iter()
            .filter(move |pad| pad.net == net && pad.kind == PadKind::Through);
        plated.map(|pad| part.place.apply(pad.at))
    });
    vias.chain(pads)
}

fn is_near(part: &Footprint, pad: &Pad, hole: Point, reach: Nm) -> bool {
    let middle = shape::pad_centre(pad, &part.place);
    if hole.distance(middle) > (reach + pad.size.0 + pad.size.1) as f64 {
        return false;
    }
    let hole = Outline::new(vec![Part::new(Core::Point(hole), 0.0)]);
    Outline::new(shape::pad(pad, &part.place, 0))
        .nearest(&hole, reach as f64)
        .is_some()
}

fn has_via_in(world: &World, (n, p): (u32, u32)) -> bool {
    let part = &world.board().footprints[n as usize];
    let pad = &part.pads[p as usize];
    holes(world, pad.net).any(|hole| is_near(part, pad, hole, 1))
}

fn has_area_below(world: &World, net: NetId, own: LayerId) -> bool {
    let areas = world
        .board()
        .zones
        .iter()
        .filter(|zone| zone.net == net && zone.keepout.is_none() && !zone.teardrop);
    areas.flat_map(|zone| &zone.fills).any(|fill| fill.layer != own)
}

/// Whether filled copper of the net covers the whole way from the pad to a place beside it, so that a track there would
/// only lie in the area. The gap round a pad with spokes isn't covered.
fn is_joined_solid(world: &World, (part, pad): (u32, u32), pen: &Pen, from: Point, at: Point) -> bool {
    let part = &world.board().footprints[part as usize];
    let copper = Outline::new(shape::pad(&part.pads[pad as usize], &part.place, 0));
    let length = from.distance(at).max(1.0);
    let (x, y) = ((at.x - from.x) as f64 / length, (at.y - from.y) as f64 / length);
    let half = pen.width as f64 / 2.0;
    let layer = [pen.layer].into_iter().collect();
    (0..=(length / STEP_ALONG) as usize + 1).all(|n| {
        let along = (n as f64 * STEP_ALONG).min(length);
        [-half, 0.0, half].into_iter().all(|aside| {
            let place = Point::new((x * along - y * aside) as Nm, (y * along + x * aside) as Nm) + from;
            copper.contains(place) || world.pour_at(place, layer, Some(pen.net)).is_some()
        })
    })
}

/// Whether filled copper of the net is under the place on another layer.
fn leads_to_area(world: &World, at: Point, net: NetId, own: LayerId) -> bool {
    let others = world.copper().iter().filter(|&layer| layer != own).collect();
    world.pour_at(at, others, Some(net)).is_some()
}
