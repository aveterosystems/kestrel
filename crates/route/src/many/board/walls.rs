//! What on the board stays where it is, and so where no track or via of another net can be.
//!
//! Each place remembers whose copper is near. The nets of a brush all keep as far from others, and none of them
//! from itself, so one map does for all of them.

use std::sync::Arc;

use ecad_model::{LayerSet, NetId, PadKind, Point};
use ecad_rules::shape::Outline;
use ecad_rules::{Item, is_filled_and_capped, is_under_part};

use crate::many::board::grid::{Grid, WAYS};
use crate::many::board::paint::{Paint, places};
use crate::many::widths::brushes::{Brushes, Own, Track, Via};
use crate::room::Room;
use crate::shape::Corners;
use crate::tool::{Drill, Tool, half_up};
use crate::world::{Kind, World};

/// Whose copper is near a place: nobody's, that of the net with this number, or that of several nets or of none.
pub(in crate::many) type Owner = u16;
pub(in crate::many) const FREE: Owner = 0;
pub(in crate::many) const ALL: Owner = Owner::MAX;

/// Where the tracks of a brush can be.
pub(in crate::many) struct TrackWalls {
    pub owner: Vec<Owner>,
    /// The ways on from each place that keep the distance between the two places as well, as bits.
    pub ways: Vec<u8>,
}

pub(in crate::many) struct Walls {
    /// One for each track brush.
    pub tracks: Vec<TrackWalls>,
    /// One for each via brush. A via is on all layers, so these have the places of one sheet.
    pub vias: Vec<Vec<Owner>>,
    /// For each net asked for, the places on a sheet where its own pads and holes keep its vias away.
    pub own_vias: Vec<Vec<u32>>,
    /// Where a via of the net has room, but so near one of its pads that solder may run off to it. In order.
    pub near_pads: Vec<Vec<u32>>,
}

/// From the edge of a pad to that of a hole, so that solder mask keeps the solder on the pad. It gives way where there
/// is no other room.
/// <https://www.eurocircuits.com/pcb-assembly-guidelines-tombstoning/>
pub(in crate::many) const FROM_PAD: f64 = 250_000.0;
pub(in crate::many) fn owner(net: NetId) -> Owner {
    match net {
        NetId::NONE => ALL,
        NetId(n) => Owner::try_from(n).unwrap_or(ALL),
    }
}

impl Walls {
    pub fn new(world: &Arc<World>, grid: &Grid, brushes: &Brushes) -> Self {
        let outside = outside(world, grid);
        let sheet = grid.sheet();
        std::thread::scope(|scope| {
            let outside = &outside;
            let tracks: Vec<Vec<_>> = brushes
                .tracks
                .iter()
                .map(|brush| {
                    let layers = 0..grid.layers.len();
                    layers
                        .map(|layer| scope.spawn(move || track_sheet(world, grid, brush, layer, outside)))
                        .collect()
                })
                .collect();
            let vias: Vec<_> = brushes
                .vias
                .iter()
                .map(|brush| scope.spawn(move || via_sheet(world, grid, brush, outside)))
                .collect();
            let own = brushes.of.iter().map(|own| own_vias(world, grid, brushes, own));
            let (own, near_pads) = own.unzip();
            let tracks = tracks.into_iter().map(|sheets| {
                let mut walls = TrackWalls {
                    owner: Vec::with_capacity(sheet * sheets.len()),
                    ways: Vec::with_capacity(sheet * sheets.len()),
                };
                for one in sheets {
                    let one = joined(one);
                    walls.owner.extend(one.owner);
                    walls.ways.extend(one.ways);
                }
                walls
            });
            Self {
                tracks: tracks.collect(),
                vias: vias.into_iter().map(joined).collect(),
                own_vias: own,
                near_pads,
            }
        })
    }
}

/// What a thread found. One that failed has the whole search fail, as its walls would be missing.
fn joined<T>(thread: std::thread::ScopedJoinHandle<'_, T>) -> T {
    thread.join().unwrap_or_else(|cause| std::panic::resume_unwind(cause))
}

