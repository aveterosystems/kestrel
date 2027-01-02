//! Where a net may have copper on a layer of a placed board.

use ecad_connect::Connectivity;
use ecad_model::{LayerId, MM, NetId, Nm, Polygon};
use ecad_rules::shape::{Area, Core, Outline, Part};
use ecad_rules::{Item, ItemId};

use super::cells::{CELL, Cell, Cells, Sheet, Spot};
use super::{SupplyNet, SupplyRoom};
use crate::current;
use crate::route::widths;
use crate::world::{Kind, World};

/// A chip has more pins than this. A track or an area under it is in the way of theirs.
const FEW_PINS: usize = 2;
/// What it costs to lie across a connection of others, which then has to change layers: as much as so many tenths of a
/// step for each cell that its track is wide.
const ACROSS: u32 = 60;

/// The room for spokes round a pad: the gap, and copper beyond it for them to end in.
const SPOKES: Nm = MM;

/// What is in the way on a layer.
pub(super) struct Layout<'a> {
    world: &'a World,
    layer: LayerId,
    /// Those that get areas.
    nets: Vec<NetId>,
    /// The cells that lie wholly on the board, off its edge and out of rule areas.
    room: Cells,
    /// The cells near each piece of copper or hole, and its net.
    near: Vec<(NetId, Vec<Cell>)>,
    /// What each cell costs, for the connections of others that go over it.
    dear: Vec<u32>,
}

impl<'a> Layout<'a> {
    pub fn new(world: &'a World, room: &SupplyRoom, nets: &[SupplyNet]) -> Self {
        let SupplyRoom { layer, clearance, .. } = *room;
        let area = Area::new(room.over_all.clone());
        let sheet = Sheet::over(area.bounds());
        let mut cells = Cells::none(sheet);
        let is_within = |cell: Cell| {
            let from = sheet.corner(cell);
            let ends = [0, CELL].into_iter().flat_map(|x| [0, CELL].map(|y| (x, y)));
            ends.into_iter()
                .all(|(x, y)| area.contains(ecad_model::Point::new(from.x + x, from.y + y)))
        };
        cells.put((0..sheet.len()).map(|n| sheet.cell(n)).filter(|&cell| is_within(cell)));
        let mut layout = Self {
            world,
            layer,
            nets: nets.iter().map(|net| net.net).collect(),
            room: cells,
            near: Vec::new(),
            dear: vec![0; sheet.len()],
        };
        layout.look_at_areas(clearance);
        for keep_off in room.keep_off {
            layout.leave(keep_off);
        }
        layout.look_at_connections(nets);
        for n in 0..world.len() as u32 {
            let thing = world.thing(n);
            if thing.kind == Kind::Area || !thing.layers.contains(layer) {
                continue;
            }
            let body = thing.body(world.board());
            for outline in [Some(&body.copper), body.hole.as_ref()].into_iter().flatten() {
                let is_pad = matches!(thing.id, ItemId::Pad { .. });
                let near = layout.near(outline, clearance, is_pad);
                layout.near.push((thing.net, near));
            }
        }
        layout
    }

    /// The cells nearer than this to an outline. Those of a pad are a box, as that leaves straight edges beside it.
    fn near(&self, outline: &Outline, clearance: Nm, is_box: bool) -> Vec<Cell> {
        let sheet = self.room.sheet;
        let within = sheet.under(outline.bounds.grown(clearance));
        if is_box {
            return within.collect();
        }
        let reach = clearance as f64 + CELL as f64 / 2.;
        let is_near = |cell: &Cell| {
            let middle = Outline::new(vec![Part::new(Core::Point(sheet.middle(*cell)), 0.)]);
            outline.nearest(&middle, reach).is_some()
        };
        within.filter(is_near).collect()
    }

    fn leave(&mut self, area: &Polygon) {
        let near = self.near(&Outline::new(vec![Part::area(area.clone(), 0.)]), 0, false);
        near.into_iter().for_each(|cell| self.room.set(cell, false));
    }

    /// Makes the cells dear that the straight lines of connections go over, but those of the nets that get areas and of
    /// one that has the board to itself.
    fn look_at_connections(&mut self, nets: &[SupplyNet]) {
        let (world, sheet) = (self.world, self.room.sheet);
        for line in Connectivity::new(world.board()).lines() {
            if nets.iter().any(|net| net.net == line.net) || self.has_plane(line.net) {
                continue;
            }
            let width = widths(world, line.net, self.layer, line.from.at).usual;
            let price = ACROSS * (width.div_euclid(CELL) as u32 + 1);
            for cell in sheet.along(line.from.at, line.to.at) {
                self.dear[sheet.place(cell)] += price;
            }
        }
    }

    fn has_plane(&self, net: NetId) -> bool {
        let mut areas = self.world.board().zones.iter();
        areas.any(|zone| zone.net == net && zone.keepout.is_none() && self.is_plane(&zone.outline))
    }

