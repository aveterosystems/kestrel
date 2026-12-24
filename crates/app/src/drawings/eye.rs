//! The camera of a flat drawing and how it moves: flying, following the wheel, and turning over like a card.

use std::time::{Duration, Instant};

use ecad_model::{Nm, Point, Rect};
use ecad_render::Camera;

/// Room left round a drawing that is fitted to its view, in interface pixels.
pub(super) const MARGIN: f64 = 26.;

/// How close to something a click has to be, in interface pixels.
pub(super) const NEAR: f64 = 4.;

/// Interface pixels in a millimetre at 100 %, as on paper at 96 to the inch.
const LIFE_SIZE: f64 = 96. / 25.4;

/// How long the view takes to fly somewhere, and to follow one notch of a wheel, in seconds.
pub(super) const FLY: f64 = 0.42;

pub(super) const NOTCH: f64 = 0.14;

/// And how long the board takes to turn over.
const TURN: f64 = 0.34;

/// Where a drawing is looked at from.
pub(crate) struct Eye {
    pub(super) camera: Camera,
    /// All there is to see, which fitting shows.
    all: Rect,
    /// All of it is in view, and stays so when the canvas changes size, until the user moves it.
    pub(super) fitted: bool,
    pub(super) flight: Option<Flight>,
    /// When it began to turn over, if it is doing so.
    turning: Option<Instant>,
    pub(super) size: [u32; 2],
    /// Device pixels per interface pixel.
    pub(super) ratio: f64,
    /// Reduced motion: the view is where it ends up at once.
    pub still: bool,
    /// Runs only while something moves, so that a change after a quiet minute still fades in.
    pub(super) clock: f64,
    pub(super) drawn: Instant,
}

/// A move from one view to another.
pub(super) struct Flight {
    from: Camera,
    to: Camera,
    at: Instant,
    time: f64,
}

impl Eye {
    pub(crate) fn new(all: Rect) -> Self {
        Self {
            camera: Camera::fit(all, [1000, 1000], MARGIN, false),
            all,
            fitted: true,
            flight: None,
            turning: None,
            size: [0; 2],
            ratio: 1.,
            still: false,
            clock: 0.,
            drawn: Instant::now(),
        }
    }

    pub(super) fn camera(&self) -> Camera {
        self.camera
    }

    pub(crate) fn ratio(&self) -> f64 {
        self.ratio
    }

    /// The clock for whatever moves in the drawing itself. `None` for reduced motion.
    pub(crate) fn time(&self) -> Option<f64> {
        (!self.still).then_some(self.clock)
    }

    /// Size on screen compared with real life, or `None` before the canvas has a size.
    pub(crate) fn zoom(&self) -> Option<f64> {
        (self.size[0] > 0).then(|| self.camera.scale * 1e6 / self.ratio / LIFE_SIZE)
    }

    /// How far it has turned over, from 0 to 1.
    pub(crate) fn turned(&self) -> Option<f64> {
        self.turning.map(|t| (t.elapsed().as_secs_f64() / TURN).min(1.))
    }

    /// How wide the drawing looks as it turns over like a card. It is thinnest half way, when the sides change places.
    pub(crate) fn width(&self) -> f32 {
        let k = self.turned().unwrap_or(1.);
        let eased = if k < 0.5 {
            2. * k * k
        } else {
            1. - 2. * (1. - k).powi(2)
        };
        (std::f64::consts::PI * eased).cos().abs().max(0.03) as f32
    }

    /// Starts to turn over, or goes back if it is past half way. False if it should happen at once.
    pub(super) fn turn_over(&mut self) -> bool {
        if self.still || self.size[0] == 0 {
            self.turning = None;
            return false;
        }
        let done = match self.turned() {
            Some(k) if k < 0.5 => k,
            Some(k) => 1. - k,
            None => 0.,
        };
        self.turning = Instant::now().checked_sub(Duration::from_secs_f64(done * TURN));
        self.turning.is_some()
    }

