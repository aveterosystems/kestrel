//! Which panels are where, and moving, joining, hiding and folding them.

use crate::layout::{Layout, Panel, Side, TableTab};

impl Layout {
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

    pub(super) fn front_of(&self, group: &[Panel]) -> Panel {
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
            self.dock = on.then(|| self.dock.unwrap_or(TableTab::Nets));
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
}
