//! The buttons at the edges of the window. Every panel has one on the side it stands on, whether it is open or closed.

use crate::{
    layout::{Layout, Panel, Part, Side, TableTab},
    panels::tables::{TABS, tab_of},
};

/// A button that opens a panel and closes it again. The tables have one for each of their tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum StripButton {
    Panel(Panel),
    Table(TableTab),
}

impl StripButton {
    pub(crate) fn panel(self) -> Panel {
        match self {
            Self::Panel(panel) => panel,
            Self::Table(_) => Panel::Tables,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Panel(panel) => panel.title(),
            Self::Table(table) => TABS
                .iter()
                .find(|tab| tab.0 == tab_of(table))
                .map_or(Panel::Tables.title(), |tab| tab.1),
        }
    }
}

impl Layout {
    /// The buttons of one side, in order.
    pub(crate) fn buttons(&self, side: Side) -> Vec<StripButton> {
        let mut all = vec![];
        for &panel in &self.zones[side as usize] {
            if !self.is_on(panel) {
                continue;
            }
            if panel == Panel::Tables {
                // One that is left out is still there while it is on show.
                let shown =
                    |tab: &(TableTab, &str)| self.dock.map(tab_of) == Some(tab.0) || self.has(Part::Tables, tab.1);
                all.extend(
                    TABS.iter()
                        .filter(|tab| shown(tab))
                        .map(|tab| StripButton::Table(tab.0)),
                );
            } else {
                all.push(StripButton::Panel(panel));
            }
        }
        all
    }

    /// Whether what a button opens can be seen.
    pub(crate) fn is_lit(&self, button: StripButton) -> bool {
        let is_its_table = match button {
            StripButton::Panel(_) => true,
            StripButton::Table(table) => self.dock.map(tab_of) == Some(table),
        };
        is_its_table && self.is_seen(button.panel())
    }

    /// Closes a panel. Its button stays.
    pub(crate) fn close(&mut self, panel: Panel) {
        if panel == Panel::Tables {
            self.dock = None;
        } else {
            self.set_folded(panel, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Panel::*;

    #[test]
    fn every_panel_has_a_button_on_its_side() {
        let mut layout = Layout::default();
        assert_eq!(layout.buttons(Side::Left), []);
        let names = |layout: &Layout, side| -> Vec<_> { layout.buttons(side).iter().map(|b| b.name()).collect() };
        assert_eq!(
            names(&layout, Side::Right),
            ["Design", "Properties", "Simulation", "History", "Versions"]
        );
        assert_eq!(names(&layout, Side::Bottom), ["Checks", "List", "Bill of materials"]);
        // They go where the panel goes, and all three tables go together.
        layout.move_to(Tables, Side::Left, 0);
        layout.move_to(Props, Side::Bottom, 0);
        assert_eq!(names(&layout, Side::Left), ["Checks", "List", "Bill of materials"]);
        assert_eq!(names(&layout, Side::Bottom), ["Properties"]);
        layout.assistant = true;
        assert!(names(&layout, Side::Right).contains(&"Assistant"));
    }

    #[test]
    fn a_closed_panel_keeps_its_button_and_an_open_one_lights_it() {
        let mut layout = Layout::default();
        let props = StripButton::Panel(Props);
        assert!(layout.is_lit(props));
        layout.close(Props);
        assert!(!layout.is_lit(props) && layout.buttons(Side::Right).contains(&props));
        layout.show(Props, true);
        assert!(layout.is_lit(props));
        // Each table lights its own button, and any kind of check lights that of the checks.
        layout.dock = Some(TableTab::Erc);
        let lit: Vec<_> = layout
            .buttons(Side::Bottom)
            .into_iter()
            .filter(|b| layout.is_lit(*b))
            .collect();
        assert_eq!(lit, [StripButton::Table(TableTab::Drc)]);
        layout.close(Tables);
        assert_eq!(layout.buttons(Side::Bottom).len(), 3);
        assert!(!layout.is_seen(Tables));
    }

    #[test]
    fn a_table_that_is_left_out_has_no_button_until_it_is_shown() {
        let mut layout = Layout::default();
        layout.leave_out(Part::Tables, "List", true);
        assert_eq!(layout.buttons(Side::Bottom).len(), 2);
        layout.dock = Some(TableTab::Vias);
        assert_eq!(layout.buttons(Side::Bottom).len(), 3);
    }
}
