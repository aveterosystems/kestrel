//! From a cut across a track to a cross-section that can be solved.
//!
//! The field of a track over a plane fades with the square of the distance. What is left of it at
//! an opening or a piece of copper decides whether that is worth solving, and how finely its place
//! is told apart. So cuts that hardly differ give the same section, which is solved once.

use ecad_model::{LayerId, NetId, Nm, Point, Track};

use super::Return;
use super::copper::{BoardCopper, Ruler, Span};
use super::layers::{Side, layers, sheltered};
use super::level::{level, mate};
use crate::impedance::section::{Section, Strip};
use crate::impedance::stackup::{Copper, Stackup};

/// How closely a cut is looked at. `tests/care.rs` measures what the usual care gives away.
pub(in crate::impedance) struct Care {
    /// How far to look to each side, in distances to the plane, or to a layer before it.
    /// What lies there is taken to go on for ever.
    pub reach: f64,
    /// The same on the track's own layer, in distances to the nearest plane.
    pub level: f64,
    /// An opening or piece of copper is left out if its size is less than this share of its
    /// distance. The share grows as the distance does over that to the plane.
    pub detail: f64,
    /// How finely places are told apart, as a share of their distance that grows alike.
    pub step: f64,
    /// Of the grid the section is solved on.
    pub fineness: f64,
}

pub(super) const USUAL: Care = Care {
    reach: 12.0,
    level: 4.0,
    detail: 0.05,
    step: 0.01,
    fineness: 0.6,
};

/// The smallest step between two places, in nanometres.
const LEAST_STEP: f64 = 250.0;

pub(super) struct Cut<'a> {
    pub care: &'a Care,
    pub ruler: Ruler,
    pub layer: LayerId,
    pub net: NetId,
    /// Half the width of the track with the pad or via that it runs through.
    pub half: f64,
    /// The other track of a pair.
    pub mate: Option<Span>,
    /// Whether to look for tracks behind the mate. It keeps their field from the impedance, but not all of their
    /// noise.
    pub behind: bool,
}

/// What a cut meets.
#[derive(Clone)]
pub(super) struct Meeting {
    /// The track first and then its partner. `None` where there is nothing to solve.
    pub section: Option<Section>,
    pub has_partner: bool,
    /// Tracks in the section that are not the line's own, and their nets.
    pub neighbours: Vec<(NetId, Strip)>,
    pub path: Return,
    pub planes: [Option<LayerId>; 2],
}

impl Meeting {
    fn nothing(path: Return) -> Self {
        Self {
            section: None,
            has_partner: false,
            neighbours: vec![],
            path,
            planes: [None; 2],
        }
    }
}

impl<'a> Cut<'a> {
    pub fn new(care: &'a Care, track: &Track, at: Point, along: Point) -> Self {
        let (x, y) = (along.x as f64, along.y as f64);
        let length = x.hypot(y);
        Self {
            care,
            ruler: Ruler {
                at,
                along: [x / length, y / length],
            },
            layer: track.layer,
            net: track.net,
            half: (track.width / 2) as f64,
            mate: None,
            behind: false,
        }
    }

    pub fn meeting(mut self, stack: &Stackup, copper: &BoardCopper, partner: Option<NetId>) -> Meeting {
        let Some(place) = stack.place(self.layer) else {
            return Meeting::nothing(Return::Missing);
        };
        let own = copper.areas(&self.ruler, self.layer, self.half, true, self.net);
        if own.iter().any(|s| s[0] < 0.0 && s[1] > 0.0) {
            return Meeting::nothing(Return::Inside);
        }
        self.widen(copper);
        let view = self.care.reach * next_layer(stack, place);
        let tracks = copper.beside(&self.ruler, self.layer, self.half + view, self.net);
        let widened = |net, span| copper.widened(&self.ruler, self.layer, net, span);
        self.mate = partner.and_then(|net| mate(&self, &tracks.signals, net).map(|span| widened(net, span)));
        let above = layers(&self, stack, copper, (0..place).rev());
        let below = layers(&self, stack, copper, place + 1..stack.copper.len());
        let near = sheltered(&self, [&above, &below]);
        let beside = level(&self, copper, tracks, view.min(self.care.level * near));
        let [above, below] = [above, below].map(|side| Side::new(&self, side, near));
        let path = match [above.plane.or(below.plane).is_some(), above.partly || below.partly] {
            [true, _] => Return::Whole,
            [_, true] => Return::Partial,
            _ if !beside.grounds.is_empty() => Return::Beside,
            _ => Return::Missing,
        };
        let returns = [above.returns, below.returns, beside.grounds].concat();
        if returns.is_empty() {
            return Meeting::nothing(Return::Missing);
        }
        let mut neighbours = beside.signals;
        Meeting {
            section: Some(self.section(&mut neighbours, returns)),
            has_partner: self.mate.is_some(),
            neighbours,
            path,
            planes: [above.plane, below.plane],
        }
    }

    /// Measures from the middle of the copper that the track is a part of here.
    fn widen(&mut self, copper: &BoardCopper) {
        let track = [-self.half, self.half];
        let [left, right] = copper.widened(&self.ruler, self.layer, self.net, track);
        if [left, right] != track {
            self.ruler = self.ruler.moved((left + right) / 2.0);
            self.half = rounded((right - left) / 2.0, 0.0) as f64;
        }
    }

