//! The place of everything in a window of a given size.

use std::collections::BTreeMap;

use crate::layout::{Frame, Gap, Layout, Panel, Panes, Rect, Side};

pub(crate) const TITLE: f32 = 42.;
pub(super) const STATUS: f32 = 30.;
pub(crate) const HEAD: f32 = 36.;
/// How tall the strip of layers under the board is.
pub(crate) const FOOT: f32 = 34.;
const FOLD_WIDTH: f32 = 190.;

/// Smallest share of the window the drawings keep, whatever the panels ask for.
const STAGE_MIN: f32 = 300.;
const PANES_MIN: f32 = 140.;

impl Layout {
    /// Places everything. `natural` gives the height that fits a panel's contents, for the
    /// panels that take only what they need.
    pub(crate) fn arrange(&self, (w, h): (f32, f32), panes: Panes, natural: &BTreeMap<Panel, f32>) -> Frame {
        let gap = self.gap();
        let mut frame = Frame {
            window: (w, h),
            ..Default::default()
        };
        let (top, bottom) = (TITLE, (h - STATUS).max(TITLE + 200.));
        let has = |s: Side| !self.off[s as usize] && !self.groups(s).is_empty();
        let sides = [has(Side::Left), has(Side::Right)];
        let mut wide = [0, 1].map(|i| if sides[i] { self.size[i] } else { 0. });
        // In a small window the sides give way before the drawings disappear.
        let spare = (w - 4. * gap - STAGE_MIN).max(0.);
        let asked = wide[0] + wide[1];
        if asked > spare && asked > 0. {
            wide = wide.map(|v| v * spare / asked);
        }
        let left = if sides[0] { gap + wide[0] } else { 0. };
        let right = if sides[1] { w - gap - wide[1] } else { w };
        let stage = Rect::new(left + gap, top, right - left - 2. * gap, bottom - top);
        frame
            .gaps
            .push((Gap::Side(Side::Left), Rect::new(left, top, gap, stage.h)));
        let right_gap = Rect::new(right - gap, top, gap, stage.h);
        frame.gaps.push((Gap::Side(Side::Right), right_gap));
        if sides[0] {
            let area = Rect::new(gap, top, wide[0], stage.h);
            self.column(Side::Left, area, natural, &mut frame);
        }
        if sides[1] {
            let area = Rect::new(right, top, wide[1], stage.h);
            self.column(Side::Right, area, natural, &mut frame);
        }

        frame.bar = Rect::new(stage.x, top, stage.w, HEAD);
        let mut area = Rect::new(stage.x, top + HEAD, stage.w, stage.h - HEAD);
        frame.stage = area;
        if has(Side::Bottom) {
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

    /// Whether a panel takes the height of its contents rather than a share.
    fn fits(&self, panel: Panel) -> bool {
        panel == Panel::Layers && !self.grow.contains_key(&panel)
    }

    /// How much of what is left a panel takes against the others beside it. The part browser holds much more than the
    /// rest of a side.
    fn weight(&self, panel: Panel, usual: f32) -> f32 {
        let usual = if panel == Panel::Library { 2.6 } else { usual };
        self.grow.get(&panel).copied().unwrap_or(usual)
    }

    fn column(&self, side: Side, area: Rect, natural: &BTreeMap<Panel, f32>, frame: &mut Frame) {
        let groups = self.groups(side);
        let gap = self.gap();
        let fronts: Vec<Panel> = groups.iter().map(|g| self.front_of(g)).collect();
        let open = |p: &Panel| !self.fold.contains(p);
        let folded = fronts.iter().filter(|p| !open(p)).count() as f32 * HEAD;
        let room = (area.h - gap * (fronts.len() as f32 - 1.) - folded).max(0.);
        let count = fronts.iter().filter(|p| open(p)).count() as f32;
        let least = (room / count.max(1.)).min(132.);

        let mut heights: Vec<f32> = fronts
            .iter()
            .map(|p| {
                if !open(p) {
                    HEAD
                } else {
                    natural.get(p).copied().unwrap_or(300.).max(least)
                }
            })
            .collect();
        let fit: Vec<usize> = (0..fronts.len())
            .filter(|&i| open(&fronts[i]) && self.fits(fronts[i]))
            .collect();
        let grow: Vec<usize> = (0..fronts.len())
            .filter(|&i| open(&fronts[i]) && !self.fits(fronts[i]))
            .collect();
        let asked: f32 = fit.iter().map(|&i| heights[i] - least).sum();
        let spare = (room - least * count).max(0.);
        if asked > spare {
            for &i in &fit {
                heights[i] = least + (heights[i] - least) * spare / asked;
            }
        }
        let rest = room - fit.iter().map(|&i| heights[i]).sum::<f32>();
        let weights: Vec<f32> = grow.iter().map(|&i| self.weight(fronts[i], 1.)).collect();
        for (i, v) in grow.iter().zip(shares(rest, &weights, least)) {
            heights[*i] = v;
        }

        let mut y = area.y;
        for (i, group) in groups.into_iter().enumerate() {
            if i > 0 {
                frame
                    .gaps
                    .push((Gap::Panel(fronts[i]), Rect::new(area.x, y, area.w, gap)));
                y += gap;
            }
            frame
                .panels
                .push((fronts[i], group, Rect::new(area.x, y, area.w, heights[i])));
            y += heights[i];
        }
    }

    fn row(&self, area: Rect, frame: &mut Frame) {
        let groups = self.groups(Side::Bottom);
        let gap = self.gap();
        let fronts: Vec<Panel> = groups.iter().map(|g| self.front_of(g)).collect();
        let open: Vec<bool> = fronts.iter().map(|p| !self.fold.contains(p)).collect();
        let folded = open.iter().filter(|o| !**o).count() as f32 * FOLD_WIDTH;
        let room = (area.w - gap * (fronts.len() as f32 - 1.) - folded).max(0.);
        let weight = |p: &Panel| self.weight(*p, if *p == Panel::Tables { 3. } else { 1. });
        let weights: Vec<f32> = fronts
            .iter()
            .zip(&open)
            .filter(|(_, o)| **o)
            .map(|(p, _)| weight(p))
            .collect();
        let least = (room / weights.len().max(1) as f32).min(200.);
        let mut widths = shares(room, &weights, least).into_iter();
        let mut x = area.x;
        for (i, group) in groups.into_iter().enumerate() {
            if i > 0 {
                frame
                    .gaps
                    .push((Gap::Panel(fronts[i]), Rect::new(x, area.y, gap, area.h)));
                x += gap;
            }
            let w = if open[i] {
                widths.next().unwrap_or(least)
            } else {
                FOLD_WIDTH
            };
            frame.panels.push((fronts[i], group, Rect::new(x, area.y, w, area.h)));
            x += w;
        }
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
