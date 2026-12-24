//! The place of everything in a window of a given size.

use std::collections::BTreeMap;

use crate::layout::{Frame, Gap, Layout, Panel, Panes, Rect, Side};

pub const TITLE: f32 = 42.;
pub const STATUS: f32 = 30.;
pub const HEAD: f32 = 36.;
const FOLD_WIDTH: f32 = 190.;

/// Smallest share of the window the drawings keep, whatever the panels ask for.
const STAGE_MIN: f32 = 300.;
const PANES_MIN: f32 = 140.;

impl Layout {
    /// Places everything. `natural` gives the height that fits a panel's contents, for the
    /// panels that take only what they need.
    pub fn arrange(&self, (w, h): (f32, f32), panes: Panes, natural: &BTreeMap<Panel, f32>) -> Frame {
        let g = self.gap();
        let mut f = Frame {
            window: (w, h),
            ..Default::default()
        };
        let (top, bottom) = (TITLE, (h - STATUS).max(TITLE + 200.));
        let has = |s: Side| !self.off[s as usize] && !self.groups(s).is_empty();
        let (l, r) = (has(Side::Left), has(Side::Right));
        let mut wide = [if l { self.size[0] } else { 0. }, if r { self.size[1] } else { 0. }];
        // In a small window the sides give way before the drawings disappear.
        let spare = (w - 4. * g - STAGE_MIN).max(0.);
        let asked = wide[0] + wide[1];
        if asked > spare && asked > 0. {
            wide = wide.map(|v| v * spare / asked);
        }
        let x0 = if l { g + wide[0] } else { 0. };
        let x1 = if r { w - g - wide[1] } else { w };
        let stage = Rect::new(x0 + g, top, x1 - x0 - 2. * g, bottom - top);
        f.gaps.push((Gap::Side(Side::Left), Rect::new(x0, top, g, stage.h)));
        f.gaps
            .push((Gap::Side(Side::Right), Rect::new(x1 - g, top, g, stage.h)));
        if l {
            self.column(Side::Left, Rect::new(g, top, wide[0], stage.h), natural, &mut f);
        }
        if r {
            self.column(Side::Right, Rect::new(x1, top, wide[1], stage.h), natural, &mut f);
        }

        f.bar = Rect::new(stage.x, top, stage.w, HEAD);
        let mut area = Rect::new(stage.x, top + HEAD, stage.w, stage.h - HEAD);
        if has(Side::Bottom) {
            let hb = self.size[2].min(area.h - g - PANES_MIN).max(HEAD);
            area.h -= hb + g;
            f.gaps
                .push((Gap::Side(Side::Bottom), Rect::new(area.x, area.bottom(), area.w, g)));
            self.row(Rect::new(area.x, area.bottom() + g, area.w, hb), &mut f);
        }
        f.stage = Rect {
            h: stage.h - HEAD,
            ..Rect::new(stage.x, top + HEAD, stage.w, 0.)
        };

        let share = match panes {
            Panes::First => 1.,
            Panes::Second => 0.,
            Panes::Both => self.split,
        };
        let share = if self.swap { 1. - share } else { share };
        let gap = if panes == Panes::Both { g } else { 0. };
        let cut = |len: f32| (len - gap) * share;
        let (a, b, between);
        if self.stack {
            let c = cut(area.h);
            a = Rect { h: c, ..area };
            b = Rect::new(area.x, area.y + c + gap, area.w, area.h - gap - c);
            between = Rect::new(area.x, area.y + c, area.w, gap);
        } else {
            let c = cut(area.w);
            a = Rect { w: c, ..area };
            b = Rect::new(area.x + c + gap, area.y, area.w - gap - c, area.h);
            between = Rect::new(area.x + c, area.y, gap, area.h);
        }
        f.panes = if self.swap { [b, a] } else { [a, b] };
        if panes == Panes::Both {
            f.gaps.push((Gap::Split, between));
        }
        f
    }

    pub fn gap(&self) -> f32 {
        if self.compact { 4. } else { 6. }
    }

    /// Whether a panel takes the height of its contents rather than a share.
    fn fits(&self, panel: Panel) -> bool {
        matches!(panel, Panel::Layers | Panel::Health) && !self.grow.contains_key(&panel)
    }

    fn column(&self, side: Side, z: Rect, natural: &BTreeMap<Panel, f32>, frame: &mut Frame) {
        let groups = self.groups(side);
        let gap = self.gap();
        let fronts: Vec<Panel> = groups.iter().map(|g| self.front_of(g)).collect();
        let open = |p: &Panel| !self.fold.contains(p);
        let folded = fronts.iter().filter(|p| !open(p)).count() as f32 * HEAD;
        let room = (z.h - gap * (fronts.len() as f32 - 1.) - folded).max(0.);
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
        let weights: Vec<f32> = grow
            .iter()
            .map(|&i| self.grow.get(&fronts[i]).copied().unwrap_or(1.))
            .collect();
        for (i, v) in grow.iter().zip(shares(rest, &weights, least)) {
            heights[*i] = v;
        }

        let mut y = z.y;
        for (i, group) in groups.into_iter().enumerate() {
            if i > 0 {
                frame.gaps.push((Gap::Panel(fronts[i]), Rect::new(z.x, y, z.w, gap)));
                y += gap;
            }
            frame
                .panels
                .push((fronts[i], group, Rect::new(z.x, y, z.w, heights[i])));
            y += heights[i];
        }
    }

    fn row(&self, z: Rect, frame: &mut Frame) {
        let groups = self.groups(Side::Bottom);
        let gap = self.gap();
        let fronts: Vec<Panel> = groups.iter().map(|g| self.front_of(g)).collect();
        let open: Vec<bool> = fronts.iter().map(|p| !self.fold.contains(p)).collect();
        let folded = open.iter().filter(|o| !**o).count() as f32 * FOLD_WIDTH;
        let room = (z.w - gap * (fronts.len() as f32 - 1.) - folded).max(0.);
        let weight = |p: &Panel| {
            self.grow
                .get(p)
                .copied()
                .unwrap_or(if *p == Panel::Tables { 3. } else { 1. })
        };
        let weights: Vec<f32> = fronts
            .iter()
            .zip(&open)
            .filter(|(_, o)| **o)
            .map(|(p, _)| weight(p))
            .collect();
        let least = (room / weights.len().max(1) as f32).min(200.);
        let mut widths = shares(room, &weights, least).into_iter();
        let mut x = z.x;
        for (i, group) in groups.into_iter().enumerate() {
            if i > 0 {
                frame.gaps.push((Gap::Panel(fronts[i]), Rect::new(x, z.y, gap, z.h)));
                x += gap;
            }
            let w = if open[i] {
                widths.next().unwrap_or(least)
            } else {
                FOLD_WIDTH
            };
            frame.panels.push((fronts[i], group, Rect::new(x, z.y, w, z.h)));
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
