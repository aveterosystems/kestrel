//! The place of everything in a window of a given size.

use crate::layout::{Frame, Gap, Layout, Panel, Panes, Rect, Side};

pub(crate) const TITLE: f32 = 42.;
pub(super) const STATUS: f32 = 30.;
pub(crate) const HEAD: f32 = 36.;
/// How tall the strip of layers under the board is.
pub(crate) const FOOT: f32 = 34.;
/// How wide the buttons at the left and right edges are.
pub(crate) const STRIP: f32 = 26.;

/// Smallest share of the window the drawings keep, whatever the panels ask for.
const STAGE_MIN: f32 = 300.;
const PANES_MIN: f32 = 140.;

impl Layout {
    /// Places everything.
    pub(crate) fn arrange(&self, (w, h): (f32, f32), panes: Panes) -> Frame {
        let gap = self.gap();
        let mut frame = Frame {
            window: (w, h),
            ..Default::default()
        };
        let (top, bottom) = (TITLE, (h - STATUS).max(TITLE + 200.));
        let sides = [self.shows(Side::Left), self.shows(Side::Right)];
        let edge = [Side::Left, Side::Right].map(|s| match self.buttons(s).is_empty() {
            true => 0.,
            false => gap + STRIP,
        });
        let mut wide = [0, 1].map(|i| if sides[i] { self.size[i] } else { 0. });
        // In a small window the sides give way before the drawings disappear.
        let spare = (w - edge[0] - edge[1] - 4. * gap - STAGE_MIN).max(0.);
        let asked = wide[0] + wide[1];
        if asked > spare && asked > 0. {
            wide = wide.map(|v| v * spare / asked);
        }
        let left = edge[0] + if sides[0] { gap + wide[0] } else { 0. };
        let right = w - edge[1] - if sides[1] { gap + wide[1] } else { 0. };
        let stage = Rect::new(left + gap, top, right - left - 2. * gap, bottom - top);
        if edge[0] > 0. {
            frame.strips[0] = Rect::new(gap, top, STRIP, stage.h);
        }
        if edge[1] > 0. {
            frame.strips[1] = Rect::new(w - gap - STRIP, top, STRIP, stage.h);
        }
        // A side that was pushed shut can be pulled open again. One with nothing open has nothing to pull.
        if !self.open_on(Side::Left).is_empty() {
            let left_gap = Rect::new(left, top, gap, stage.h);
            frame.gaps.push((Gap::Side(Side::Left), left_gap));
        }
        if !self.open_on(Side::Right).is_empty() {
            let right_gap = Rect::new(right - gap, top, gap, stage.h);
            frame.gaps.push((Gap::Side(Side::Right), right_gap));
        }
        if sides[0] {
            let area = Rect::new(left - wide[0], top, wide[0], stage.h);
            self.column(Side::Left, area, &mut frame);
        }
        if sides[1] {
            let area = Rect::new(right, top, wide[1], stage.h);
            self.column(Side::Right, area, &mut frame);
        }

        frame.bar = Rect::new(stage.x, top, stage.w, HEAD);
        let mut area = Rect::new(stage.x, top + HEAD, stage.w, stage.h - HEAD);
        frame.stage = area;
        if self.shows(Side::Bottom) {
            let high = self.size[2].min(area.h - gap - PANES_MIN).max(HEAD);
            area.h -= high + gap;
            let above = Rect::new(area.x, area.bottom(), area.w, gap);
            frame.gaps.push((Gap::Side(Side::Bottom), above));
            self.row(Rect::new(area.x, area.bottom() + gap, area.w, high), &mut frame);
        }
        self.split_panes(area, panes, &mut frame);
        frame
    }

