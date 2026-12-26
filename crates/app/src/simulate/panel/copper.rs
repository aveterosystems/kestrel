//! The copper on the outside of the board: how thick it counts, and whether the plating is in that.

use ecad_sim::{OuterCopper, outer_copper};
use gpui::{AnyElement, Context, Window};

use crate::{
    simulate::panel::remark,
    widgets::rows::{pairs, row},
    workspace::Workspace,
};

const MEANT: &[(&str, Option<OuterCopper>)] = &[
    ("Not known", None),
    ("Finished", Some(OuterCopper::Finished)),
    ("Before plating", Some(OuterCopper::Foil)),
];

impl Workspace {
    /// Nothing for a board whose stackup does not say how thick its copper is.
    pub(super) fn copper_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let layers = outer_copper(&self.design.board, &self.simulation.setup);
        if layers.len() < 2 {
            return None;
        }
        let mut facts: Vec<_> = layers
            .iter()
            .map(|l| row(l.name.clone(), format!("{} µm", (l.um * 10.).round() / 10.)))
            .collect();
        let meant = self.one_of(
            "outer copper",
            "What the stackup gives for the outer copper",
            MEANT,
            self.simulation.setup.copper.outer,
            cx,
            |this, v, cx| this.change_setup(cx, |s| s.setup.copper.outer = v),
        );
        facts.push(("Stackup gives".into(), meant));
        let mut body = vec![pairs(&self.theme, facts)];
        if layers.iter().any(|l| l.unsure) {
            let about = "Counted as finished until you say. If it is the foil before plating, there is more copper \
                         and the board stays cooler.";
            body.push(remark(about, &self.theme));
        }
        Some(self.section("Outer copper", "", body, window, cx))
    }
}