fn track_sheet(world: &Arc<World>, grid: &Grid, brush: &Track, layer: usize, outside: &[bool]) -> TrackWalls {
    let mut walls = TrackWalls {
        owner: outside.iter().map(|&is_out| if is_out { ALL } else { FREE }).collect(),
        ways: vec![u8::MAX; grid.sheet()],
    };
    let layers = [grid.layers[layer]].into_iter().collect();
    each_near(
        world,
        layers,
        |net| brush.tool(world, layer, &grid.layers, net),
        |net, outline, need| {
            let on = Paint { grid, outline, need };
            on.each(|n, is_tight| match is_tight {
                None => claim(&mut walls.owner[n], owner(net)),
                Some(at) => walls.ways[n] &= on.ways_from(at),
            });
        },
    );
    watched(
        world,
        grid,
        brush.tool(world, layer, &grid.layers, NetId::NONE),
        &mut walls.owner,
    );
    walls
}

fn via_sheet(world: &Arc<World>, grid: &Grid, brush: &Via, outside: &[bool]) -> Vec<Owner> {
    let mut walls: Vec<Owner> = outside.iter().map(|&is_out| if is_out { ALL } else { FREE }).collect();
    each_near(
        world,
        world.copper(),
        |net| brush.tool(world, net),
        |net, outline, need| {
            let on = Paint { grid, outline, need };
            on.each(|n, is_tight| {
                if is_tight.is_none() {
                    claim(&mut walls[n], owner(net));
                }
            });
        },
    );
    watched(world, grid, brush.tool(world, NetId::NONE), &mut walls);
    walls
}

fn claim(place: &mut Owner, by: Owner) {
    *place = if *place == FREE || *place == by { by } else { ALL };
}

/// Calls `each` with the net of everything fixed on some layers, its copper or its hole, and how far to stay from
/// it with the tool there is for that net.
fn each_near(
    world: &Arc<World>,
    layers: LayerSet,
    tool: impl Fn(NetId) -> Option<Tool>,
    mut each: impl FnMut(NetId, &Outline, f64),
) {
    // A net does not keep away from itself, so its things are measured with another net of the brush.
    let mut rooms: Vec<(NetId, Room)> = Vec::new();
    for n in 0..world.len() as u32 {
        let thing = world.thing(n);
        if thing.layers.0 & layers.0 == 0 {
            continue;
        }
        let Some(tool) = tool(thing.net) else { continue };
        let known = rooms.iter().position(|(net, _)| *net == tool.net());
        let at = known.unwrap_or_else(|| {
            rooms.push((tool.net(), Room::new(world.clone(), tool, Corners::FortyFive)));
            rooms.len() - 1
        });
        let (copper, hole) = rooms[at].1.keeps_from(n);
        let body = thing.body(world.board());
        let net = if thing.kind == Kind::Copper {
            thing.net
        } else {
            NetId::NONE
        };
        if copper > 0.0 {
            each(net, &body.copper, copper);
        }
        if let Some(outline) = body.hole.as_ref().filter(|_| hole > 0.0) {
            each(net, outline, hole);
        }
    }
}

/// Where a net's own pads and holes keep its vias away, and where they are only near its pads.
fn own_vias(world: &Arc<World>, grid: &Grid, brushes: &Brushes, own: &Own) -> (Vec<u32>, Vec<u32>) {
    let drill = Drill {
        net: own.net,
        ..brushes.vias[own.via].drill
    };
    let mut room = Room::new(world.clone(), Tool::Via(drill), Corners::FortyFive);
    let (mut places, mut near) = (Vec::new(), Vec::new());
    for n in (0..world.len() as u32).filter(|&n| world.thing(n).net == own.net) {
        let (copper, hole) = room.keeps_from(n);
        let solder = from_solder(world, n, &drill);
        let copper = copper.max(solder.unwrap_or(0.0));
        let body = world.thing(n).body(world.board());
        let paint = |outline: Option<&Outline>, need: f64, places: &mut Vec<u32>| {
            let Some(outline) = outline.filter(|_| need > 0.0) else {
                return;
            };
            Paint { grid, outline, need }.each(|n, is_tight| {
                if is_tight.is_none() {
                    places.push(n as u32);
                }
            });
        };
        paint(Some(&body.copper), copper, &mut places);
        paint(body.hole.as_ref(), hole, &mut places);
        paint(
            Some(&body.copper),
            solder.map_or(0.0, |solder| solder + FROM_PAD),
            &mut near,
        );
    }
    for places in [&mut places, &mut near] {
        places.sort_unstable();
        places.dedup();
    }
    (places, near)
}

