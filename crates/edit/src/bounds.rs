//! The boxes round items.

use ecad_model::*;

use crate::item::Item;

/// How far a line that stands in for a curve may be from it.
const CURVE: Nm = 1_000;

/// The box round boxes.
pub fn around(boxes: impl IntoIterator<Item = Rect>) -> Rect {
    boxes.into_iter().fold(Rect::EMPTY, Rect::union)
}

/// The box items are aligned by. For a part it goes round its pads and drawings and not its texts, as in KiCad.
pub fn body(board: &Board, item: Item) -> Rect {
    match item {
        Item::Track(n) => track(&board.tracks[n as usize]),
        Item::Via(n) => {
            let via = &board.vias[n as usize];
            Rect::around([via.at]).grown(via.widest() / 2)
        }
        Item::Zone(n) => zone(&board.zones[n as usize]),
        Item::Footprint(n) => part(&board.footprints[n as usize]),
        Item::Shape(n) => shape(&board.shapes[n as usize], &Placement::default()),
        Item::Text(n) => text(&board.texts[n as usize], &Placement::default(), 0),
        Item::Property(f, _) => item
            .property(board)
            .map_or(Rect::EMPTY, |t| text(t, &board.footprints[f as usize].place, 0)),
    }
}

/// The place of an item that is put on the grid when it is dragged.
pub fn grip(board: &Board, item: Item) -> Point {
    let first = |rings: &Polygon| rings.first().and_then(|r| r.first()).copied();
    match item {
        Item::Track(n) => match board.tracks[n as usize].shape {
            TrackShape::Line { start, .. } => start,
            TrackShape::Arc(arc) => arc.start,
        },
        Item::Via(n) => board.vias[n as usize].at,
        Item::Zone(n) => first(&board.zones[n as usize].outline).unwrap_or_default(),
        Item::Footprint(n) => board.footprints[n as usize].place.at,
        Item::Shape(n) => match &board.shapes[n as usize].kind {
            ShapeKind::Line { start, .. } => *start,
            ShapeKind::Arc(arc) => arc.start,
            ShapeKind::Circle { centre, .. } => *centre,
            ShapeKind::Rect { a, .. } => *a,
            ShapeKind::Polygon(rings) => first(rings).unwrap_or_default(),
            ShapeKind::Bezier(points) => points[0],
        },
        Item::Text(n) => board.texts[n as usize].at,
        Item::Property(f, _) => {
            let place = &board.footprints[f as usize].place;
            item.property(board).map_or(place.at, |t| place.apply(t.at))
        }
    }
}

/// The box round everything an item draws, texts included.
pub(crate) fn reach(board: &Board, item: Item) -> Rect {
    let Item::Footprint(n) = item else {
        return body(board, item);
    };
    let f = &board.footprints[n as usize];
    // A text such as `${REFERENCE}` is longer or shorter than it is written.
    let longest = f.properties.iter().map(|p| p.value.chars().count()).max().unwrap_or(0);
    let drawn = f.properties.iter().filter_map(|p| p.text.as_ref()).chain(&f.texts);
    let texts = drawn.map(|t| text(t, &f.place, if t.text.contains("${") { longest } else { 0 }));
    around(texts).union(part(f))
}

fn track(t: &Track) -> Rect {
    let line = match t.shape {
        TrackShape::Line { start, end } => Rect::around([start, end]),
        TrackShape::Arc(arc) => Rect::around(arc.flatten(CURVE)),
    };
    line.grown(t.width / 2)
}

fn zone(z: &Zone) -> Rect {
    let fills = z.fills.iter().flat_map(|f| &f.outline);
    Rect::around(z.outline.iter().flatten().chain(fills).copied())
}

fn part(f: &Footprint) -> Rect {
    let looks = f.pads.iter().flat_map(|p| p.looks(p.layers));
    let pads = looks.map(|(_, p)| pad(&p, &f.place));
    let shapes = f.shapes.iter().map(|s| shape(s, &f.place));
    let zones = f.zones.iter().map(|z| zone(z));
    let all = around(pads.chain(shapes).chain(zones));
    if all.is_empty() {
        Rect::around([f.place.at])
    } else {
        all
    }
}

