//! Panels folded to their header: which are, and folding one so that another has room.
//!
//! While the board is simulated other panels are folded than while it is drawn, as other things matter then.

use std::collections::BTreeSet;

use crate::layout::{Layout, Panel, Side, arrange::HEAD};

/// How tall an open panel should at least be, in pixels: a dozen rows with a header.
const ROOMY: f32 = 300.;

impl Layout {
    pub(crate) fn folded(&self) -> &BTreeSet<Panel> {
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

    pub(crate) fn toggle_fold(&mut self, panel: Panel) {
        self.set_folded(panel, !self.folded().contains(&panel));
    }

    /// The front panels of a side that are not folded, whether or not the side itself is on show.
    fn open_on(&self, side: Side) -> Vec<Panel> {
        let mut fronts = self.fronts(side);
        fronts.retain(|p| !self.folded().contains(p));
        fronts
    }

    /// Every panel that is open at either side.
    pub(super) fn open_at_the_sides(&self) -> Vec<Panel> {
        [self.open_on(Side::Left), self.open_on(Side::Right)].concat()
    }

    /// Folds the panels used longest ago on the side of one just opened, until those still open have enough of the
    /// side's height.
    pub(super) fn make_room_for(&mut self, opened: Panel, high: f32) {
        let side = self.side_of(opened);
        self.bring_up(opened);
        if self.crowded || side == Side::Bottom || high <= 0. {
            return;
        }
        loop {
            let (all, open) = (self.fronts(side).len() as f32, self.open_on(side));
            let count = open.len() as f32;
            let room = high - self.gap() * (all - 1.) - HEAD * (all - count);
            if room >= ROOMY * count {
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

    /// Opens a panel as a click on its header does.
    fn unfold(layout: &mut Layout, panel: Panel, high: f32) {
        layout.toggle_fold(panel);
        layout.make_room_for(panel, high);
    }

    #[test]
    fn a_panel_that_opens_folds_the_one_used_longest_ago() {
        let mut layout = Layout::default();
        assert_eq!(open(&layout), [Browse, Props]);
        layout.bring_up(Browse);
        unfold(&mut layout, Simulation, 800.);
        assert_eq!(open(&layout), [Browse, Simulation]);
        unfold(&mut layout, Props, 800.);
        assert_eq!(open(&layout), [Props, Simulation]);
        // One low window has room for only one, and never folds the one just opened.
        unfold(&mut layout, Browse, 400.);
        assert_eq!(open(&layout), [Browse]);
    }

    #[test]
    fn nothing_folds_with_room_for_all_or_when_not_wanted() {
        let mut tall = Layout::default();
        // Three of 300 with gaps between them and the header of the fourth, to the pixel.
        unfold(&mut tall, Simulation, 954.);
        assert_eq!(open(&tall), [Browse, Props, Simulation]);
        let mut short = Layout::default();
        unfold(&mut short, Simulation, 953.);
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
    fn what_is_folded_while_simulating_is_apart() {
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
