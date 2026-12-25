//! What the line of sight meets: parts, the faces of the board, its sides and the cut.

use ecad_model::*;
use glam::{DAffine3, DVec3};

use super::{Found, Look};
use crate::{
    board::{Item, LayerMode},
    three::render::block_place,
};

impl Look<'_> {
    pub(super) fn parts(&self, found: &mut Vec<Found>) {
        let shapes = self.gpu.shapes();
        let parts = &self.scene.flat.board.footprints;
        let mut has = vec![false; parts.len()];
        let mut meet = |i: usize, shape, to: &DAffine3| {
            // Those that are not placed are not there, or see-through.
            if parts.get(i).is_some_and(|f| f.flags.do_not_fit) {
                return;
            }
            let below = parts.get(i).is_some_and(|f| f.side == Side::Bottom);
            let lift = self.moved[if below { self.moved.len() - 1 } else { 0 }];
            let to = DAffine3::from_translation(DVec3::new(0.0, 0.0, lift)) * *to;
            let far = self.ray.shape(shape, &to, |p| self.kept(p));
            found.extend(far.map(|t| (t, Some(Item::Footprint(i as u32)))));
        };
        for p in &self.scene.placed {
            if let Some(Some(shape)) = shapes.get(p.model as usize) {
                has[p.part as usize] = true;
                meet(p.part as usize, &shape.shape, &p.to);
            }
        }
        for i in (0..has.len()).filter(|i| self.view.blocks && !has[*i]) {
            if let Some(to) = block_place(self.scene, i as u32) {
                meet(i, &self.gpu.block.shape, &to);
            }
        }
    }

    /// The layers of a board that is pulled apart, or the only one that shows.
    /// Glass lies between them, so copper further down wins over what is not copper further up.
    pub(super) fn sheets(&self) -> Option<Found> {
        let mut planes = self.planes();
        planes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let item = |(t, layer): (f64, LayerId)| {
            let p = self.here(t)?;
            Some((t, self.flat([layer].into_iter().collect(), p, self.tolerance)))
        };
        let found: Vec<Found> = planes.into_iter().filter_map(item).collect();
        let is_thin = |f: &&Found| {
            f.1.is_some_and(|i| !matches!(i, Item::Zone(_) | Item::PartZone(..) | Item::Footprint(_)))
        };
        let any = || found.iter().find(|f| f.1.is_some()).or(found.first());
        found.iter().find(is_thin).or_else(any).copied()
    }

    /// How far it is to each layer that shows.
    fn planes(&self) -> Vec<(f64, LayerId)> {
        let (stack, view) = (&self.scene.stack, self.view);
        let only = view.mode == LayerMode::Only;
        let shows = |l: LayerId| {
            if only {
                l == view.active
            } else {
                view.visible.contains(l)
            }
        };
        let copper = stack.copper.iter().enumerate().filter(|(_, l)| shows(**l));
        let height = |i: usize| stack.copper_at(i)[0] + self.moved[i];
        let planes: Vec<_> = copper
            .filter_map(|(i, l)| Some((self.ray.to(2, height(i))?, *l)))
            .collect();
        if !only || !planes.is_empty() {
            return planes;
        }
        let layer = self.scene.flat.board.layers.get(view.active.0 as usize);
        let below = layer.is_some_and(|l| l.side == Side::Bottom);
        let far = self.ray.to(2, stack.faces()[below as usize]);
        far.map(|t| (t, view.active)).into_iter().collect()
    }

    /// The face of the whole board that looks at the viewer.
    pub(super) fn outside(&self) -> Option<Found> {
        let below = self.ray.way.z > 0.0;
        let t = self.ray.to(2, self.scene.stack.faces()[below as usize])?;
        let p = self.here(t)?;
        let side = if below { Side::Bottom } else { Side::Top };
        let layers = &self.scene.flat.board.layers;
        let outer = |l: &LayerId| layers.get(l.0 as usize).is_some_and(|k| k.side == side);
        let layers = self.view.visible.iter().filter(outer).collect();
        Some((t, self.flat(layers, p, self.tolerance)))
    }

    /// The sides of the whole board.
    pub(super) fn sides(&self, found: &mut Vec<Found>) {
        let [top, bottom] = self.scene.stack.faces();
        // Each stretch is two triangles, whose first two corners are its ends.
        for w in self.scene.walls.as_chunks::<6>().0 {
            let [a, b] = [w[0].at, w[1].at].map(|p| DVec3::new(p[0] as f64, p[1] as f64, 0.0));
            let along = b - a;
            let out = DVec3::new(along.y, -along.x, 0.0);
            let t = (a - self.ray.from).dot(out) / self.ray.way.dot(out);
            let p = self.ray.at(t);
            let s = (p - a).dot(along) / along.length_squared();
            if t > 0.0 && (0.0..=1.0).contains(&s) && (bottom..=top).contains(&p.z) && self.kept(p) {
                found.push((t, None));
            }
        }
    }

    pub(super) fn cut_face(&self) -> Option<Found> {
        let saw = self.saw?;
        let t = self.ray.to(saw.across(), saw.at)?;
        let item = self.section(self.ray.at(t))?;
        self.here(t).map(|_| (t, item))
    }

    /// A place on the board in the line of sight, unless it is beside the board or cut away. Holes are left aside.
    fn here(&self, t: f64) -> Option<DVec3> {
        let p = self.ray.at(t);
        let (points, indices) = &self.scene.face;
        let [x, y] = [p.x as f32, p.y as f32];
        let on = |t: &[u32; 3]| {
            let c = t.map(|i| points[i as usize]);
            let side = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
            let s = [side(c[0], c[1]), side(c[1], c[2]), side(c[2], c[0])];
            s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
        };
        (self.kept(p) && indices.as_chunks::<3>().0.iter().any(on)).then_some(p)
    }
}
