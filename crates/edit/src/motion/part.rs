//! Parts, whose insides are relative to their place.
//!
//! Ported from `FOOTPRINT::Flip` in KiCad's `pcbnew/footprint.cpp` and `PAD::Flip` in `pcbnew/pad.cpp`.
//! Copyright (C) 2017 Jean-Pierre Charras. Copyright The KiCad Developers, see AUTHORS.txt for
//! contributors. GPL-3.0-or-later.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;

use super::looks::{swap_looks, turn_machining_over};
use super::text::{move_outlines, turn_over, turn_reading};
use super::{Motion, Sides, half_turn, move_shape, move_zone, tidy};

/// A part of a board as it is with its middle at another place, on the side it is on.
pub fn part_at(board: &Board, part: &Footprint, place: Placement) -> Footprint {
    let (mut part, sides) = (part.clone(), Sides::of(board));
    let (about, angle) = (part.place.at, place.angle - part.place.angle);
    if angle != 0. {
        move_part(&mut part, &board.free_texts, Motion::Turn { about, angle }, &sides);
    }
    move_part(&mut part, &board.free_texts, Motion::Shift(place.at - about), &sides);
    part
}

/// Moves a part with everything in it. `free` are the texts that need not stay readable.
pub(crate) fn move_part(f: &mut Footprint, free: &HashSet<u32>, motion: Motion, sides: &Sides) {
    f.place.at = motion.point(f.place.at);
    for zone in &mut f.zones {
        move_zone(Arc::make_mut(zone), motion, sides);
    }
    if matches!(motion, Motion::Shift(_)) {
        return;
    }
    let texts = f
        .properties
        .iter_mut()
        .filter_map(|p| p.text.as_mut())
        .chain(&mut f.texts)
        .chain(&mut f.private.texts);
    for t in texts {
        let free = t.src.is_some_and(|n| free.contains(&n));
        turn_reading(t, free, motion);
        if motion.is_over() {
            t.at = turned_over(t.at);
            move_outlines(t, turned_over);
        }
        turn_over(t, motion, sides);
    }
    if !motion.is_over() {
        f.place.angle = half_turn(motion.angle(f.place.angle));
        for pad in &mut f.pads {
            pad.angle = tidy(motion.angle(pad.angle)).rem_euclid(360.0);
        }
        return;
    }
    // KiCad turns a part over its level line and then by half a turn, so inside it only y changes sign.
    f.place.angle = half_turn(180.0 - f.place.angle);
    f.side = match f.side {
        Side::Top => Side::Bottom,
        Side::Bottom => Side::Top,
        Side::Inner => Side::Inner,
    };
    f.pads.iter_mut().for_each(|p| turn_pad_over(p, sides));
    let shapes = f.shapes.iter_mut().chain(&mut f.private.shapes);
    shapes.for_each(|s| turn_shape_over(s, sides));
    f.private.layers = motion.layers(f.private.layers, sides);
}

/// A place in a part, once the part is on the other side.
fn turned_over(p: Point) -> Point {
    Point::new(p.x, -p.y)
}

fn turn_shape_over(s: &mut Shape, sides: &Sides) {
    move_shape(s, Motion::Over(Point::ZERO), sides);
    move_shape(
        s,
        Motion::Turn {
            about: Point::ZERO,
            angle: 180.0,
        },
        sides,
    );
}

fn turn_pad_over(p: &mut Pad, sides: &Sides) {
    p.at = turned_over(p.at);
    p.angle = tidy(180.0 - p.angle).rem_euclid(360.0);
    p.layers = p.layers.iter().map(|l| sides.opposite(l)).collect();
    let others = p.others.iter_mut().map(|look| (&mut look.shape, &mut look.offset));
    for (shape, offset) in others.chain([(&mut p.shape, &mut p.offset)]) {
        *offset = turned_over(*offset);
        turn_pad_shape_over(shape, sides);
    }
    swap_looks(p, sides);
    turn_machining_over(&mut p.machining, sides);
}

fn turn_pad_shape_over(shape: &mut PadShape, sides: &Sides) {
    match shape {
        PadShape::Trapezoid { delta } => *delta = turned_over(*delta),
        PadShape::Chamfered { corners, .. } => corners.reverse(),
        PadShape::Custom { parts, .. } => parts.iter_mut().for_each(|s| {
            let layer = s.layer;
            turn_shape_over(s, sides);
            s.layer = layer;
        }),
        PadShape::Circle | PadShape::Rect | PadShape::Oval | PadShape::RoundRect { .. } => {}
    }
}