/// The box round a drawing whose own place is `place`.
fn shape(s: &Shape, place: &Placement) -> Rect {
    let corners = match &s.kind {
        ShapeKind::Line { start, end } => vec![*start, *end],
        ShapeKind::Arc(arc) => arc.flatten(CURVE),
        ShapeKind::Circle { centre, radius } => {
            return Rect::around([place.apply(*centre)]).grown(radius + s.width / 2);
        }
        ShapeKind::Rect { a, b, .. } => vec![*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)],
        ShapeKind::Polygon(rings) => rings.concat(),
        ShapeKind::Bezier(points) => (0..=32).map(|n| on_curve(points, n as f64 / 32.0)).collect(),
    };
    Rect::around(corners.into_iter().map(|p| place.apply(p))).grown(s.width / 2)
}

fn on_curve(p: &[Point; 4], t: f64) -> Point {
    let u = 1.0 - t;
    let share = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    let sum = |of: fn(&Point) -> Nm| p.iter().zip(share).map(|(p, s)| of(p) as f64 * s).sum::<f64>();
    Point::new(sum(|p| p.x).round() as Nm, sum(|p| p.y).round() as Nm)
}

fn pad(p: &Pad, place: &Placement) -> Rect {
    let own = Placement {
        at: place.apply(p.at),
        angle: p.angle,
    };
    let (w, h) = p.size;
    let round = match p.shape {
        PadShape::Circle | PadShape::Oval => w.min(h) / 2,
        PadShape::RoundRect { ratio } => (w.min(h) as f64 * ratio) as Nm,
        _ => 0,
    };
    let (w, h) = (if p.shape == PadShape::Circle { w.min(h) } else { w }, h);
    let mut copper = turned_box(p.offset, (w - 2 * round, h - 2 * round), &own).grown(round);
    if let PadShape::Trapezoid { delta } = p.shape {
        // One end of each side goes out by half the difference and the other end in.
        let (w, h) = (w + delta.y.abs(), h + delta.x.abs());
        copper = turned_box(p.offset, (w, h), &own);
    }
    if let PadShape::Custom { parts, .. } = &p.shape {
        copper = copper.union(around(parts.iter().map(|s| shape(s, &own))));
    }
    copper.union(p.drill.map_or(Rect::EMPTY, |size| turned_box(Point::ZERO, size, &own)))
}

/// The upright box round a box of this size.
fn turned_box(centre: Point, (w, h): (Nm, Nm), place: &Placement) -> Rect {
    let corners = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
    Rect::around(corners.map(|(x, y)| place.apply(centre + Point::new(x * w / 2, y * h / 2))))
}

/// The box round a text, which may turn out as long as `least` letters.
///
/// shortcut: every letter is as wide as the text's size, measure the strokes when aligning texts by their
/// edges has to be exact.
fn text(t: &Text, place: &Placement, least: usize) -> Rect {
    if let Some(outlines) = &t.outlines {
        return Rect::around(outlines.iter().flatten().flatten().map(|&p| place.apply(p)));
    }
    let letters = t.text.lines().map(|l| l.chars().count()).max().unwrap_or(0).max(least);
    let lines = t.text.lines().count().max(1);
    let (w, h) = (t.style.size.0 * letters as Nm, t.style.size.1 * 8 / 5 * lines as Nm);
    let toward = if t.style.mirrored { -1 } else { 1 };
    let x = match t.style.h {
        HAlign::Left => w / 2 * toward,
        HAlign::Centre => 0,
        HAlign::Right => -w / 2 * toward,
    };
    let y = match t.style.v {
        VAlign::Top => h / 2,
        VAlign::Middle => 0,
        VAlign::Bottom => -h / 2,
    };
    let own = Placement {
        at: place.apply(t.at),
        angle: t.angle,
    };
    turned_box(Point::new(x, y), (w, h), &own)
}
