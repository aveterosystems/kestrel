//! Things to draw, and the channels they go into.

use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use ecad_model::*;

use crate::flat::prims::Class;

/// No channel.
pub const NONE: u8 = 255;

/// How something is drawn into a channel, as in `cover.wgsl`, which says what each is for.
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

/// Strengths of tracks, pads, vias, areas, drawings and outlines.
pub fn kinds(areas: f32) -> [f32; 8] {
    let mut out = [1.0; 8];
    out[Class::Area as usize] = areas;
    out[Class::Outline as usize] = 0.0;
    out
}

/// How strongly holes of parts and vias show.
pub fn holes(parts: f32, vias: f32) -> [f32; 8] {
    [parts, vias, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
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
    /// A channel nothing is in yet.
    pub fn channel(&mut self) -> u8 {
        self.channels += 1;
        // There are never this many: at most 32 layers with two each and a few more.
        (self.channels - 1).min(254) as u8
    }

    /// Adds something to draw into one channel.
    pub fn job(&mut self, channel: u8, mut slot: Slot, what: Vec<Cover>) {
        slot.paint[channel as usize % 4] = 1.0;
        self.jobs.push((channel as usize / 4, slot, what));
    }

    /// Draws something into a channel of its own.
    pub fn one(&mut self, slot: Slot, what: Vec<Cover>) -> u8 {
        let channel = self.channel();
        self.job(channel, slot, what);
        channel
    }
}
