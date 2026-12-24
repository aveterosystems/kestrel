//! Net names, pad numbers and part names, laid out each frame for what is in view.
//!
//! Letters come from the stroke font, kept as a small picture of distances so that they stay
//! sharp at any size and can have a halo.

use std::collections::{BTreeSet, HashMap};

use bytemuck::{Pod, Zeroable};
use ecad_model::*;
use rayon::prelude::*;

use crate::{
    geometry,
    mesh::{Local, local},
    pick::{Index, solids},
    scene::{Ink, Item, LINE, Palette, Prim, Scene},
    text,
    view::{LayerMode, View},
};

/// Pixels of the letter picture for the height of a letter.
pub const EM: usize = 40;
/// The furthest distance it holds, as a share of a letter's height.
pub const SPREAD: f64 = 0.35;
/// Room left of a letter and above its baseline, and the whole height, in the same share.
const LEFT: f64 = 0.35;
const UP: f64 = 1.4;
const TALL: f64 = 2.05;
const SIDE: usize = 1024;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Letter {
    /// Pixels from the middle of the picture to the letter's place in the row.
    pub at: [f32; 2],
    /// Which way the text runs, as long as a letter is high.
    pub along: [f32; 2],
    /// Its box in the letter picture.
    pub cell: [u16; 4],
    pub colour: u32,
    /// Pixels of halo. Zero has none.
    pub halo: f32,
}

/// A word ready to set: each letter's box and place, in letter heights.
#[derive(Clone, Debug, Default)]
struct Word {
    letters: Vec<([u16; 4], f32)>,
    /// Bars over parts of it.
    bars: Vec<(f32, f32)>,
    width: f32,
}

struct TrackName {
    a: Local,
    b: Local,
    width: f32,
    net: u32,
    /// The parts of the track no pad or via covers, from 0 to 1.
    free: Vec<(f32, f32)>,
}

struct PadName {
    at: Local,
    /// Width and height as they lie on the board.
    size: [f32; 2],
    hole: f32,
    layers: LayerSet,
    number: u32,
    net: u32,
}

struct PartName {
    min: Local,
    max: Local,
    side: Side,
    word: u32,
    pads: usize,
    /// Where its name is printed on the board, and how high.
    printed: Option<(LayerId, f32)>,
}

pub struct Labels {
    pub picture: Vec<u8>,
    pub size: [u32; 2],
    words: Vec<Word>,
    /// By layer, widest first.
    tracks: Vec<Vec<TrackName>>,
    /// Largest first.
    pads: Vec<PadName>,
    parts: Vec<PartName>,
    origin: Point,
}

/// KiCad writes a slash inside a name as `{slash}`, and starts a name with its sheet.
fn short(name: &str) -> String {
    let name = name.trim_start_matches('/').rsplit('/').next().unwrap_or(name);
    let name = name.replace("{slash}", "/");
    if name.starts_with("unconnected-(") {
        "NC".into()
    } else {
        name
    }
}

struct Words {
    cells: HashMap<char, [u16; 4]>,
}

impl Words {
    fn set(&self, name: &str) -> Word {
        let mut out = Word::default();
        let mut bar = None;
        let mut rest = name.chars().peekable();
        while let Some(c) = rest.next() {
            if matches!(c, '~' | '_' | '^') && rest.peek() == Some(&'{') {
                rest.next();
                if c == '~' {
                    bar = Some(out.width);
                }
                continue;
            }
            if c == '}' {
                out.bars.extend(bar.take().map(|from| (from, out.width)));
                continue;
            }
            if let Some(&cell) = self.cells.get(&c) {
                out.letters.push((cell, out.width));
            }
            out.width += text::glyph(text::glyph_index(c)).width as f32;
        }
        out.bars.extend(bar.map(|from| (from, out.width)));
        out
    }
}

