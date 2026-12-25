//! Under the list, the nets of the class or pair chosen, each with its length, to pick one.

use ecad_model::NetId;
use gpui::{AnyElement, Context, ParentElement, Styled, div, prelude::*, px};

use crate::{
    panels::{
        browse::BrowseKind,
        section::{list_line, scroller},
    },
    widgets::heading,
    workspace::{Selection, Workspace},
};

/// The most room the nets take before they scroll.
const MOST: f32 = 200.;

impl Workspace {
    /// The nets of the class or pair chosen, or nothing when neither is.
    pub(super) fn browse_members(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chosen = self.browser.chosen?;
        let nets = match self.browser.kind {
            BrowseKind::Classes => self.class_nets(chosen),
            BrowseKind::Pairs => self.pair_nets(chosen).map(|(a, b)| vec![a, b])?,
            _ => return None,
        };
        let (name, _) = self.browse_row_text(self.browser.kind, chosen)?;
        let scroll = self.scroll("members");
        // Room for every net up to a limit, after which the list scrolls.
        let high = (nets.len() as f32 * self.row_height() + 6.).min(MOST);
        let theme = &self.theme;
        let rows = nets.into_iter().enumerate().map(|(k, n)| {
            let long = self.net_length(n).map_or_else(String::new, |l| self.unit().show(l, 1));
            let on = self.selected_net() == Some(n);
            list_line(
                ("member", k),
                self.design.net_marked(n),
                long,
                on,
                self.row_height(),
                theme,
            )
            .when(on, |s| s.bg(theme.pick))
            .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Net(n), true, cx)))
        });
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .border_t_1()
                .border_color(theme.line)
                .px(px(6.))
                .child(heading(format!("Nets of {name}")).px(px(8.)).pt(px(8.)))
                .child(
                    div()
                        .flex()
                        .h(px(high))
                        .child(scroller("members", &scroll, div().pb(px(6.)).children(rows))),
                )
                .into_any_element(),
        )
    }

    /// The nets of a class worth listing, in name order.
    pub(super) fn class_nets(&self, class: u32) -> Vec<NetId> {
        let board = &self.design.board;
        let in_class = |n: &&NetId| board.nets.get(n.0 as usize).is_some_and(|net| net.class == class);
        self.design.facts.net_list.iter().filter(in_class).copied().collect()
    }

    /// The positive and negative halves of the pair whose positive half is net `plus`.
    pub(super) fn pair_nets(&self, plus: u32) -> Option<(NetId, NetId)> {
        let pair = self.browser.pairs.get(plus as usize)?.as_ref()?;
        Some((NetId(plus), pair.other))
    }
}