    /// Shares the middle between the two drawings, or gives it all to one.
    fn split_panes(&self, area: Rect, panes: Panes, frame: &mut Frame) {
        let share = match panes {
            Panes::First => 1.,
            Panes::Second => 0.,
            Panes::Both => self.split,
        };
        let share = if self.swap { 1. - share } else { share };
        // Two drawings in the one panel are parted by a line, not a gap.
        let gap = if panes == Panes::Both { 1. } else { 0. };
        let (one, two, between);
        if self.stack {
            let cut = (area.h - gap) * share;
            one = Rect { h: cut, ..area };
            two = Rect::new(area.x, area.y + cut + gap, area.w, area.h - gap - cut);
            between = Rect::new(area.x, area.y + cut, area.w, gap);
        } else {
            let cut = (area.w - gap) * share;
            one = Rect { w: cut, ..area };
            two = Rect::new(area.x + cut + gap, area.y, area.w - gap - cut, area.h);
            between = Rect::new(area.x + cut, area.y, gap, area.h);
        }
        frame.panes = if self.swap { [two, one] } else { [one, two] };
        if panes == Panes::Both {
            frame.gaps.push((Gap::Split, between));
        }
    }

    pub(crate) fn gap(&self) -> f32 {
        if self.compact { 4. } else { 6. }
    }

    /// How much of what is left a panel takes against the others beside it.
    fn weight(&self, panel: Panel, usual: f32) -> f32 {
        self.grow.get(&panel).copied().unwrap_or(usual)
    }

    fn column(&self, side: Side, area: Rect, frame: &mut Frame) {
        let open = self.open_groups(side);
        let gap = self.gap();
        let count = open.len() as f32;
        let room = (area.h - gap * (count - 1.)).max(0.);
        let least = (room / count.max(1.)).min(132.);
        let weights: Vec<f32> = open.iter().map(|(p, _)| self.weight(*p, usual_height(*p))).collect();
        let mut y = area.y;
        for (i, ((front, group), high)) in open.into_iter().zip(shares(room, &weights, least)).enumerate() {
            if i > 0 {
                frame.gaps.push((Gap::Panel(front), Rect::new(area.x, y, area.w, gap)));
                y += gap;
            }
            frame.panels.push((front, group, Rect::new(area.x, y, area.w, high)));
            y += high;
        }
    }

    fn row(&self, area: Rect, frame: &mut Frame) {
        let open = self.open_groups(Side::Bottom);
        let gap = self.gap();
        let count = open.len() as f32;
        let room = (area.w - gap * (count - 1.)).max(0.);
        let least = (room / count.max(1.)).min(200.);
        let usual = |p: Panel| if p == Panel::Tables { 3. } else { 1. };
        let weights: Vec<f32> = open.iter().map(|(p, _)| self.weight(*p, usual(*p))).collect();
        let mut x = area.x;
        for (i, ((front, group), wide)) in open.into_iter().zip(shares(room, &weights, least)).enumerate() {
            if i > 0 {
                frame.gaps.push((Gap::Panel(front), Rect::new(x, area.y, gap, area.h)));
                x += gap;
            }
            frame.panels.push((front, group, Rect::new(x, area.y, wide, area.h)));
            x += wide;
        }
    }
}

/// How much of a column a panel takes against the others until its edge is dragged. Versions has a chart, a list and
/// figures below each other, and Assistant whole answers to read.
fn usual_height(panel: Panel) -> f32 {
    match panel {
        Panel::Versions | Panel::Assistant => 2.,
        _ => 1.,
    }
}

/// Splits a length by weight, with nothing under `least`.
fn shares(total: f32, weights: &[f32], least: f32) -> Vec<f32> {
    let mut out = vec![None; weights.len()];
    loop {
        let fixed: f32 = out.iter().flatten().sum();
        let free: f32 = weights
            .iter()
            .zip(&out)
            .filter(|(_, o)| o.is_none())
            .map(|(w, _)| w)
            .sum();
        let unit = (total - fixed) / free;
        let Some(i) = (0..out.len()).find(|&i| out[i].is_none() && weights[i] * unit < least) else {
            return weights.iter().zip(out).map(|(w, o)| o.unwrap_or(w * unit)).collect();
        };
        out[i] = Some(least);
    }
}
