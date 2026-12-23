//! Where every panel sits, and what happens when one is moved, folded or resized.
//! Plain numbers in and out, so all of it is tested without a window.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::settings::{take, take_list};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Panel {
    Layers,
    Browse,
    Props,
    Health,
    History,
    Tables,
}

impl Panel {
    pub const ALL: [Self; 6] = [
        Self::Layers,
        Self::Browse,
        Self::Props,
        Self::Health,
        Self::History,
        Self::Tables,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Layers => "Layers",
            Self::Browse => "Nets and parts",
            Self::Props => "Properties",
            Self::Health => "Health",
            Self::History => "History",
            Self::Tables => "Tables",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    Bottom,
}

impl Side {
    pub const ALL: [Self; 3] = [Self::Left, Self::Right, Self::Bottom];

    pub fn name(self) -> &'static str {
        ["left", "right", "bottom"][self as usize]
    }
}

/// The tables that can fill the Tables panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dock {
    Drc,
    Erc,
    Nets,
    Rules,
    Parts,
    Tracks,
    Stack,
    Vias,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x > self.x && x < self.right() && y > self.y && y < self.bottom()
    }
    pub fn mix(&self, to: &Self, t: f32) -> Self {
        let f = |a: f32, b: f32| a + (b - a) * t;
        Self::new(f(self.x, to.x), f(self.y, to.y), f(self.w, to.w), f(self.h, to.h))
    }
}

pub const TITLE: f32 = 42.;
pub const STATUS: f32 = 30.;
pub const HEAD: f32 = 36.;
const FOLD_WIDTH: f32 = 190.;
/// Smallest share of the window the drawings keep, whatever the panels ask for.
const STAGE_MIN: f32 = 300.;
const PANES_MIN: f32 = 140.;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Layout {
    pub zones: [Vec<Panel>; 3],
    /// Panels that share a spot with the one before them, as tabs.
    pub tabs: BTreeSet<Panel>,
    pub front: Vec<Panel>,
    pub hidden: BTreeSet<Panel>,
    pub fold: BTreeSet<Panel>,
    pub grow: BTreeMap<Panel, f32>,
    pub size: [f32; 3],
    pub off: [bool; 3],
    pub split: f32,
    pub stack: bool,
    pub swap: bool,
    pub compact: bool,
    /// The table on show. The Tables panel is there while one is.
    pub dock: Option<Dock>,
    /// The left drawing is the board in 3D, not its schematic.
    pub twin: bool,
    pub hidden_tools: BTreeSet<String>,
    pub tool_names: bool,
}

impl Default for Layout {
    fn default() -> Self {
        use Panel::*;
        Self {
            zones: [vec![Layers, Browse, Health], vec![Props, History], vec![Tables]],
            tabs: [Health].into(),
            front: vec![],
            hidden: [Health, History].into(),
            fold: BTreeSet::new(),
            grow: BTreeMap::new(),
            size: [236., 304., 246.],
            off: [false; 3],
            split: 0.5,
            stack: false,
            swap: false,
            compact: false,
            dock: None,
            twin: false,
            hidden_tools: BTreeSet::new(),
            tool_names: false,
        }
    }
}

pub const BUILT_IN: [&str; 4] = ["Standard", "Routing", "Review", "Focus"];

pub fn built_in(name: &str) -> Layout {
    use Panel::*;
    let base = Layout::default();
    match name {
        "Routing" => Layout {
            tabs: BTreeSet::new(),
            zones: [vec![Layers, Props], vec![Health, Browse, History], vec![Tables]],
            hidden: [Health, Browse, History].into(),
            ..base
        },
        "Review" => Layout {
            tabs: BTreeSet::new(),
            zones: [vec![Health, Layers, Browse], vec![Props, History], vec![Tables]],
            hidden: [Browse].into(),
            dock: Some(Dock::Drc),
            ..base
        },
        "Focus" => Layout {
            off: [true, true, false],
            ..base
        },
        _ => base,
    }
}

