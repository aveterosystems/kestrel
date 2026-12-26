//! What is selected or under the pointer. A wire has a dashed line along it with a square at each end, and everything
//! else a dashed box round it with a square at each corner. The colour of a net stays in view under both.

use ecad_model::*;
use ecad_nets::Item;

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
const SQUARE: f64 = 2.5;
const SQUARE_IN_LINE: f64 = 1.0 / 7.0;
const DASH: f32 = 3.5;

pub(super) fn outlines(scene: &SheetScene, view: &SheetView, out: &mut Vec<Ink>) {
    let ratio = view.pixel_ratio;
    if let Some(h) = view.hovered.filter(|h| !view.selected.contains(h)) {
        for (a, b) in along(scene, h).unwrap_or_else(|| around(scene, h)) {
            line(a, b, scene.origin, Palette::Faint, 1.2 * ratio, 0.0, out);
        }
    }
    let mut squares = vec![];
    for &item in view.selected.iter() {
        let on_line = along(scene, item);
        // Ground under the dashes on a wire, so they show on one of any colour.
        let (ground, gold) = if on_line.is_some() { (2.5, 1.5) } else { (0.0, 1.0) };
        let lines = on_line.unwrap_or_else(|| around(scene, item));
        for &(a, b) in &lines {
            if ground > 0.0 {
                line(a, b, scene.origin, Palette::Ground, ground * ratio, 0.0, out);
            }
            line(a, b, scene.origin, Palette::Gold, gold * ratio, DASH * ratio, out);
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
    for (colour, half) in [(Palette::Ground, half * 1.4), (Palette::Gold, half)] {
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