    /// Takes a canvas's size and moves on to the next picture. True while the view is on its way somewhere.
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
            if self.fitted {
                (self.camera, self.flight) = (self.whole(), None);
            }
        }
        self.clock += self.drawn.elapsed().as_secs_f64().min(1. / 30.);
        self.drawn = Instant::now();

        if self.turned() == Some(1.) {
            self.turning = None;
        }
        let turning = self.turning.is_some();
        let Some(f) = &self.flight else { return turning };
        let t = (f.at.elapsed().as_secs_f64() / f.time).min(1.);
        self.camera = between(&f.from, &f.to, 1. - (1. - t).powi(3));
        if t >= 1. {
            self.flight = None;
        }
        t < 1. || turning
    }

    /// Looks at the other side, or back.
    pub(crate) fn flip(&mut self, flipped: bool) {
        self.camera.flipped = flipped;
        if let Some(f) = &mut self.flight {
            (f.from.flipped, f.to.flipped) = (flipped, flipped);
        }
    }

    /// Where it looks from once it has arrived.
    pub(super) fn goal(&self) -> Camera {
        self.flight.as_ref().map_or(self.camera, |f| f.to)
    }

    /// Goes over to another drawing at once, with all of it in view.
    pub(crate) fn show(&mut self, all: Rect) {
        (self.all, self.fitted, self.flight) = (all, true, None);
        if self.size[0] > 0 {
            self.camera = self.whole();
        }
    }

    /// The drawing has grown or shrunk. Nothing moves until all of it is asked for.
    pub(crate) fn reaches(&mut self, all: Rect) {
        self.all = all;
    }

    /// The same, but arriving from a little further away.
    pub(super) fn arrive(&mut self, all: Rect) {
        self.show(all);
        if self.size[0] > 0 && !self.still {
            let to = self.camera;
            self.camera.scale *= 0.94;
            self.fly(to, FLY);
        }
    }

    fn pixel(&self, at: [f64; 2]) -> [f64; 2] {
        at.map(|v| v * self.ratio)
    }

    /// The place in the drawing under a pointer, counted in interface pixels from the canvas's corner.
    pub(crate) fn place(&self, at: [f64; 2]) -> Point {
        self.camera.to_board(self.pixel(at), self.size)
    }

    /// The place in the drawing in the middle of what shows.
    pub(crate) fn middle(&self) -> Point {
        self.camera.to_board(self.size.map(|v| f64::from(v) / 2.), self.size)
    }

    /// The other way round.
    pub(crate) fn on_canvas(&self, p: Point) -> [f64; 2] {
        self.camera.to_pixel(p, self.size).map(|v| v / self.ratio)
    }

    /// How far from something a click may be, in device pixels.
    pub(crate) fn near(&self) -> f64 {
        NEAR * self.ratio
    }

    fn whole(&self) -> Camera {
        Camera::fit(self.all, self.size, MARGIN * self.ratio, self.camera.flipped)
    }

    fn fly(&mut self, to: Camera, time: f64) {
        if self.still || self.size[0] == 0 {
            (self.camera, self.flight) = (to, None);
        } else {
            self.flight = Some(Flight {
                from: self.camera,
                to,
                at: Instant::now(),
                time,
            });
        }
    }

    pub(crate) fn fit(&mut self) {
        self.fitted = true;
        self.fly(self.whole(), FLY);
    }

    /// Stops any flight where it is.
    pub(super) fn halt(&mut self) {
        self.flight = None;
    }

    pub(crate) fn pan(&mut self, by: [f64; 2]) {
        (self.fitted, self.flight) = (false, None);
        self.camera.pan(self.pixel(by));
    }

    pub(crate) fn zoom_at(&mut self, at: [f64; 2], factor: f64) {
        (self.fitted, self.flight) = (false, None);
        self.camera.zoom(self.pixel(at), self.size, factor);
    }

    /// Glides to a zoom in steps. More steps before it gets there add up.
    pub(super) fn notch(&mut self, at: [f64; 2], factor: f64) {
        let mut to = self.goal();
        to.zoom(self.pixel(at), self.size, factor);
        self.fitted = false;
        self.fly(to, NOTCH);
    }

    /// Flies to an area unless all of it can be seen already at a size that can be read. `most` is how many
    /// interface pixels a millimetre may take, so that a tiny part is not blown up to fill the view.
    pub(crate) fn reveal(&mut self, area: Rect, most: f64) {
        self.show_at(area, most, 0.04);
    }

    /// The same, coming closer when the area fills only a small part of the view, as for a place to look into.
    pub(crate) fn look_into(&mut self, area: Rect, most: f64) {
        self.show_at(area, most, 0.15);
    }

    /// `least` is the share of the view an area has to fill to count as seen.
    fn show_at(&mut self, area: Rect, most: f64, least: f64) {
        if area.is_empty() || self.size[0] == 0 {
            return;
        }
        let now = self.goal();
        let seen = now.area(self.size);
        let share = |a: Nm, b: Nm| a as f64 / (b as f64).max(1.);
        let (is, all) = (area.max - area.min, seen.max - seen.min);
        let small = share(is.x, all.x).max(share(is.y, all.y)) < least;
        if seen.contains(area.min) && seen.contains(area.max) && !small {
            return;
        }
        let least = f64::from(self.size[0].min(self.size[1]));
        let mut to = Camera::fit(area, self.size, least * 0.3, self.camera.flipped);
        to.scale = to.scale.min(most * self.ratio / 1e6);
        self.fitted = false;
        self.fly(to, FLY);
    }
}