/// A gap between two things, dragged to resize them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gap {
    Side(Side),
    /// Above this panel, or to its left in the bottom row.
    Panel(Panel),
    Split,
}

/// Where everything goes for one window size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// The front panel of each spot, with the tabs it shares the spot with.
    pub panels: Vec<(Panel, Vec<Panel>, Rect)>,
    pub gaps: Vec<(Gap, Rect)>,
    pub bar: Rect,
    /// Everything between the left and right sides, below the toolbar.
    pub stage: Rect,
    /// The left or upper drawing, and the board.
    pub panes: [Rect; 2],
    pub window: (f32, f32),
}

impl Frame {
    pub fn panel(&self, p: Panel) -> Option<Rect> {
        self.panels.iter().find(|(q, ..)| *q == p).map(|(.., r)| *r)
    }
}

/// Which of the two drawings a view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panes {
    First,
    Both,
    Second,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    To(Side, usize),
    Join(Panel),
    Stay,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    pub rect: Rect,
    pub join: bool,
    pub go: Move,
}

impl Layout {
    /// Reads a saved layout, keeping what makes sense and filling in the rest, so an older or
    /// damaged one still opens.
    pub fn read(v: &Value) -> Self {
        let mut l = Self::default();
        if let Some(zones) = v.get("zones").and_then(Value::as_array) {
            l.zones = Default::default();
            for (to, from) in l.zones.iter_mut().zip(zones) {
                take_list(from, to);
            }
        }
        let mut set = |key: &str, to: &mut BTreeSet<Panel>| {
            if let Some(list) = v.get(key) {
                let mut found = vec![];
                take_list(list, &mut found);
                *to = found.into_iter().collect();
            }
        };
        set("tabs", &mut l.tabs);
        set("hidden", &mut l.hidden);
        set("fold", &mut l.fold);
        if let Some(list) = v.get("front") {
            take_list(list, &mut l.front);
        }
        take(v, "grow", &mut l.grow);
        take(v, "size", &mut l.size);
        take(v, "off", &mut l.off);
        take(v, "split", &mut l.split);
        take(v, "stack", &mut l.stack);
        take(v, "swap", &mut l.swap);
        take(v, "compact", &mut l.compact);
        take(v, "dock", &mut l.dock);
        take(v, "twin", &mut l.twin);
        take(v, "hidden_tools", &mut l.hidden_tools);
        take(v, "tool_names", &mut l.tool_names);

        let mut seen = BTreeSet::new();
        for z in &mut l.zones {
            z.retain(|p| seen.insert(*p));
        }
        for p in Panel::ALL {
            if seen.insert(p) {
                l.zones[Side::Right as usize].push(p);
                l.hidden.insert(p);
            }
        }
        // Nothing sits before the first panel of a side, so it has nothing to be a tab of.
        for lead in l.zones.iter().filter_map(|z| z.first()) {
            l.tabs.remove(lead);
        }
        l.hidden.remove(&Panel::Tables);
        l.grow.retain(|_, g| g.is_finite() && *g > 0.);
        for (i, (lo, hi)) in [(190., 460.), (230., 520.), (110., 2000.)].into_iter().enumerate() {
            l.size[i] = l.size[i].clamp(lo, hi);
        }
        l.split = l.split.clamp(0.15, 0.85);
        l
    }

    pub fn side_of(&self, p: Panel) -> Side {
        Side::ALL
            .into_iter()
            .find(|s| self.zones[*s as usize].contains(&p))
            .unwrap_or(Side::Right)
    }

    pub fn is_on(&self, p: Panel) -> bool {
        if p == Panel::Tables {
            self.dock.is_some()
        } else {
            !self.hidden.contains(&p)
        }
    }

    /// Whether the panel's contents can be seen right now.
    pub fn is_seen(&self, p: Panel) -> bool {
        let s = self.side_of(p);
        self.is_on(p) && !self.fold.contains(&p) && !self.off[s as usize] && self.fronts(s).contains(&p)
    }

