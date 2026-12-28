//! A drawing on its way: where the blocks are, the wires and the flags, and what it all costs.

use super::blocks::Variant;
use super::canvas::Canvas;
use super::scene::Scene;
use crate::squares::{Area, Cell};

#[derive(Clone, Debug)]
pub(super) struct Sketch {
    pub canvas: Canvas,
    /// Where each block of the scene is.
    pub spots: Vec<Option<Spot>>,
    pub routes: Vec<Route>,
    pub flags: Vec<Raised>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    /// A place in [`Block::variants`](super::blocks::Block::variants).
    pub variant: usize,
    pub at: Cell,
    /// What it costs to stand there, besides its wires.
    pub cost: i32,
}

/// A wire by its corners.
#[derive(Clone, Debug)]
pub(super) struct Route {
    pub net: usize,
    pub path: Vec<Cell>,
    pub cost: i32,
}

/// A label or the symbol of a supply. Its wire is one of the routes.
#[derive(Clone, Debug)]
pub(super) struct Raised {
    pub net: usize,
    pub at: Cell,
    /// A place in [`SceneNet::flags`](super::scene::SceneNet::flags).
    pub shape: usize,
    pub cost: i32,
}

/// A drawing as it was before something was tried on it.
pub(super) struct Before {
    canvas: usize,
    spots: Vec<Option<Spot>>,
    routes: Vec<Route>,
    flags: Vec<Raised>,
}

/// What is joined of a net.
#[derive(Clone, Debug)]
pub(super) struct Part {
    pub cells: Vec<Cell>,
    pub is_named: bool,
    /// How much more its name costs, as nothing is on it but what should hang on something else.
    pub hangs: i32,
    /// Whether it was on the sheet before.
    pub is_standing: bool,
}

impl Sketch {
    pub fn new(scene: &Scene, size: Cell) -> Self {
        Self {
            canvas: Canvas::new(size),
            spots: vec![None; scene.blocks.len()],
            routes: Vec::new(),
            flags: Vec::new(),
        }
    }

