//! Every conductor that a cut across a track meets, on its own layer and on the layers above and below it up to the
//! planes, for crosstalk. Tracks of nets that carry signals are lines of their own, copper of nets with filled areas
//! carries return current, and copper of no net floats.

use ecad_model::{Board, LayerId, NetId, Nm, Point, Track};

use super::copper::{BoardCopper, Ruler, Span};
use crate::Problem;
use crate::impedance::section::{Section, Strip};
use crate::impedance::stackup::Stackup;

/// Lines in one cut, the track it is across counted. Those further off are left out, the furthest first, as each
/// costs the solver more than the last.
const MOST_LINES: usize = 8;

/// The board's copper, ready to be cut anywhere.
pub struct Surroundings {
    copper: BoardCopper,
    stack: Stackup,
}

/// What a cut across a track meets.
#[derive(Clone, Debug, PartialEq)]
pub struct Conductors {
    /// The track itself first. Measured from its middle.
    pub section: Section,
    /// The net of each of the section's tracks.
    pub nets: Vec<NetId>,
}

impl Surroundings {
    /// Fails with what is missing from the stackup.
    pub fn new(board: &Board) -> Result<Self, Vec<Problem>> {
        Ok(Self {
            copper: BoardCopper::new(board),
            stack: Stackup::new(board)?,
        })
    }

    pub fn stack(&self) -> &Stackup {
        &self.stack
    }

    /// The cut across `track` at `at`, as far as `reach` nanometres to each side, between the planes given. `None`
    /// where the cut has no return or its copper overlaps, as where a track runs inside an area.
    pub fn conductors(&self, track: &Track, at: Point, planes: [Option<LayerId>; 2], reach: f64) -> Option<Conductors> {
        let along = direction(track)?;
        let ruler = Ruler { at, along };
        let half = track.width as f64 / 2.0;
        let mut lines: Vec<(NetId, Strip)> = vec![(track.net, strip(track.layer, [-half, half]))];
        let mut returns: Vec<Strip> = planes.into_iter().flatten().map(Strip::plane).collect();
        let mut floating = Vec::new();
        for layer in self.layers_between(track.layer, planes) {
            for (net, span) in self.copper.areas_with_nets(&ruler, layer, reach) {
                let piece = edged(layer, span, reach);
                match net {
                    NetId::NONE => floating.push(strip(layer, clipped(span, reach))),
                    _ if net == track.net => {}
                    _ => returns.push(piece),
                }
            }
            for (net, span, grounds) in self.copper.tracks_with_nets(&ruler, layer, reach) {
                let own = layer == track.layer && span[0] < half && span[1] > -half;
                match net {
                    _ if own || net == track.net => {}
                    NetId::NONE => floating.push(strip(layer, span)),
                    _ if grounds => returns.push(strip(layer, span)),
                    _ => lines.push((net, strip(layer, span))),
                }
            }
        }
        if returns.is_empty() {
            return None;
        }
        lines[1..].sort_by_key(|(_, s)| s.left.abs().min(s.right.abs()));
        lines.truncate(MOST_LINES);
        let all: Vec<&Strip> = lines.iter().map(|(_, s)| s).chain(&returns).chain(&floating).collect();
        if (1..all.len()).any(|i| (0..i).any(|j| overlap(all[i], all[j]))) {
            return None;
        }
        Some(Conductors {
            section: Section {
                tracks: lines.iter().map(|(_, s)| *s).collect(),
                returns,
                floating,
                masked: true,
            },
            nets: lines.into_iter().map(|(net, _)| net).collect(),
        })
    }

    /// The track's own layer and those above and below it that are not past a plane.
    fn layers_between(&self, layer: LayerId, planes: [Option<LayerId>; 2]) -> Vec<LayerId> {
        let all: Vec<LayerId> = self.stack.copper.iter().map(|c| c.id).collect();
        let place = |id: LayerId| all.iter().position(|&l| l == id);
        let Some(own) = place(layer) else { return vec![] };
        let first = planes[0].and_then(place).map_or(0, |p| p + 1);
        let last = planes[1].and_then(place).unwrap_or(all.len());
        all[first.min(own)..last.max(own + 1)].to_vec()
    }
}

/// The way along a straight track, or along the chord of an arc. `None` for a track of no length.
fn direction(track: &Track) -> Option<[f64; 2]> {
    let (start, end) = match track.shape {
        ecad_model::TrackShape::Line { start, end } => (start, end),
        ecad_model::TrackShape::Arc(arc) => (arc.start, arc.end),
    };
    let (x, y) = ((end.x - start.x) as f64, (end.y - start.y) as f64);
    let length = x.hypot(y);
    (length > 0.0).then(|| [x / length, y / length])
}

/// To a micrometre, so that cuts that differ by a hair are the same section.
fn strip(layer: LayerId, [left, right]: Span) -> Strip {
    let round = |u: f64| (u / 1_000.0).round() as Nm * 1_000;
    Strip {
        layer,
        left: round(left),
        right: round(right).max(round(left) + 1_000),
    }
}

/// Copper that reaches the edge of the cut goes on for ever, as it does for the field.
fn edged(layer: LayerId, [left, right]: Span, reach: f64) -> Strip {
    let whole = Strip::plane(layer);
    let inside = strip(layer, [left, right]);
    Strip {
        left: if left <= -reach { whole.left } else { inside.left },
        right: if right >= reach { whole.right } else { inside.right },
        ..inside
    }
}

fn clipped([left, right]: Span, reach: f64) -> Span {
    [left.max(-reach), right.min(reach)]
}

fn overlap(a: &Strip, b: &Strip) -> bool {
    a.layer == b.layer && a.left < b.right && b.left < a.right
}
