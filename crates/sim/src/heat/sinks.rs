//! Heatsinks on the tops of parts. Each has a value of its own, for the spot of its base that the part heats.

use ecad_model::{Point, Rect, Side};
use i_overlay::core::overlay_rule::OverlayRule;

use super::NoSink;
use super::body::Body;
use super::building::{Builder, tied};
use super::fins::{Held, given_off, spreading};
use super::model::{Face, Model, SINK};
use super::solving::Cooling;
use crate::copper::{Outlines, combined};
use crate::setup::{FinRun, Heatsink, Setup, SinkKind};

/// What became of a heatsink of the setup.
pub(super) type Mounted = Result<Stands, NoSink>;

/// A heatsink that counts.
pub(super) struct Stands {
    pub value: usize,
    /// Its place among the faces.
    pub face: usize,
    /// The body it stands on, and the W/K between the two.
    body: usize,
    conduct: f64,
    /// Square metres of it that the part touches.
    under: f64,
    /// Whether it hangs below the board.
    down: bool,
}

/// What is said of a heatsink until a part takes it.
pub(super) fn waiting(sink: &Heatsink) -> Mounted {
    Err(if sink.is_complete() {
        NoSink::NoBody
    } else {
        NoSink::Unfinished
    })
}

/// Where the base of a sink lies on the board, over the middle of the part.
pub(super) fn base(sink: &Heatsink, body: &Body) -> Outlines {
    let SinkKind::Plates(p) = &sink.kind else { return vec![] };
    let box_ = Rect::around(body.outline.iter().flatten().copied());
    let middle = Point::new(box_.min.x.midpoint(box_.max.x), box_.min.y.midpoint(box_.max.y));
    let [wide, high] = match p.run {
        FinRun::UpDown => [p.width, p.length],
        FinRun::Across => [p.length, p.width],
    };
    let [x, y] = [wide, high].map(|mm| (mm * 5e5) as i64);
    let corner = |i: i64, j: i64| Point::new(middle.x + i * x, middle.y + j * y);
    vec![vec![corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1)]]
}

impl Builder<'_> {
    /// Puts its heatsink on a part whose body is at `node`, with `inner` m²K/W from there to its top. Gives the square
    /// metres of the top that it covers.
    pub(super) fn add_sink(&mut self, part: &str, body: &Body, node: u32, inner: f64) -> Option<f64> {
        let setup = self.setup;
        let at = setup.heatsinks.iter().position(|s| s.part == part)?;
        let sink = setup.heatsinks.get(at).filter(|s| s.is_complete())?;
        let down = body.side == Side::Bottom;
        let mut under = body.top_m2();
        if let SinkKind::Plates(p) = &sink.kind {
            under = under.min(p.length * p.width * 1e-6);
        }
        let value = self.add_value();
        let conduct = under / (inner + sink.pad? * 1e-4).max(1e-9);
        self.entries.extend(tied(node, value, conduct));
        if let SinkKind::Plates(p) = &sink.kind {
            let beside = combined(&base(sink, body), &body.outline, OverlayRule::Difference);
            self.shade(&beside, body.height, p.emissivity, value, down);
        }
        self.sinks[at] = Ok(Stands {
            value: value as usize,
            face: self.faces.len(),
            body: node as usize,
            conduct,
            under,
            down,
        });
        self.faces.push(Face {
            value,
            m2: 1.0,
            inner: 0.0,
            way: SINK,
        });
        Some(under)
    }
}

impl Model {
    /// What the heatsink behind a face gives to the air of the room.
    pub(super) fn sink_takes(&self, face: &Face, setup: &Setup, rise: &[f64]) -> Cooling {
        let mut all = self.sinks.iter().zip(&setup.heatsinks);
        let own = all.find_map(|(s, sink)| Some((s.as_ref().ok().filter(|s| s.value == face.value as usize)?, sink)));
        let Some((stands, sink)) = own else {
            return Cooling::default();
        };
        let each = match &sink.kind {
            SinkKind::Rated(rated) => 1.0 / rated.to_air,
            SinkKind::Plates(plates) => {
                let air = &setup.air;
                let held = Held::of(plates, air, stands.down);
                let film = air.film.map(|f| f[usize::from(stands.down)]);
                let hottest = rise[stands.value];
                // The base is cooler on average than where the part heats it.
                let (mut on_average, mut each) = (hottest, 0.0);
                for _ in 0..3 {
                    let given = given_off(plates, air, held, on_average, film);
                    each = 1.0 / (1.0 / given.max(f64::MIN_POSITIVE) + spreading(plates, stands.under, given));
                    on_average = hottest * each / given.max(f64::MIN_POSITIVE);
                }
                each
            }
        };
        Cooling { each, back: 0.0 }
    }

    /// Watts that go from a body into its heatsink.
    pub(super) fn passed_to_sink(&self, body: usize, rise: &[f64]) -> f64 {
        let own = self.sinks.iter().flatten().find(|s| s.body == body);
        own.map_or(0.0, |s| s.conduct * (rise[s.body] - rise[s.value]))
    }
}