    /// The neighbours are turned the same way as the section.
    fn section(&self, neighbours: &mut [(NetId, Strip)], returns: Vec<Strip>) -> Section {
        let half = self.half as Nm;
        let own = Strip {
            layer: self.layer,
            left: -half,
            right: half,
        };
        let mate = self.mate.map(|s| self.track(s));
        let fixed = 1 + usize::from(mate.is_some());
        let mut out = Section {
            tracks: [own]
                .into_iter()
                .chain(mate)
                .chain(neighbours.iter().map(|n| n.1))
                .collect(),
            returns,
            floating: vec![],
            masked: true,
        };
        if turn(&mut out, fixed) {
            neighbours.iter_mut().for_each(|(_, strip)| mirror(strip));
        }
        out
    }

    /// How far out the track and its mate reach, on the side where that is more.
    pub fn wide(&self) -> f64 {
        self.mate.map_or(self.half, |m| self.half.max(m[1]).max(-m[0]))
    }

    /// How far a span on a layer is from the track or its mate, `apart` being the way up or down.
    pub fn far(&self, span: Span, apart: f64) -> f64 {
        let from = |track: Span| (span[0] - track[1]).max(track[0] - span[1]).max(0.0);
        let own = from([-self.half, self.half]);
        self.mate.map_or(own, |mate| own.min(from(mate))).hypot(apart)
    }

    /// The share of its distance `far` that something may be moved or changed by, for each unit of
    /// care, over a plane that is `near`. Without a plane the field fades far less.
    pub fn slack(far: f64, near: f64) -> f64 {
        far * (far / near).max(1.0)
    }

    /// Without the openings and pieces of copper that do too little.
    pub fn simplified(&self, spans: Vec<Span>, apart: f64, near: f64) -> Vec<Span> {
        let small = |s: Span| s[1] - s[0] < self.care.detail * Self::slack(self.far(s, apart), near);
        let mut out: Vec<Span> = Vec::new();
        for span in spans {
            match out.last_mut() {
                Some(last) if small([last[1], span[0]]) => last[1] = span[1],
                _ => out.push(span),
            }
        }
        out.retain(|s| !small(*s));
        out
    }

    /// Rounded to steps that grow with the distance.
    pub fn strip(&self, layer: LayerId, span: Span, apart: f64, near: f64) -> Strip {
        let whole = Strip::plane(layer);
        let round = |u: f64| rounded(u, self.care.step * Self::slack(self.far([u, u], apart), near));
        let [left, right] = span;
        Strip {
            layer,
            left: if left.is_finite() { round(left) } else { whole.left },
            right: if right.is_finite() { round(right) } else { whole.right },
        }
    }

    /// A track beside this one, with its gap rounded and its width kept.
    pub fn track(&self, span: Span) -> Strip {
        let gap = span[0].max(-span[1]) - self.half;
        let width = rounded(span[1] - span[0], 0.0);
        let near = self.half as Nm + rounded(gap, self.care.step * gap);
        let [left, right] = if span[0] > 0.0 {
            [near, near + width]
        } else {
            [-near - width, -near]
        };
        Strip {
            layer: self.layer,
            left,
            right,
        }
    }
}

/// To the nearest of the places that lie a step apart. Steps only ever double, so that places do not
/// drift between them.
fn rounded(place: f64, step: f64) -> Nm {
    let step = LEAST_STEP * (step / LEAST_STEP).max(1.0).log2().floor().exp2();
    ((place / step).round() * step) as Nm
}

/// How far to look for neighbours where no other layer says how far is far, in nanometres.
const ALONE: f64 = 1e6;

/// The way to the next copper layer, above or below.
fn next_layer(stack: &Stackup, place: usize) -> f64 {
    let others = [place.checked_sub(1), Some(place + 1)].into_iter().flatten();
    let ways = others.filter_map(|i| Some(between(&stack.copper[place], stack.copper.get(i)?)));
    ways.reduce(f64::min).unwrap_or(ALONE)
}

/// Insulation between two copper layers, in nanometres.
pub(super) fn between(a: &Copper, b: &Copper) -> f64 {
    (a.bottom() - b.top()).max(b.bottom() - a.top()) * 1e9
}

/// Puts the copper in order, and turns the section the same way as its mirror image. The first
/// `fixed` tracks keep their place in the list. True when it was turned over.
fn turn(section: &mut Section, fixed: usize) -> bool {
    let order = |section: &mut Section| {
        section.tracks[fixed..].sort_by_key(|s| s.left);
        section.returns.sort_by_key(|s| (s.layer, s.left));
    };
    let mut mirrored = section.clone();
    mirrored.tracks.iter_mut().chain(&mut mirrored.returns).for_each(mirror);
    order(section);
    order(&mut mirrored);
    let places = |s: &Section| -> Vec<Nm> { s.tracks.iter().chain(&s.returns).map(|s| s.left).collect() };
    let turned = places(&mirrored) < places(section);
    if turned {
        *section = mirrored;
    }
    turned
}

fn mirror(strip: &mut Strip) {
    (strip.left, strip.right) = (-strip.right, -strip.left);
}
