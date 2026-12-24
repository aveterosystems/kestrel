//! What is under the pointer, and where on its surface.

use ecad_model::*;
use glam::{DAffine3, DVec3};

use crate::{
    scene::Item,
    three::{
        render::{GpuScene, block_place},
        scene::Scene,
        shape::Shape,
        stack::Sheet,
        view::{Axis, View},
    },
    view::{self, LayerMode},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// `None` is the board itself.
    pub item: Option<Item>,
    /// In nanometres, x and y as on the board and z up from the middle of it, where [`Camera`](super::Camera) has it too.
    pub at: [f64; 3],
}

/// The line of sight in millimetres from the scene's origin.
struct Ray {
    from: DVec3,
    way: DVec3,
}

impl Ray {
    fn at(&self, t: f64) -> DVec3 {
        self.from + self.way * t
    }

    /// How far it is to where one coordinate has a value.
    fn to(&self, axis: usize, value: f64) -> Option<f64> {
        let t = (value - self.from[axis]) / self.way[axis];
        (self.way[axis].abs() > 1e-12 && t > 0.0).then_some(t)
    }

    /// Where it goes into and out of a box.
    fn through(&self, min: DVec3, max: DVec3) -> Option<(f64, f64)> {
        let (a, b) = ((min - self.from) / self.way, (max - self.from) / self.way);
        // Along a side it is not a number, and `min` and `max` pass over that.
        let (near, far) = (a.min(b).max_element(), a.max(b).min_element());
        (near <= far && far > 0.0).then_some((near, far))
    }
}

/// What the cut leaves standing.
struct Kept(Option<(Axis, f64, f64)>);

impl Kept {
    fn has(&self, p: DVec3) -> bool {
        self.0
            .is_none_or(|(axis, at, side)| side * (p[(axis == Axis::Y) as usize] - at) <= 1e-9)
    }
}

/// How far it is to a shape that stands somewhere.
fn part(shape: &Shape, to: &DAffine3, ray: &Ray, kept: &Kept) -> Option<f64> {
    let back = to.inverse();
    if !back.is_finite() {
        return None;
    }
    // Not made one long, so that distances stay those of the ray outside.
    let own = Ray {
        from: back.transform_point3(ray.from),
        way: back.transform_vector3(ray.way),
    };
    let grown = DVec3::splat(1e-3);
    own.through(
        DVec3::from(shape.min.map(f64::from)) - grown,
        DVec3::from(shape.max.map(f64::from)) + grown,
    )?;
    let mut best: Option<f64> = None;
    // A level that strays 20 um is as good as the finest for a pointer.
    for run in &shape.levels[1] {
        for t in shape.indices[run.start as usize..run.end as usize].as_chunks::<3>().0 {
            let p = t.map(|i| DVec3::from(shape.place(&shape.corners[i as usize]).map(f64::from)));
            let (e, f) = (p[1] - p[0], p[2] - p[0]);
            let h = own.way.cross(f);
            let det = e.dot(h);
            if det.abs() < 1e-15 {
                continue;
            }
            let s = own.from - p[0];
            let u = s.dot(h) / det;
            let q = s.cross(e);
            let v = own.way.dot(q) / det;
            let far = f.dot(q) / det;
            if u >= 0.0
                && v >= 0.0
                && u + v <= 1.0
                && far > 0.0
                && best.is_none_or(|b| far < b)
                && kept.has(ray.at(far))
            {
                best = Some(far);
            }
        }
    }
    best
}

/// Whether the board is there at a place, holes left aside.
fn on_board(scene: &Scene, p: DVec3) -> bool {
    let (points, indices) = &scene.face;
    let p = [p.x as f32, p.y as f32];
    indices.as_chunks::<3>().0.iter().any(|t| {
        let c = t.map(|i| points[i as usize]);
        let side = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let s = [side(c[0], c[1]), side(c[1], c[2]), side(c[2], c[0])];
        s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
    })
}

/// What is on some layers at a place, as in 2D. `scale` is pixels for each nanometre there.
fn flat(scene: &Scene, view: &View, layers: LayerSet, p: DVec3, scale: f64, tolerance: f64) -> Option<Item> {
    let board = &scene.flat.board;
    let o = scene.flat.origin;
    let camera = view::Camera {
        centre: [0.0; 2],
        scale,
        flipped: view.camera.axes()[2][2] < 0.0,
    };
    let mut v = view::View::new(board, camera);
    v.visible = layers;
    v.active = layers
        .iter()
        .find(|l| scene.stack.copper.contains(l))
        .or(layers.iter().next())?;
    v.mode = LayerMode::All;
    let at = Point::new(
        o.x + (p.x * MM as f64).round() as Nm,
        o.y + (p.y * MM as f64).round() as Nm,
    );
    scene.flat.pick(&v, at, tolerance).first().copied()
}

