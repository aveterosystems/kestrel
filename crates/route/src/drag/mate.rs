//! The leg of the other half of a pair, beside a dragged leg, goes with it the same way and as far, so the two
//! stay together at the gap they kept. Ported in idea from KiCad's `pns_diff_pair.cpp`, which drags both halves.

use ecad_model::{Point, TrackShape};
use ecad_rules::ItemId;

use super::DragOptions;
use super::tracks::TrackDrag;
use crate::pair::{halves_nearest, sizes};
use crate::route::{Mode, Options, ends};
use crate::shape::{Path, on_leg};
use crate::tool::Pen;
use crate::tune::beside;

/// Where a drag is: the place of what is held and the tracks for it, and the same of the leg beside it.
pub(super) type Spot = (Point, Vec<(Pen, Path)>, Option<(Point, Vec<(Pen, Path)>)>);

/// The other half of a pair that goes along with a dragged leg.
pub(super) struct Mate {
    pub drag: Box<TrackDrag>,
    /// The nearest the middles of the two tracks may come: the pitch, or nearer where they were nearer already.
    pub least_apart: f64,
}

impl TrackDrag {
    /// Takes the leg of the other half of a pair along, where the held leg is a half and the other runs beside it.
    pub(super) fn take_mate(&mut self, options: &DragOptions) {
        let Some(track) = self.held_track() else { return };
        let Some(pair) = self.world.rules().pair(track.net) else {
            return;
        };
        let (width, gap) = sizes(
            &self.world,
            [track.net, pair.other],
            track.layer,
            self.held.at,
            &Options::on(track.layer),
        );
        // Halves further apart than half as much again as the pair asks for are not coupled.
        let farthest = (width + gap) as f64 * 1.5;
        let Some(line) = beside(&self.world, &track, pair.other, farthest) else {
            return;
        };
        let (start, end) = ends(&line.track);
        let options = DragOptions {
            layer: track.layer,
            reach: 1,
            ..*options
        };
        let Ok(mut drag) = TrackDrag::start_alone(self.world.clone(), on_leg(self.held.at, start, end), options) else {
            return;
        };
        if !drag.held.is_leg {
            return;
        }
        let pitch = self.held.at.distance(drag.held.at);
        let before = halves_nearest(&[self.held_points(), drag.held_points()]);
        let mine: Vec<ItemId> = self.held_tracks();
        drag.rooms = drag
            .rooms
            .drain(..)
            .map(|room| room.without(mine.iter().copied()))
            .collect();
        let theirs = drag.held_tracks();
        self.rooms = self
            .rooms
            .drain(..)
            .map(|room| room.without(theirs.iter().copied()))
            .collect();
        self.mate = Some(Mate {
            drag: Box::new(drag),
            least_apart: pitch.min(before),
        });
    }

    /// Moves the leg beside as far as this one has moved, and says whether both are clear and apart.
    pub(super) fn mate_follows(&mut self) -> bool {
        let moved = self.at - self.held.at;
        let Some(mate) = self.mate.as_mut() else { return true };
        let target = mate.drag.held.at + moved;
        let Some(along) = mate.drag.direction() else {
            return false;
        };
        let far = mate.drag.far(along, target);
        if !mate.drag.slide_by(along, far) {
            return false;
        }
        let least_apart = mate.least_apart;
        let theirs = mate.drag.path_points();
        self.mode == Mode::Mark || halves_nearest(&[self.path_points(), theirs]) >= least_apart - 2.0
    }

    /// Where it is now, to go back to.
    pub(super) fn spot(&self) -> Spot {
        let mate = self.mate.as_ref().map(|mate| (mate.drag.at, mate.drag.paths.clone()));
        (self.at, self.paths.clone(), mate)
    }

    pub(super) fn go_back(&mut self, (at, paths, mate_spot): Spot) {
        (self.at, self.paths) = (at, paths);
        if let (Some(mate), Some((at, paths))) = (self.mate.as_mut(), mate_spot) {
            (mate.drag.at, mate.drag.paths) = (at, paths);
        }
    }

    /// The straight track under what is held.
    fn held_track(&self) -> Option<ecad_model::Track> {
        let pen = self.held.arms.first()?.pen;
        let tracks = self.world.board().tracks.iter().enumerate();
        tracks
            .filter(|(_, track)| track.net == pen.net && track.layer == pen.layer)
            .filter(|(_, track)| matches!(track.shape, TrackShape::Line { .. }))
            .find(|(_, track)| {
                let (start, end) = ends(track);
                on_leg(self.held.at, start, end).distance(self.held.at) < 2.0
            })
            .map(|(_, track)| *track)
    }

    /// The corners of the track through what is held, as it is on the board.
    fn held_points(&self) -> Vec<Point> {
        let [first, second] = &self.held.arms[..] else {
            return Vec::new();
        };
        let points = first.path.points().iter().rev().chain(second.path.points());
        points.copied().collect()
    }

    fn path_points(&self) -> Vec<Point> {
        self.paths
            .iter()
            .flat_map(|(_, path)| path.points().iter().copied())
            .collect()
    }

    fn held_tracks(&self) -> Vec<ItemId> {
        let gone = self.held.arms.iter().flat_map(|arm| &arm.gone);
        gone.map(|&n| ItemId::Track(n)).collect()
    }
}
