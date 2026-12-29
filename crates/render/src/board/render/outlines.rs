//! Outlines of what is selected.

use std::sync::Arc;

use ecad_model::*;

use super::Renderer;
use crate::{
    board::{Item, Patch, Scene, View, items::solids},
    flat::{
        marks::line,
        palette::Palette,
        prims::{Class, Ink, Prim},
    },
    geometry::{self, Solid},
    mesh::{self, Local, local},
    serial::Serial,
};

/// What the outlines were made from: what is selected and hovered, the scene, the pixel ratio and what has
/// changed since the scene was made.
pub(super) type Marked = (Arc<Vec<Item>>, Option<Item>, Serial, f32, Option<Arc<Patch>>);

impl Renderer {
    /// These change far less often than the view moves, so they are kept.
    pub(super) fn write_outlines(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: &View) {
        let from = (
            view.selected.clone(),
            // The line round whole nets takes the place of that round it.
            view.hovered.filter(|_| view.traced.is_empty()),
            scene.serial,
            view.pixel_ratio,
            view.patch.as_ref().map(|p| p.patch.clone()),
        );
        let same = |m: &Marked| {
            Arc::ptr_eq(&m.0, &from.0)
                && (m.1, m.2, m.3) == (from.1, from.2, from.3)
                && m.4.as_ref().map(Arc::as_ptr) == from.4.as_ref().map(Arc::as_ptr)
        };
        if self.marked.as_ref().is_some_and(same) {
            return;
        }
        let ratio = view.pixel_ratio;
        let board = from.4.as_ref().map_or(&scene.board, |p| &p.board);
        let mut out = vec![];
        if let Some(h) = from.1.filter(|h| !view.selected.contains(h)) {
            around(board, scene.origin, h, Palette::Ink, 2.5 * ratio, 1.2 * ratio, &mut out);
        }
        for &s in view.selected.iter() {
            around(
                board,
                scene.origin,
                s,
                Palette::Gold,
                3.0 * ratio,
                2.0 * ratio,
                &mut out,
            );
        }
        self.still.write(device, queue, &out);
        self.marked = Some(from);
    }
}

/// An outline a little way off an item.
pub(super) fn around(
    board: &Board,
    origin: Point,
    item: Item,
    colour: Palette,
    off: f32,
    width: f32,
    out: &mut Vec<Ink>,
) {
    let mut shapes = solids(board, item);
    if matches!(item, Item::Footprint(_)) {
        // A part's outline is a box, and as one it gets round corners.
        shapes = vec![Solid::upright(&item.bounds(board))];
    }
    if shapes.iter().any(|s| matches!(s, Solid::Poly(_))) {
        shapes = vec![Solid::Poly(joined(&shapes, origin))];
    }
    for s in &shapes {
        if let Solid::Poly(rings) = s {
            let edges = rings.iter().flat_map(|r| geometry::edges(r));
            edges.for_each(|(a, b)| line(a, b, origin, colour, width, 0.0, out));
        }
        out.extend(Prim::new(s, class_of(item), 0, origin).map(|prim| Ink {
            prim,
            colour: colour as u32,
            grow: off,
            line: width,
            dash: 0.0,
        }));
    }
}

/// Pads have a class of their own, as their corners may be drawn square.
pub(super) fn class_of(item: Item) -> Class {
    match item {
        Item::Pad(..) => Class::Pad,
        _ => Class::Graphic,
    }
}

/// Odd shapes are made of several, and what shows is the edge of them all together.
pub(super) fn joined(shapes: &[Solid], origin: Point) -> Polygon {
    let rings = shapes
        .iter()
        .filter_map(|s| s.outline(geometry::TOLERANCE).into_iter().next());
    let rings = mesh::join(rings.map(|r| r.iter().map(|&p| local(p, origin)).collect()));
    let back = |p: &Local| origin + Point::new(p[0] as Nm, p[1] as Nm);
    rings.iter().map(|r| r.iter().map(back).collect()).collect()
}
