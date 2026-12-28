//! One cluster of blocks to draw, and what its nets need.

use super::blocks::Block;
use super::costs::{FORBIDDEN, NAMELESS, Naming, SUPPLY};
use crate::circuit::{Circuit, NetKind};
use crate::squares::{Area, Cell, STEP, Way};
use crate::symbols::{Flag, SUPPLY_LABEL};

/// How many joints make a drawing crowded.
const CROWDED: usize = 60;

/// What a drawing is made from, and what never changes while it is made.
#[derive(Clone, Debug)]
pub(super) struct Scene<'a> {
    pub circuit: &'a Circuit,
    pub blocks: Vec<&'a Block>,
    /// In the order of [`Circuit::nets`].
    pub nets: Vec<SceneNet>,
    /// What names cost against wires here.
    pub naming: Naming,
}

#[derive(Clone, Debug)]
pub(super) struct SceneNet {
    pub kind: NetKind,
    /// The blocks that it joins here.
    pub blocks: Vec<usize>,
    /// Whether its name has to be somewhere here, as it goes on elsewhere or somebody gave it that name.
    pub is_named: bool,
    pub flags: Vec<FlagShape>,
    /// What each of its flags costs.
    pub flag_cost: i32,
}

impl SceneNet {
    /// How long a level wire has to be to carry the name.
    pub fn name_length(&self) -> i32 {
        let level = self.flags.iter().find(|flag| flag.way == Way::Right);
        level.map_or(0, |flag| flag.run)
    }
}

/// A flag that reaches one way, around the crossing where it joins.
#[derive(Clone, Debug)]
pub(super) struct FlagShape {
    /// The way of [`Mark`](crate::symbols::Mark).
    pub way: Way,
    pub rooms: Vec<Area>,
    /// How far the wire goes on below a label, whose text runs back along it. Zero for all others.
    pub run: i32,
    /// Whether it's a label that stands for the symbol of a supply.
    pub is_label: bool,
}

impl<'a> Scene<'a> {
    pub fn new(circuit: &'a Circuit, all: &'a [Block], cluster: &[usize]) -> Self {
        let blocks: Vec<&Block> = cluster.iter().map(|&n| &all[n]).collect();
        let naming = if joints(&blocks) > CROWDED {
            Naming::CROWDED
        } else {
            Naming::SPARE
        };
        let has_sheet = blocks.iter().any(|block| block.is_standing());
        let nets = (0..circuit.nets.len()).map(|net| {
            let one = &circuit.nets[net];
            let here: Vec<usize> = (0..blocks.len()).filter(|&n| blocks[n].nets.contains(&net)).collect();
            let goes_on = all.iter().filter(|block| block.nets.contains(&net)).count() > here.len();
            let has_loose_pins = blocks.iter().any(|block| is_off_the_grid(circuit, block, net));
            SceneNet {
                kind: one.kind,
                is_named: one.is_named && one.is_telling
                    || goes_on
                    || !one.islands.is_empty() && !has_sheet
                    || has_loose_pins,
                flags: if here.is_empty() {
                    Vec::new()
                } else {
                    all_shapes(&one.flag, &one.name)
                },
                flag_cost: match one.kind {
                    _ if one.is_wired => FORBIDDEN,
                    NetKind::Signal => {
                        let is_local = !goes_on && one.islands.is_empty();
                        naming.label + if one.is_named { 0 } else { NAMELESS } + if is_local { naming.local } else { 0 }
                    }
                    _ => SUPPLY,
                },
                blocks: here,
            }
        });
        Self {
            nets: nets.collect(),
            circuit,
            blocks,
            naming,
        }
    }

    /// How many ends of nets its blocks have, which is what drawing takes time for.
    pub fn joints(&self) -> usize {
        joints(&self.blocks)
    }

    /// Whether a net gets the symbol of a supply, or a label that stands for one.
    pub fn is_supply(&self, net: usize) -> bool {
        self.nets[net].kind != NetKind::Signal
    }