/// How far the middle of a via stays from a pad of its own net, so that its hole is not in the solder. `None` where it
/// may be: on a pad without solder paste, or on the one under a part, which is there to have vias in it.
pub(in crate::many) fn from_solder(world: &World, thing: u32, drill: &Drill) -> Option<f64> {
    let Some(Item::Pad(part, pad)) = world.item(thing) else {
        return None;
    };
    let via = drill.via(Point::default());
    let is_closed = is_filled_and_capped(&world.rules().cover(&via));
    let is_open = pad.kind == PadKind::Smd && !is_under_part(part, pad) && !is_closed;
    is_open.then(|| half_up(drill.hole) as f64)
}

/// Asks the rules about each place that the project's own rules look into.
fn watched(world: &Arc<World>, grid: &Grid, tool: Option<Tool>, walls: &mut [Owner]) {
    let Some(tool) = tool.filter(|_| !world.watched().is_empty()) else {
        return;
    };
    let half = tool.half();
    let mut room = Room::new(world.clone(), tool, Corners::FortyFive);
    for bounds in world.watched().boxes() {
        let window = grid.window(bounds.grown(half));
        for (n, at) in places(grid, window) {
            if walls[n] == ALL {
                continue;
            }
            let hits = room.too_close(at, at);
            hits.iter()
                .for_each(|&hit| claim(&mut walls[n], owner(world.thing(hit).net)));
            if hits.is_empty() && !room.is_clear(at, at) {
                walls[n] = ALL;
            }
        }
    }
}

/// The places of a sheet that are not on the board. Those near its edge are left to the rules.
fn outside(world: &World, grid: &Grid) -> Vec<bool> {
    const UNKNOWN: u8 = 0;
    const EDGE: u8 = 1;
    const INSIDE: u8 = 2;
    const OUTSIDE: u8 = 3;
    let mut known = vec![UNKNOWN; grid.sheet()];
    for n in (0..world.len() as u32).filter(|&n| world.thing(n).kind == Kind::Edge) {
        let outline = &world.thing(n).body(world.board()).copper;
        let need = 1.5 * grid.step as f64;
        Paint { grid, outline, need }.each(|n, is_tight| {
            if is_tight.is_none() {
                known[n] = EDGE;
            }
        });
    }
    // Between the edges all places are alike, so one of them is asked about.
    let mut open = Vec::new();
    for start in 0..known.len() {
        if known[start] != UNKNOWN {
            continue;
        }
        let is_outside = world.is_outside(grid.point_of(start as u32));
        let found = if is_outside { OUTSIDE } else { INSIDE };
        known[start] = found;
        open.push(start as u32);
        while let Some(place) = open.pop() {
            let (_, x, y) = grid.split(place);
            for (dx, dy) in &WAYS[..4] {
                let (x, y) = (x + dx, y + dy);
                if grid.holds(x, y) && known[grid.place(0, x, y) as usize] == UNKNOWN {
                    known[grid.place(0, x, y) as usize] = found;
                    open.push(grid.place(0, x, y));
                }
            }
        }
    }
    let is_outside = |(n, &known): (usize, &u8)| match known {
        EDGE => world.is_outside(grid.point_of(n as u32)),
        known => known == OUTSIDE,
    };
    known.iter().enumerate().map(is_outside).collect()
}