    /// Takes out rule areas without copper, and the areas that other nets have there for themselves.
    fn look_at_areas(&mut self, clearance: Nm) {
        let world = self.world;
        let board = world.board();
        for id in ItemId::all(board) {
            let Some(Item::Zone(zone, _)) = id.find(board) else {
                continue;
            };
            if !zone.layers.contains(self.layer) || zone.teardrop {
                continue;
            }
            let outline = Outline::new(vec![Part::area(zone.outline.clone(), 0.)]);
            match zone.keepout {
                Some(keepout) if keepout.copper => {
                    self.leave(&zone.outline);
                }
                None if !self.is_plane(&zone.outline) => {
                    let near = self.near(&outline, clearance.max(zone.clearance).min(MM), false);
                    self.near.push((zone.net, near));
                }
                _ => {}
            }
        }
    }

    /// Whether an area covers so much of the board that others may lie in it.
    fn is_plane(&self, outline: &Polygon) -> bool {
        let ring = outline
            .first()
            .map_or(0., |ring| ecad_rules::shape::twice_area(ring).abs() / 2.);
        ring > self.room.sheet.len() as f64 * (CELL as f64).powi(2) / 2.
    }

    pub fn sheet(&self) -> Sheet {
        self.room.sheet
    }

    pub fn dear(&self) -> &[u32] {
        &self.dear
    }

    /// The cells where a net may have copper: its own pads, and what is not near anything of others.
    pub fn free_for(&self, net: NetId) -> Cells {
        let mut free = self.room.clone();
        let others = self.near.iter().filter(|(other, _)| *other != net);
        others
            .flat_map(|(_, near)| near)
            .for_each(|&cell| free.set(cell, false));
        free
    }

    /// The cells of a pad on this layer. For one on another layer, those that a via beside it can be in.
    pub fn pad(&self, (part, pad): (u32, u32)) -> Option<Spot> {
        let board = self.world.board();
        let part = board.footprints.get(part as usize)?;
        let pad = part.pads.get(pad as usize)?;
        let outline = Outline::new(ecad_rules::shape::pad(pad, &part.place, 0));
        let reach = if pad.layers.contains(self.layer) { 0 } else { MM };
        Spot::new(&self.sheet(), outline.bounds.grown(reach))
    }

    /// Round the pads of small parts whose net has the board to itself. It joins them with spokes from more than one side
    /// if there is room.
    pub fn grounds(&self, but: NetId) -> Cells {
        let mut cells = Cells::none(self.sheet());
        for part in self.world.board().footprints.iter() {
            if !ecad_rules::is_small_with_two_ends(part) {
                continue;
            }
            let pads = part
                .pads
                .iter()
                .filter(|pad| pad.layers.contains(self.layer) && pad.net != but);
            for pad in pads.filter(|pad| self.has_plane(pad.net)) {
                let outline = Outline::new(ecad_rules::shape::pad(pad, &part.place, 0));
                cells.put(self.sheet().under(outline.bounds.grown(SPOKES)));
            }
        }
        cells
    }

    /// Whether a pad is of a small part with two ends, which get spokes.
    pub fn is_small(&self, (part, _): (u32, u32)) -> bool {
        let part = self.world.board().footprints.get(part as usize);
        part.is_some_and(|part| ecad_rules::is_small_with_two_ends(part))
    }

    /// Whether a part stands between the nets that get areas, so that all their current goes through it.
    pub fn is_in_series(&self, (part, _): (u32, u32)) -> bool {
        let part = self.world.board().footprints.get(part as usize);
        part.is_some_and(|part| part.pads.iter().all(|pad| self.nets.contains(&pad.net)))
    }

    /// The narrowest that carries the current of a net, and no narrower than its tracks.
    pub fn least_width(&self, of: &SupplyNet) -> Nm {
        let board = self.world.board();
        let is_outside = [board.copper().next(), board.copper().last()].contains(&Some(self.layer));
        let needed = current::width_for(of.amps, current::copper_of(board, self.layer), is_outside);
        needed.max(widths(self.world, of.net, self.layer, self.sheet().from).usual)
    }

    /// The pads of a net that copper on this layer can join, with a via if need be.
    pub fn pads_of(&self, net: NetId) -> Vec<(u32, u32)> {
        let parts = (0..).zip(self.world.board().footprints.iter());
        let pads = parts.flat_map(|(part, own)| (0..).zip(&own.pads).map(move |(pad, own)| (part, pad, own)));
        pads.filter(|(.., pad)| pad.net == net)
            .map(|(part, pad, _)| (part, pad))
            .collect()
    }

    /// The cells between the pins of chips that a net has no part in.
    pub fn under_others(&self, net: NetId) -> Cells {
        let mut cells = Cells::none(self.sheet());
        for part in self.world.board().footprints.iter() {
            let pads = || part.pads.iter().filter(|pad| pad.layers.contains(self.layer));
            if pads().count() <= FEW_PINS || pads().any(|pad| pad.net == net) {
                continue;
            }
            let places = pads().map(|pad| ecad_rules::shape::pad_centre(pad, &part.place));
            cells.put(self.sheet().under(ecad_model::Rect::around(places)));
        }
        cells
    }
}
