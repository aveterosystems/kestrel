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
            .map(|l| row(l.name.clone(), format!("{} µm", rounded(l.um))))
            .collect();
        let meant = self.one_of(
            "outer copper",
            "Outer copper in the stackup",
            MEANT,
            self.simulation.setup.copper.outer,
            cx,
            |this, v, cx| this.change_setup(cx, |s| s.setup.copper.outer = v),
        );
        facts.push(("Stackup gives".into(), meant));
        let mut body = vec![pairs(&self.theme, facts)];
        if layers.iter().any(|l| l.unsure) {
            let about = "Assumed finished. If the stackup gives the foil before plating, there's more copper and \
                the board runs cooler.";
            body.push(remark(about, &self.theme));
        }
        let mut thick: Vec<String> = layers.iter().map(|l| format!("{}", rounded(l.um))).collect();
        thick.dedup();
        let note = self.when_shut("Outer copper", |_| format!("{} µm", thick.join(" and ")));
        Some(self.section("Outer copper", note, body, window, cx))
    }
}

/// Micrometres to one digit after the point.
fn rounded(um: f64) -> f64 {
    (um * 10.).round() / 10.
}
