//! Taking a dimension to the pointer, and working out where its text stands and what it says.
//!
//! Ported from `updateText` in KiCad's `pcbnew/pcb_dimension.cpp` and `DrawDimension` in
//! `pcbnew/tools/drawing_tool.cpp`.
//! Copyright (C) 2011 Wayne Stambaugh. Copyright (C) 2014-2017 CERN. Copyright (C) 2020 CERN.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::*;

use crate::drawing::{crossbar, resized};
use crate::value::words;

/// How many arrows long the way is from the bend of a leader to where its text begins.
const TO_TEXT: Nm = 2;

/// Takes the second measured place somewhere. A text without a place of its own goes with it.
pub fn end_at(dimension: &mut Dimension, to: Point) {
    let to = match dimension.kind {
        DimensionKind::Centre => straightened(dimension.start, to),
        _ => to,
    };
    let bend = knee(dimension);
    dimension.end = to;
    let way = to - dimension.start;
    if let DimensionKind::Orthogonal { is_upright } = &mut dimension.kind {
        *is_upright = way.x.abs() < way.y.abs();
    }
    let by = knee(dimension) - bend;
    if let (DimensionKind::Radial { .. } | DimensionKind::Leader { .. }, Some(text)) =
        (dimension.kind, &mut dimension.text)
    {
        text.at = text.at + by;
    }
}

/// Puts the text of a leader or radius to the side of its bend that it points to. `own` is as with [`settle`].
pub fn text_beside(dimension: &mut Dimension, own: DimensionUnit) {
    let says = words(dimension, own);
    let half = dimension
        .text
        .as_ref()
        .map_or(0, |text| ecad_text::width(&says, &text.style) as Nm / 2);
    let away = TO_TEXT * dimension.style.arrow + half;
    let away = if dimension.end.x < dimension.start.x {
        -away
    } else {
        away
    };
    let at = knee(dimension) + Point::new(away, 0);
    if let Some(text) = &mut dimension.text {
        text.at = at;
    }
}

/// Takes the crossbar to the pointer. One across or upright changes to the other beside the box of what it measures.
pub fn crossbar_to(dimension: &mut Dimension, pointer: Point) {
    let (start, end) = (dimension.start, dimension.end);
    match &mut dimension.kind {
        DimensionKind::Orthogonal { is_upright } => {
            let around = Rect::around([start, end]);
            if !around.contains(pointer) {
                *is_upright = is_beside(&around, pointer);
            }
            let from = pointer - start;
            dimension.height = if *is_upright { from.x } else { from.y };
        }
        DimensionKind::Aligned => {
            let (along, to) = (end - start, pointer - end);
            let length = Point::ZERO.distance(along);
            let square = to.y as f64 * along.x as f64 - to.x as f64 * along.y as f64;
            dimension.height = (square / length.max(1.0)).round() as Nm;
        }
        _ => {}
    }
}

/// Whether a place is to the left or right of a box, and not above or below it.
fn is_beside(around: &Rect, at: Point) -> bool {
    let Rect { min, max } = *around;
    if min.x == max.x || min.y == max.y {
        return min.x == max.x;
    }
    match (at.x > min.x && at.x < max.x, at.y > min.y && at.y < max.y) {
        (true, _) => false,
        (_, true) => true,
        _ => {
            let from = at - Point::new((min.x + max.x) / 2, (min.y + max.y) / 2);
            from.y.abs() < from.x.abs()
        }
    }
}

/// Works out what the text says, where it stands and how it is turned. `own` is the unit of whoever looks at it.
pub fn settle(dimension: &mut Dimension, own: DimensionUnit) {
    let says = words(dimension, own);
    let place = match dimension.kind {
        DimensionKind::Aligned | DimensionKind::Orthogonal { .. } => beside_crossbar(dimension),
        _ => None,
    };
    let along = match dimension.kind {
        DimensionKind::Radial { .. } => dimension.text.as_ref().map(|text| text.at - knee(dimension)),
        DimensionKind::Aligned | DimensionKind::Orthogonal { .. } => {
            let (_, bar) = crossbar(dimension);
            Some(bar.1 - bar.0)
        }
        _ => None,
    };
    let is_radial = matches!(dimension.kind, DimensionKind::Radial { .. });
    let angle = along.filter(|_| dimension.is_aligned).map(readable);
    // As many digits as a file has, and never minus zero.
    let angle = angle.map(|angle| if is_radial { angle.round() } else { (angle * 1e7).round() / 1e7 } + 0.0);
    let Some(text) = &mut dimension.text else { return };
    if *text.text != *says {
        text.text = says.into();
        text.outlines = None;
    }
    text.at = place.unwrap_or(text.at);
    text.angle = angle.unwrap_or(text.angle);
}

/// `None` where the text was put somewhere.
fn beside_crossbar(dimension: &Dimension) -> Option<Point> {
    let (_, bar) = crossbar(dimension);
    let half = Point::new((bar.1.x - bar.0.x) / 2, (bar.1.y - bar.0.y) / 2);
    let middle = bar.0 + half;
    match dimension.text_place {
        TextPlace::Free => None,
        TextPlace::Inline => Some(middle),
        TextPlace::Outside => {
            let style = &dimension.text.as_ref()?.style;
            let away = ecad_text::pen(style) + style.size.1;
            // Above a crossbar, and to the left of one that is upright.
            let is_back = if half.x == 0 { half.y > 0 } else { half.x < 0 };
            let up = half.rotated(if is_back { -90.0 } else { 90.0 });
            Some(middle + resized(up, away as f64))
        }
    }
}

/// The angle of a text along a line, never upside down.
fn readable(along: Point) -> f64 {
    let angle = (-(along.y as f64).atan2(along.x as f64).to_degrees()).rem_euclid(360.0);
    if angle > 90.0 && angle <= 270.0 {
        (angle - 180.0).rem_euclid(360.0)
    } else {
        angle
    }
}

/// Where the line of a radius or a leader bends towards its text.
pub(crate) fn knee(dimension: &Dimension) -> Point {
    match dimension.kind {
        DimensionKind::Radial { on } => dimension.end + resized(dimension.end - dimension.start, on as f64),
        _ => dimension.end,
    }
}

/// The nearest place across, down or at 45°.
fn straightened(from: Point, to: Point) -> Point {
    let way = to - from;
    let (across, down) = (way.x.abs(), way.y.abs());
    let long = across.max(down);
    if 2 * across.min(down) < long {
        return match across > down {
            true => Point::new(to.x, from.y),
            false => Point::new(from.x, to.y),
        };
    }
    from + Point::new(long * way.x.signum(), long * way.y.signum())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