impl GpuScene {
    /// What is at a pixel. `tolerance` is how close to thin copper is close enough, in pixels.
    ///
    /// See-through parts are passed over, so that what shows through them can be picked.
    pub fn pick(&self, view: &View, pixel: [f64; 2], size: [u32; 2], tolerance: f64) -> Option<Hit> {
        let scene = &*self.scene;
        let (stack, board) = (&scene.stack, &scene.flat.board);
        let unit = MM as f64;
        let o = scene.flat.origin;
        let (from, way) = view.camera.ray(pixel, size);
        let ray = Ray {
            from: DVec3::new(from[0] - o.x as f64, from[1] - o.y as f64, from[2]) / unit,
            way: DVec3::from(way),
        };
        let only = view.mode == LayerMode::Only;
        let kept = Kept(view.cut_side().filter(|_| !only).map(|(axis, side)| {
            let at = view.cut.map_or(0, |c| c.at) - if axis == Axis::X { o.x } else { o.y };
            (axis, at as f64 / unit, side)
        }));
        let whole = !only && view.spread <= 0.0;
        let n = stack.copper.len();
        let moved = |i: usize| {
            if whole || only {
                0.0
            } else {
                ((n - 1) as f64 / 2.0 - i as f64) * view.spread / unit
            }
        };
        // Pixels for each nanometre at a place.
        let scale = |p: DVec3| {
            let there = [p.x * unit + o.x as f64, p.y * unit + o.y as f64, p.z * unit];
            view.camera.scale_at(there, size)
        };
        let mut best: Option<(f64, Option<Item>)> = None;
        let mut offer = |t: f64, item: Option<Item>| {
            if best.is_none_or(|b| t < b.0) {
                best = Some((t, item));
            }
        };

        if view.parts >= 1.0 && !only && view.light.is_none() && view.painting.is_none() {
            let shapes = self.shapes();
            let lift = |part: u32| match board.footprints.get(part as usize).map(|f| f.side) {
                Some(Side::Bottom) => moved(n.max(1) - 1),
                _ => moved(0),
            };
            let up = |part: u32| DAffine3::from_translation(DVec3::new(0.0, 0.0, lift(part)));
            let mut has = vec![false; board.footprints.len()];
            for p in &scene.placed {
                if let Some(Some(shape)) = shapes.get(p.model as usize) {
                    has[p.part as usize] = true;
                    if let Some(t) = part(&shape.shape, &(up(p.part) * p.to), &ray, &kept) {
                        offer(t, Some(Item::Footprint(p.part)));
                    }
                }
            }
            for i in (0..has.len()).filter(|i| view.blocks && !has[*i]) {
                let to = block_place(scene, i as u32);
                if let Some(t) = to.and_then(|to| part(&self.block().shape, &(up(i as u32) * to), &ray, &kept)) {
                    offer(t, Some(Item::Footprint(i as u32)));
                }
            }
        }

        let here = |t: f64| Some(ray.at(t)).filter(|p| kept.has(*p) && on_board(scene, *p));
        if !whole {
            // Glass lies between the layers, so copper further down wins over what is not copper further up.
            let mut planes: Vec<(f64, LayerId)> = vec![];
            for (i, l) in stack.copper.iter().enumerate() {
                if only && *l == view.active || !only && view.visible.contains(*l) {
                    planes.extend(ray.to(2, stack.copper_at(i)[0] + moved(i)).map(|t| (t, *l)));
                }
            }
            if only && planes.is_empty() {
                let below = board
                    .layers
                    .get(view.active.0 as usize)
                    .is_some_and(|l| l.side == Side::Bottom);
                planes.extend(ray.to(2, stack.faces()[below as usize]).map(|t| (t, view.active)));
            }
            planes.sort_by(|a, b| a.0.total_cmp(&b.0));
            let found: Vec<(f64, Option<Item>)> = planes
                .iter()
                .filter_map(|&(t, l)| {
                    let p = here(t)?;
                    Some((t, flat(scene, view, [l].into_iter().collect(), p, scale(p), tolerance)))
                })
                .collect();
            let thin = |i: &Option<Item>| {
                i.is_some_and(|i| !matches!(i, Item::Zone(_) | Item::PartZone(..) | Item::Footprint(_)))
            };
            let first = found
                .iter()
                .find(|f| thin(&f.1))
                .or(found.iter().find(|f| f.1.is_some()))
                .or(found.first());
            if let Some(&(t, item)) = first {
                offer(t, item);
            }
        } else {
            let [top, bottom] = stack.faces();
            let below = ray.way.z > 0.0;
            if let Some(t) = ray.to(2, if below { bottom } else { top })
                && let Some(p) = here(t)
            {
                let side = if below { Side::Bottom } else { Side::Top };
                let outer = |l: &LayerId| board.layers.get(l.0 as usize).is_some_and(|k| k.side == side);
                let layers: LayerSet = view.visible.iter().filter(outer).collect();
                offer(t, flat(scene, view, layers, p, scale(p), tolerance));
            }
            // The side of the board, and the face of the cut.
            for w in scene.walls.chunks(6) {
                let (a, b) = (DVec3::new(w[0].at[0] as f64, w[0].at[1] as f64, 0.0), w[1].at);
                let along = DVec3::new(b[0] as f64, b[1] as f64, 0.0) - a;
                let out = DVec3::new(along.y, -along.x, 0.0);
                let t = (a - ray.from).dot(out) / ray.way.dot(out);
                let p = ray.at(t);
                let s = (p - a).dot(along) / along.length_squared();
                if t > 0.0 && (0.0..=1.0).contains(&s) && (bottom..=top).contains(&p.z) && kept.has(p) {
                    offer(t, None);
                }
            }
        }
        if let Some((axis, at, _)) = kept.0
            && let Some(t) = ray.to((axis == Axis::Y) as usize, at)
            && let p = ray.at(t)
            && let Some(item) = section(scene, view, p, scale(p), tolerance, &moved)
            && here(t).is_some()
        {
            offer(t, item);
        }
        best.map(|(t, item)| {
            let p = ray.at(t) * unit;
            Hit {
                item,
                at: [p.x + o.x as f64, p.y + o.y as f64, p.z],
            }
        })
    }
}

