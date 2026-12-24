//! Texts, which are mirrored on the other side of the board and stay readable on parts.
//!
//! Ported from `Flip` and `KeepUpright` in KiCad's `pcbnew/pcb_text.cpp`.
//! Copyright (C) 2012 Jean-Pierre Charras. Copyright The KiCad Developers, see AUTHORS.txt for
//! contributors. GPL-3.0-or-later.

use std::sync::Arc;

use ecad_model::*;

use super::{Motion, Sides, tidy};

/// Moves a text of the board itself.
pub(crate) fn move_text(t: &mut Text, motion: Motion, sides: &Sides) {
    t.at = motion.point(t.at);
    t.angle = tidy(motion.angle(t.angle)).rem_euclid(360.0);
    move_outlines(t, |p| motion.point(p));
    turn_over(t, motion, sides);
}

/// Moves a text of a part that itself stays where it is. A text that is not `free` stays readable.
pub(crate) fn move_part_text(t: &mut Text, free: bool, place: &Placement, motion: Motion, sides: &Sides) {
    let point = |p: &Point| (motion.point(place.apply(*p)) - place.at).rotated(-place.angle);
    t.at = point(&t.at);
    move_outlines(t, |p| point(&p));
    turn_reading(t, free, motion);
    turn_over(t, motion, sides);
}

pub(super) fn move_outlines(t: &mut Text, point: impl Fn(Point) -> Point) {
    if let Some(outlines) = &mut t.outlines {
        let glyphs = Arc::make_mut(outlines);
        glyphs.iter_mut().flatten().flatten().for_each(|p| *p = point(*p));
    }
}

/// Gives a text of a part its new angle. Upside down, it is turned by half a turn round its own middle.
pub(super) fn turn_reading(t: &mut Text, free: bool, motion: Motion) {
    let rigid = motion.angle(t.angle);
    if free {
        t.angle = tidy(rigid).rem_euclid(360.0);
        return;
    }
    // KiCad keeps the angle from 0 to 180 and draws it from -90 to 90, which is what the model has.
    let hidden = if t.angle < 0.0 { 180.0 } else { 0.0 };
    let mut angle = tidy(rigid + hidden).rem_euclid(360.0);
    if angle >= 180.0 {
        angle -= 180.0;
        t.style.h = match t.style.h {
            HAlign::Left => HAlign::Right,
            HAlign::Centre => HAlign::Centre,
            HAlign::Right => HAlign::Left,
        };
        t.style.v = match t.style.v {
            VAlign::Top => VAlign::Bottom,
            VAlign::Middle => VAlign::Middle,
            VAlign::Bottom => VAlign::Top,
        };
    }
    t.angle = if angle > 90.0 { angle - 180.0 } else { angle };
    // The letters now run the other way, so what the file worked out for them no longer holds.
    if tidy(t.angle - rigid).rem_euclid(360.0) != 0.0 {
        t.outlines = None;
    }
}

/// Puts a text on the opposite layer when the motion turns it over.
pub(super) fn turn_over(t: &mut Text, motion: Motion, sides: &Sides) {
    if !motion.is_over() {
        return;
    }
    if sides.has_side(t.layer) {
        t.style.mirrored = !t.style.mirrored;
    } else {
        t.outlines = None;
    }
    t.layer = sides.opposite(t.layer);
}
