//! What is selected or under the pointer. A selected wire stays the line it is, with fine dashes in the middle of it and
//! a square at each end. Everything else gets a dashed box with a square at each corner.

use ecad_model::*;
use ecad_nets::{Item, Net};

use crate::{
    flat::{
        marks::line,
        palette::Palette,
        prims::{Class, Ink, Prim},
    },
    geometry::{self, Solid},
    schematic::{SheetScene, SheetView},
};

/// How far a box stays off what is in it.
const OFF: Nm = 600_000;
/// Half a square, in pixels, and the most of it in the shortest line that has one. Squares stay apart from far away.
const SQUARE: f64 = 3.0;
const SQUARE_IN_LINE: f64 = 1.0 / 5.0;
/// The least a selected wire is wide, in pixels, which leaves some of it on both sides of the dashes.
const WIRE: f64 = 3.0;
/// How long the dashes in a wire and round a box are, in pixels.
const IN_WIRE: f32 = 3.0;
const ROUND_BOX: f32 = 2.0;
/// How wide the net under the pointer is, in pixels, and what is added to that in nanometres on either side.
const NET: f32 = 1.8;
const NET_LEAST: f32 = 100_000.0;

/// The selected wires in their own colours, to go under the marks.
pub(super) fn wires(scene: &SheetScene, view: &SheetView) -> Vec<Ink> {
    let least = WIRE / 2.0 * f64::from(view.pixel_ratio) / view.camera.scale;
    let ink = |colour: u32, solid: &Solid| {
        let &Solid::Line { a, b, r } = solid else { return None };
        let solid = Solid::Line { a, b, r: r.max(least) };
        let prim = Prim::new(&solid, Class::Graphic, 0, scene.origin)?;
        Some(Ink {
            prim,
            colour,
            ..Default::default()
        })
    };
    let coloured = view
        .selected
        .iter()
        .filter_map(|&item| Some((item, scene.wire_colour(item)?)));
    coloured
        .flat_map(|(item, colour)| scene.hits_of(item).iter().filter_map(move |hit| ink(colour, &hit.1)))
        .collect()
}

pub(super) fn outlines(scene: &SheetScene, view: &SheetView, out: &mut Vec<Ink>) {
    let ratio = view.pixel_ratio;
    let is_lit = |net: &Net| view.light.as_ref().is_some_and(|light| light.nets.contains(net));
    let traced = view.traced.filter(|net| !is_lit(net));
    for (a, b) in traced.map_or(vec![], |net| scene.lines_of(net)) {
        line(a, b, scene.origin, Palette::Ink, NET * ratio, 0.0, out);
        // As thick as wires are from near by.
        out.last_mut().into_iter().for_each(|ink| ink.prim.r = NET_LEAST);
    }
    // What is on the net stands out with it.
    let is_part = |item: Item| traced.is_some() && along(scene, item).is_some();
    if let Some(h) = view.hovered.filter(|h| !view.selected.contains(h) && !is_part(*h)) {
        for (a, b) in along(scene, h).unwrap_or_else(|| around(scene, h)) {
            line(a, b, scene.origin, Palette::Faint, 1.2 * ratio, 0.0, out);
        }
    }
    let mut squares = vec![];
    for &item in view.selected.iter() {
        let lines = along(scene, item).unwrap_or_else(|| around(scene, item));
        let (colour, dash) = match scene.wire_colour(item) {
            Some(_) => (Palette::Ground, IN_WIRE),
            None => (Palette::Gold, ROUND_BOX),
        };
        for &(a, b) in &lines {
            line(a, b, scene.origin, colour, ratio, dash * ratio, out);
        }
        let shortest = lines.iter().map(|(a, b)| a.distance(*b)).filter(|long| *long > 0.0);
        let most = SQUARE_IN_LINE * shortest.fold(f64::INFINITY, f64::min);
        squares.extend(lines.iter().flat_map(|&(a, b)| [(a, most), (b, most)]));
    }
    // Pieces of wire that meet share a square, the smaller of the two.
    squares.sort_unstable_by(|a, b| (a.0.x, a.0.y).cmp(&(b.0.x, b.0.y)).then(a.1.total_cmp(&b.1)));
    squares.dedup_by_key(|square| square.0);
    let pixels = f64::from(ratio) / view.camera.scale;
    for (at, most) in squares {
        square(at, (SQUARE * pixels).min(most), scene.origin, out);
    }
}

fn square(c: Point, half: f64, origin: Point, out: &mut Vec<Ink>) {
    for (colour, half) in [(Palette::Ink, half), (Palette::Gold, half * 0.72)] {
        let solid = Solid::Box {
            c,
            half: (half, half),
            r: 0.0,
            angle: 0.0,
        };
        out.extend(Prim::new(&solid, Class::Graphic, 0, origin).map(|prim| Ink {
            prim,
            colour: colour as u32,
            ..Default::default()
        }));
    }
}

/// The lines of a wire, or of a drawing that is only lines.
fn along(scene: &SheetScene, item: Item) -> Option<Vec<(Point, Point)>> {
    let has_lines = matches!(
        item,
        Item::Wire(_) | Item::Pin(..) | Item::BusEntry(_) | Item::Junction(_) | Item::Shape(_)
    );
    let ends = |solid: &Solid| match *solid {
        Solid::Line { a, b, .. } => Some((a, b)),
        _ => None,
    };
    let hits = scene.hits_of(item).iter().map(|hit| ends(&hit.1));
    hits.collect::<Option<_>>().filter(|_| has_lines)
}

/// The sides of a box round anything else.
fn around(scene: &SheetScene, item: Item) -> Vec<(Point, Point)> {
    let area = scene.item_bounds(item);
    if area.is_empty() {
        return vec![];
    }
    geometry::edges(&geometry::corners(&area.grown(OFF))).collect()
}
