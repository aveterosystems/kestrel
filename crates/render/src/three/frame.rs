//! What to draw for one view: where everything is on the screen, and what goes into which channel.

use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use ecad_model::*;
use glam::DVec3;

use crate::{
    board::{LayerMode, Light, Painting, RAMP, Through, paint::Painted},
    colour::Colour,
    flat::{
        palette::{LIT, THROUGH, VIAS},
        prims::Class,
        seen::Seen,
    },
    three::{
        scene::{Hole, Scene},
        stack::{Finish, PASTE, PLATING, Sheet},
        view::{Axis, Quality, View},
    },
};

pub const SLABS: usize = 80;
/// No channel.
pub const NONE: u8 = 255;
/// Copper this far apart is pulled apart for good, and everything but copper has turned to glass.
const APART: f64 = 0.8;
/// How strongly filled areas show, or they would hide every layer below them.
const AREAS: [f32; 2] = [0.32, 0.6];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
    pub x: [f32; 4],
    pub y: [f32; 4],
    pub z: [f32; 4],
    pub w: [f32; 4],
    pub centre: [i32; 2],
    pub part: [f32; 2],
    pub half: [f32; 2],
    pub height: f32,
    pub ratio: f32,
    pub eye: [f32; 4],
    pub cut: [f32; 4],
    pub map: [f32; 4],
    pub more: [f32; 4],
    pub field: [f32; 4],
    pub faces: [f32; 4],
    pub lift: [f32; 4],
    pub ground: [f32; 4],
    pub paints: [[f32; 4]; 10],
    pub slabs: [[f32; 4]; SLABS],
    pub counts: [f32; 4],
    pub layers: [[f32; 4]; 32],
    pub levels: [[f32; 4]; 32],
    pub rows: [f32; 4],
    pub paint: [f32; 4],
    pub board: [f32; 4],
    pub ramp: [Colour; 5],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Slot {
    pub paint: [f32; 4],
    pub kinds: [f32; 8],
    pub z: f32,
    pub grow: f32,
    pub copper: u32,
    pub plane: f32,
    /// One to draw it at half the size, which is enough for what only shines through.
    pub coarse: f32,
    /// One to leave out the soft edges of areas, which cost as much as the areas do.
    pub hard: f32,
    pub from: [f32; 2],
}

/// One face of the board as an instance. The channels it reads are in groups of four.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Face {
    pub z: f32,
    pub side: f32,
    pub coarse: f32,
    pub layer: u32,
    /// Copper, mask openings, printing, holes.
    pub a: [u8; 4],
    /// Copper at its foot, copper whose rounded edge shows, paste, covered holes.
    pub b: [u8; 4],
    /// Lit copper here, lit copper below, lit barrels.
    pub c: [u8; 4],
    /// Which picture of results it shows, whether those cover all of it, how solid what is not
    /// copper stays when pulled apart, and the copper they are kept to.
    pub d: [u8; 4],
}

/// Results of one layer, which go into a picture of their own.
pub struct Paint {
    /// The first strength is that of the squares, the second is above zero where they cover the whole board, and
    /// the others are the channel of the copper they are kept to and how much stronger to take that.
    pub runs: Vec<(Slot, Range<u32>)>,
}

/// One thing to draw into a channel.
#[derive(Clone, Copy, Debug)]
pub enum Cover {
    Layer(usize),
    /// Holes of parts and vias, as each has a strength of its own.
    Holes,
    /// The same, but they take away from what is there.
    Bore,
    LitHoles,
    /// Lit copper of one layer, whose place from the top is given as a bit.
    Lit(LayerId, u32),
    /// The same for nets with results.
    Painted(LayerId, u32),
    /// The board itself.
    Face,
}

/// Something to draw, and which picture or row it goes to.
pub type Job = (usize, Slot, Vec<Cover>);

/// What goes into channels this frame.
#[derive(Default)]
pub struct Plan {
    pub jobs: Vec<Job>,
    pub channels: usize,
    pub faces: Vec<Face>,
    pub paints: Vec<Paint>,
}

impl Plan {
    fn channel(&mut self) -> u8 {
        self.channels += 1;
        // There are never this many: at most 32 layers with two each and a few more.
        (self.channels - 1).min(254) as u8
    }

    fn job(&mut self, channel: u8, mut slot: Slot, what: Vec<Cover>) {
        slot.paint[channel as usize % 4] = 1.0;
        self.jobs.push((channel as usize / 4, slot, what));
    }

    fn one(&mut self, slot: Slot, what: Vec<Cover>) -> u8 {
        let channel = self.channel();
        self.job(channel, slot, what);
        channel
    }
}

/// What lies along the cut, one row for each height.
pub struct Rows {
    pub globals: Globals,
    pub jobs: Vec<Job>,
    pub count: u32,
    pub seen: Seen,
    /// Those the cut goes through or nearly so.
    pub holes: Vec<Hole>,
    /// Pixels in a row.
    pub along: u32,
}

