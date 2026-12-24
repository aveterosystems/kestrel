//! Where a panel being dragged would land, and putting it there.

use crate::layout::{DropMove, DropSpot, Frame, Layout, Panel, Rect, Side};

impl Layout {
    /// Where a panel let go at this point would land, with the area to light up.
    pub(crate) fn spot(&self, panel: Panel, frame: &Frame, x: f32, y: f32) -> Option<DropSpot> {
        let bar = frame.bar;
        let stage = Rect::new(bar.x, bar.y, bar.w, bar.h + frame.stage.h);
        let low = frame.panels.iter().filter(|(q, ..)| self.side_of(*q) == Side::Bottom);
        let deep = low.map(|(.., r)| r.h).fold(110f32, f32::max);
        let side = if x < stage.x + 50. {
            Side::Left
        } else if x > stage.right() - 50. {
            Side::Right
        } else if y > stage.bottom() - deep {
            Side::Bottom
        } else {
            return None;
        };
        let fronts = self.fronts(side);
        let mine = self.group_of(panel);
        let alone = fronts.len() == 1 && mine.len() == 1 && fronts[0] == panel;
        if self.off[side as usize] || fronts.is_empty() || alone {
            return Some(self.spot_on_empty_side(panel, side, stage, frame.window.0));
        }
        let places: Vec<(Panel, Rect)> = fronts.iter().filter_map(|q| Some((*q, frame.panel(*q)?))).collect();
        let over_header = |r: &Rect| x > r.x && x < r.right() && y > r.y + 6. && y < r.y + 40.;
        if let Some((other, rect)) = places.iter().find(|(q, r)| !mine.contains(q) && over_header(r)) {
            return Some(DropSpot {
                rect: *rect,
                join: true,
                go: DropMove::Join(*other),
            });
        }
        let before = places.iter().position(|(_, r)| match side {
            Side::Bottom => x < r.x + r.w / 2.,
            Side::Left | Side::Right => y < r.y + r.h / 2.,
        });
        self.spot_between(panel, side, &places, before)
    }

    fn spot_on_empty_side(&self, panel: Panel, side: Side, stage: Rect, window: f32) -> DropSpot {
        let gap = self.gap();
        let rect = match side {
            Side::Left => Rect::new(gap, stage.y, 220., stage.h),
            Side::Right => Rect::new(window - 220. - gap, stage.y, 220., stage.h),
            Side::Bottom => Rect::new(stage.x, stage.bottom() - 180., stage.w, 180.),
        };
        let go = if self.side_of(panel) == side {
            DropMove::Stay
        } else {
            DropMove::To(side, 0)
        };
        DropSpot { rect, join: false, go }
    }

    /// Before one of the panels on a side, or after them all. There is none where the panel already is.
    fn spot_between(
        &self,
        panel: Panel,
        side: Side,
        places: &[(Panel, Rect)],
        before: Option<usize>,
    ) -> Option<DropSpot> {
        let mine = self.group_of(panel);
        let i = before.unwrap_or(places.len());
        let now = places.iter().position(|(q, _)| mine.contains(q));
        if mine.len() == 1 && now.is_some_and(|now| i == now || i == now + 1) {
            return None;
        }
        let last = places.last()?.1;
        let next = before.map(|i| places[i].1);
        let rect = if side == Side::Bottom {
            Rect::new(next.map_or(last.right(), |r| r.x) - 5., last.y, 5., last.h)
        } else {
            Rect::new(last.x, next.map_or(last.bottom(), |r| r.y) - 5., last.w, 5.)
        };
        // Counted without the panel being carried, as it leaves its place first.
        let rest: Vec<Panel> = self.zones[side as usize]
            .iter()
            .copied()
            .filter(|q| *q != panel)
            .collect();
        let next = before.and_then(|i| self.group_of(places[i].0).into_iter().find(|q| *q != panel));
        let index = next
            .and_then(|next| rest.iter().position(|q| *q == next))
            .unwrap_or(rest.len());
        Some(DropSpot {
            rect,
            join: false,
            go: DropMove::To(side, index),
        })
    }

    pub(crate) fn apply(&mut self, panel: Panel, go: DropMove) {
        match go {
            DropMove::To(side, i) => self.move_to(panel, side, i),
            DropMove::Join(to) => self.join(panel, to),
            DropMove::Stay => {}
        }
    }
}