/// Draws each letter's distances into one picture.
fn letters(used: BTreeSet<char>) -> (Words, Vec<u8>, [u32; 2]) {
    let tall = (TALL * EM as f64).ceil() as usize;
    let (mut x, mut y) = (0, 0);
    let mut cells = HashMap::new();
    for c in used {
        let wide = ((text::glyph(text::glyph_index(c)).width + 2.0 * LEFT) * EM as f64)
            .ceil()
            .max(1.0) as usize;
        if x + wide > SIDE {
            (x, y) = (0, y + tall);
        }
        // shortcut: room for about 2,000 different letters, and the rest are left blank; use a second picture if a board needs them
        if y + tall > 4 * SIDE {
            break;
        }
        cells.insert(c, [x as u16, y as u16, wide as u16, tall as u16]);
        x += wide;
    }
    let size = [SIDE as u32, (y + tall) as u32];
    let mut picture = vec![0u8; SIDE * (y + tall)];
    let drawn: Vec<_> = cells
        .par_iter()
        .map(|(&c, &[_, _, w, h])| {
            let lines: Vec<_> = text::glyph(text::glyph_index(c))
                .strokes
                .iter()
                .flat_map(|s| {
                    s.windows(2)
                        .map(|p| (p[0], p[1]))
                        .chain((s.len() == 1).then(|| (s[0], s[0])))
                })
                .collect();
            let near = |px: f64, py: f64| {
                let one = |&(a, b): &([f64; 2], [f64; 2])| {
                    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [px - a[0], py - a[1]]);
                    let len = d[0] * d[0] + d[1] * d[1];
                    let t = if len == 0.0 {
                        0.0
                    } else {
                        ((q[0] * d[0] + q[1] * d[1]) / len).clamp(0.0, 1.0)
                    };
                    (q[0] - t * d[0]).hypot(q[1] - t * d[1])
                };
                lines.iter().map(one).fold(SPREAD, f64::min)
            };
            let em = |v: usize| (v as f64 + 0.5) / EM as f64;
            let pixels = (0..h as usize).flat_map(|y| (0..w as usize).map(move |x| (x, y)));
            (
                c,
                pixels
                    .map(|(x, y)| ((1.0 - near(em(x) - LEFT, em(y) - UP) / SPREAD) * 255.0) as u8)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    for (c, pixels) in drawn {
        let [x, y, w, _] = cells[&c].map(usize::from);
        for (i, row) in pixels.chunks(w).enumerate() {
            let at = (y + i) * SIDE + x;
            picture[at..at + w].copy_from_slice(row);
        }
    }
    (Words { cells }, picture, size)
}

impl Labels {
    pub fn build(board: &Board, index: &Index, origin: Point) -> Self {
        let mut names: Vec<String> = board.nets.iter().map(|n| short(&n.name)).collect();
        let mut place: HashMap<String, u32> = HashMap::new();
        let mut word = |s: &str| {
            *place.entry(s.to_owned()).or_insert_with(|| {
                names.push(s.to_owned());
                names.len() as u32 - 1
            })
        };
        let mut pads = vec![];
        let mut parts = vec![];
        for (i, f) in board.footprints.iter().enumerate() {
            let area = Self::part_area(f, board);
            if !area.is_empty() && f.pads.len() > 1 && !f.reference().is_empty() {
                parts.push(PartName {
                    min: local(area.min, origin),
                    max: local(area.max, origin),
                    side: f.side,
                    word: word(f.reference()),
                    pads: f.pads.len(),
                    printed: f
                        .properties
                        .iter()
                        .find(|p| &*p.name == "Reference")
                        .and_then(|p| p.text.as_ref())
                        .filter(|t| t.visible)
                        .map(|t| (t.layer, t.style.size.1 as f32)),
                });
            }
            let boxes: Vec<Rect> = (0..f.pads.len())
                .into_par_iter()
                .map(|k| {
                    solids(board, Item::Pad(i as u32, k as u32))
                        .iter()
                        .fold(Rect::EMPTY, |r, s| r.union(s.bounds()))
                })
                .collect();
            let mut same: HashMap<&str, Vec<usize>> = HashMap::new();
            f.pads
                .iter()
                .enumerate()
                .for_each(|(k, p)| same.entry(&p.number).or_default().push(k));
            for (k, p) in f.pads.iter().enumerate() {
                let r = boxes[k];
                if p.kind == PadKind::Unplated || p.number.is_empty() || r.is_empty() {
                    continue;
                }
                let area = |r: Rect| (r.max.x - r.min.x) as f64 * (r.max.y - r.min.y) as f64;
                // The number goes in the hole, which need not be in the middle, and may belong to
                // another pad of the same number under this one.
                let middle = geometry::pad_centre(p, &f.place);
                let drilled = |k: usize| {
                    let hole = geometry::pad_hole(&f.pads[k], &f.place)?.bounds();
                    (!hole.is_empty()).then_some(hole)
                };
                let hole = drilled(k).or_else(|| {
                    let under = same[&*p.number].iter().filter_map(|&o| drilled(o));
                    // A hole that is small beside the pad leaves room to write on the copper.
                    under
                        .filter(|h| h.contains(middle) && area(*h) > 0.05 * area(r))
                        .max_by(|a, b| area(*a).total_cmp(&area(*b)))
                });
                let centre = hole.map_or_else(
                    || middle,
                    |b| Point::new(b.min.x.midpoint(b.max.x), b.min.y.midpoint(b.max.y)),
                );
                // Holes under a chip share its large pad's number, so one label does for the pile.
                let hidden = same[&*p.number].iter().any(|&o| {
                    let shared = f.pads[o].layers.0 & p.layers.0 != 0;
                    o != k && shared && boxes[o].contains(centre) && (area(boxes[o]), k) > (area(r), o)
                });
                if hidden {
                    continue;
                }
                pads.push(PadName {
                    at: local(centre, origin),
                    size: [(r.max.x - r.min.x) as f32, (r.max.y - r.min.y) as f32],
                    hole: hole.map_or(0.0, |h| (h.max.x - h.min.x).min(h.max.y - h.min.y) as f32),
                    layers: p.layers,
                    number: word(&p.number),
                    net: p.net.0,
                });
            }
        }
        pads.sort_by(|a, b| b.size[0].min(b.size[1]).total_cmp(&a.size[0].min(a.size[1])));

        let mut tracks: Vec<Vec<TrackName>> = (0..board.layers.len()).map(|_| vec![]).collect();
        let named: Vec<_> = board
            .tracks
            .par_iter()
            .filter(|t| t.net != NetId::NONE && (t.net.0 as usize) < board.nets.len())
            .filter_map(|t| match t.shape {
                // A bend is too short to hold a name.
                TrackShape::Line { start, end } if start.distance(end) > 2.0 * t.width as f64 => Some((t, start, end)),
                _ => None,
            })
            .map(|(t, a, b)| {
                (
                    t.layer.0 as usize,
                    TrackName {
                        a: local(a, origin),
                        b: local(b, origin),
                        width: t.width as f32,
                        net: t.net.0,
                        free: free(board, index, t, a, b),
                    },
                )
            })
            .collect();
        for (layer, t) in named {
            if let Some(l) = tracks.get_mut(layer) {
                l.push(t);
            }
        }
        parts.sort_by_key(|p| std::cmp::Reverse(p.pads));
        tracks
            .iter_mut()
            .for_each(|l| l.sort_by(|a, b| b.width.total_cmp(&a.width)));

        let used = names
            .iter()
            .flat_map(|n| n.chars())
            .filter(|c| !c.is_whitespace())
            .collect();
        let (set, picture, size) = letters(used);
        Self {
            picture,
            size,
            words: names.iter().map(|n| set.set(n)).collect(),
            tracks,
            pads,
            parts,
            origin,
        }
    }

    fn part_area(f: &Footprint, board: &Board) -> Rect {
        let mut out = vec![];
        f.pads
            .iter()
            .for_each(|p| out.extend(geometry::pad(p, &f.place, (0, 0))));
        let fab = |l: LayerId| board.layers.get(l.0 as usize).is_some_and(|l| l.kind == LayerKind::Fab);
        f.shapes
            .iter()
            .filter(|s| fab(s.layer))
            .for_each(|s| geometry::shape(s, &f.place, &mut out));
        out.iter().fold(Rect::EMPTY, |r, s| r.union(s.bounds()))
    }

    /// Letters for this picture, and the bars over them.
    pub fn frame(&self, scene: &Scene, view: &View, size: [u32; 2], letters: &mut Vec<Letter>, bars: &mut Vec<Ink>) {
        let c = &view.camera;
        let ratio = view.pixel_ratio;
        let scale = c.scale as f32;
        let flip = if c.flipped { -1.0f32 } else { 1.0 };
        let half = [size[0] as f32 / 2.0, size[1] as f32 / 2.0];
        let origin = [self.origin.x as f64 - c.centre[0], self.origin.y as f64 - c.centre[1]];
        // Pixels from the middle of the picture.
        let to = |p: Local| {
            [
                ((p[0] as f64 + origin[0]) * c.scale) as f32 * flip,
                ((p[1] as f64 + origin[1]) * c.scale) as f32,
            ]
        };
        let seen = |p: [f32; 2], slack: f32| p[0].abs() < half[0] + slack && p[1].abs() < half[1] + slack;
        let (least, most) = (5.5 * ratio, 13.0 * ratio);
        let copper = self.tracks.len();
        let active = view.active.0 as usize;
        let lit = view.light.as_deref();
        let is_lit = |net: u32| lit.is_some_and(|l| l.nets.contains(&NetId(net)));

        let mut set = |word: &Word, at: [f32; 2], turn: [f32; 2], px: f32, colour: Palette, halo: f32| {
            // A bar needs room above the letters, so they get smaller and move down.
            let (px, bar) = if word.bars.is_empty() {
                (px, 0.0)
            } else {
                (px * 0.8, 0.14)
            };
            let along = [turn[0] * px, turn[1] * px];
            // The row is centred on its place: half its width back, and capitals are 20/21 high.
            let (back, down) = (word.width / 2.0, 10.0 / 21.0 + bar);
            let start = [
                at[0] - along[0] * back - along[1] * down,
                at[1] - along[1] * back + along[0] * down,
            ];
            letters.extend(word.letters.iter().map(|&(cell, x)| Letter {
                at: [start[0] + along[0] * x, start[1] + along[1] * x],
                along,
                cell,
                colour: colour as u32,
                halo,
            }));
            bars.extend(word.bars.iter().map(|&(from, to)| {
                let end = |x: f32| {
                    let p = [
                        start[0] + along[0] * x + along[1] * 1.23,
                        start[1] + along[1] * x - along[0] * 1.23,
                    ];
                    let nm = [
                        (p[0] * flip) as f64 / c.scale - origin[0],
                        p[1] as f64 / c.scale - origin[1],
                    ];
                    nm.map(|v| v.round().clamp(-1e9, 1e9) as i32)
                };
                Ink {
                    prim: Prim {
                        a: end(from + 0.1),
                        b: end(to - 0.1),
                        r: px * 0.07 / scale,
                        bits: LINE,
                        mask: u32::MAX,
                        ..Default::default()
                    },
                    colour: colour as u32,
                    ..Default::default()
                }
            }));
        };

        // The larger names go first, and nothing is written over another.
        let mut taken = Taken::new(half);
        if view.part_names && view.mode != LayerMode::Only {
            let near = if c.flipped { Side::Bottom } else { Side::Top };
            for p in self.parts.iter().filter(|p| p.side == near) {
                // A name that can already be read in print is not written again.
                if p.printed
                    .is_some_and(|(l, high)| view.shows(&scene.board, l) && high * scale > 7.0 * ratio)
                {
                    continue;
                }
                let (a, b) = (to(p.min), to(p.max));
                let (w, h) = ((b[0] - a[0]).abs(), (b[1] - a[1]).abs());
                let word = &self.words[p.word as usize];
                let height = if p.pads > 6 { 1.1e6 } else { 0.55e6 } * scale;
                let px = height.min(15.0 * ratio).min(w.max(h) * 0.95 / word.width);
                if px < 6.5 * ratio {
                    continue;
                }
                // Close up the name moves off the pads, to just above the part.
                let close = scale * 1e6 > 40.0 * ratio;
                let middle = [
                    (a[0] + b[0]) / 2.0,
                    if close {
                        a[1].min(b[1]) - 0.12e6 * scale - px * 0.7
                    } else {
                        (a[1] + b[1]) / 2.0
                    },
                ];
                let turn = if h > w * 1.2 && !close { [0.0, -1.0] } else { [1.0, 0.0] };
                if seen(middle, w.max(px * word.width)) && taken.take(middle, turn, word.width * px, px) {
                    set(word, middle, turn, px, Palette::Ink, 2.0 * ratio);
                }
            }
        }

        if view.names && view.strengths.tracks > 0.0 {
            for layer in 0..copper {
                let id = LayerId(layer as u8);
                // With a net lit, only its own names show, on every layer it is on.
                if !view.shows(&scene.board, id) || (lit.is_none() && layer != active) {
                    continue;
                }
                for t in &self.tracks[layer] {
                    let px = (t.width * 0.72 * scale).min(most);
                    if px < least {
                        break;
                    }
                    if lit.is_some() && !is_lit(t.net) {
                        continue;
                    }
                    let word = &self.words[t.net as usize];
                    let need = (word.width + 1.0) * px;
                    let (a, b) = (to(t.a), to(t.b));
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let len = d[0].hypot(d[1]);
                    if len < need || word.letters.is_empty() {
                        continue;
                    }
                    let Some((lo, hi)) = clip(a, d, half) else { continue };
                    // Always reads left to right, or upwards.
                    let turn = if d[0] < -1e-3 * len || (d[0].abs() <= 1e-3 * len && d[1] > 0.0) {
                        [-d[0] / len, -d[1] / len]
                    } else {
                        [d[0] / len, d[1] / len]
                    };
                    for &(from, to) in &t.free {
                        let span = (to - from) * len;
                        if span < need {
                            continue;
                        }
                        // Halving the gap between names keeps each one where it was as the view moves closer.
                        let n = (span / (need * 3.0)).max(1.0).log2().floor().exp2();
                        let step = (to - from) / n;
                        let first = ((lo - from) / step - 0.5).ceil().max(0.0) as u32;
                        let last = ((hi - from) / step - 0.5).floor().min(n - 1.0);
                        for i in (first..).take_while(|&i| i as f32 <= last).take(64) {
                            let f = from + step * (i as f32 + 0.5);
                            let at = [a[0] + d[0] * f, a[1] + d[1] * f];
                            if taken.take(at, turn, word.width * px, px) {
                                set(word, at, turn, px, Palette::OnCopper, 0.0);
                            }
                        }
                    }
                }
            }
        }

        if view.names && view.strengths.pads > 0.0 {
            let copper: LayerSet = scene.board.copper().collect();
            for p in &self.pads {
                let short = p.size[0].min(p.size[1]) * scale;
                if short * 0.62 < least {
                    break;
                }
                let at = to(p.at);
                if !p.layers.contains(view.active)
                    || !copper.contains(view.active)
                    || !seen(at, short)
                    || (!view.shows(&scene.board, view.active))
                {
                    continue;
                }
                let long = p.size[0].max(p.size[1]) * scale;
                let up = p.size[1] > p.size[0] * 1.15;
                let turn = if up { [0.0, -1.0] } else { [1.0, 0.0] };
                let shift = |d: f32| if up { [at[0] + d, at[1]] } else { [at[0], at[1] + d] };
                let most = 15.0 * ratio;
                let (number, name) = (&self.words[p.number as usize], &self.words[p.net as usize]);
                let named = p.net != 0 && !name.letters.is_empty();
                let hole = p.hole * scale;
                if hole > 0.0 {
                    let px = (hole * 0.62).min(most).min(hole * 0.9 / number.width);
                    if px >= least && taken.take(at, turn, number.width * px, px) {
                        set(number, at, turn, px, Palette::Ink, 0.0);
                    }
                    let ring = (short - hole) / 2.0;
                    let px = (ring * 0.62).min(long * 0.9 / name.width.max(1.0)).min(most);
                    if named && px >= least && taken.take(shift(short / 2.0 - ring / 2.0), turn, name.width * px, px) {
                        set(name, shift(short / 2.0 - ring / 2.0), turn, px, Palette::OnGold, 0.0);
                    }
                    continue;
                }
                let colour = if is_lit(p.net) || p.layers.0 & copper.0 & (p.layers.0 & copper.0).wrapping_sub(1) != 0 {
                    Palette::OnGold
                } else {
                    Palette::OnCopper
                };
                let two = named && short > 26.0 * ratio;
                let px = (short * if two { 0.34 } else { 0.62 })
                    .min(most)
                    .min(long * 0.85 / number.width);
                let off = if two { short * 0.2 } else { 0.0 };
                if px < least || !taken.take(shift(-off), turn, number.width * px, px) {
                    continue;
                }
                set(number, shift(-off), turn, px, colour, 0.0);
                let px = (short * 0.3).min(long * 0.88 / name.width.max(0.1)).min(most);
                if two && px >= least && taken.take(shift(off), turn, name.width * px, px) {
                    set(name, shift(off), turn, px, colour, 0.0);
                }
            }
        }
    }
}

/// Which parts of the picture have writing on them, in squares of four pixels.
struct Taken {
    half: [f32; 2],
    wide: usize,
    squares: Vec<bool>,
}

impl Taken {
    const SQUARE: f32 = 4.0;

    fn new(half: [f32; 2]) -> Self {
        let [wide, high] = half.map(|h| (h * 2.0 / Self::SQUARE).ceil() as usize + 1);
        Self {
            half,
            wide,
            squares: vec![false; wide * high],
        }
    }

    /// Takes the room for a word, or returns false if some of it is gone.
    fn take(&mut self, at: [f32; 2], turn: [f32; 2], long: f32, high: f32) -> bool {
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
        if found.iter().any(|&i| self.squares[i]) {
            return false;
        }
        found.iter().for_each(|&i| self.squares[i] = true);
        true
    }
}

/// The part of a line, from 0 to 1, that is inside a box around 0, 0.
fn clip(a: [f32; 2], d: [f32; 2], half: [f32; 2]) -> Option<(f32, f32)> {
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for i in 0..2 {
        if d[i].abs() < 1e-6 {
            if a[i].abs() > half[i] {
                return None;
            }
            continue;
        }
        let (p, q) = ((-half[i] - a[i]) / d[i], (half[i] - a[i]) / d[i]);
        lo = lo.max(p.min(q));
        hi = hi.min(p.max(q));
    }
    (lo < hi).then_some((lo, hi))
}

/// The stretches of a track that no pad or via lies over.
fn free(board: &Board, index: &Index, t: &Track, a: Point, b: Point) -> Vec<(f32, f32)> {
    let len = a.distance(b);
    let r = t.width as f64 * 0.4;
    let area = Rect::around([a, b]).grown(t.width / 2);
    let mut taken: Vec<(f64, f64)> = index
        .near(&area)
        .filter(|e| matches!(e.item, Item::Pad(..) | Item::Via(_)) && e.layers.contains(t.layer))
        .filter_map(|e| {
            let c = Point::new(
                e.bounds.min.x.midpoint(e.bounds.max.x),
                e.bounds.min.y.midpoint(e.bounds.max.y),
            );
            // Only the part of it that comes within reach of the letters counts.
            let near = match e.item {
                Item::Via(i) => {
                    (board.vias[i as usize].size as f64 / 2.0 + r - geometry::line_distance(c, a, b)).max(0.0)
                }
                _ => {
                    geometry::corners(&e.bounds)
                        .iter()
                        .map(|p| p.distance(c))
                        .fold(0.0, f64::max)
                        + r
                        - geometry::line_distance(c, a, b)
                }
            };
            let mid = geometry::along(c, a, b);
            let reach = c.distance(e.bounds.max) / len;
            (near > 0.0).then_some((mid - reach, mid + reach))
        })
        .collect();
    taken.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut out = vec![];
    let mut from = 0.0;
    for (lo, hi) in taken.into_iter().chain([(1.0, 1.0)]) {
        if lo > from {
            out.push((from as f32, lo as f32));
        }
        from = from.max(hi);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_shortened_as_people_say_them() {
        assert_eq!(short("/power/VDD_3V3"), "VDD_3V3");
        assert_eq!(short("Net-(U1-A{slash}B)"), "Net-(U1-A/B)");
        assert_eq!(short("unconnected-(U5-Pad21)"), "NC");
    }

    #[test]
    fn lines_are_clipped_to_the_picture() {
        assert_eq!(clip([-20.0, 0.0], [40.0, 0.0], [10.0, 10.0]), Some((0.25, 0.75)));
        assert_eq!(clip([-20.0, 11.0], [40.0, 0.0], [10.0, 10.0]), None);
    }

    #[test]
    fn words_do_not_share_room() {
        let mut t = Taken::new([100.0, 100.0]);
        assert!(t.take([0.0, 0.0], [1.0, 0.0], 60.0, 10.0));
        assert!(!t.take([20.0, 5.0], [0.0, -1.0], 60.0, 10.0));
        assert!(t.take([0.0, 20.0], [1.0, 0.0], 60.0, 10.0));
        // Beyond the picture nothing is taken, and nothing breaks.
        assert!(t.take([1e6, 0.0], [1.0, 0.0], 60.0, 10.0));
    }
}
