//! The places on a board that are worth measuring from: the middles of pads and vias, the ends of tracks, and the ends,
//! corners and centres of what is drawn. Those on layers that do not show do not count.

use ecad_model::*;

/// How far off the centre of an arc may be, which is worked out from three places on it: a micrometre.
const ROUNDED: f64 = MM as f64 / 1000.;

/// The nearest of them to a place, if there is one within reach.
pub(super) fn nearest(board: &Board, seen: LayerSet, at: Point, reach: f64) -> Option<Point> {
    let mut found: Option<(f64, Point)> = None;
    let mut look_at = |place: Point| {
        let far = place.distance(at);
        // Of two that are all but the same, the first is the exact one. Centres of arcs come last, as they are rounded.
        if far <= reach && found.is_none_or(|(least, _)| far + ROUNDED < least) {
            found = Some((far, place));
        }
    };
    board.vias.iter().for_each(|via| look_at(via.at));
    for part in board.footprints.iter() {
        let pads = part
            .pads
            .iter()
            .filter(|pad| pad.layers.iter().any(|l| seen.contains(l)));
        pads.for_each(|pad| look_at(part.place.apply(pad.at)));
    }
    for track in board.tracks.iter().filter(|track| seen.contains(track.layer)) {
        let (start, end) = match track.shape {
            TrackShape::Line { start, end } => (start, end),
            TrackShape::Arc(arc) => (arc.start, arc.end),
        };
        look_at(start);
        look_at(end);
    }
    for (place, shape) in drawn(board, seen) {
        places_of(&shape.kind, &mut |at| look_at(place.apply(at)));
    }
    found.map(|found| found.1)
}

/// The radius of the circle or arc round a centre that comes nearest to `wanted`: a drawn one, a pad, a via or a hole.
pub(super) fn radius_round(board: &Board, seen: LayerSet, centre: Point, wanted: f64) -> Option<f64> {
    let is_there = |at: Point| at.distance(centre) <= ROUNDED;
    let mut all: Vec<f64> = vec![];
    for via in board.vias.iter().filter(|via| is_there(via.at)) {
        all.extend([via.size as f64 / 2., via.drill as f64 / 2.]);
    }
    for part in board.footprints.iter() {
        for pad in part.pads.iter().filter(|pad| is_there(part.place.apply(pad.at))) {
            let copper = (pad.shape == PadShape::Circle).then_some((pad.size.0, pad.size.0));
            let round = [copper, pad.drill].into_iter().flatten().filter(|(w, h)| w == h);
            all.extend(round.map(|(w, _)| w as f64 / 2.));
        }
    }
    for (place, shape) in drawn(board, seen) {
        all.extend(match &shape.kind {
            ShapeKind::Circle { centre, radius } if is_there(place.apply(*centre)) => Some(*radius as f64),
            ShapeKind::Arc(arc) => arc
                .sweep()
                .filter(|round| is_there(place.apply(centre_of(round))))
                .map(|round| round.radius),
            _ => None,
        });
    }
    all.into_iter()
        .min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))
}

/// All that is drawn and shows, with the place that its coordinates are from. The lines of dimensions are left out.
fn drawn(board: &Board, seen: LayerSet) -> impl Iterator<Item = (Placement, &Shape)> {
    let is_measure = |shape: &Shape| shape.src.is_some_and(|src| board.dimensions.contains_key(&src));
    let alone = board.shapes.iter().filter(move |shape| !is_measure(shape));
    let alone = alone.map(|shape| (Placement::default(), shape));
    let in_parts = (board.footprints.iter()).flat_map(|part| part.shapes.iter().map(|shape| (part.place, shape)));
    alone
        .chain(in_parts)
        .filter(move |(_, shape)| seen.contains(shape.layer))
}

fn places_of(kind: &ShapeKind, each: &mut impl FnMut(Point)) {
    match kind {
        ShapeKind::Line { start, end } => [*start, *end].into_iter().for_each(each),
        ShapeKind::Arc(arc) => {
            let centre = arc.sweep().map(|round| centre_of(&round));
            [arc.start, arc.end].into_iter().chain(centre).for_each(each);
        }
        ShapeKind::Circle { centre, radius } => {
            let edge = [(*radius, 0), (0, *radius), (-radius, 0), (0, -radius)];
            each(*centre);
            edge.into_iter().for_each(|(x, y)| each(*centre + Point::new(x, y)));
        }
        ShapeKind::Rect { a, b, .. } => [*a, *b, Point::new(a.x, b.y), Point::new(b.x, a.y)]
            .into_iter()
            .for_each(each),
        ShapeKind::Polygon(rings) => rings.iter().flatten().copied().for_each(each),
        ShapeKind::Bezier(points) => [points[0], points[3]].into_iter().for_each(each),
    }
}

fn centre_of(round: &Sweep) -> Point {
    Point::new(round.cx.round() as Nm, round.cy.round() as Nm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pad_counts_before_the_rounded_centre_of_an_arc_round_it() {
        let layer = LayerId(0);
        let seen: LayerSet = [layer].into_iter().collect();
        let line = |kind| Shape {
            kind,
            width: 1,
            style: LineStyle::default(),
            fill: Fill::None,
            layer,
            net: NetId::NONE,
            src: None,
        };
        let hole = Via {
            at: Point::mm(10., 10.),
            size: 3 * MM,
            drill: 2 * MM,
            ..Via::default()
        };
        let at = |x: i64, y: i64| hole.at + Point::new(x, y);
        // Its centre is a few nanometres to the right of the hole.
        let arc = Arc3 {
            start: at(5 - 2 * MM, 0),
            mid: at(5, 2 * MM),
            end: at(5 + 2 * MM, 0),
        };
        let board = Board {
            vias: std::sync::Arc::new(vec![hole.clone()]),
            shapes: std::sync::Arc::new(vec![line(ShapeKind::Arc(arc))]),
            ..Board::default()
        };
        assert_eq!(nearest(&board, seen, at(400_000, 0), 500_000.), Some(hole.at));
        assert_eq!(nearest(&board, seen, at(600_000, 0), 500_000.), None);
        assert_eq!(nearest(&board, seen, at(2 * MM, 9), 500_000.), Some(arc.end));
        // The hole, the pad and the arc are all round one centre.
        let radius = |wanted| radius_round(&board, seen, hole.at, wanted).map(|r| r.round() as Nm);
        assert_eq!(
            [0.9e6, 1.4e6, 9e6].map(radius),
            [Some(MM), Some(3 * MM / 2), Some(2 * MM)]
        );
        assert_eq!(radius_round(&board, LayerSet::default(), at(MM, 0), 1.), None);
        // What does not show is not landed on.
        assert_eq!(nearest(&board, LayerSet::default(), at(2 * MM, 9), 500_000.), None);
    }
}
