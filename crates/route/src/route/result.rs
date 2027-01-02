//! What is drawn while going, and the command that lays it.

use ecad_edit::{Command, Item, Laying, New};
use ecad_model::{Point, Track, TrackShape, Via};
use ecad_rules::ItemId;

use super::Route;
use super::head::Head;
use super::neck::{IN, OUT};
use super::replaced::{self, Replaced};
use super::stage::Stage;
use crate::clash::{self, Clash};
use crate::push::Pushed;
use crate::shape::{Corners, Path};

/// Tracks and vias.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
}

impl Laid {
    /// How long the tracks are along their middle, in nanometres.
    pub fn length(&self) -> f64 {
        self.tracks.iter().map(length_of).sum()
    }
}

/// How long a track is along its middle, in nanometres.
pub(crate) fn length_of(track: &Track) -> f64 {
    match track.shape {
        TrackShape::Line { start, end } => start.distance(end),
        TrackShape::Arc(arc) => arc
            .sweep()
            .map_or(arc.start.distance(arc.end), |sweep| sweep.radius * sweep.by.abs()),
    }
}

/// A route as it is now. Nothing of it is on the board yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preview {
    /// What clicks have fixed.
    pub fixed: Laid,
    /// What the next click would add.
    pub head: Laid,
    /// Where the head ends.
    pub end: Point,
    /// What it ends on.
    pub on: Option<ItemId>,
    /// Whether it ends where the pointer is, or in the middle of what is under it.
    pub arrives: bool,
    /// What it is too close to, the worst first. Only [`Mode::Mark`](super::Mode::Mark) lets that happen.
    pub clashes: Vec<Clash>,
    /// Tracks and vias of other nets where they are pushed to, by the clicks and the head.
    pub pushed: Laid,
    /// What is on the board and has to be hidden, as it is pushed.
    pub replaced: Vec<Item>,
}

impl Route {
    /// What to draw now, without moving.
    pub fn preview(&self) -> Preview {
        let head = &self.head;
        let end = head.path.end().unwrap_or(self.start_of_head());
        let via = self.drill().filter(|_| head.has_via);
        let pushed = self.pushed_now();
        Preview {
            fixed: self.laid(),
            head: Laid {
                tracks: self.tracks_of(head),
                vias: via.map(|drill| drill.via(end)).into_iter().collect(),
            },
            end: head.entry.end().unwrap_or(end),
            on: head.on.map(|spot| spot.item),
            arrives: head.arrives,
            clashes: head.clashes.clone(),
            pushed: pushed.laid(),
            replaced: pushed.replaced(),
        }
    }

    fn tracks_of(&self, head: &Head) -> Vec<Track> {
        let full = head.shapes.iter().map(|&shape| self.pen.track(shape));
        let mut tracks = self.neck_tracks(OUT, &head.exit);
        tracks.extend(full);
        tracks.extend(self.neck_tracks(IN, &head.entry));
        tracks
    }

    /// What the head and the clicks before it push aside.
    fn pushed_now(&self) -> Pushed {
        self.head.pushed.clone().unwrap_or_else(|| self.pushed_before())
    }

    /// What keeps the head from the pointer, or what it runs into where that is let through.
    pub fn in_the_way(&mut self) -> Vec<Clash> {
        if self.head.arrives || self.is_done {
            return self.head.clashes.clone();
        }
        let room = match &mut self.via_room {
            Some(via_room) => via_room,
            None => &mut self.room,
        };
        clash::worst_of_each(room.clashes(self.pointer, self.pointer))
    }

    /// What clicks have fixed, with the pieces that go straight on joined to one.
    fn laid(&self) -> Laid {
        let mut laid = Laid::default();
        let mut run: Vec<&Stage> = Vec::new();
        for stage in &self.stages {
            if run.last().is_some_and(|last| !goes_on(last, stage)) {
                laid.tracks.extend(joined(&run));
                run.clear();
            }
            run.push(stage);
            laid.vias.extend(stage.via.clone());
        }
        laid.tracks.extend(joined(&run));
        laid
    }

    /// Lays what clicks have fixed, as one step, with what they push aside. Old tracks that it makes needless go
    /// with it. `None` when nothing is fixed.
    pub fn command(&self) -> Option<Command> {
        let laid = self.laid();
        if laid == Laid::default() {
            return None;
        }
        let own = self.world.board().routing_of(self.pen.net);
        let keeps_loops = own.is_some_and(|own| own.keeps_loops) || !self.options.removes_loops;
        let old = match keeps_loops {
            true => Replaced::default(),
            false => replaced::by(self, &laid),
        };
        let pushed = self.pushed_before();
        let moved = pushed.laid();
        let tracks = laid
            .tracks
            .into_iter()
            .chain(old.kept)
            .chain(moved.tracks)
            .map(New::Track);
        let vias = laid.vias.into_iter().chain(moved.vias).map(New::Via);
        let mut remove = old.items;
        remove.extend(pushed.replaced());
        Some(Command::Route {
            what: Laying::Route,
            remove,
            add: tracks.chain(vias).collect(),
        })
    }
}

fn goes_on(last: &Stage, next: &Stage) -> bool {
    let is_sharp = |stage: &Stage| stage.corners != Corners::Rounded;
    last.pen == next.pen && last.via.is_none() && is_sharp(last) && is_sharp(next)
}

/// Stages of one track without corners that are none, and without loops.
fn joined(run: &[&Stage]) -> Vec<Track> {
    let Some(first) = run.first() else {
        return Vec::new();
    };
    if let [one] = run {
        return one.shapes.iter().map(|&shape| one.pen.track(shape)).collect();
    }
    let points = run.iter().flat_map(|stage| stage.path.points().iter().copied());
    let path = Path::through(points).without_loops();
    let legs = path.legs().map(|(start, end)| TrackShape::Line { start, end });
    legs.map(|shape| first.pen.track(shape)).collect()
}
