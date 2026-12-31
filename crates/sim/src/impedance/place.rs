//! Putting a section's copper where it belongs: between the nearest planes, or as far as the air.

use ecad_model::Nm;

use super::section::{Section, Strip};
use super::stackup::{Copper, Mask, Medium, Stackup};
use crate::Problem;

/// How far the section reaches to each side, as a share of its tracks and the way to their return.
const REACH: f64 = 100.0;
/// The narrowest a track's top can be, as a share of its foot.
const LEAST_TOP: f64 = 0.2;
/// A step off a face that is far less than any sheet is thick, in metres.
pub(super) const HAIR: f64 = 1e-10;

/// Across and up, in metres.
pub(super) type Spot = [f64; 2];

/// A strip in place, in metres.
pub(super) struct Bar<'a> {
    pub copper: &'a Copper,
    pub left: f64,
    pub right: f64,
    pub shrink: f64,
    pub track: Option<usize>,
}

/// The part of the section between the nearest planes, or as far as the air.
pub(super) struct Room<'a> {
    pub stack: &'a Stackup,
    middle: f64,
    reach: f64,
    pub apart: f64,
    pub bottom: Option<f64>,
    pub top: Option<f64>,
    pub bars: Vec<Bar<'a>>,
    /// How many of the bars are floating copper. They come after the tracks.
    pub floating: usize,
    /// Boxes that solder mask fills, as left, right, bottom and top.
    coats: Vec<[f64; 4]>,
    coat: [Option<Mask>; 2],
}

fn metres(length: Nm) -> f64 {
    length as f64 * 1e-9
}

fn place<'a>(stack: &'a Stackup, strips: &[Strip]) -> Result<Vec<(Strip, &'a Copper)>, Problem> {
    let find = |s: &Strip| {
        let missing = || Problem::new("This track's layer isn't in the stackup. Add it in Board setup.");
        Ok((*s, &stack.copper[stack.place(s.layer).ok_or_else(missing)?]))
    };
    strips.iter().map(find).collect()
}

fn check(section: &Section) -> Result<(), Problem> {
    if section.tracks.is_empty() {
        return Err(Problem::new("No track here."));
    }
    if section.returns.is_empty() {
        return Err(Problem::new(
            "This track has no return path. Add a plane or ground copper next to it.",
        ));
    }
    let all: Vec<&Strip> = section
        .tracks
        .iter()
        .chain(&section.returns)
        .chain(&section.floating)
        .collect();
    if all.iter().any(|s| s.right <= s.left) {
        return Err(Problem::new("Widths and gaps must be greater than 0."));
    }
    let meet = |a: &Strip, b: &Strip| a.layer == b.layer && a.left <= b.right && b.left <= a.right;
    if (0..all.len()).any(|i| (0..i).any(|j| meet(all[i], all[j]))) {
        return Err(Problem::new("Copper overlaps in this cross-section."));
    }
    Ok(())
}

/// How far apart two placed strips are, across and up.
fn distance(a: &(Strip, &Copper), b: &(Strip, &Copper)) -> f64 {
    let across = metres((a.0.left - b.0.right).max(b.0.left - a.0.right).max(0));
    let up = (a.1.bottom() - b.1.top()).max(b.1.bottom() - a.1.top()).max(0.0);
    across.hypot(up)
}

type Placed<'a> = (Strip, &'a Copper);

/// Checks a section and puts it in place.
pub(super) fn room<'a>(stack: &'a Stackup, section: &Section) -> Result<Room<'a>, Problem> {
    let tracks = place(stack, &section.tracks)?;
    let returns = place(stack, &section.returns)?;
    let floating = place(stack, &section.floating)?;
    check(section)?;
    let left = tracks.iter().map(|t| t.0.left).min().unwrap_or(0);
    let right = tracks.iter().map(|t| t.0.right).max().unwrap_or(0);
    let apart = tracks.iter().flat_map(|t| returns.iter().map(move |r| distance(t, r)));
    let apart = apart.fold(f64::INFINITY, f64::min);
    let mut room = Room {
        stack,
        middle: (metres(left) + metres(right)) / 2.0,
        reach: REACH * (metres(right - left) / 2.0 + apart),
        apart,
        bottom: None,
        top: None,
        bars: vec![],
        floating: 0,
        coats: vec![],
        coat: [None; 2],
    };
    room.close(&tracks, &returns)?;
    room.lay(&tracks, &returns, &floating);
    if section.masked {
        room.coat = [
            stack.masks[0].filter(|_| room.top.is_none()),
            stack.masks[1].filter(|_| room.bottom.is_none()),
        ];
        room.coats = [true, false].into_iter().flat_map(|up| room.coat_boxes(up)).collect();
    }
    Ok(room)
}

