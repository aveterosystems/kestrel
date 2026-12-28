//! Pin 1 of parts that fit two ways round, and the polarity of diodes and capacitors, where the footprint doesn't show
//! them. KiCad's library convention asks footprints for it, F5.1, but not all follow that.

use ecad_model::{Footprint, LayerKind, Point, Rect, ShapeKind};

use super::{Marking, MarkingAbout, MarkingKind};
use crate::circuit::{Circuit, Sort};

/// Drawings are this exact.
const NEAR: f64 = 50_000.0;

impl Circuit<'_> {
    pub(super) fn mark(&self, part: usize) -> Option<Marking> {
        let footprint = &self.board.footprints[part];
        let (words, number) = self.marked_pin(part)?;
        let pads: Vec<Point> = footprint.pads.iter().map(|pad| pad.at).collect();
        // Pads that only fit one way round, and any drawing that isn't the same upside down, say it already.
        let middle = middle(&pads)?;
        let is_plain = is_same_turned(&pads, middle) && is_same_turned(&self.drawn_points(footprint), middle);
        is_plain.then(|| Marking {
            kind: MarkingKind::Mark,
            about: MarkingAbout::Pin(part, number),
            words: words.into(),
        })
    }

    /// What marks which way round a part goes, and the pad it stands at.
    fn marked_pin(&self, part: usize) -> Option<(&'static str, std::sync::Arc<str>)> {
        let pins = &self.part(part).pins;
        let numbered = |name: &str| {
            pins.iter()
                .find(|pin| *pin.number == *name)
                .map(|pin| pin.number.clone())
        };
        match self.sort(part) {
            Sort::Led | Sort::Diode => {
                let cathode = pins.iter().find(|pin| pin.name == "K")?;
                Some(("K", cathode.number.clone()))
            }
            Sort::Capacitor if self.part(part).about.contains("polarized") => Some(("+", numbered("1")?)),
            Sort::Chip | Sort::Connector | Sort::Protector if pins.len() > 2 => {
                Some(("1", numbered("1").or_else(|| numbered("A1"))?))
            }
            _ => None,
        }
    }

    /// The points of what a footprint has on the silkscreen.
    fn drawn_points(&self, footprint: &Footprint) -> Vec<Point> {
        let is_silk = |layer: ecad_model::LayerId| {
            let layer = self.board.layers.get(layer.0 as usize);
            layer.is_some_and(|layer| layer.kind == LayerKind::Silk)
        };
        let mut points = Vec::new();
        for shape in footprint.shapes.iter().filter(|shape| is_silk(shape.layer)) {
            match shape.kind {
                ShapeKind::Circle { centre, radius } => {
                    points.extend([Point::new(radius, 0), Point::new(-radius, 0)].map(|by| centre + by));
                }
                _ => shape.kind.clone().each_point(|at| points.push(*at)),
            }
        }
        // Those that only stand for a reference or a value say nothing.
        let texts = footprint
            .texts
            .iter()
            .filter(|text| is_silk(text.layer) && !text.text.contains("${"));
        points.extend(texts.map(|text| text.at));
        points
    }
}

fn middle(points: &[Point]) -> Option<Point> {
    let Rect { min, max } = Rect::around(points.iter().copied());
    (points.len() > 1).then(|| Point::new((min.x + max.x) / 2, (min.y + max.y) / 2))
}

/// Whether points look the same upside down.
fn is_same_turned(points: &[Point], about: Point) -> bool {
    let turned = |at: &Point| Point::new(2 * about.x - at.x, 2 * about.y - at.y);
    let is_there = |at: Point| points.iter().any(|other| other.distance(at) <= NEAR);
    points.iter().all(|at| is_there(turned(at)))
}
