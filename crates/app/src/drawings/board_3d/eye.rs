//! The camera of the 3D view and how it moves.

use std::{f64::consts::PI, time::Instant};

use ecad_model::Rect;
use ecad_render::three::{Camera, Face, LENS, Volume};

use crate::drawings::{
    board::CLOSE,
    board_3d::draw::{ENTER, LOOK},
    eye::{FLY, Held, MARGIN, margin},
};

/// Where the board is looked at from.
pub(crate) struct Eye3d {
    pub(super) camera: Camera,
    pub(super) flight: Option<Flight>,
    /// The board, and the heights of its two faces.
    pub(super) volume: Volume,
    pub(super) faces: [f64; 2],
    /// How far the board reaches up and down past that with its layers apart, in nanometres.
    pub(super) reach: f64,
    /// How high the part stands above the board, where it is shown by itself.
    pub(super) over: f64,
    /// What stands in the air round the board, in nanometres.
    pub(super) air: Volume,
    pub(super) held: Held,
    /// What it turns about while it is dragged.
    pub(super) pivot: [f64; 3],
    pub(super) size: [u32; 2],
    /// Device pixels per interface pixel.
    pub(super) ratio: f64,
    pub(super) still: bool,
    /// Room left round all of the board as a share of the width, in place of the usual margin.
    pub(super) room: Option<f64>,
    /// Runs only while something moves, so that a change after a quiet minute still fades in.
    pub(super) clock: f64,
    pub(super) drawn: Instant,
}

/// A move from one view to another.
pub(crate) struct Flight {
    from: Camera,
    to: Camera,
    at: Instant,
    time: f64,
    /// Starts slowly as well as ending slowly.
    soft: bool,
}

impl Eye3d {
    pub(crate) fn new(outline: Rect) -> Self {
        let [a, b] = [outline.min, outline.max].map(|p| [p.x as f64, p.y as f64, 0.]);
        let volume = Volume { min: a, max: b };
        Self {
            camera: Camera::fit(&volume, Face::Top, [1000, 1000], MARGIN, LENS),
            flight: None,
            volume,
            faces: [0.; 2],
            reach: 0.,
            over: 0.,
            air: Volume::EMPTY,
            held: Held::All,
            pivot: [0.; 3],
            size: [0; 2],
            ratio: 1.,
            still: false,
            room: None,
            clock: 0.,
            drawn: Instant::now(),
        }
    }

    pub(crate) fn goal(&self) -> Camera {
        self.flight.as_ref().map_or(self.camera, |f| f.to)
    }

    /// Whether it looks, or is about to look, at the bottom of the board.
    pub(crate) fn below(&self) -> bool {
        self.goal().angles()[1] > PI / 2. + 1e-6
    }

    pub(crate) fn face(&self) -> f64 {
        self.faces[usize::from(self.below())]
    }

    /// Takes a canvas's size and moves on to the next picture. True while the view is on its way somewhere, and once
    /// more when it is there, for what floats over the drawing.
    pub(crate) fn next(&mut self, size: [u32; 2], ratio: f64) -> bool {
        if self.ratio != ratio {
            let by = ratio / self.ratio;
            self.camera.scale *= by;
            if let Some(f) = &mut self.flight {
                f.from.scale *= by;
                f.to.scale *= by;
            }
            self.ratio = ratio;
        }
        if self.size != size {
            self.size = size;
            let to = match self.held {
                Held::All => Some(self.whole(self.goal())),
                Held::Area(area, most) => Some(self.close_to(area, most)),
                Held::Nothing => None,
            };
            match (to, &mut self.flight) {
                (Some(to), Some(f)) => f.to = to,
                (Some(to), None) => self.camera = to,
                _ => {}
            }
        }
        self.clock += self.drawn.elapsed().as_secs_f64().min(1. / 30.);
        self.drawn = Instant::now();
        let Some(f) = &self.flight else { return false };
        let t = (f.at.elapsed().as_secs_f64() / f.time).min(1.);
        let k = match (f.soft, t < 0.5) {
            (false, _) => 1. - (1. - t).powi(3),
            (true, true) => 4. * t.powi(3),
            (true, false) => 1. - 4. * (1. - t).powi(3),
        };
        self.camera = f.from.towards(&f.to, k);
        if t >= 1. {
            self.flight = None;
        }
        true
    }

    /// All of the board, seen the same way as by `camera`.
    pub(crate) fn whole(&self, mut camera: Camera) -> Camera {
        let mut all = self.volume.union(self.air);
        all.min[2] -= self.reach;
        all.max[2] += self.reach + self.over;
        let edge = match self.room {
            Some(share) => share * f64::from(self.size[0]),
            None => margin(MARGIN + 14., self.size, self.ratio),
        };
        camera.show(&all, self.size, edge);
        camera
    }

