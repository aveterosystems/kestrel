//! Which panels are where, and moving, joining, hiding and folding them.

use crate::layout::{Layout, Panel, Side, TableTab};

impl Layout {
    pub(crate) fn side_of(&self, panel: Panel) -> Side {
        Side::ALL
            .into_iter()
            .find(|s| self.zones[*s as usize].contains(&panel))
            .unwrap_or(Side::Right)
    }

    pub(crate) fn is_on(&self, panel: Panel) -> bool {
        if panel == Panel::Tables {
            self.dock.is_some()
        } else {
            !self.hidden.contains(&panel)
        }
    }

    /// Whether the panel's contents can be seen right now.
    pub(crate) fn is_seen(&self, panel: Panel) -> bool {
        let s = self.side_of(panel);
        self.is_on(panel) && !self.fold.contains(&panel) && !self.off[s as usize] && self.fronts(s).contains(&panel)
    }

    /// The spots on one side: each is a panel, or several sharing it as tabs.
    pub(crate) fn groups(&self, side: Side) -> Vec<Vec<Panel>> {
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

    pub(super) fn group_of(&self, panel: Panel) -> Vec<Panel> {
        self.groups(self.side_of(panel))
            .into_iter()
            .find(|g| g.contains(&panel))
            .unwrap_or(vec![panel])
    }

    pub(super) fn front_of(&self, group: &[Panel]) -> Panel {
        *group.iter().find(|p| self.front.contains(p)).unwrap_or(&group[0])
    }

    pub(crate) fn fronts(&self, side: Side) -> Vec<Panel> {
        self.groups(side).iter().map(|g| self.front_of(g)).collect()
    }

    pub(crate) fn bring_up(&mut self, panel: Panel) {
        let g = self.group_of(panel);
        self.front.retain(|q| !g.contains(q));
        self.front.push(panel);
    }

    /// Takes a panel out of its place. If it led a group of tabs, the next one leads.
    fn lift(&mut self, panel: Panel) {
        let zone = &mut self.zones[self.side_of(panel) as usize];
        let Some(i) = zone.iter().position(|q| *q == panel) else {
            return;
        };
        if !self.tabs.contains(&panel)
            && let Some(next) = zone.get(i + 1)
        {
            self.tabs.remove(next);
        }
        self.tabs.remove(&panel);
        zone.remove(i);
    }

    pub(crate) fn move_to(&mut self, panel: Panel, side: Side, index: usize) {
        self.lift(panel);
        let zone = &mut self.zones[side as usize];
        let i = index.min(zone.len());
        // A panel set down in the middle of a group of tabs would split it, so it goes after.
        let i = (i..zone.len())
            .find(|&k| !self.tabs.contains(&zone[k]))
            .unwrap_or(zone.len());
        zone.insert(i, panel);
        self.grow.clear();
        self.off[side as usize] = false;
    }

    pub(crate) fn join(&mut self, panel: Panel, to: Panel) {
        let Some(&last) = self.group_of(to).iter().rfind(|q| **q != panel) else {
            return;
        };
        self.lift(panel);
        let zone = &mut self.zones[self.side_of(to) as usize];
        let i = zone.iter().position(|q| *q == last).map_or(zone.len(), |i| i + 1);
        zone.insert(i, panel);
        self.tabs.insert(panel);
        self.grow.clear();
        self.bring_up(panel);
    }

    pub(crate) fn take_out(&mut self, panel: Panel) {
        let side = self.side_of(panel);
        let last = self.group_of(panel).last().copied().filter(|q| *q != panel);
        self.lift(panel);
        let zone = &mut self.zones[side as usize];
        let i = last
            .and_then(|l| zone.iter().position(|q| *q == l))
            .map_or(zone.len(), |i| i + 1);
        zone.insert(i, panel);
        self.grow.clear();
    }

    /// Moves a whole spot one place along its side.
    pub(crate) fn nudge(&mut self, panel: Panel, later: bool) {
        let side = self.side_of(panel);
        let groups = self.groups(side);
        let Some(i) = groups.iter().position(|g| g.contains(&panel)) else {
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

    pub(crate) fn show(&mut self, panel: Panel, on: bool) {
        if panel == Panel::Tables {
            self.dock = on.then(|| self.dock.unwrap_or(TableTab::Drc));
        } else if on {
            self.hidden.remove(&panel);
        } else {
            self.hidden.insert(panel);
        }
        if on {
            self.off[self.side_of(panel) as usize] = false;
            self.fold.remove(&panel);
            self.bring_up(panel);
        }
    }

    pub(crate) fn toggle_fold(&mut self, panel: Panel) {
        if !self.fold.remove(&panel) {
            self.fold.insert(panel);
        }
    }

    /// The same with only the drawings.
    pub(crate) fn without_sides(&self) -> Self {
        Self {
            off: [true; 3],
            ..self.clone()
        }
    }

    /// The same with one panel taken out, for a view it has nothing to show in.
    pub(crate) fn without(&self, panel: Panel) -> Self {
        let mut out = self.clone();
        for zone in &mut out.zones {
            zone.retain(|p| *p != panel);
        }
        out
    }

    /// F4: hides both sides, or brings both back if neither shows.
    pub(crate) fn bare(&mut self) {
        let hide = !(self.off[0] && self.off[1]);
        self.off[0] = hide;
        self.off[1] = hide;
    }
}
