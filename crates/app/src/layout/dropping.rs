//! Where a panel being dragged would land, and putting it there.

use crate::layout::{DropMove, DropSpot, Frame, Layout, Panel, Rect, Side};

impl Layout {
    /// Where a panel let go at this point would land, with the area to light up.
    pub fn spot(&self, panel: Panel, frame: &Frame, x: f32, y: f32) -> Option<DropSpot> {
        let st = Rect::new(frame.bar.x, frame.bar.y, frame.bar.w, frame.bar.h + frame.stage.h);
        let low = frame.panels.iter().filter(|(q, ..)| self.side_of(*q) == Side::Bottom);
        let deep = low.map(|(.., r)| r.h).fold(110f32, f32::max);
        let side = if x < st.x + 50. {
            Side::Left
        } else if x > st.right() - 50. {
            Side::Right
        } else if y > st.bottom() - deep {
            Side::Bottom
        } else {
            return None;
        };
        let row = side == Side::Bottom;
        let on = self.fronts(side);
        let mine = self.group_of(panel);
        let alone = on.len() == 1 && mine.len() == 1 && on[0] == panel;
        if self.off[side as usize] || on.is_empty() || alone {
            let gap = self.gap();
            let rect = match side {
                Side::Left => Rect::new(gap, st.y, 220., st.h),
                Side::Right => Rect::new(frame.window.0 - 220. - gap, st.y, 220., st.h),
                Side::Bottom => Rect::new(st.x, st.bottom() - 180., st.w, 180.),
            };
            let go = if self.side_of(panel) == side {
                DropMove::Stay
            } else {
                DropMove::To(side, 0)
            };
            return Some(DropSpot { rect, join: false, go });
        }
        let rects: Vec<(Panel, Rect)> = on.iter().filter_map(|q| Some((*q, frame.panel(*q)?))).collect();
        if let Some((q, r)) = rects
            .iter()
            .find(|(q, r)| !mine.contains(q) && x > r.x && x < r.right() && y > r.y + 6. && y < r.y + 40.)
        {
            return Some(DropSpot {
                rect: *r,
                join: true,
                go: DropMove::Join(*q),
            });
        }
        let k = rects
            .iter()
            .position(|(_, r)| if row { x < r.x + r.w / 2. } else { y < r.y + r.h / 2. });
        let i = k.unwrap_or(rects.len());
        let me = rects.iter().position(|(q, _)| mine.contains(q));
        if mine.len() == 1 && me.is_some_and(|m| i == m || i == m + 1) {
            return None;
        }
        let last = rects.last()?.1;
        let at = k.map(|k| rects[k].1);
        let rect = if row {
            Rect::new(at.map_or(last.right(), |r| r.x) - 5., last.y, 5., last.h)
        } else {
            Rect::new(last.x, at.map_or(last.bottom(), |r| r.y) - 5., last.w, 5.)
        };
        // Counted without the panel being carried, as it leaves its place first.
        let rest: Vec<Panel> = self.zones[side as usize]
            .iter()
            .copied()
            .filter(|q| *q != panel)
            .collect();
        let before = k.and_then(|k| self.group_of(rects[k].0).into_iter().find(|q| *q != panel));
        let index = before
            .and_then(|b| rest.iter().position(|q| *q == b))
            .unwrap_or(rest.len());
        Some(DropSpot {
            rect,
            join: false,
            go: DropMove::To(side, index),
        })
    }

    pub fn apply(&mut self, panel: Panel, go: DropMove) {
        match go {
            DropMove::To(side, i) => self.move_to(panel, side, i),
            DropMove::Join(to) => self.join(panel, to),
            DropMove::Stay => {}
        }
    }
}
