//! Where a panel being dragged would land, and putting it there.

use crate::layout::{DropMove, DropSpot, Frame, Layout, Panel, Rect, Side};

/// How far a side reaches into the drawings for a panel that is dragged there.
const REACH: f32 = 100.;

impl Layout {
    /// Where a panel let go at this point would land, with the area to light up. `buttons` are those at the edges,
    /// each with the panel it opens.
    pub(crate) fn spot(
        &self,
        panel: Panel,
        frame: &Frame,
        buttons: &[(Panel, Rect)],
        x: f32,
        y: f32,
    ) -> Option<DropSpot> {
        let stage = middle(frame);
        let side = if y >= stage.bottom() {
            Side::Bottom
        } else {
            let areas = self.edges(frame);
            Side::ALL.into_iter().find(|s| areas[*s as usize].contains(x, y))?
        };
        if on_buttons(frame, side, x, y) {
            let places = self.buttons_by_panel(side, buttons);
            if !places.is_empty() {
                return self.spot_between(panel, side, &places, first_after(side, &places, x, y));
            }
        }
        let fronts = self.fronts(side).into_iter();
        let places: Vec<(Panel, Rect)> = fronts.filter_map(|q| Some((q, frame.panel(q)?))).collect();
        let mine = self.group_of(panel);
        let alone = places.len() == 1 && mine.len() == 1 && places[0].0 == panel;
        if places.is_empty() || alone {
            return Some(self.spot_on_empty_side(panel, side, stage));
        }
        let over_header = |r: &Rect| x > r.x && x < r.right() && y > r.y + 6. && y < r.y + 40.;
        if let Some((other, rect)) = places.iter().find(|(q, r)| !mine.contains(q) && over_header(r)) {
            return Some(DropSpot {
                rect: *rect,
                join: true,
                go: DropMove::Join(*other),
            });
        }
        self.spot_between(panel, side, &places, first_after(side, &places, x, y))
    }

    /// The part of the window that takes a panel to each side, buttons and open panels included.
    pub(crate) fn edges(&self, frame: &Frame) -> [Rect; 3] {
        let (stage, gap) = (middle(frame), self.gap());
        let low = frame.panels.iter().filter(|(q, ..)| self.side_of(*q) == Side::Bottom);
        let deep = low.map(|(.., r)| r.h).fold(110f32, f32::max);
        let (left, right) = (stage.x + REACH, stage.right() - REACH);
        [
            Rect::new(gap, stage.y, left - gap, stage.h),
            Rect::new(right, stage.y, frame.window.0 - gap - right, stage.h),
            Rect::new(left, stage.bottom() - deep, right - left, deep),
        ]
    }

    /// Where the buttons of each panel of a side are. The tables have several.
    fn buttons_by_panel(&self, side: Side, buttons: &[(Panel, Rect)]) -> Vec<(Panel, Rect)> {
        let mut places: Vec<(Panel, Rect)> = vec![];
        for (panel, rect) in buttons.iter().filter(|(panel, _)| self.side_of(*panel) == side) {
            match places.last_mut() {
                Some((last, whole)) if last == panel => {
                    let (right, bottom) = (whole.right().max(rect.right()), whole.bottom().max(rect.bottom()));
                    (whole.w, whole.h) = (right - whole.x, bottom - whole.y);
                }
                _ => places.push((*panel, *rect)),
            }
        }
        places
    }

    fn spot_on_empty_side(&self, panel: Panel, side: Side, stage: Rect) -> DropSpot {
        let rect = match side {
            Side::Left => Rect::new(stage.x, stage.y, 220., stage.h),
            Side::Right => Rect::new(stage.right() - 220., stage.y, 220., stage.h),
            Side::Bottom => Rect::new(stage.x, stage.bottom() - 180., stage.w, 180.),
        };
        let go = if self.side_of(panel) == side {
            DropMove::Stay
        } else {
            DropMove::To(side, usize::MAX)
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

/// Everything between the left and right sides, from the toolbar down.
fn middle(frame: &Frame) -> Rect {
    let bar = frame.bar;
    Rect::new(bar.x, bar.y, bar.w, bar.h + frame.stage.h)
}

/// Whether a point is among the buttons of a side and not on its panels. Those of the bottom are in the status bar.
fn on_buttons(frame: &Frame, side: Side, x: f32, y: f32) -> bool {
    match side {
        Side::Left => x < frame.strips[0].right(),
        Side::Right => frame.strips[1].w > 0. && x > frame.strips[1].x,
        Side::Bottom => y >= middle(frame).bottom(),
    }
}

/// The first thing along a side whose middle lies beyond a point.
fn first_after(side: Side, places: &[(Panel, Rect)], x: f32, y: f32) -> Option<usize> {
    places.iter().position(|(_, r)| match side {
        Side::Bottom => x < r.x + r.w / 2.,
        Side::Left | Side::Right => y < r.y + r.h / 2.,
    })
}