/// Part of the way from one camera to another. Whatever both show in one place stays in that place on the way.
fn between(a: &Camera, b: &Camera, k: f64) -> Camera {
    if k >= 1. {
        return *b;
    }
    let scale = a.scale * (b.scale / a.scale).powf(k);
    let (near, far) = (1. / b.scale, 1. / a.scale);
    let along = if (b.scale / a.scale).ln().abs() < 1e-3 {
        k
    } else {
        (far - 1. / scale) / (far - near)
    };
    Camera {
        centre: [0, 1].map(|i| a.centre[i] + (b.centre[i] - a.centre[i]) * along),
        scale,
        flipped: b.flipped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flight_keeps_what_both_ends_show_in_place() {
        let size = [1600, 900];
        let a = Camera {
            centre: [5e6, 7e6],
            scale: 2e-5,
            flipped: false,
        };
        let pixel = [300., 640.];
        let mut b = a;
        b.zoom(pixel, size, 12.);
        let there = a.to_board(pixel, size);
        for k in [0., 0.2, 0.5, 0.9, 1.] {
            let c = between(&a, &b, k);
            let now = c.to_pixel(there, size);
            assert!((now[0] - pixel[0]).hypot(now[1] - pixel[1]) < 0.1, "{k}: {now:?}");
            assert!((c.scale - 2e-5 * 12f64.powf(k)).abs() < 1e-9);
        }
        // With the same zoom at both ends it slides.
        let to = Camera {
            centre: [9e6, 7e6],
            ..a
        };
        assert_eq!(between(&a, &to, 0.25).centre, [6e6, 7e6]);
    }

    #[test]
    fn a_fitted_view_stays_fitted_until_it_is_moved() {
        let mut eye = Eye::new(Rect::around([Point::ZERO, Point::mm(100., 50.)]));
        eye.still = true;
        eye.next([1000, 600], 2.);
        let whole = eye.camera;
        assert_eq!(whole.centre, [50e6, 25e6]);
        eye.next([500, 300], 2.);
        assert!(eye.camera.scale < whole.scale);
        eye.pan([10., 0.]);
        let moved = eye.camera;
        eye.next([1000, 600], 2.);
        assert_eq!(eye.camera, moved);
        // Something already in view and large enough stays where it is, and the rest is brought in.
        eye.fit();
        eye.reveal(Rect::around([Point::mm(10., 10.), Point::mm(20., 20.)]), 60.);
        assert_eq!(eye.camera, whole);
        eye.reveal(Rect::around([Point::mm(200., 10.), Point::mm(201., 11.)]), 60.);
        assert_eq!(eye.camera.centre, [200.5e6, 10.5e6]);
        assert!((eye.camera.scale - 60. * 2. / 1e6).abs() < 1e-12);
    }

    #[test]
    fn turning_over_can_be_taken_back_on_the_way() {
        let mut eye = Eye::new(Rect::around([Point::ZERO, Point::mm(100., 50.)]));
        assert!(!eye.turn_over(), "there is nothing to see yet");
        eye.next([1000, 600], 2.);
        let gone = |e: &mut Eye, k: f64| e.turning = Instant::now().checked_sub(Duration::from_secs_f64(k * TURN));
        assert_eq!(eye.width(), 1.);
        assert!(eye.turn_over() && eye.next([1000, 600], 2.));
        gone(&mut eye, 0.5);
        assert!(eye.width() < 0.1);
        // Past half way it goes back from where it is.
        gone(&mut eye, 0.8);
        let was = eye.width();
        assert!(eye.turn_over() && (eye.width() - was).abs() < 0.05 && eye.turned().is_some_and(|k| k < 0.3));
        gone(&mut eye, 1.);
        assert!(!eye.next([1000, 600], 2.) && eye.width() == 1.);
        eye.still = true;
        assert!(!eye.turn_over());
    }
}