    pub fn variant<'a>(&self, scene: &Scene<'a>, block: usize) -> Option<(&'a Variant, Spot)> {
        let spot = self.spots[block]?;
        Some((&scene.blocks[block].variants[spot.variant], spot))
    }

    /// Puts a block on the paper, with the wires that it brings.
    pub fn put(&mut self, scene: &Scene, block: usize, spot: Spot) {
        self.spots[block] = Some(spot);
        self.paint_block(scene, block);
    }

    fn paint_block(&mut self, scene: &Scene, block: usize) {
        let Some((variant, spot)) = self.variant(scene, block) else {
            return;
        };
        variant
            .solid
            .iter()
            .for_each(|area| self.canvas.cover(area.moved(spot.at)));
        for (piece, at, outline) in &variant.parts {
            for (pin, place) in std::iter::zip(&scene.circuit.pieces[*piece].pins, &outline.pins) {
                let cell = place.cell.unwrap_or(Cell::near(place.at)) + *at + spot.at;
                self.canvas
                    .put_pin(cell, place.way, pin.net.filter(|_| place.cell.is_some()));
                if pin.unused {
                    // The mark on it reaches halfway to the next crossing.
                    let next = cell.step(place.way, 1);
                    self.canvas.cover(Area { min: next, max: next });
                }
            }
        }
        for &(cell, way, net) in &variant.pins {
            self.canvas.put_pin(cell, way, Some(net));
        }
        for (net, path) in &variant.wires {
            let path: Vec<Cell> = path.iter().map(|&cell| cell + spot.at).collect();
            self.canvas.draw(&path, *net);
        }
        for joint in &variant.joints {
            if !scene.is_supply(joint.net) && !self.is_complete(scene, joint.net) {
                let (cell, way) = joint.places[0];
                self.canvas.hold(cell + spot.at, way, joint.net);
            }
        }
    }

    /// Whether every block on a net has its place.
    pub fn is_complete(&self, scene: &Scene, net: usize) -> bool {
        scene.nets[net].blocks.iter().all(|&block| self.spots[block].is_some())
    }

    pub fn draw(&mut self, route: Route) {
        self.canvas.draw(&route.path, route.net);
        self.routes.push(route);
    }

    pub fn raise(&mut self, scene: &Scene, flag: Raised) {
        self.paint_flag(scene, &flag);
        self.flags.push(flag);
    }

    fn paint_flag(&mut self, scene: &Scene, flag: &Raised) {
        let shape = &scene.nets[flag.net].flags[flag.shape];
        shape
            .rooms
            .iter()
            .for_each(|area| self.canvas.cover(area.moved(flag.at)));
    }

    /// The parts of a net that are on the paper and don't touch each other, in the order of the blocks.
    pub fn parts(&self, scene: &Scene, net: usize) -> Vec<Part> {
        let mut parts: Vec<Part> = Vec::new();
        for &block in &scene.nets[net].blocks {
            let Some((variant, spot)) = self.variant(scene, block) else {
                continue;
            };
            let hangs = scene.blocks[block]
                .hangs
                .filter(|hangs| hangs.net == net)
                .map_or(0, |hangs| hangs.cost);
            for joint in variant.joints.iter().filter(|joint| joint.net == net) {
                let start = joint.places[0].0 + spot.at;
                if let Some(part) = parts.iter_mut().find(|part| part.cells.contains(&start)) {
                    part.hangs = part.hangs.min(hangs);
                    continue;
                }
                let cells = self.canvas.joined(start, net);
                let mut flags = self.flags.iter();
                let is_named = flags.any(|flag| flag.net == net && cells.contains(&flag.at))
                    || variant.names.iter().any(|cell| cells.contains(cell));
                parts.push(Part {
                    cells,
                    is_named,
                    hangs,
                    is_standing: scene.blocks[block].is_standing(),
                });
            }
        }
        parts
    }

    /// Takes a block off, with the wires and flags of all it was joined to. Gives the nets that are open now.
    pub fn lift(&mut self, scene: &Scene, block: usize) -> Vec<usize> {
        let nets: Vec<usize> = scene.blocks[block].nets.iter().copied().collect();
        let own = self.own_cells(scene, block);
        for &net in &nets {
            let mut cells = Vec::new();
            for part in self.parts(scene, net) {
                // A signal is drawn anew as a whole, of a supply only the part that the block is on.
                if !scene.is_supply(net) || own.iter().any(|cell| part.cells.contains(cell)) {
                    cells.extend(part.cells);
                }
            }
            self.routes
                .retain(|route| route.net != net || !cells.contains(&route.path[0]));
            self.flags.retain(|flag| flag.net != net || !cells.contains(&flag.at));
        }
        self.spots[block] = None;
        self.paint(scene);
        nets
    }

    /// Takes the names off a net where one block is on it, so that something else can be joined there.
    pub fn open(&mut self, scene: &Scene, net: usize, block: usize) {
        let own = self.own_cells(scene, block);
        let parts = self.parts(scene, net).into_iter();
        let cells: Vec<Cell> = parts
            .filter(|part| own.iter().any(|cell| part.cells.contains(cell)))
            .flat_map(|part| part.cells)
            .collect();
        let taken = self
            .flags
            .extract_if(.., |flag| flag.net == net && cells.contains(&flag.at));
        let ends: Vec<Cell> = taken.map(|flag| flag.at).collect();
        if !ends.is_empty() {
            let is_open = |route: &Route| route.net == net && route.path.last().is_some_and(|end| ends.contains(end));
            self.routes.retain(|route| !is_open(route));
            self.paint(scene);
        }
    }

    fn own_cells(&self, scene: &Scene, block: usize) -> Vec<Cell> {
        let Some((variant, spot)) = self.variant(scene, block) else {
            return Vec::new();
        };
        variant.joints.iter().map(|joint| joint.places[0].0 + spot.at).collect()
    }

    /// Takes the wires and flags of a net off.
    pub fn clear(&mut self, scene: &Scene, net: usize) {
        self.routes.retain(|route| route.net != net);
        self.flags.retain(|flag| flag.net != net);
        self.paint(scene);
    }

    fn paint(&mut self, scene: &Scene) {
        self.canvas.wipe();
        for block in 0..self.spots.len() {
            self.paint_block(scene, block);
        }
        for route in &self.routes {
            self.canvas.draw(&route.path, route.net);
        }
        for flag in self.flags.clone() {
            self.paint_flag(scene, &flag);
        }
    }

    /// This drawing now, to come back to by [`back_to`](Self::back_to).
    pub fn now(&self) -> Before {
        Before {
            canvas: self.canvas.now(),
            spots: self.spots.clone(),
            routes: self.routes.clone(),
            flags: self.flags.clone(),
        }
    }

    pub fn back_to(&mut self, before: Before) {
        self.canvas.back_to(before.canvas);
        (self.spots, self.routes, self.flags) = (before.spots, before.routes, before.flags);
    }

    /// Around everything that has a place.
    pub fn area(&self, scene: &Scene) -> Area {
        let blocks = (0..self.spots.len()).filter_map(|block| self.variant(scene, block));
        let blocks = blocks.fold(Area::EMPTY, |all, (variant, spot)| {
            all.union(variant.area().moved(spot.at))
        });
        let wires = self.routes.iter().flat_map(|route| route.path.iter().copied());
        blocks.union(Area::around(wires))
    }

    pub fn cost(&self, scene: &Scene) -> i32 {
        let routes: i32 = self.routes.iter().map(|route| route.cost).sum();
        let flags: i32 = self.flags.iter().map(|flag| flag.cost).sum();
        let spots: i32 = self.spots.iter().flatten().map(|spot| spot.cost).sum();
        let size = self.area(scene).size();
        routes + flags + spots + (size.x + size.y) / 3
    }
}