pub struct Frame<'a> {
    pub globals: Globals,
    pub seen: Seen,
    /// How fine flat things are drawn, and those that only shine through.
    pub detail: [usize; 2],
    /// Whether this is the board as it is made, in one piece.
    pub whole: bool,
    pub barrels: bool,
    scene: &'a Scene,
    view: &'a View,
    size: [u32; 2],
    /// Pixels for each millimetre at the nearest place on the board.
    near: f64,
    axes: [DVec3; 3],
    centre: DVec3,
    pull: f64,
    scale: f64,
    /// How far each copper layer is from where it belongs, in millimetres.
    moved: Vec<f64>,
    /// The way to what is cut off, as a sign along the axis of the cut.
    cut: Option<(Axis, f64, f64)>,
}

fn linear([r, g, b, a]: Colour) -> [f32; 4] {
    let one = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [one(r), one(g), one(b), a]
}

/// Strengths of tracks, pads, vias, areas, drawings and outlines.
fn kinds(areas: f32) -> [f32; 8] {
    let mut out = [1.0; 8];
    out[Class::Area as usize] = areas;
    out[Class::Outline as usize] = 0.0;
    out
}

/// How strongly holes of parts and vias show.
fn holes(parts: f32, vias: f32) -> [f32; 8] {
    [parts, vias, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
}

impl<'a> Frame<'a> {
    /// `size` is that of the picture drawn, which has `share` pixels of the target to a side for each of its own.
    /// `tall` is how far parts reach below and above the middle of the board, in millimetres.
    pub fn new(scene: &'a Scene, view: &'a View, size: [u32; 2], share: f64, tall: [f64; 2]) -> Self {
        let stack = &scene.stack;
        let camera = &view.camera;
        let unit = MM as f64;
        let origin = scene.flat.origin;
        let axes = camera.axes().map(DVec3::from);
        let [right, up, towards] = axes;
        let scale = camera.scale * unit / share;
        // The same share of the distance is the same in either picture.
        let whole_size = size.map(|s| s * share as u32);
        let pull = camera.pull(whole_size) * unit;
        let centre = DVec3::new(
            (camera.centre[0] - origin.x as f64) / unit,
            (camera.centre[1] - origin.y as f64) / unit,
            camera.centre[2] / unit,
        );
        let half = [size[0] as f64 / 2.0, size[1] as f64 / 2.0];

        let only = view.mode == LayerMode::Only;
        let n = stack.copper.len();
        let spread = if only { 0.0 } else { view.spread.max(0.0) / unit };
        let moved: Vec<f64> = (0..n.max(1))
            .map(|i| ((n.max(1) - 1) as f64 / 2.0 - i as f64) * spread)
            .collect();
        let whole = !only && spread == 0.0;
        let apart = if only { 1.0 } else { (spread / APART).min(1.0) };
        let [first, last] = [moved[0], moved[moved.len() - 1]];

        // Depth runs from one at what is nearest to zero at what is furthest.
        let r = scene.flat.bounds;
        let place = |x: Nm, o: Nm| (x - o) as f64 / unit;
        let low = DVec3::new(
            place(r.min.x, origin.x) - 5.0,
            place(r.min.y, origin.y) - 5.0,
            tall[0] + last - 0.5,
        );
        let high = DVec3::new(
            place(r.max.x, origin.x) + 5.0,
            place(r.max.y, origin.y) + 5.0,
            tall[1] + first + 0.5,
        );
        let corners = (0..8).map(|k| {
            let pick = |i: usize| if k >> i & 1 == 0 { low[i] } else { high[i] };
            (DVec3::new(pick(0), pick(1), pick(2)) - centre).dot(towards)
        });
        let (mut far, mut close) = (f64::MAX, f64::MIN);
        for d in corners {
            (far, close) = (far.min(d), close.max(d));
        }
        // Whatever is nearer than a fiftieth of the distance to the middle is not drawn.
        let close = if pull > 1e-12 { close.min(0.98 / pull) } else { close }.max(far + 1e-3);
        let a = (1.0 - pull * close) / (close - far);
        let row = |v: DVec3, by: f64, add: f64| [v.x * by, v.y * by, v.z * by, add].map(|v| v as f32);

        let height = centre.z;
        let mut slabs = [[0.0; 4]; SLABS];
        let mut below = 0;
        let mut count = 0;
        for (to, s) in slabs.iter_mut().zip(&stack.slabs) {
            let (kind, which) = match s.sheet {
                Sheet::Mask => (0.0, below),
                Sheet::Copper(i) => {
                    below = i;
                    (1.0, i)
                }
                Sheet::Core => (2.0, below),
                Sheet::Prepreg => (3.0, below),
            };
            let by = moved.get(below).copied().unwrap_or(0.0);
            *to = [(s.top + by) as f32, (s.bottom + by) as f32, kind, which as f32];
            count += 1;
        }
        let [top, bottom] = stack.faces();
        let [inner_top, inner_bottom] = stack.laminate();
        let theme = &view.theme;
        let mask = |i: usize| linear(view.mask.unwrap_or(stack.mask[i]));
        let finish = match stack.finish {
            Finish::Gold => [0.97, 0.65, 0.25, 0.24],
            Finish::Tin => [0.58, 0.585, 0.59, 0.38],
            Finish::Silver => [0.74, 0.73, 0.70, 0.30],
            Finish::Copper => [0.93, 0.55, 0.38, 0.30],
        };
        let mut layers = [[0.0; 4]; 32];
        let mut levels = [[0.0; 4]; 32];
        let colour = |l: LayerId| linear(theme.layers.get(l.0 as usize).copied().unwrap_or(theme.faint));
        for (i, l) in stack.copper.iter().take(32).enumerate() {
            let [t, b] = stack.copper_at(i);
            layers[i] = colour(*l);
            levels[i] = [(t + moved[i]) as f32, (b + moved[i]) as f32, 0.0, 0.0];
        }
        if only {
            layers[0] = colour(view.active);
        }
        let masked = scene.flat.board.layers.iter().enumerate().take(128);
        let masked = masked
            .clone()
            .any(|(i, l)| l.kind == LayerKind::Mask && view.visible.contains(LayerId(i as u8)));

        let cut = view.cut_side().zip(view.cut).map(|((axis, side), c)| match axis {
            Axis::X => (axis, place(c.at, origin.x), side),
            Axis::Y => (axis, place(c.at, origin.y), side),
        });
        let cut_row = cut.map_or([0.0; 4], |(axis, at, side)| match axis {
            Axis::X => [side as f32, 0.0, 0.0, (side * (at - centre.x)) as f32],
            Axis::Y => [0.0, side as f32, 0.0, (side * (at - centre.y)) as f32],
        });
        let nanos = [(centre.x * unit).round(), (centre.y * unit).round()];
        let reach = i32::MAX as f64 / 2.0;
        let globals = Globals {
            x: row(right, scale / half[0], 0.0),
            y: row(up, scale / half[1], 0.0),
            z: row(towards, a, -a * far),
            w: row(towards, -pull, 1.0),
            centre: nanos.map(|v| v.clamp(-reach, reach) as i32),
            part: [(centre.x * unit - nanos[0]) as f32, (centre.y * unit - nanos[1]) as f32],
            half: half.map(|v| v as f32),
            height: height as f32,
            ratio: view.pixel_ratio / share as f32,
            eye: if pull > 1e-12 {
                (towards / pull).extend(1.0).as_vec4().to_array()
            } else {
                towards.extend(0.0).as_vec4().to_array()
            },
            cut: cut_row,
            map: [0.0; 4],
            more: [1.0, 0.0, 0.0, 0.0],
            field: [0.0; 4],
            faces: [top + first, bottom + last, inner_top + first, inner_bottom + last].map(|v| v as f32),
            lift: [first as f32, last as f32, 0.0, 0.0],
            ground: linear(theme.ground),
            paints: [
                mask(0),
                mask(1),
                linear(stack.silk[0]),
                linear(stack.silk[1]),
                finish,
                [0.93, 0.55, 0.38, 0.30],
                linear(crate::rgb(0xb9ac82)),
                linear(theme.gold),
                linear(theme.action),
                linear(theme.ink),
            ],
            slabs,
            counts: [count as f32, n.min(32) as f32, apart as f32, masked as u8 as f32],
            layers,
            levels,
            rows: [0.0; 4],
            paint: [0.0; 4],
            board: theme.board,
            ramp: RAMP,
        };

        let mut frame = Self {
            globals,
            seen: Seen {
                min: [i64::MIN / 4; 2],
                max: [i64::MAX / 4; 2],
                small: 0.0,
            },
            detail: [0; 2],
            whole,
            barrels: !only && !scene.holes.is_empty(),
            scene,
            view,
            size,
            near: scale,
            axes,
            centre,
            pull,
            scale,
            moved,
            cut,
        };
        frame.look([top + first, bottom + last]);
        frame
    }

    /// Finds out which part of the board is in view between two heights, and how large it gets.
    fn look(&mut self, heights: [f64; 2]) {
        let half = [self.size[0] as f64 / 2.0, self.size[1] as f64 / 2.0];
        let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
        let mut open = false;
        for z in heights {
            for k in 0..4 {
                // A few pixels more, for soft edges and lines drawn wider than they are.
                let slack = 4.0 * self.view.pixel_ratio.max(1.0) as f64;
                let to = |i: usize| {
                    if k >> i & 1 == 0 {
                        -half[i] - slack
                    } else {
                        half[i] + slack
                    }
                };
                match self.on([to(0), to(1)], z) {
                    Some(p) => (0..2).for_each(|i| (min[i], max[i]) = (min[i].min(p[i]), max[i].max(p[i]))),
                    None => open = true,
                }
            }
        }
        let r = self.scene.flat.bounds;
        let o = self.scene.flat.origin;
        let all = [[r.min.x - o.x, r.max.x - o.x], [r.min.y - o.y, r.max.y - o.y]].map(|v| v.map(to_mm));
        for i in 0..2 {
            (min[i], max[i]) = if open {
                (all[i][0], all[i][1])
            } else {
                (min[i].clamp(all[i][0], all[i][1]), max[i].clamp(all[i][0], all[i][1]))
            };
        }
        // The nearest corner of what is in view is the largest.
        let mut most = f64::MIN;
        for k in 0..8 {
            let at = |i: usize| if k >> i & 1 == 0 { min[i] } else { max[i] };
            let p = DVec3::new(at(0), at(1), heights[k >> 2]);
            most = most.max((p - self.centre).dot(self.axes[2]));
        }
        self.near = self.scale / (1.0 - self.pull * most).max(0.02);
        let nm = |v: f64| (v * MM as f64) as i64;
        self.seen = Seen {
            min: min.map(|v| nm(v) - 1),
            max: max.map(|v| nm(v) + 1),
            small: 1.2 * self.globals.ratio * (MM as f64 / self.near) as f32,
        };
        // Layers shine through each other when there are many, which hides more than a pixel's worth of corners.
        let shown = if self.whole {
            self.near
        } else {
            self.near.min(self.scale) / 3.0
        };
        self.detail = [shown, self.near / 6.0].map(|s| crate::Scene::level(s / MM as f64));
    }

    /// Where the line of sight through a place in the picture, in pixels from its middle, meets a height.
    fn on(&self, [x, y]: [f64; 2], z: f64) -> Option<DVec3> {
        let [right, up, towards] = self.axes;
        let through = self.centre + right * (x / self.scale) + up * (y / self.scale);
        let (from, way) = if self.pull > 1e-12 {
            let eye = self.centre + towards / self.pull;
            (eye, through - eye)
        } else {
            (through + towards * 1e4, -towards)
        };
        let t = (z - from.z) / way.z;
        (way.z.abs() > 1e-9 && t > 0.0).then(|| from + way * t)
    }

    /// Pixels for each millimetre there, unless something this large is out of the picture or cut away.
    pub fn sees(&self, middle: DVec3, reach: f64) -> Option<f64> {
        let d = middle - self.centre;
        let w = 1.0 - self.pull * d.dot(self.axes[2]);
        let least = self.pull * reach;
        if w + least <= 0.0 {
            return None;
        }
        if let Some((axis, at, side)) = self.cut
            && side * (if axis == Axis::X { middle.x } else { middle.y } - at) > reach
        {
            return None;
        }
        // Nearer than its own size there is no telling, so it is drawn.
        let scale = self.scale / (w - least).max(0.02);
        let away = |axis: DVec3, half: u32| {
            w > 2.0 * least && (d.dot(axis).abs() - reach) * self.scale > half as f64 / 2.0 * (w + least)
        };
        (!away(self.axes[0], self.size[0]) && !away(self.axes[1], self.size[1])).then_some(scale)
    }

    /// How far a side's parts are moved when the board is pulled apart.
    pub fn lift(&self, side: Side) -> f64 {
        self.globals.lift[(side == Side::Bottom) as usize] as f64
    }

    fn layer(&self, kind: LayerKind, side: Side) -> Option<usize> {
        let mut all = self.scene.flat.board.layers.iter().take(128);
        let i = all.position(|l| l.kind == kind && l.side == side)?;
        self.view.visible.contains(LayerId(i as u8)).then_some(i)
    }

    /// Heights in the shader are from the camera's centre.
    fn z(&self, z: f64) -> f32 {
        (z - self.centre.z) as f32
    }

    fn copper(&self, i: usize, z: f64, areas: f32) -> (Slot, Vec<Cover>) {
        let slot = Slot {
            kinds: kinds(areas),
            z: self.z(z),
            copper: 1u32 << i,
            ..Default::default()
        };
        let layer = self.scene.stack.copper[i].0 as usize;
        (
            slot,
            vec![Cover::Layer(layer), Cover::Layer(THROUGH), Cover::Layer(VIAS)],
        )
    }

    /// Lit copper of one layer, if the net has any there.
    fn lit(&self, light: &Light, i: usize, z: f64, areas: f32) -> Option<(Slot, Vec<Cover>)> {
        let id = self.scene.stack.copper[i];
        let bit = 1u32 << i;
        let own = |r: &(usize, u32, _)| r.1 & bit != 0 && (r.0 == LIT || r.0 == id.0 as usize);
        let areas_here = light.fills.iter().any(|&f| self.scene.flat.fills[f].layer == id);
        if !areas_here && !light.runs.iter().any(own) {
            return None;
        }
        let plane = light
            .field
            .as_ref()
            .and_then(|f| f.layers.iter().position(|l| *l == id));
        let slot = Slot {
            kinds: [1.0, 1.0, 1.0, areas, 0.0, 0.0, 0.0, 0.0],
            z: self.z(z),
            copper: bit,
            plane: plane.unwrap_or(0) as f32,
            ..Default::default()
        };
        Some((slot, vec![Cover::Lit(id, bit)]))
    }

    /// The results of a copper layer for a face that looks at it. `copper` is its channel, and `glass` is how solid
    /// the rest stays when pulled apart.
    fn paint(&self, plan: &mut Plan, p: &Painting, i: usize, z: f64, copper: u8, glass: f64) -> [u8; 4] {
        let stack = &self.scene.stack;
        let covers = |i: usize| {
            let mut on = p.layers.iter().filter(move |r| r.0 == stack.copper[i]);
            on.find(|r| r.1 == Through::Board)
        };
        let shown = self.view.mode == LayerMode::Only || self.view.visible.contains(stack.copper[i]);
        let mut runs: Vec<_> = p
            .layers
            .iter()
            .filter(|r| r.0 == stack.copper[i] && (shown || r.1 == Through::Board))
            .collect();
        if self.whole && covers(i).is_none() {
            // The laminate is about as warm at the nearest layer that has an answer.
            let near = (0..stack.copper.len().min(32)).filter_map(|k| Some((k.abs_diff(i), covers(k)?)));
            runs.splice(..0, near.min_by_key(|n| n.0).map(|n| n.1));
        }
        let Some(first) = runs.first() else { return [NONE; 4] };
        let board = first.1 == Through::Board;
        let net = if first.1 == Through::Nets {
            let Some((slot, _)) = self.lit(&p.net, i, z, 1.0) else {
                return [NONE; 4];
            };
            // No light travels along it.
            let slot = Slot { plane: -1.0, ..slot };
            plan.one(slot, vec![Cover::Painted(stack.copper[i], 1 << i)])
        } else if board {
            NONE
        } else {
            let (slot, what) = self.copper(i, z, 1.0);
            plan.one(slot, what)
        };
        // Areas are drawn weaker where more shows below them, but results belong to all of their copper.
        let areas = match self.view.mode {
            LayerMode::Only => AREAS[1],
            _ if self.whole => 1.0,
            _ => AREAS[0],
        };
        let run = |r: &Painted| {
            // As strong as on the 2D canvas, and copper alone only gets its strength on the face.
            let (strength, kept) = match r.1 {
                Through::Board => (0.9, NONE),
                Through::Copper if board => (0.9, copper),
                _ => (1.0, NONE),
            };
            let whole = (r.1 == Through::Board) as u8 as f32;
            let slot = Slot {
                kinds: [strength, whole, kept as f32, 1.0 / areas, 0.0, 0.0, 0.0, 0.0],
                z: self.z(z),
                coarse: self.pulled() as u8 as f32,
                ..Default::default()
            };
            (slot, r.2.clone())
        };
        let wanted = |r: &&&Painted| r.1 != Through::Copper || copper != NONE;
        plan.paints.push(Paint {
            runs: runs.iter().filter(wanted).map(|r| run(r)).collect(),
        });
        let solid = if board { (glass * 255.0) as u8 } else { 0 };
        [plan.paints.len() as u8 - 1, board as u8, solid, net]
    }

    /// Whether several layers show at once, each with results of its own.
    pub fn pulled(&self) -> bool {
        !self.whole && self.view.mode != LayerMode::Only
    }

    pub fn plan(&self, light: Option<&Light>, painting: Option<&Painting>) -> Plan {
        let mut plan = Plan::default();
        let stack = &self.scene.stack;
        let n = stack.copper.len().min(32);
        let above = self.above();
        if self.view.mode == LayerMode::Only {
            self.single(&mut plan, light, painting);
            return plan;
        }
        if self.whole {
            // The far face is only ever seen from inside the board, so one is enough.
            let [top, bottom] = stack.faces();
            let side = if above && self.over(top) {
                Side::Top
            } else if !above && !self.over(bottom) {
                Side::Bottom
            } else {
                return plan;
            };
            self.made(&mut plan, side, light, painting);
            return plan;
        }
        // With a net lit the rest has stepped back, and there may be dozens of layers.
        // Results over all of a layer need the edges of its copper, though.
        let coarse = painting.map_or(light.is_some(), |p| !p.covers()) as u8 as f32;
        // However many layers there are, all their glass together hides as much.
        let glass = 1.0 - 0.3f64.powf(1.0 / n.max(1) as f64);
        for i in 0..n {
            let visible = self.view.visible.contains(stack.copper[i]);
            let outer = if i == 0 {
                Some(Side::Top)
            } else {
                (i + 1 == n).then_some(Side::Bottom)
            };
            let z = stack.copper_at(i)[if i + 1 == n && n > 1 { 1 } else { 0 }] + self.moved[i];
            let copper = if visible {
                let (slot, what) = self.copper(i, z, AREAS[0]);
                let slot = Slot { coarse, ..slot };
                let id = plan.one(slot, what);
                let bore = Slot {
                    kinds: holes(1.0, 1.0),
                    ..slot
                };
                plan.job(id, bore, vec![Cover::Bore]);
                id
            } else {
                NONE
            };
            let mut flat = |kind| {
                let layer = outer.and_then(|s| self.layer(kind, s));
                layer.map_or(NONE, |l| self.drawing(&mut plan, l, z))
            };
            let (open, silk) = (flat(LayerKind::Mask), flat(LayerKind::Silk));
            if copper == NONE && open == NONE && silk == NONE {
                continue;
            }
            let lit = light.filter(|_| visible).and_then(|l| self.lit(l, i, z, 0.35));
            let lit = lit.map_or(NONE, |(slot, what)| plan.one(slot, what));
            let d = painting.map_or([NONE; 4], |p| self.paint(&mut plan, p, i, z, copper, glass));
            plan.faces.push(Face {
                z: self.z(z),
                side: if above { 1.0 } else { -1.0 },
                coarse,
                layer: i as u32,
                a: [copper, open, silk, NONE],
                b: [NONE; 4],
                c: [lit, NONE, NONE, NONE],
                d,
            });
        }
        // What is furthest is drawn first.
        let eye = self.eye();
        plan.faces.sort_by(|a, b| {
            let far = |f: &Face| eye.map_or(if above { -f.z } else { f.z }, |e| (f.z - self.z(e)).abs());
            far(b).total_cmp(&far(a))
        });
        plan
    }

    /// Whether the viewer looks down on the board.
    fn above(&self) -> bool {
        self.axes[2].z >= 0.0
    }

    /// The height the viewer is at, unless they are endlessly far.
    fn eye(&self) -> Option<f64> {
        (self.pull > 1e-12).then(|| self.centre.z + self.axes[2].z / self.pull)
    }

    /// Whether the viewer is above a height.
    fn over(&self, z: f64) -> bool {
        self.eye().map_or(self.axes[2].z > 0.0, |e| e > z)
    }

    fn drawing(&self, plan: &mut Plan, layer: usize, z: f64) -> u8 {
        let slot = Slot {
            kinds: kinds(1.0),
            z: self.z(z),
            ..Default::default()
        };
        plan.one(slot, vec![Cover::Layer(layer)])
    }

    /// One face of the board as it is made.
    fn made(&self, plan: &mut Plan, side: Side, light: Option<&Light>, painting: Option<&Painting>) {
        let stack = &self.scene.stack;
        let n = stack.copper.len().min(32);
        let up = side == Side::Top;
        let z = stack.faces()[!up as usize];
        let i = if up { 0 } else { n.saturating_sub(1) };
        let fine = self.view.quality == Quality::High;
        let through = Slot {
            kinds: holes(1.0, 0.0),
            z: self.z(z),
            copper: if n == 0 { 0 } else { 1 << i },
            ..Default::default()
        };
        let mut a = [NONE; 4];
        let mut b = [NONE; 4];
        let mut c = [NONE; 4];
        let open = self.layer(LayerKind::Mask, side);
        a[1] = open.map_or(NONE, |l| self.drawing(plan, l, z));
        a[2] = self
            .layer(LayerKind::Silk, side)
            .map_or(NONE, |l| self.drawing(plan, l, z));
        a[3] = plan.one(through, vec![Cover::Holes]);
        if n > 0 && self.view.visible.contains(stack.copper[i]) {
            let (slot, what) = self.copper(i, z, 1.0);
            a[0] = plan.one(slot, what.clone());
            // The side of copper and its rounded edge under the mask, once a pixel is small enough to show them.
            let [t, b0] = stack.copper_at(i);
            let slant = (1.0 - self.axes[2].z.powi(2)).max(0.0).sqrt();
            if fine && (t - b0) * self.near * slant > 0.5 {
                let foot = Slot {
                    z: self.z(if up { b0 } else { t }),
                    ..slot
                };
                b[0] = plan.one(foot, what);
            }
            if fine {
                b[1] = a[0];
            }
            let covered = Slot {
                kinds: holes(0.0, 1.0),
                ..through
            };
            if open.is_some() {
                b[3] = plan.one(covered, vec![Cover::Holes]);
            } else {
                // Without mask nothing covers the holes of vias.
                plan.job(a[3], covered, vec![Cover::Holes]);
            }
        }
        if self.view.paste
            && let Some(l) = self.layer(LayerKind::Paste, side)
        {
            b[2] = self.drawing(plan, l, z + if up { PASTE } else { -PASTE });
        }
        if let Some(light) = light {
            let shown = |i: &usize| self.view.visible.contains(stack.copper[*i]);
            let here = Some(i).filter(|i| *i < n && shown(i));
            if let Some((slot, what)) = here.and_then(|i| self.lit(light, i, z, 0.5)) {
                c[0] = plan.one(slot, what);
            }
            for k in (0..n).filter(|k| *k != i && shown(k)) {
                if let Some((slot, what)) = self.lit(light, k, stack.copper_at(k)[!up as usize], 0.4) {
                    if c[1] == NONE {
                        c[1] = plan.channel();
                    }
                    let slot = Slot {
                        coarse: 1.0,
                        hard: 1.0,
                        ..slot
                    };
                    plan.job(c[1], slot, what);
                }
            }
            // Barrels show through as a row of rings, close enough to look like one.
            c[2] = plan.channel();
            let [top, bottom] = stack.faces();
            let slant = (1.0 - self.axes[2].z.powi(2)).max(0.0).sqrt();
            let rings = (((top - bottom) * self.near * slant / 6.0) as usize).clamp(4, 20);
            for k in 0..rings {
                let at = top + (bottom - top) * k as f64 / (rings - 1) as f64;
                let above = (0..n).rev().find(|i| stack.copper_at(*i)[0] >= at).unwrap_or(0);
                let below = (0..n)
                    .find(|i| stack.copper_at(*i)[1] <= at)
                    .unwrap_or(n.saturating_sub(1));
                let ring = Slot {
                    kinds: holes(1.0, 1.0),
                    z: self.z(at),
                    copper: 1 << above | 1 << below,
                    grow: PLATING as f32,
                    coarse: 1.0,
                    ..Default::default()
                };
                plan.job(c[2], ring, vec![Cover::LitHoles]);
            }
        }
        let painting = painting.filter(|_| n > 0);
        let d = painting.map_or([NONE; 4], |p| self.paint(plan, p, i, z, a[0], 1.0));
        plan.faces.push(Face {
            z: self.z(z),
            side: if up { 1.0 } else { -1.0 },
            coarse: 0.0,
            layer: i as u32,
            a,
            b,
            c,
            d,
        });
    }

    /// The active layer and nothing else.
    fn single(&self, plan: &mut Plan, light: Option<&Light>, painting: Option<&Painting>) {
        let stack = &self.scene.stack;
        let board = &self.scene.flat.board;
        let Some(layer) = board.layers.get(self.view.active.0 as usize) else {
            return;
        };
        let index = stack.copper.iter().take(32).position(|l| *l == self.view.active);
        let z = match (index, layer.side) {
            (Some(i), _) => stack.copper_at(i)[(i + 1 == stack.copper.len() && i > 0) as usize],
            (None, Side::Bottom) => stack.faces()[1],
            _ => stack.faces()[0],
        };
        let (mut a, mut c, mut d) = ([NONE; 4], [NONE; 4], [NONE; 4]);
        match index {
            Some(i) => {
                let (slot, what) = self.copper(i, z, AREAS[1]);
                a[0] = plan.one(slot, what);
                plan.job(
                    a[0],
                    Slot {
                        kinds: holes(1.0, 1.0),
                        ..slot
                    },
                    vec![Cover::Bore],
                );
                if let Some((slot, what)) = light.and_then(|l| self.lit(l, i, z, 0.6)) {
                    c[0] = plan.one(slot, what);
                }
                if let Some(p) = painting {
                    d = self.paint(plan, p, i, z, a[0], 1.0);
                }
            }
            None => a[0] = self.drawing(plan, self.view.active.0 as usize, z),
        }
        plan.faces.push(Face {
            z: self.z(z),
            side: if self.above() { 1.0 } else { -1.0 },
            coarse: 0.0,
            layer: 0,
            a,
            b: [NONE; 4],
            c,
            d,
        });
    }

    /// Everything along the cut: for each copper layer a row, for each gap below one a row, and one for the board.
    pub fn rows(&self, along: u32, light: Option<&Light>) -> Option<Rows> {
        let (axis, at, _) = self.cut?;
        if self.view.mode == LayerMode::Only {
            return None;
        }
        let stack = &self.scene.stack;
        let n = stack.copper.len().min(32);
        let k = (axis == Axis::X) as usize;
        let o = self.scene.flat.origin;
        let r = self.scene.flat.outline;
        let span = if k == 1 {
            [r.min.y - o.y, r.max.y - o.y]
        } else {
            [r.min.x - o.x, r.max.x - o.x]
        };
        let [mut from, mut to] = [to_mm(span[0]) - 0.1, to_mm(span[1]) + 0.1];
        if let Some([a, b]) = self.along(axis, at) {
            // Only what is in view, so that a close look gets sharp rows.
            let (a, b) = (from.max(a), to.min(b));
            if a < b {
                [from, to] = [a, b];
            }
        }
        let long = (to - from).max(1e-3);
        // Rows are a tenth of a micrometre deep.
        const DEEP: f64 = 1e-4;
        let mut globals = self.globals;
        let middle = (from + to) / 2.0;
        let centre = if k == 1 { [at, middle] } else { [middle, at] };
        let nanos = centre.map(|v| (v * MM as f64).round());
        globals.centre = nanos.map(|v| v as i32);
        globals.part = [0.0; 2];
        for i in 0..2 {
            globals.field[i] += (nanos[i] / MM as f64 - self.centre[i]) as f32 * globals.field[i + 2];
        }
        let (l, d) = ((2.0 / long) as f32, (2.0 / DEEP) as f32);
        (globals.x, globals.y) = if k == 1 {
            ([0.0, l, 0.0, 0.0], [d, 0.0, 0.0, 0.0])
        } else {
            ([l, 0.0, 0.0, 0.0], [0.0, d, 0.0, 0.0])
        };
        globals.z = [0.0; 4];
        globals.w = [0.0, 0.0, 0.0, 1.0];
        globals.half = [along as f32 / 2.0, 0.5];
        let start = nanos[k] / MM as f64 - long / 2.0;
        let mut jobs: Vec<Job> = vec![];
        let mut job = |row: usize, channel: usize, mut slot: Slot, what: Vec<Cover>| {
            slot.paint[channel] = 1.0;
            slot.from = [0.0, row as f32];
            slot.z = 0.0;
            jobs.push((row, slot, what));
        };
        let bore = |copper: u32, grow: f64| Slot {
            kinds: holes(1.0, 1.0),
            copper,
            grow: grow as f32,
            ..Default::default()
        };
        for (i, &layer) in stack.copper.iter().enumerate().take(n) {
            if self.view.visible.contains(layer) {
                let (slot, what) = self.copper(i, 0.0, 1.0);
                job(i, 0, slot, what);
                if let Some((slot, what)) = light.and_then(|l| self.lit(l, i, 0.0, 1.0)) {
                    job(i, 3, slot, what);
                }
            }
            job(i, 1, bore(1 << i, PLATING), vec![Cover::Holes]);
            job(i, 2, bore(1 << i, 0.0), vec![Cover::Holes]);
            if i + 1 < n {
                job(n + i, 1, bore(3 << i, PLATING), vec![Cover::Holes]);
                job(n + i, 2, bore(3 << i, 0.0), vec![Cover::Holes]);
                if light.is_some() {
                    job(n + i, 3, bore(3 << i, PLATING), vec![Cover::LitHoles]);
                }
            }
        }
        job(2 * n, 0, Slot::default(), vec![Cover::Face]);
        for (channel, side) in [(1, Side::Top), (2, Side::Bottom)] {
            if let Some(l) = self.layer(LayerKind::Mask, side) {
                job(
                    2 * n,
                    channel,
                    Slot {
                        kinds: kinds(1.0),
                        ..Default::default()
                    },
                    vec![Cover::Layer(l)],
                );
            }
        }
        let nm = |v: f64| (v * MM as f64) as i64;
        let (mut min, mut max) = ([nm(at) - 10; 2], [nm(at) + 10; 2]);
        (min[k], max[k]) = (nm(from) - 1000, nm(to) + 1000);
        let holes = self.scene.holes.iter().filter(|h| {
            let [a, b] = [h.a, h.b].map(|p| p[1 - k] as f64);
            let r = (h.r + h.plating) as f64 + 1000.0;
            (a.min(b) - r..=a.max(b) + r).contains(&(at * MM as f64))
        });
        let holes = holes.copied().collect();
        Some(Rows {
            globals: Globals {
                rows: [start as f32, long as f32, 0.0, 0.0],
                ..globals
            },
            jobs,
            count: 2 * n as u32 + 1,
            seen: Seen { min, max, small: 0.0 },
            holes,
            along,
        })
    }

    /// Those of some holes that are in view.
    pub fn holes(&self, all: &[Hole]) -> Vec<Hole> {
        let Seen { min, max, .. } = self.seen;
        let near = |h: &&Hole| {
            let r = (h.r + h.plating) as i64;
            (0..2).all(|i| {
                let [a, b] = [h.a[i] as i64, h.b[i] as i64];
                a.max(b) + r >= min[i] && a.min(b) - r <= max[i]
            })
        };
        all.iter().filter(near).copied().collect()
    }

    /// The stretch of the cut that is in view, unless there is no telling.
    fn along(&self, axis: Axis, at: f64) -> Option<[f64; 2]> {
        let half = [self.size[0] as f64 / 2.0, self.size[1] as f64 / 2.0];
        let [right, up, towards] = self.axes;
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for k in 0..4 {
            let to = |i: usize| if k >> i & 1 == 0 { -half[i] } else { half[i] };
            let through = self.centre + right * (to(0) / self.scale) + up * (to(1) / self.scale);
            let (from, way) = if self.pull > 1e-12 {
                let eye = self.centre + towards / self.pull;
                (eye, through - eye)
            } else {
                (through + towards * 1e4, -towards)
            };
            let (f, w) = if axis == Axis::X {
                (from.x, way.x)
            } else {
                (from.y, way.y)
            };
            let t = (at - f) / w;
            if w.abs() < 1e-9 || t <= 0.0 {
                return None;
            }
            let p = from + way * t;
            let v = if axis == Axis::X { p.y } else { p.x };
            (lo, hi) = (lo.min(v), hi.max(v));
        }
        Some([lo, hi])
    }

    /// How barrels are drawn: from the inside in a whole board, and as they are when it is pulled apart.
    pub fn tubes(&self) -> Slot {
        Slot {
            grow: if self.whole { 0.0 } else { 1.0 },
            ..Default::default()
        }
    }

    /// The height at which something on some layers of copper, or on a side, is marked.
    pub fn mark_height(&self, copper: u32, side: Side) -> f32 {
        let stack = &self.scene.stack;
        let [top, bottom] = stack.faces();
        let up = self.above();
        let n = stack.copper.len().min(32);
        let i = match copper {
            0 => {
                let last = side == Side::Bottom;
                return self.z(if last {
                    bottom + self.moved[self.moved.len() - 1]
                } else {
                    top + self.moved[0]
                });
            }
            c if up => c.trailing_zeros() as usize,
            c => 31 - c.leading_zeros() as usize,
        };
        if i == 0 {
            self.z(top + self.moved[0])
        } else if i + 1 >= n {
            self.z(bottom + self.moved[self.moved.len() - 1])
        } else {
            self.z(stack.copper_at(i)[!up as usize] + self.moved[i])
        }
    }
}