    /// Paper with enough room around all of it.
    pub fn paper(&self) -> Cell {
        let areas = self.blocks.iter().map(|block| block.variants[0].area().size());
        let all: i32 = areas.clone().map(|size| (size.x + 8) * (size.y + 6)).sum();
        let widest = areas.map(|size| size.x.max(size.y)).max().unwrap_or(0);
        let side = 2 * f64::from(all).sqrt() as i32 + widest + 90;
        Cell::new(side, side)
    }
}

fn joints(blocks: &[&Block]) -> usize {
    blocks.iter().map(|block| block.variants[0].joints.len()).sum()
}

/// A pin that is not on the grid gets its flag right at its end, as no wire of ours comes there.
fn is_off_the_grid(circuit: &Circuit, block: &Block, net: usize) -> bool {
    let parts = block.variants[0].parts.iter();
    parts.into_iter().any(|(piece, _, outline)| {
        let mut pins = std::iter::zip(&circuit.pieces[*piece].pins, &outline.pins);
        pins.any(|(pin, at)| pin.net == Some(net) && at.cell.is_none())
    })
}

/// Every way a net can be named. A supply may have a label too, for where its symbol has no room.
fn all_shapes(flag: &Flag, name: &str) -> Vec<FlagShape> {
    let mut all = shapes(flag, name);
    if matches!(flag, Flag::Supply(_)) {
        let labels = shapes(&SUPPLY_LABEL, name).into_iter();
        all.extend(labels.map(|shape| FlagShape {
            is_label: true,
            ..shape
        }));
    }
    all
}

fn shapes(flag: &Flag, name: &str) -> Vec<FlagShape> {
    let shape = |way: Way| {
        let rooms = flag.rooms(name, Cell::default().point(), way);
        let long = rooms.iter().map(|r| {
            if way.is_level() {
                r.max.x - r.min.x
            } else {
                r.max.y - r.min.y
            }
        });
        let run = long.max().unwrap_or(0).div_euclid(STEP) as i32 + 2;
        let beyond = |area: Area| match way {
            // What is left of the row or column that the wire comes in is no trouble to anybody.
            Way::Up => Area {
                max: Cell::new(area.max.x, area.max.y.min(-1)),
                ..area
            },
            Way::Down => Area {
                min: Cell::new(area.min.x, area.min.y.max(1)),
                ..area
            },
            Way::Right => Area {
                min: Cell::new(area.min.x.max(1), area.min.y),
                ..area
            },
            Way::Left => Area {
                max: Cell::new(area.max.x.min(-1), area.max.y),
                ..area
            },
        };
        let above = |area: Area| match way.is_level() {
            true => Area {
                max: Cell::new(area.max.x, -1),
                ..area
            },
            false => Area {
                max: Cell::new(-1, area.max.y),
                ..area
            },
        };
        // Only on one side, so that two of them fit on neighbouring pins.
        let more = match flag.is_boxed() {
            true if way.is_level() => Cell::new(0, 1),
            true => Cell::new(1, 0),
            false => Cell::default(),
        };
        let boxed = |area: Area| Area {
            max: area.max + more,
            ..area
        };
        let is_on_wire = flag.is_on_its_wire();
        let next = Cell::default().step(way, 1);
        // The outline begins right where the wire ends, so the text below it has to stay clear there too.
        let corner = flag.is_boxed().then_some(Area { min: more, max: more });
        let areas = rooms
            .into_iter()
            .map(Area::under)
            .chain((!is_on_wire).then_some(Area { min: next, max: next }));
        let areas = areas.map(|area| if is_on_wire { above(area) } else { beyond(boxed(area)) });
        FlagShape {
            way,
            is_label: false,
            rooms: areas.chain(corner).filter(|area| !area.is_empty()).collect(),
            run: if is_on_wire { run } else { 0 },
        }
    };
    flag.ways().into_iter().map(shape).collect()
}
