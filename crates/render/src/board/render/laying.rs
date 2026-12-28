//! Copper that is being laid, the room it asks for, and what is in its way.

use ecad_model::*;

use super::outlines::{around, joined};
use crate::{
    board::{View, items::solids},
    flat::{
        marks::line,
        net_colours::net_bits,
        palette::{Palette, VIAS},
        prims::{Class, Ink, Prim},
    },
    geometry::{self, Solid},
};

/// Adds all of it, the lowest first. `board` is the one that the numbers of things in the way are of.
pub(super) fn draw(board: &Board, origin: Point, view: &View, out: &mut Vec<Ink>) {
    let Some(laying) = &view.laying else { return };
    let ratio = view.pixel_ratio;
    let pixels = |length: Nm| (length as f64 * view.camera.scale) as f32;
    let wrong = laying.in_the_way.iter().map(|&thing| (thing, Palette::Error));
    let holding = laying.held_by.iter().map(|&thing| (thing, Palette::Gold));
    for ((item, gap), colour) in wrong.chain(holding) {
        around(board, origin, item, colour, 0.0, 2.0 * ratio, out);
        // A border does not grow, and would only be drawn twice.
        let grows = !solids(board, item).iter().any(|s| matches!(s, Solid::Poly(_)));
        if gap > 0 && grows {
            around(board, origin, item, colour, pixels(gap), ratio, out);
        }
    }
    let disc = |via: &Via, across: Nm| Solid::disc(via.at, across as f64 / 2.0);
    let tracks: Vec<(Solid, &Track)> = laying
        .tracks
        .iter()
        .flat_map(|t| geometry::track(t).into_iter().map(move |solid| (solid, t)))
        .collect();
    if laying.gap > 0 {
        let wide = |solid: &Solid| grown(solid, laying.gap as f64);
        let rings = laying.vias.iter().map(|via| wide(&disc(via, via.size)));
        let all: Vec<Solid> = tracks.iter().map(|(solid, _)| wide(solid)).chain(rings).collect();
        let colour = if laying.in_the_way.is_empty() {
            Palette::Gold
        } else {
            Palette::Error
        };
        for ring in joined(&all, origin) {
            geometry::edges(&ring).for_each(|(a, b)| line(a, b, origin, colour, ratio, 0.0, out));
        }
    }
    let is_coloured = view.on_copper().is_some();
    let mut fill = |solid: &Solid, colour: usize, net: NetId| {
        out.extend(Prim::new(solid, Class::Graphic, 0, origin).map(|mut prim| {
            prim.bits |= if is_coloured { net_bits(net) } else { 0 };
            Ink {
                prim,
                colour: colour as u32,
                ..Default::default()
            }
        }));
    };
    tracks
        .iter()
        .for_each(|(solid, track)| fill(solid, track.layer.0 as usize, track.net));
    for via in &laying.vias {
        fill(&disc(via, via.size), VIAS, via.net);
        fill(&disc(via, via.drill), Palette::Hole as usize, NetId::NONE);
    }
}

fn grown(solid: &Solid, by: f64) -> Solid {
    let mut grown = solid.clone();
    if let Solid::Line { r, .. } | Solid::Arc { r, .. } = &mut grown {
        *r += by;
    }
    grown
}
