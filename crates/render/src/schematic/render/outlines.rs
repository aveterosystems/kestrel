//! Outlines of what is selected or under the pointer.

use ecad_model::*;
use ecad_nets::Item;

use crate::{
    flat::{
        palette::Palette,
        prims::{Class, Ink, Prim},
    },
    geometry::Solid,
    schematic::{SheetScene, SheetView},
};

/// How far a box stays off what is in it, and the radius of its corners.
const OFF: Nm = 600_000;
const ROUND: f64 = 3e5;

pub(super) fn outlines(scene: &SheetScene, view: &SheetView, out: &mut Vec<Ink>) {
    if let Some(h) = view.hovered.filter(|h| !view.selected.contains(h)) {
        around(scene, h, Palette::Faint, 1.2, view.pixel_ratio, out);
    }
    for &s in view.selected.iter() {
        around(scene, s, Palette::Gold, 2.0, view.pixel_ratio, out);
    }
}

fn around(scene: &SheetScene, item: Item, colour: Palette, width: f32, ratio: f32, out: &mut Vec<Ink>) {
    let thin = matches!(
        item,
        Item::Wire(_) | Item::Pin(..) | Item::BusEntry(_) | Item::Junction(_) | Item::Shape(_)
    );
    let mut draw = |solid: &Solid| {
        out.extend(Prim::new(solid, Class::Graphic, 0, scene.origin).map(|prim| Ink {
            prim,
            colour: colour as u32,
            grow: if thin { 3.0 * ratio } else { 0.0 },
            line: width * ratio,
            dash: 0.0,
        }));
    };
    if thin {
        scene.hits_of(item).iter().for_each(|h| draw(&h.1));
        return;
    }
    let area = scene.item_bounds(item);
    if !area.is_empty() {
        let mut solid = Solid::upright(&area.grown(OFF));
        if let Solid::Box { r, .. } = &mut solid {
            *r = ROUND;
        }
        draw(&solid);
    }
}
