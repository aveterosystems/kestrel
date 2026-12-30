//! Panels closed to their button: which are, and closing one so that another has room.
//!
//! While the board is simulated other panels are closed than while it is drawn, as other things matter then.

use std::collections::BTreeSet;

use crate::layout::{Layout, Panel, Side};

/// How tall an open panel should at least be, in pixels: a dozen rows with a header.
const ROOMY: f32 = 300.;

impl Layout {
    fn folded(&self) -> &BTreeSet<Panel> {
        if self.simulating {
            &self.fold_simulating
        } else {
            &self.fold
        }
    }

    pub(super) fn set_folded(&mut self, panel: Panel, folded: bool) {
        let list = if self.simulating {
            &mut self.fold_simulating
        } else {
            &mut self.fold
        };
        if folded {
            list.insert(panel);
        } else {
            list.remove(&panel);
        }
    }

    /// Whether a panel is closed to its button. The tables are while none of them is on show.
    pub(crate) fn is_closed(&self, panel: Panel) -> bool {
        match panel {
            Panel::Tables => self.dock.is_none(),
            _ => self.folded().contains(&panel),
        }
    }

    /// The spots of a side with a panel open in them, each with the panel in front.
    pub(super) fn open_groups(&self, side: Side) -> Vec<(Panel, Vec<Panel>)> {
        let groups = self.groups(side).into_iter();
        let fronts = groups.map(|group| (self.front_of(&group), group));
        fronts.filter(|(front, _)| !self.is_closed(*front)).collect()
    }

    /// The front panels of a side that are open, whether or not the side itself is on show.
    pub(super) fn open_on(&self, side: Side) -> Vec<Panel> {
        self.open_groups(side).into_iter().map(|(front, _)| front).collect()
    }

    /// Whether any panel of a side can be seen.
    pub(crate) fn shows(&self, side: Side) -> bool {
        !self.off[side as usize] && !self.open_on(side).is_empty()
    }

    /// Every panel that is open at either side.
    pub(super) fn open_at_the_sides(&self) -> Vec<Panel> {
        [self.open_on(Side::Left), self.open_on(Side::Right)].concat()
    }

    /// Closes the panels used longest ago on the side of one just opened, until those still open have enough of the
    /// side's height.
    pub(super) fn make_room_for(&mut self, opened: Panel, high: f32) {
        let side = self.side_of(opened);
        self.bring_up(opened);
        if self.crowded || side == Side::Bottom || high <= 0. {
            return;
        }
        loop {
            let open = self.open_on(side);
            let count = open.len() as f32;
            if high - self.gap() * (count - 1.) >= ROOMY * count {
                return;
            }
            // `front` has the one used last at its end. One never used is not in it, and goes first.
            let used = |p: &Panel| self.front.iter().position(|q| q == p);
            let Some(oldest) = open.into_iter().filter(|p| *p != opened).min_by_key(used) else {
                return;
            };
            self.set_folded(oldest, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Panel::*;

    fn open(layout: &Layout) -> Vec<Panel> {
        layout.open_at_the_sides()
    }

    /// Opens a panel as a click on its button does.
    fn unfold(layout: &mut Layout, panel: Panel, high: f32) {
        layout.show(panel, true);
        layout.make_room_for(panel, high);
    }

    #[test]
    fn a_panel_that_opens_closes_the_one_used_longest_ago() {
        let mut layout = Layout::default();
        assert_eq!(open(&layout), [Browse, Props]);
        layout.bring_up(Browse);
        unfold(&mut layout, Simulation, 800.);
        assert_eq!(open(&layout), [Browse, Simulation]);
        unfold(&mut layout, Props, 800.);
        assert_eq!(open(&layout), [Props, Simulation]);
        // One low window has room for only one, and never closes the one just opened.
        unfold(&mut layout, Browse, 400.);
        assert_eq!(open(&layout), [Browse]);
    }

    #[test]
    fn nothing_closes_with_room_for_all_or_when_not_wanted() {
        let mut tall = Layout::default();
        // Three of 300 with two gaps between them, to the pixel.
        unfold(&mut tall, Simulation, 912.);
        assert_eq!(open(&tall), [Browse, Props, Simulation]);
        let mut short = Layout::default();
        unfold(&mut short, Simulation, 911.);
        assert_eq!(open(&short), [Props, Simulation]);
        let mut crowded = Layout {
            crowded: true,
            ..Layout::default()
        };
        unfold(&mut crowded, Simulation, 800.);
        assert_eq!(open(&crowded), [Browse, Props, Simulation]);
        // The other side has its own height.
        let mut two = Layout::default();
        two.move_to(Browse, Side::Left, 0);
        unfold(&mut two, Simulation, 800.);
        assert_eq!(open(&two), [Browse, Props, Simulation]);
    }

    #[test]
    fn what_is_closed_while_simulating_is_apart() {
        let mut layout = Layout {
            simulating: true,
            ..Layout::default()
        };
        assert_eq!(open(&layout), [Simulation]);
        unfold(&mut layout, Props, 800.);
        assert_eq!(open(&layout), [Props, Simulation]);
        layout.simulating = false;
        assert_eq!(open(&layout), [Browse, Props]);
    }
}
