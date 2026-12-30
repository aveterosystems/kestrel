//! Sets words in a picture, each where there is room for it.

use ecad_model::*;

use super::letters::Word;
use crate::{
    board::View,
    flat::{
        Letter,
        palette::Palette,
        prims::{Ink, LINE, Prim},
    },
    mesh::Local,
};

/// Interface pixels of halo round letters on copper of several colours.
pub(super) const HALO: f32 = 1.5;

/// Places are in pixels from the middle of the picture.
pub(super) struct Writer<'a> {
    pub ratio: f32,
    /// Pixels for each nanometre.
    pub scale: f32,
    pub half: [f32; 2],
    exact_scale: f64,
    flip: f32,
    /// From the middle of the picture to the scene's origin, in nanometres.
    origin: [f64; 2],
    /// Whether results of the solver cover the copper.
    painted: bool,
    taken: Taken,
    letters: &'a mut Vec<Letter>,
    bars: &'a mut Vec<Ink>,
}

/// How a word is written: which way it runs, how high, in which colour, and pixels of halo.
#[derive(Clone, Copy)]
pub(super) struct Hand {
    pub turn: [f32; 2],
    pub high: f32,
    pub colour: Palette,
    pub halo: f32,
}

impl<'a> Writer<'a> {
    /// Starts on an empty picture. What it writes goes to `letters`.
    pub fn new(
        view: &View,
        size: [u32; 2],
        origin: Point,
        letters: &'a mut Vec<Letter>,
        bars: &'a mut Vec<Ink>,
    ) -> Self {
        let c = &view.camera;
        let half = [size[0] as f32 / 2.0, size[1] as f32 / 2.0];
        Self {
            ratio: view.pixel_ratio,
            scale: c.scale as f32,
            half,
            exact_scale: c.scale,
            flip: if c.flipped { -1.0 } else { 1.0 },
            origin: [origin.x as f64 - c.centre[0], origin.y as f64 - c.centre[1]],
            painted: view.painting.is_some(),
            taken: Taken::new(half),
            letters,
            bars,
        }
    }

    /// Where a place on the board lies, in pixels from that of the origin.
    pub fn to_pixel(&self, p: Local) -> [f32; 2] {
        let at = [0, 1].map(|i| ((p[i] as f64 + self.origin[i]) * self.exact_scale) as f32);
        [at[0] * self.flip, at[1]]
    }

    /// Whether a place shows, or is at most `slack` pixels away from that.
    pub fn sees(&self, p: [f32; 2], slack: f32) -> bool {
        p[0].abs() < self.half[0] + slack && p[1].abs() < self.half[1] + slack
    }

    /// Whether nothing is written around a place, as far as the height of these letters.
    pub fn is_free(&self, at: [f32; 2], hand: Hand) -> bool {
        self.taken
            .is_free(&self.taken.under(at, hand.turn, hand.high, hand.high))
    }

    /// Writes a word around a place, unless something is written there.
    pub fn write(&mut self, word: &Word, at: [f32; 2], mut hand: Hand) -> bool {
        if !self.taken.take(at, hand.turn, word.width * hand.high, hand.high) {
            return false;
        }
        if self.painted && hand.halo == 0.0 {
            // Results go from dark to bright, and only letters with a halo can be read on all of it.
            (hand.colour, hand.halo) = (Palette::Ink, HALO * self.ratio);
        }
        // A bar needs room above the letters, so they get smaller and move down.
        let (high, bar) = if word.bars.is_empty() {
            (hand.high, 0.0)
        } else {
            (hand.high * 0.8, 0.14)
        };
        let along = [hand.turn[0] * high, hand.turn[1] * high];
        // The row is centred on its place: half its width back, and capitals are 20/21 high.
        let (back, down) = (word.width / 2.0, 10.0 / 21.0 + bar);
        let start = [
            at[0] - along[0] * back - along[1] * down,
            at[1] - along[1] * back + along[0] * down,
        ];
        self.letters.extend(word.letters.iter().map(|&(cell, x)| Letter {
            at: [start[0] + along[0] * x, start[1] + along[1] * x],
            along,
            cell,
            colour: hand.colour as u32,
            halo: hand.halo,
        }));
        for &(from, to) in &word.bars {
            let ends = [from + 0.1, to - 0.1];
            if hand.halo > 0.0 {
                self.bar(start, along, ends, high * 0.14 + 2.0 * hand.halo, Palette::Halo);
            }
            self.bar(start, along, ends, high * 0.14, hand.colour);
        }
        true
    }

    /// A line over part of a word, from one distance along it to another, so many pixels wide.
    fn bar(&mut self, start: [f32; 2], along: [f32; 2], ends: [f32; 2], width: f32, colour: Palette) {
        let [a, b] = ends.map(|x| {
            let p = [
                start[0] + along[0] * x + along[1] * 1.23,
                start[1] + along[1] * x - along[0] * 1.23,
            ];
            let board = [
                (p[0] * self.flip) as f64 / self.exact_scale - self.origin[0],
                p[1] as f64 / self.exact_scale - self.origin[1],
            ];
            board.map(|v| v.round().clamp(-1e9, 1e9) as i32)
        });
        self.bars.push(Ink {
            prim: Prim {
                a,
                b,
                r: width / 2.0 / self.scale,
                bits: LINE,
                mask: u32::MAX,
                ..Default::default()
            },
            colour: colour as u32,
            ..Default::default()
        });
    }
}

/// Which parts of the picture have writing on them, in squares of four pixels.
pub(super) struct Taken {
    half: [f32; 2],
    wide: usize,
    squares: Vec<bool>,
}

impl Taken {
    const SQUARE: f32 = 4.0;

    /// Nothing taken yet, in a picture that reaches this far from its middle.
    pub fn new(half: [f32; 2]) -> Self {
        let [wide, high] = half.map(|h| (h * 2.0 / Self::SQUARE).ceil() as usize + 1);
        Self {
            half,
            wide,
            squares: vec![false; wide * high],
        }
    }

    /// Takes the room for a word, or returns false if some of it is gone.
    pub fn take(&mut self, at: [f32; 2], turn: [f32; 2], long: f32, high: f32) -> bool {
        let under = self.under(at, turn, long, high);
        let is_free = self.is_free(&under);
        if is_free {
            under.iter().for_each(|&i| self.squares[i] = true);
        }
        is_free
    }

    fn is_free(&self, squares: &[usize]) -> bool {
        !squares.iter().any(|&i| self.squares[i])
    }

    /// The squares under a word.
    fn under(&self, at: [f32; 2], turn: [f32; 2], long: f32, high: f32) -> Vec<usize> {
        // Sampled along the word, so that slanted ones do not take a whole box.
        let steps = (long / Self::SQUARE).ceil().max(1.0) as i32;
        let rows = (high * 0.9 / Self::SQUARE).ceil().max(1.0) as i32;
        let mut found = vec![];
        for i in 0..=steps {
            for j in 0..=rows {
                let (u, v) = (
                    (i as f32 / steps as f32 - 0.5) * long,
                    (j as f32 / rows as f32 - 0.5) * high * 0.9,
                );
                let p = [at[0] + turn[0] * u - turn[1] * v, at[1] + turn[1] * u + turn[0] * v];
                if p[0].abs() < self.half[0] && p[1].abs() < self.half[1] {
                    let [x, y] = [0, 1].map(|k| ((p[k] + self.half[k]) / Self::SQUARE) as usize);
                    found.push(y * self.wide + x);
                }
            }
        }
        found
    }
}
