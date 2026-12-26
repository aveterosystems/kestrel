//! Whether the connections to route of nets are drawn. It stands with the colour of nets, as it is only about their look.

use ecad_model::NetId;
use ecad_rules::NetRules;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

use crate::{
    widgets::{
        Seg, choice,
        rows::{INSET, named},
        seg,
    },
    workspace::Workspace,
};

impl Workspace {
    /// The row to show or hide them. Nothing without a board.
    pub(crate) fn net_ratsnest_row(&mut self, nets: &[NetId], cx: &mut Context<Self>) -> Option<AnyElement> {
        // The sections below say why nobody knows.
        let shown = self.design.has_board.then(|| self.shown_net_rules(nets))?.ok()?;
        let nets = nets.to_vec();
        let on = shown.hides_ratsnest.map(usize::from);
        let list = vec![choice("Show"), choice("Hide")];
        let buttons = seg(
            "net ratsnest",
            Seg::Plain,
            list,
            on,
            &self.theme,
            cx,
            move |this, at, _, cx| {
                let change = |_, own: &mut NetRules| {
                    own.routing.hides_ratsnest = at == 1;
                    Ok(())
                };
                this.choose_net_rules(&nets, change, cx);
            },
        );
        let body = div().flex().pl(px(INSET)).child(buttons);
        Some(named(&self.theme, "Ratsnest", body).into_any_element())
    }
}