    pub(crate) fn fly(&mut self, to: Camera, time: f64, soft: bool) {
        if self.still || self.size[0] == 0 {
            (self.camera, self.flight) = (to, None);
        } else {
            self.flight = Some(Flight {
                from: self.camera,
                to,
                at: Instant::now(),
                time,
                soft,
            });
        }
    }

    pub(crate) fn fit(&mut self) {
        self.held = Held::All;
        self.fly(self.whole(self.goal()), FLY, false);
    }

    /// Turns to look from a given way, with all of the board in view.
    pub(crate) fn look(&mut self, [azimuth, tilt]: [f64; 2], time: f64) {
        let mut to = self.goal();
        to.look(azimuth, tilt, to.centre);
        self.held = Held::All;
        self.fly(self.whole(to), time, true);
    }

    pub(super) fn face_on(&mut self, face: Face) {
        self.look(face.angles(), LOOK);
    }

    /// From above, with the board turned clockwise by a quarter.
    pub(super) fn turned(&mut self) {
        let [azimuth, tilt] = Face::Top.angles();
        self.look([azimuth + PI / 2., tilt], LOOK);
    }

    /// Looks at the other side, as if the board were rolled over sideways.
    pub(crate) fn turn_over(&mut self) {
        let mut to = self.goal();
        let [azimuth, tilt] = to.angles();
        to.look(azimuth + PI, PI - tilt, to.centre);
        // Seen from below, the same board has its middle elsewhere in the picture.
        if matches!(self.held, Held::All) {
            to = self.whole(to);
        }
        self.fly(to, ENTER, true);
    }

    /// Turns perspective on or off, with the board staying the size it is.
    pub(super) fn lens(&mut self, flat: bool) {
        let mut to = self.goal();
        to.lens = if flat { 0. } else { LENS };
        if to.lens != self.goal().lens {
            self.fly(to, 0.32, true);
        }
    }

    pub(crate) fn pan(&mut self, by: [f64; 2]) {
        (self.held, self.flight) = (Held::Nothing, None);
        let by = by.map(|v| v * self.ratio);
        self.camera.pan(by, self.pivot, self.size);
    }

    /// Turns the board with the pointer. Half the height of the view is half way round.
    pub(crate) fn turn(&mut self, by: [f64; 2]) {
        (self.held, self.flight) = (Held::Nothing, None);
        let [round, over] = by.map(|v| -v * self.ratio * 2. * PI / f64::from(self.size[1].max(1)));
        self.camera.orbit(round, over, self.pivot);
    }

    /// Flies to an area on the side that is seen, unless it can be seen already at a size that can be read.
    pub(crate) fn reveal(&mut self, area: Rect) {
        if area.is_empty() || self.size[0] == 0 {
            return;
        }
        let now = self.goal();
        let (at, long) = self.spot(area);
        let least = f64::from(self.size[0].min(self.size[1]));
        let seen = now.to_pixel(at, self.size).is_some_and(|p| {
            let edge = least * 0.1;
            (0..2).all(|i| (edge..f64::from(self.size[i]) - edge).contains(&p[i]))
        });
        let share = long * now.scale_at(at, self.size) / f64::from(self.size[0].max(self.size[1]));
        if seen && (0.04..1.).contains(&share) {
            return;
        }
        self.held = Held::Area(area, CLOSE);
        self.fly(self.close_to(area, CLOSE), ENTER, true);
    }

    /// The middle of an area on the side that is seen, and its longer side.
    fn spot(&self, area: Rect) -> ([f64; 3], f64) {
        let (a, b) = (area.min, area.max);
        let at = [(a.x + b.x) as f64 / 2., (a.y + b.y) as f64 / 2., self.face()];
        (at, ((b.x - a.x).max(b.y - a.y) as f64).max(1.))
    }

    fn close_to(&self, area: Rect, most: f64) -> Camera {
        let mut to = self.goal();
        let (at, long) = self.spot(area);
        let least = f64::from(self.size[0].min(self.size[1]));
        to.centre = at;
        to.scale = (least * 0.4 / long).min(most * self.ratio / 1e6);
        to
    }
}

/// Straight down on the board, or straight up at it from below.
pub(super) fn straight(flipped: bool) -> [f64; 2] {
    if flipped { Face::Bottom } else { Face::Top }.angles()
}

/// From above and a little to the side, or the same from below.
pub(crate) fn corner(flipped: bool) -> [f64; 2] {
    let [azimuth, tilt] = Face::Corner.angles();
    if flipped {
        [azimuth + PI, PI - tilt]
    } else {
        [azimuth, tilt]
    }
}
