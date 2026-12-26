//! The panels round the drawings. This file draws the frame of any panel.
//!
//! - `header`: its name or tabs, and what can be done to it
//! - `in_short`: what a folded panel says beside its name
//! - `section`: a part of a panel that opens and shuts, and lists that scroll
//! - `browse`: the lists of parts and nets
//! - `properties`: what is selected; the Simulation panel is in `simulate`
//! - `history`: the steps that can be undone; the Versions panel is in `versions`, and the Assistant in `assistant`
//! - `routing`: how much is left to route
//! - `tables`: tables of everything in the design

pub(crate) mod browse;
mod header;
mod history;
mod in_short;
pub(crate) mod properties;
mod routing;
pub(crate) mod section;
pub(crate) mod tables;

use gpui::{AnyElement, Context, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use crate::{
    layout::{Panel, Rect},
    widgets::place,
    workspace::{Drag, Workspace},
};

impl Workspace {
    /// A panel, or the front one of several that share its place.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn panel_view(
        &mut self,
        p: Panel,
        tabs: &[Panel],
        rect: Rect,
        opacity: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme.clone();
        let folded = self.settings.layout.folded().contains(&p);
        let carried = matches!(&self.drag, Some(Drag::Panel { panel, at: Some(_), .. }) if *panel == p);
        let tabbed = tabs.len() > 1;
        // These two have tabs of their own in place of a title.
        let own_head = matches!(p, Panel::Browse | Panel::Tables);

        let mut heads = vec![];
        if tabbed {
            heads.push(self.tab_strip(p, tabs, folded, window, cx));
        }
        if own_head && !(tabbed && folded) || !tabbed {
            heads.push(self.panel_header(p, tabbed, folded, cx));
        }
        // What goes with a table has a line of its own under the head, as every panel's head is alike.
        if p == Panel::Tables && !folded {
            let controls = self.tables_controls(window, cx);
            let line = div().flex().flex_wrap().flex_none().items_center().gap(px(5.));
            heads.push(line.px(px(10.)).pt(px(8.)).children(controls).into_any_element());
        }
        let body = (!folded).then(|| match p {
            Panel::Browse => self.browse_body(window, cx),
            Panel::Props => self.properties_body(window, cx),
            Panel::Simulation => self.simulation_body(window, cx),
            Panel::History => self.history_body(window, cx),
            Panel::Versions => self.versions_body(window, cx),
            Panel::Assistant => self.assistant_body(window, cx),
            Panel::Tables => self.tables_body(cx),
        });
        place(rect)
            .id(("panel", p as usize))
            .role(Role::Region)
            .aria_label(p.title())
            .group("panel")
            // The one used last is the last to be folded when another needs room.
            .capture_any_mouse_down(cx.listener(move |this, _, _, _| this.settings.layout.bring_up(p)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(self.corner_radius()))
            .bg(theme.panel)
            .opacity(if carried { 0.35 } else { opacity })
            .children(heads)
            .when(!folded, |s| s.child(div().flex_none().h(px(8.))))
            .children(body)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(self.corner_radius()))
                    .shadow(theme.edge()),
            )
            .into_any_element()
    }
}
