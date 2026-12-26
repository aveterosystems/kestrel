//! Settings of nets that the board does not have any more, to be seen and taken out.

use gpui::{AnyElement, Context, Window, prelude::*};

use crate::{
    panels::section::list_line,
    widgets::{icon_button, icons, tip},
    workspace::Workspace,
};

impl Workspace {
    /// The names of those nets, each with a button that removes its settings. `None` when there are none.
    pub(crate) fn nets_gone_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // Why nothing is known is said where rules are shown.
        let gone = self.ready_net_rules().ok()?.gone.clone();
        if gone.is_empty() {
            return None;
        }
        let rows = gone.iter().enumerate().map(|(n, name)| {
            let (net, id) = (name.clone(), format!("Remove rules of {name}"));
            let remove = icon_button(("removegone", n), id.clone(), icons::CLOSE, true, &self.theme)
                .tooltip(tip(&self.theme, "Remove its rules", String::new()))
                .debug_selector(move || id)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let rules = this.ready_net_rules().map(|ready| ready.rules.clone());
                    match rules.and_then(|rules| rules.without_net(&net)) {
                        Ok(change) => this.take_in(change, cx),
                        Err(why) => this.flash(why, cx),
                    }
                }));
            list_line(("gone", n), name.to_string(), "", false, self.row_height(), &self.theme).child(remove)
        });
        let rows = vec![Self::wide_rows(rows.collect())];
        Some(self.section("Rules of missing nets", gone.len().to_string(), rows, window, cx))
    }
}
