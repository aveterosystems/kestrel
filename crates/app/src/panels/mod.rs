//! The panels round the drawings. This file draws the frame of any panel.
//!
//! - `header`: its name or tabs, and what can be done to it
//! - `in_short`: what the button of a closed panel says about it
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
    layout::{Panel, Rect, Side},
    widgets::place,
    workspace::{Drag, Workspace, drawers::DrawnPanel},
};

impl Workspace {
    /// A panel, or the front one of several that share its place.
    pub(crate) fn panel_view(
        &mut self,
        drawn: &DrawnPanel,
        opacity: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (theme, p) = (self.theme.clone(), drawn.panel);
        let carried = matches!(&self.drag, Some(Drag::Panel { panel, at: Some(_), .. }) if *panel == p);
        let head = self.panel_header(p, &drawn.tabs, cx);
        // Every panel's head is alike, so what else a panel has at its top gets a line of its own.
        let line = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(5.))
            .px(px(10.))
            .pt(px(8.));
        let line = match p {
            Panel::Browse => Some(line.child(self.browse_tabs(cx))),
            Panel::Tables => Some(line.flex_wrap().children(self.tables_controls(window, cx))),
            _ => None,
        };
        let body = match p {
            Panel::Browse => self.browse_body(window, cx),
            Panel::Props => self.properties_body(window, cx),
            Panel::Simulation => self.simulation_body(window, cx),
            Panel::History => self.history_body(window, cx),
            Panel::Versions => self.versions_body(window, cx),
            Panel::Assistant => self.assistant_body(window, cx),
            Panel::Tables => self.tables_body(cx),
        };
        let shown = drawn.shown;
        let rect = match drawn.is_whole() {
            true => shown,
            // The left side comes out with its right edge first.
            false => {
                let is_left = self.settings.layout.side_of(p) == Side::Left;
                let x = if is_left { shown.w - drawn.size.0 } else { 0. };
                Rect::new(x, 0., drawn.size.0, drawn.size.1)
            }
        };
        let edge = || {
            div()
                .absolute()
                .inset_0()
                .rounded(px(self.corner_radius()))
                .shadow(theme.edge())
        };
        let panel = place(rect)
            .id(("panel", p as usize))
            .role(Role::Region)
            .aria_label(p.title())
            .group("panel")
            // The one used last is the last to be closed when another needs room.
            .capture_any_mouse_down(cx.listener(move |this, _, _, _| this.settings.layout.bring_up(p)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(self.corner_radius()))
            .bg(theme.panel)
            .opacity(if carried { 0.35 } else { opacity })
            .child(head)
            .children(line)
            .child(div().flex_none().h(px(8.)))
            .child(body)
            .child(edge());
        if drawn.is_whole() {
            return panel.into_any_element();
        }
        place(shown)
            .overflow_hidden()
            .child(panel)
            .child(edge())
            .into_any_element()
    }
}
