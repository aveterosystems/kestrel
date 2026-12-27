//! Where a symbol that is there already has room for one pin more.

use ecad_model::*;

use super::{
    drawing,
    pin::{Known, Side},
    sides::Sides,
};

const STEP: Nm = 2_540_000;

/// What a unit has by now.
pub(super) struct Room<'a> {
    pub body: Rect,
    pub all: &'a [PinDef],
    /// Between the edge of the body and the names in it, if they are shown.
    pub offset: Option<Nm>,
}

impl Room<'_> {
    /// The pin at the free place that is nearest to the middle of its side, a step or more from every other pin. A side
    /// where its name would run into others is left for one where it doesn't, unless another than the usual was asked for.
    pub(super) fn place(&self, known: &Known, length: Nm) -> Option<PinDef> {
        let usual = usual_side(known);
        let asked = known.side.unwrap_or(usual);
        let others = [Side::Left, Side::Right, Side::Top, Side::Bottom];
        let others = others.into_iter().filter(|_| asked == usual);
        let on = |side| self.free(side, known, length);
        std::iter::once(asked)
            .chain(others)
            .find_map(|side| on(side).find(|pin| self.is_legible(pin)))
            .or_else(|| on(asked).next())
    }

    fn free<'a>(&'a self, side: Side, known: &'a Known, length: Nm) -> impl Iterator<Item = PinDef> + 'a {
        let body = self.body;
        let (least, most) = match side {
            Side::Top | Side::Bottom => (body.min.x, body.max.x),
            Side::Left | Side::Right => (body.min.y, body.max.y),
        };
        let middle = (least + most) / 2 / STEP * STEP;
        let steps = (0..=(most - least) / STEP).flat_map(move |n| [middle + n * STEP, middle - n * STEP]);
        let on_edge = steps.filter(move |along| *along > least && *along < most);
        let places = on_edge.map(move |along| match side {
            Side::Top => (Point::new(along, body.min.y - length), 270.),
            Side::Bottom => (Point::new(along, body.max.y + length), 90.),
            Side::Left => (Point::new(body.min.x - length, along), 0.),
            Side::Right => (Point::new(body.max.x + length, along), 180.),
        });
        let near = |a: Point, b: Point| (a.x - b.x).abs() < STEP && (a.y - b.y).abs() < STEP;
        places
            .filter(move |(at, _)| !self.all.iter().any(|other| near(*at, other.at)))
            .map(move |(at, angle)| drawing::pin(known, at, angle, length))
    }

    /// Whether the name of a pin keeps clear of those that are there.
    fn is_legible(&self, pin: &PinDef) -> bool {
        // Without an offset the names are over their pins, outside of the body.
        let Some(offset) = self.offset.filter(|offset| *offset > 0) else {
            return true;
        };
        let own = name_box(pin, offset);
        let mut others = self.all.iter().filter_map(|other| name_box(other, offset));
        own.is_none_or(|own| !others.any(|other| own.intersects(&other)))
    }
}

/// What the name of a pin covers, if it is shown.
fn name_box(pin: &PinDef, offset: Nm) -> Option<Rect> {
    let width = drawing::name_width(&pin.name, pin.name_size);
    let is_shown = pin.visible && width > 0;
    let (sin, cos) = pin.angle.to_radians().sin_cos();
    let inwards = |by: Nm| Point::new(pin.at.x + (by as f64 * cos) as Nm, pin.at.y - (by as f64 * sin) as Nm);
    let start = pin.length + offset;
    is_shown.then(|| {
        let line = Rect::around([inwards(start), inwards(start + width)]);
        // Letters are a bit more than their size with their line, and need some room between them.
        let half = pin.name_size * 3 / 4;
        match cos.abs() > 0.5 {
            true => Rect::around([
                Point::new(line.min.x, line.min.y - half),
                Point::new(line.max.x, line.max.y + half),
            ]),
            false => Rect::around([
                Point::new(line.min.x - half, line.min.y),
                Point::new(line.max.x + half, line.max.y),
            ]),
        }
    })
}

/// Where a new symbol would have it.
fn usual_side(pin: &Known) -> Side {
    let sides = Sides::new(vec![Known {
        side: None,
        ..pin.clone()
    }]);
    match () {
        () if !sides.top.is_empty() => Side::Top,
        () if !sides.right.is_empty() => Side::Right,
        () if !sides.left.is_empty() => Side::Left,
        () => Side::Bottom,
    }
}
