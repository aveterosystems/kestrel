//! What is drawn while a bus goes, and the command that lays it.

use ecad_edit::{Command, Laying, New};
use ecad_model::{Point, Track};

use super::held::vias_of;
use super::{BusRoute, Run};
use crate::route::{Laid, Preview};
use crate::tool::Pen;

impl BusRoute {
    /// What to draw now, without moving.
    pub fn preview(&self) -> Preview {
        let head = &self.head;
        let pushed = head.pushed.as_ref().unwrap_or(&self.run.pushed);
        let tracks = if self.has_room() {
            &head.tracks
        } else {
            &self.run.tracks
        };
        Preview {
            fixed: self.laid(self.runs.iter()),
            head: Laid {
                tracks: self.tracks(tracks, &self.run),
                vias: vias_of(&head.to).to_vec(),
            },
            end: head.middle.end().or(self.run.middle.end()).unwrap_or(self.pointer),
            on: None,
            arrives: head.arrives,
            clashes: head.clashes.clone(),
            pushed: pushed.laid(),
            replaced: pushed.replaced(),
        }
    }

    /// Lays what clicks have fixed as one step, with what it pushes aside. `None` when nothing is fixed.
    pub fn command(&self) -> Option<Command> {
        let laid = self.laid(self.runs.iter().chain([&self.run]));
        if laid.tracks.is_empty() {
            return None;
        }
        let moved = self.run.pushed.laid();
        let tracks = laid.tracks.into_iter().chain(moved.tracks).map(New::Track);
        let vias = laid.vias.into_iter().chain(moved.vias).map(New::Via);
        Some(Command::Route {
            what: Laying::Bus,
            remove: self.run.pushed.replaced(),
            add: tracks.chain(vias).collect(),
        })
    }

    fn laid<'a>(&self, runs: impl Iterator<Item = &'a Run>) -> Laid {
        let mut laid = Laid::default();
        for run in runs {
            laid.tracks.extend(self.tracks(&run.tracks, run));
            laid.vias.extend_from_slice(vias_of(&run.to));
        }
        laid
    }

    fn tracks(&self, tracks: &[Vec<Point>], run: &Run) -> Vec<Track> {
        let of_net = |((track, &net), &width): ((&Vec<Point>, _), _)| {
            let layer = run.layer;
            let pen = Pen { net, width, layer };
            let legs = track.windows(2).filter(|leg| leg[0] != leg[1]);
            legs.map(|leg| pen.leg(leg[0], leg[1])).collect::<Vec<_>>()
        };
        tracks
            .iter()
            .zip(&self.nets)
            .zip(&run.lanes.widths)
            .flat_map(of_net)
            .collect()
    }
}