impl<'a> Room<'a> {
    /// Finds the nearest planes that reach right across, below and above the tracks.
    fn close(&mut self, tracks: &[Placed], returns: &[Placed]) -> Result<(), Problem> {
        let [left, right] = self.sides();
        let whole = |r: &&Placed| metres(r.0.left) <= left && metres(r.0.right) >= right;
        let planes: Vec<&Copper> = returns.iter().filter(whole).map(|r| r.1).collect();
        let low = tracks.iter().map(|t| t.1.bottom()).fold(f64::INFINITY, f64::min);
        let high = tracks.iter().map(|t| t.1.top()).fold(f64::NEG_INFINITY, f64::max);
        if planes.iter().any(|p| p.bottom() > low && p.top() < high) {
            return Err(Problem::new(
                "There's a plane between these tracks. Check each side separately.",
            ));
        }
        self.bottom = planes.iter().map(|p| p.top()).filter(|&y| y <= low).reduce(f64::max);
        self.top = planes
            .iter()
            .map(|p| p.bottom())
            .filter(|&y| y >= high)
            .reduce(f64::min);
        Ok(())
    }

    /// Lays the copper that is left between the planes.
    fn lay(&mut self, tracks: &[Placed<'a>], returns: &[Placed<'a>], floating: &[Placed<'a>]) {
        let [from, to] = self.sides();
        let taper = self.stack.taper.max(0.0);
        let bar = |(strip, copper): Placed<'a>, track: Option<usize>| {
            let (left, right) = (metres(strip.left).max(from), metres(strip.right).min(to));
            Bar {
                copper,
                left,
                right,
                shrink: (taper * copper.thickness()).min((1.0 - LEAST_TOP) / 2.0 * (right - left)),
                track,
            }
        };
        let open = |r: &&Placed| self.is_open((r.1.base + r.1.tip) / 2.0);
        let mut bars: Vec<Bar> = tracks.iter().enumerate().map(|(i, t)| bar(*t, Some(i))).collect();
        bars.extend(returns.iter().filter(open).map(|r| bar(*r, None)));
        bars.retain(|b| b.right > b.left);
        // Each floating piece is solved as a track of its own, and only then given no charge.
        let mut loose: Vec<Bar> = floating.iter().filter(open).map(|f| bar(*f, None)).collect();
        loose.retain(|b| b.right > b.left);
        let first = tracks.len();
        loose
            .iter_mut()
            .enumerate()
            .for_each(|(k, b)| b.track = Some(first + k));
        self.floating = loose.len();
        bars.extend(loose);
        self.bars = bars;
    }

    /// Whether a height is clear of the planes.
    pub fn is_open(&self, y: f64) -> bool {
        self.bottom.is_none_or(|b| y > b + HAIR) && self.top.is_none_or(|t| y < t - HAIR)
    }

    pub fn sides(&self) -> [f64; 2] {
        [self.middle - self.reach, self.middle + self.reach]
    }

    /// The board's face that solder mask lies on, and the way out.
    fn board_face(&self, up: bool) -> (f64, f64) {
        let slabs = &self.stack.slabs;
        if up {
            (slabs.last().map_or(0.0, |s| s.top), 1.0)
        } else {
            (slabs.first().map_or(0.0, |s| s.bottom), -1.0)
        }
    }

    /// Mask over the bare board, then over each piece of copper with what lies close beside it.
    pub fn coat_boxes(&self, up: bool) -> Vec<[f64; 4]> {
        let Some(mask) = self.coat[usize::from(!up)] else {
            return vec![];
        };
        let (face, out) = self.board_face(up);
        let [left, right] = self.sides();
        let level = |x0: f64, x1: f64, height: f64| {
            let end = face + out * height;
            [x0, x1, face.min(end), face.max(end)]
        };
        let mut boxes = vec![level(left, right, mask.thickness)];
        let mut outer: Vec<&Bar> = self
            .bars
            .iter()
            .filter(|b| (b.copper.base - face).abs() < HAIR)
            .collect();
        outer.sort_by(|a, b| a.left.total_cmp(&b.left));
        for bar in outer {
            let (from, to) = (bar.left - mask.thickness, bar.right + mask.thickness);
            match boxes[1..].last_mut() {
                Some(last) if last[1] >= from => last[1] = to.min(right),
                _ => boxes.push(level(
                    from.max(left),
                    to.min(right),
                    mask.thickness + bar.copper.thickness(),
                )),
            }
        }
        boxes
    }

    fn medium(&self, [x, y]: Spot) -> Medium {
        let coat = self.coats.iter().any(|b| x > b[0] && x < b[1] && y > b[2] && y < b[3]);
        let slab = self.stack.slabs.iter().find(|s| y > s.bottom && y < s.top);
        match slab {
            Some(slab) => slab.medium,
            None if coat => {
                let up = y > self.board_face(true).0;
                self.coat[usize::from(!up)].map_or(Medium::AIR, |m| m.medium)
            }
            None => Medium::AIR,
        }
    }

    /// What lies just to the left and right of an edge.
    pub fn beside(&self, from: Spot, to: Spot) -> [Medium; 2] {
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let step = HAIR / dx.hypot(dy);
        let at = |s: f64| {
            [
                (from[0] + to[0]) / 2.0 - s * dy * step,
                (from[1] + to[1]) / 2.0 + s * dx * step,
            ]
        };
        [self.medium(at(1.0)), self.medium(at(-1.0))]
    }
}