    /// The spots on one side: each is a panel, or several sharing it as tabs.
    pub fn groups(&self, side: Side) -> Vec<Vec<Panel>> {
        let mut all: Vec<Vec<Panel>> = vec![];
        for &p in &self.zones[side as usize] {
            match all.last_mut() {
                Some(g) if self.tabs.contains(&p) => g.push(p),
                _ => all.push(vec![p]),
            }
        }
        for g in &mut all {
            g.retain(|p| self.is_on(*p));
        }
        all.retain(|g| !g.is_empty());
        all
    }

    pub fn group_of(&self, p: Panel) -> Vec<Panel> {
        self.groups(self.side_of(p))
            .into_iter()
            .find(|g| g.contains(&p))
            .unwrap_or(vec![p])
    }

    fn front_of(&self, group: &[Panel]) -> Panel {
        *group.iter().find(|p| self.front.contains(p)).unwrap_or(&group[0])
    }

    pub fn fronts(&self, side: Side) -> Vec<Panel> {
        self.groups(side).iter().map(|g| self.front_of(g)).collect()
    }

    pub fn bring_up(&mut self, p: Panel) {
        let g = self.group_of(p);
        self.front.retain(|q| !g.contains(q));
        self.front.push(p);
    }

    /// Takes a panel out of its place. If it led a group of tabs, the next one leads.
    fn lift(&mut self, p: Panel) {
        let zone = &mut self.zones[self.side_of(p) as usize];
        let Some(i) = zone.iter().position(|q| *q == p) else {
            return;
        };
        if !self.tabs.contains(&p)
            && let Some(next) = zone.get(i + 1)
        {
            self.tabs.remove(next);
        }
        self.tabs.remove(&p);
        zone.remove(i);
    }

    pub fn move_to(&mut self, p: Panel, side: Side, index: usize) {
        self.lift(p);
        let zone = &mut self.zones[side as usize];
        let i = index.min(zone.len());
        // A panel set down in the middle of a group of tabs would split it, so it goes after.
        let i = (i..zone.len())
            .find(|&k| !self.tabs.contains(&zone[k]))
            .unwrap_or(zone.len());
        zone.insert(i, p);
        self.grow.clear();
        self.off[side as usize] = false;
    }

    pub fn join(&mut self, p: Panel, to: Panel) {
        let Some(&last) = self.group_of(to).iter().rfind(|q| **q != p) else {
            return;
        };
        self.lift(p);
        let zone = &mut self.zones[self.side_of(to) as usize];
        let i = zone.iter().position(|q| *q == last).map_or(zone.len(), |i| i + 1);
        zone.insert(i, p);
        self.tabs.insert(p);
        self.grow.clear();
        self.bring_up(p);
    }

    pub fn take_out(&mut self, p: Panel) {
        let side = self.side_of(p);
        let last = self.group_of(p).last().copied().filter(|q| *q != p);
        self.lift(p);
        let zone = &mut self.zones[side as usize];
        let i = last
            .and_then(|l| zone.iter().position(|q| *q == l))
            .map_or(zone.len(), |i| i + 1);
        zone.insert(i, p);
        self.grow.clear();
    }

    /// Moves a whole spot one place along its side.
    pub fn nudge(&mut self, p: Panel, later: bool) {
        let side = self.side_of(p);
        let groups = self.groups(side);
        let Some(i) = groups.iter().position(|g| g.contains(&p)) else {
            return;
        };
        let Some(j) = (if later { i.checked_add(1) } else { i.checked_sub(1) }) else {
            return;
        };
        let Some(other) = groups.get(j) else { return };
        // Hidden tabs travel with their group, so the full runs are swapped.
        let run = |z: &[Panel], lead: Panel| {
            let at = z.iter().position(|q| *q == lead).unwrap_or(0);
            let from = (0..=at).rev().find(|&k| !self.tabs.contains(&z[k])).unwrap_or(0);
            let to = (at + 1..z.len())
                .find(|&k| !self.tabs.contains(&z[k]))
                .unwrap_or(z.len());
            from..to
        };
        let zone = self.zones[side as usize].clone();
        let (a, b) = (run(&zone, groups[i][0]), run(&zone, other[0]));
        let (a, b) = if a.start < b.start { (a, b) } else { (b, a) };
        let mut out = zone[..a.start].to_vec();
        out.extend_from_slice(&zone[b.clone()]);
        out.extend_from_slice(&zone[a.end..b.start]);
        out.extend_from_slice(&zone[a.clone()]);
        out.extend_from_slice(&zone[b.end..]);
        self.zones[side as usize] = out;
        self.grow.clear();
    }

