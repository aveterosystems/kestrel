//! What is drawn while a pair goes, and the command that lays it.

use ecad_edit::{Command, Laying, New};
use ecad_model::{Point, Track, TrackShape};

use super::{End, PairRoute, Run};
use crate::push::Pushed;
use crate::route::{Laid, Preview};

impl PairRoute {
    /// What to draw now, without moving.
    pub fn preview(&self) -> Preview {
        let head = &self.head;
        let pushed = head.pushed.clone().unwrap_or_else(|| self.run.pushed.clone());
        let mut fixed = Laid::default();
        for run in &self.runs {
            fixed.tracks.extend(self.tracks(&run.halves, run));
            fixed.vias.extend(vias(&run.to));
        }
        let halves = if head.halves.iter().any(|half| half.len() > 1) {
            &head.halves
        } else {
            &self.run.halves
        };
        let current = Laid {
            tracks: self.tracks(halves, &self.run),
            vias: vias(&head.to),
        };
        let end = head.middle.end().or(self.run.middle.end()).unwrap_or(self.pointer);
        Preview {
            fixed,
            head: current,
            end,
            on: None,
            arrives: head.arrives,
            clashes: head.clashes.clone(),
            pushed: pushed.laid(),
            replaced: pushed.replaced(),
        }
    }

    /// Whether it has arrived on the two pads it was going to.
    pub fn arrives_on_pads(&self) -> bool {
        matches!(self.head.to, Some(End::Pads(_))) || self.is_done
    }

    /// What clicks have fixed, without what it pushes aside.
    pub(super) fn laid(&self) -> Laid {
        let mut laid = Laid::default();
        for run in self.runs.iter().chain([&self.run]) {
            laid.tracks.extend(self.tracks(&run.halves, run));
            laid.vias.extend(vias(&run.to));
        }
        laid
    }

    /// Lays what clicks have fixed as one step, with what it pushes aside. `None` when nothing is fixed.
    pub fn command(&self) -> Option<Command> {
        let laid = self.laid();
        if laid.tracks.is_empty() {
            return None;
        }
        let pushed: &Pushed = &self.run.pushed;
        let moved = pushed.laid();
        let tracks = laid.tracks.into_iter().chain(moved.tracks).map(New::Track);
        let vias = laid.vias.into_iter().chain(moved.vias).map(New::Via);
        Some(Command::Route {
            what: Laying::Pair,
            remove: pushed.replaced(),
            add: tracks.chain(vias).collect(),
        })
    }

    fn tracks(&self, halves: &[Vec<Point>; 2], run: &Run) -> Vec<Track> {
        let mut tracks = Vec::new();
        for (half, net) in halves.iter().zip(self.nets) {
            tracks.extend(half.windows(2).filter(|leg| leg[0] != leg[1]).map(|leg| Track {
                shape: TrackShape::Line {
                    start: leg[0],
                    end: leg[1],
                },
                width: run.sizes.0,
                layer: run.layer,
                net,
                locked: false,
                src: None,
            }));
        }
        tracks
    }
}

fn vias(end: &Option<End>) -> Vec<ecad_model::Via> {
    match end {
        Some(End::Vias(vias)) => vias.to_vec(),
        _ => Vec::new(),
    }
}