/// What the face of the cut shows at a place: copper, a barrel, or the board itself. `None` where there is nothing.
fn section(
    scene: &Scene,
    view: &View,
    p: DVec3,
    scale: f64,
    tolerance: f64,
    moved: &dyn Fn(usize) -> f64,
) -> Option<Option<Item>> {
    let stack = &scene.stack;
    let mut below = 0;
    let slack = tolerance / scale / MM as f64;
    let mut inside = false;
    for s in &stack.slabs {
        if let Sheet::Copper(i) = s.sheet {
            below = i;
        }
        let by = moved(below);
        let (top, bottom) = (s.top + by, s.bottom + by);
        inside |= (bottom..=top).contains(&p.z);
        // Copper is thin, so a miss by a few pixels still counts.
        if let Sheet::Copper(i) = s.sheet
            && (bottom - slack..=top + slack).contains(&p.z)
            && view.visible.contains(stack.copper[i])
        {
            let layers = [stack.copper[i]].into_iter().collect();
            if let Some(item) = flat(scene, view, layers, p, scale, 0.0).filter(|i| !matches!(i, Item::Footprint(_))) {
                return Some(Some(item));
            }
        }
    }
    if !inside {
        return None;
    }
    // Between copper layers only barrels are left.
    let all = stack.copper.iter().copied().collect();
    let found = flat(scene, view, all, p, scale, 0.0);
    let board = &scene.flat.board;
    let at = Point::new(
        scene.flat.origin.x + (p.x * MM as f64) as Nm,
        scene.flat.origin.y + (p.y * MM as f64) as Nm,
    );
    Some(found.filter(|i| {
        match i {
            Item::Via(v) => board.vias.get(*v as usize).is_some_and(|v| {
                let d = v.at - at;
                (d.x as f64).hypot(d.y as f64) < v.drill as f64 / 2.0 + super::stack::PLATING * MM as f64
            }),
            Item::Pad(f, k) => board
                .footprints
                .get(*f as usize)
                .and_then(|f| f.pads.get(*k as usize))
                .is_some_and(|p| p.drill.is_some()),
            _ => false,
        }
    }))
}