    pub fn show(&mut self, p: Panel, on: bool) {
        if p == Panel::Tables {
            self.dock = on.then(|| self.dock.unwrap_or(Dock::Nets));
        } else if on {
            self.hidden.remove(&p);
        } else {
            self.hidden.insert(p);
        }
        if on {
            self.off[self.side_of(p) as usize] = false;
            self.fold.remove(&p);
            self.bring_up(p);
        }
    }

    pub fn toggle_fold(&mut self, p: Panel) {
        if !self.fold.remove(&p) {
            self.fold.insert(p);
        }
    }

    /// F4: hides both sides, or brings both back if neither shows.
    pub fn bare(&mut self) {
        let hide = !(self.off[0] && self.off[1]);
        self.off[0] = hide;
        self.off[1] = hide;
    }

    pub fn gap(&self) -> f32 {
        if self.compact { 4. } else { 6. }
    }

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

    /// Whether a panel takes the height of its contents rather than a share.
    fn fits(&self, p: Panel) -> bool {
        matches!(p, Panel::Layers | Panel::Health) && !self.grow.contains_key(&p)
    }

    fn column(&self, side: Side, z: Rect, natural: &BTreeMap<Panel, f32>, f: &mut Frame) {
        let groups = self.groups(side);
        let g = self.gap();
        let fronts: Vec<Panel> = groups.iter().map(|g| self.front_of(g)).collect();
        let open = |p: &Panel| !self.fold.contains(p);
        let folded = fronts.iter().filter(|p| !open(p)).count() as f32 * HEAD;
        let room = (z.h - g * (fronts.len() as f32 - 1.) - folded).max(0.);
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
                f.gaps.push((Gap::Panel(fronts[i]), Rect::new(z.x, y, z.w, g)));
                y += g;
            }
            f.panels.push((fronts[i], group, Rect::new(z.x, y, z.w, heights[i])));
            y += heights[i];
        }
    }

    fn row(&self, z: Rect, f: &mut Frame) {
        let groups = self.groups(Side::Bottom);
        let g = self.gap();
        let fronts: Vec<Panel> = groups.iter().map(|g| self.front_of(g)).collect();
        let open: Vec<bool> = fronts.iter().map(|p| !self.fold.contains(p)).collect();
        let folded = open.iter().filter(|o| !**o).count() as f32 * FOLD_WIDTH;
        let room = (z.w - g * (fronts.len() as f32 - 1.) - folded).max(0.);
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
                f.gaps.push((Gap::Panel(fronts[i]), Rect::new(x, z.y, g, z.h)));
                x += g;
            }
            let w = if open[i] {
                widths.next().unwrap_or(least)
            } else {
                FOLD_WIDTH
            };
            f.panels.push((fronts[i], group, Rect::new(x, z.y, w, z.h)));
            x += w;
        }
    }

    /// The layout after a gap has been pulled by this much since `frame` was drawn.
    pub fn resized(&self, gap: Gap, frame: &Frame, dx: f32, dy: f32) -> Self {
        let mut l = self.clone();
        match gap {
            Gap::Split => {
                let [a, b] = frame.panes;
                let d = if self.stack { dy / (a.h + b.h) } else { dx / (a.w + b.w) };
                if d.is_finite() {
                    l.split = (self.split + if self.swap { -d } else { d }).clamp(0.15, 0.85);
                }
            }
            Gap::Side(side) => {
                let i = side as usize;
                let (lo, hi) = [(190., 460.), (230., 520.), (110., frame.window.1 * 0.65)][i];
                let start = if self.off[i] { 0. } else { self.size[i] };
                let v = start + [dx, -dx, -dy][i];
                // Pushed well past its smallest size a side closes, and pulled back it opens.
                if side != Side::Bottom && !self.groups(side).is_empty() {
                    l.off[i] = v < lo * 0.55;
                }
                if !l.off[i] {
                    l.size[i] = v.clamp(lo, hi.max(lo));
                }
            }
            Gap::Panel(p) => {
                let side = self.side_of(p);
                let long = |r: Rect| if side == Side::Bottom { r.w } else { r.h };
                let open: Vec<(Panel, f32)> = self
                    .fronts(side)
                    .into_iter()
                    .filter(|q| !self.fold.contains(q))
                    .filter_map(|q| Some((q, long(frame.panel(q)?))))
                    .collect();
                let Some(i) = open.iter().position(|(q, _)| *q == p).filter(|i| *i > 0) else {
                    return l;
                };
                let ((up, a), (_, b)) = (open[i - 1], open[i]);
                let d = if side == Side::Bottom { dx } else { dy };
                let (lo, hi) = ((130. - a).min(0.), (b - 130.).max(0.));
                let d = d.clamp(lo, hi);
                l.grow = open.into_iter().collect();
                l.grow.insert(up, a + d);
                l.grow.insert(p, b - d);
            }
        }
        l
    }

    /// A double-click on a gap puts it back.
    pub fn reset(&mut self, gap: Gap) {
        match gap {
            Gap::Split => self.split = 0.5,
            Gap::Panel(_) => self.grow.clear(),
            Gap::Side(s) => {
                self.size[s as usize] = Self::default().size[s as usize];
                self.off[s as usize] = false;
            }
        }
    }

    /// Where a panel let go at this point would land, with the area to light up.
    pub fn spot(&self, p: Panel, f: &Frame, x: f32, y: f32) -> Option<Drop> {
        let st = Rect::new(f.bar.x, f.bar.y, f.bar.w, f.bar.h + f.stage.h);
        let low = f.panels.iter().filter(|(q, ..)| self.side_of(*q) == Side::Bottom);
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
        let mine = self.group_of(p);
        let alone = on.len() == 1 && mine.len() == 1 && on[0] == p;
        if self.off[side as usize] || on.is_empty() || alone {
            let g = self.gap();
            let rect = match side {
                Side::Left => Rect::new(g, st.y, 220., st.h),
                Side::Right => Rect::new(f.window.0 - 220. - g, st.y, 220., st.h),
                Side::Bottom => Rect::new(st.x, st.bottom() - 180., st.w, 180.),
            };
            let go = if self.side_of(p) == side {
                Move::Stay
            } else {
                Move::To(side, 0)
            };
            return Some(Drop { rect, join: false, go });
        }
        let rects: Vec<(Panel, Rect)> = on.iter().filter_map(|q| Some((*q, f.panel(*q)?))).collect();
        if let Some((q, r)) = rects
            .iter()
            .find(|(q, r)| !mine.contains(q) && x > r.x && x < r.right() && y > r.y + 6. && y < r.y + 40.)
        {
            return Some(Drop {
                rect: *r,
                join: true,
                go: Move::Join(*q),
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
        let rest: Vec<Panel> = self.zones[side as usize].iter().copied().filter(|q| *q != p).collect();
        let before = k.and_then(|k| self.group_of(rects[k].0).into_iter().find(|q| *q != p));
        let index = before
            .and_then(|b| rest.iter().position(|q| *q == b))
            .unwrap_or(rest.len());
        Some(Drop {
            rect,
            join: false,
            go: Move::To(side, index),
        })
    }

    pub fn apply(&mut self, p: Panel, go: Move) {
        match go {
            Move::To(side, i) => self.move_to(p, side, i),
            Move::Join(to) => self.join(p, to),
            Move::Stay => {}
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

#[cfg(test)]
mod tests {
    use super::*;
    use Panel::*;
    use serde_json::json;

    const WIN: (f32, f32) = (1480., 872.);

    fn frame(l: &Layout) -> Frame {
        l.arrange(WIN, Panes::Both, &[(Layers, 435.), (Health, 200.)].into())
    }

    /// Every panel sits in exactly one place, whatever has been done to the layout.
    fn check(l: &Layout) {
        let mut all: Vec<Panel> = l.zones.concat();
        all.sort();
        assert_eq!(all, Panel::ALL);
        for z in &l.zones {
            assert!(z.first().is_none_or(|p| !l.tabs.contains(p)), "{l:?}");
        }
        let f = frame(l);
        for (i, (p, _, a)) in f.panels.iter().enumerate() {
            assert!(a.w > 0. && a.h > 0. && a.right() <= WIN.0 && a.bottom() <= WIN.1 - STATUS + 0.01);
            for (q, _, b) in &f.panels[i + 1..] {
                let apart = a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
                assert!(apart, "{p:?} {a:?} covers {q:?} {b:?}");
            }
        }
    }

    #[test]
    fn standard_layout_matches_the_mockup_to_the_pixel() {
        // Read off the mockup at 1480 by 872.
        let f = frame(&Layout::default());
        assert_eq!(f.panel(Layers), Some(Rect::new(6., 42., 236., 435.)));
        assert_eq!(f.panel(Browse), Some(Rect::new(6., 483., 236., 359.)));
        assert_eq!(f.panel(Props), Some(Rect::new(1170., 42., 304., 800.)));
        assert_eq!(
            f.panes,
            [Rect::new(248., 78., 455., 764.), Rect::new(709., 78., 455., 764.)]
        );
        assert_eq!(f.panel(Tables), None);
    }

    #[test]
    fn a_side_that_is_off_gives_its_room_to_the_drawings() {
        let f = frame(&built_in("Focus"));
        assert!(f.panels.is_empty());
        assert_eq!((f.stage.x, f.stage.w), (6., 1468.));
    }

    #[test]
    fn random_moves_never_lose_a_panel_or_overlap() {
        let mut seed = 7u32;
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % n
        };
        let mut l = Layout::default();
        for _ in 0..4000 {
            let p = Panel::ALL[roll(6)];
            match roll(9) {
                0 | 1 => l.move_to(p, Side::ALL[roll(3)], roll(6)),
                2 | 3 => {
                    let to = Panel::ALL[roll(6)];
                    if to != p {
                        l.join(p, to);
                    }
                }
                4 => l.take_out(p),
                5 => l.nudge(p, roll(2) == 0),
                6 => l.show(p, roll(3) > 0),
                7 => l.toggle_fold(p),
                _ => {
                    let f = frame(&l);
                    let (x, y) = (roll(1480) as f32, roll(872) as f32);
                    if let Some(d) = l.spot(p, &f, x, y) {
                        l.apply(p, d.go);
                    }
                }
            }
            check(&l);
        }
    }

    #[test]
    fn tabs_share_a_spot_and_only_the_front_one_shows() {
        let mut l = Layout::default();
        l.join(Browse, Layers);
        assert_eq!(l.groups(Side::Left), [vec![Layers, Browse]]);
        assert!(l.is_seen(Browse) && !l.is_seen(Layers));
        l.bring_up(Layers);
        assert_eq!(l.fronts(Side::Left), [Layers]);
        // The leader leaves, and the next one leads in its place.
        l.move_to(Layers, Side::Right, 0);
        assert_eq!(l.groups(Side::Left), [vec![Browse]]);
        assert_eq!(l.fronts(Side::Right), [Layers, Props]);
        l.join(Layers, Props);
        l.take_out(Props);
        assert_eq!(l.groups(Side::Right), [vec![Layers], vec![Props]]);
    }

    #[test]
    fn panels_move_along_a_side_with_their_tabs() {
        let mut l = Layout::default();
        l.show(Health, true);
        assert_eq!(l.groups(Side::Left), [vec![Layers], vec![Browse, Health]]);
        l.nudge(Health, false);
        assert_eq!(l.groups(Side::Left), [vec![Browse, Health], vec![Layers]]);
        l.nudge(Browse, false);
        assert_eq!(l.groups(Side::Left), [vec![Browse, Health], vec![Layers]]);
    }

    #[test]
    fn gaps_stop_at_their_limits_and_a_side_closes_when_pushed_past() {
        let l = Layout::default();
        let f = frame(&l);
        let left = Gap::Side(Side::Left);
        assert_eq!(l.resized(left, &f, 40., 0.).size[0], 276.);
        assert_eq!(l.resized(left, &f, 900., 0.).size[0], 460.);
        assert_eq!(l.resized(left, &f, -100., 0.).size[0], 190.);
        assert!(l.resized(left, &f, -140., 0.).off[0]);
        let shut = Layout {
            off: [true, false, false],
            ..l.clone()
        };
        assert!(!shut.resized(left, &frame(&shut), 120., 0.).off[0]);
        assert_eq!(l.resized(Gap::Split, &f, 9000., 0.).split, 0.85);

        let grown = l.resized(Gap::Panel(Browse), &f, 0., -500.);
        let g = frame(&grown);
        assert_eq!(g.panel(Layers).map(|r| r.h.round()), Some(132.));
        assert_eq!(g.panel(Browse).map(|r| r.h.round()), Some(662.));
        let mut back = grown;
        back.reset(Gap::Panel(Browse));
        assert_eq!(frame(&back), f);
    }

    #[test]
    fn a_header_joins_an_edge_inserts_and_the_middle_does_nothing() {
        let l = Layout::default();
        let f = frame(&l);
        let head = l.spot(Browse, &f, 1300., 60.).expect("over a header");
        assert_eq!((head.join, head.go), (true, Move::Join(Props)));
        let under = l.spot(Browse, &f, 1300., 830.).expect("under the panel");
        assert_eq!((under.join, under.go), (false, Move::To(Side::Right, 2)));
        assert_eq!(l.spot(Browse, &f, 700., 400.), None);
        // Nothing is at the bottom yet, so the whole strip lights up.
        let low = l.spot(Browse, &f, 700., 820.).expect("the bottom");
        assert_eq!((low.rect.h, low.go), (180., Move::To(Side::Bottom, 0)));
        // Its own place is no move at all.
        assert_eq!(l.spot(Browse, &f, 100., 830.), None);
    }

    #[test]
    fn a_layout_survives_a_save_and_a_load() {
        let mut l = built_in("Review");
        l.join(History, Health);
        l.size[0] = 300.;
        l.hidden_tools.insert("via".into());
        let v = serde_json::to_value(&l).expect("plain data");
        assert_eq!(Layout::read(&v), l);
    }

    #[test]
    fn older_and_damaged_layouts_still_open() {
        for v in [
            json!(null),
            json!([]),
            json!({"zones": 4, "size": "wide", "split": {}, "off": [1, 2]}),
            json!({"zones": [["layers", "layers", "minimap"], ["props"]], "tabs": ["layers", 9]}),
            json!({"zones": [[], [], [], ["layers"]], "grow": {"layers": -5.0}, "split": 1e9}),
            json!({"size": [1e30, -4.0, 0.0], "hidden": ["tables", "nothing"]}),
        ] {
            let l = Layout::read(&v);
            check(&l);
            assert!(l.size[0] <= 460. && l.size[1] >= 230. && l.split <= 0.85, "{v}");
        }
        // A panel the file has never heard of starts hidden.
        let l = Layout::read(&json!({"zones": [["layers"], ["props"], ["tables"]], "hidden": []}));
        assert!(!l.is_on(History) && l.is_on(Props));
    }

    #[test]
    fn a_small_window_keeps_room_for_the_drawings() {
        let l = Layout {
            size: [460., 520., 900.],
            dock: Some(Dock::Nets),
            ..Default::default()
        };
        let f = l.arrange((900., 560.), Panes::Both, &BTreeMap::new());
        assert!(f.stage.w >= 299. && f.panes[0].h >= 100., "{f:?}");
    }
}
