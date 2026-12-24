//! The panels round the drawings. This file draws the frame of any panel.
//!
//! - `header`: its name or tabs, and what can be done to it
//! - `section`: a part of a panel that opens and shuts, and lists that scroll
//! - `layers`: which layers show; `browse`: lists of nets, parts and sheets
//! - `properties`: what is selected; `health`: whether the design passes its checks
//! - `routing`: how much is left to route
//! - `tables`: tables of everything in the design, and its rules

pub(crate) mod browse;
mod header;
mod health;
mod layers;
pub(crate) mod properties;
mod routing;
pub(crate) mod section;
pub(crate) mod tables;

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use crate::{
    layout::{Panel, Rect, arrange::HEAD},
    widgets::place,
    workspace::{Drag, Workspace},
};

pub(crate) use layers::SoloLayer;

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
        let folded = self.settings.layout.fold.contains(&p);
        let carried = matches!(&self.drag, Some(Drag::Panel { panel, at: Some(_), .. }) if *panel == p);
        let tabbed = tabs.len() > 1;
        // These two have tabs of their own in place of a title.
        let own_head = matches!(p, Panel::Browse | Panel::Tables);

        let mut heads = vec![];
        if tabbed {
            heads.push(self.tab_strip(p, tabs, folded, window, cx));
        }
        if own_head && !(tabbed && folded) || !tabbed {
            heads.push(self.panel_header(p, tabbed, folded, window, cx));
        }
        let body = (!folded).then(|| match p {
            Panel::Layers => self.layers_body(cx),
            Panel::Browse => self.browse_body(window, cx),
            Panel::Props => self.properties_body(window, cx),
            Panel::Health => self.health_body(window, cx),
            Panel::History => div()
                .px(px(14.))
                .py(px(2.))
                .text_color(theme.ink2)
                .child("Changes are not listed here yet. Undo and redo go through them one by one.")
                .into_any_element(),
            Panel::Tables => self.tables_body(cx),
        });
        place(rect)
            .id(("panel", p as usize))
            .role(Role::Region)
            .aria_label(p.title())
            .group("panel")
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

    /// Tells the layout how tall a panel's contents are, so it can be just that tall.
    fn measure_panel(&self, panel: Panel, body: Div, cx: &mut Context<Self>) -> Div {
        let view = cx.entity().downgrade();
        let known = self.natural_heights.get(&panel).copied();
        body.on_children_prepainted(move |b, _, cx| {
            let (Some(first), Some(last)) = (b.first(), b.last()) else {
                return;
            };
            let high = HEAD + 8. + f32::from(last.bottom() - first.top()).ceil() + 8.;
            if known.is_some_and(|k| (k - high).abs() < 1.) {
                return;
            }
            let view = view.clone();
            cx.defer(move |cx| {
                let _ = view.update(cx, |this, cx| {
                    this.natural_heights.insert(panel, high);
                    cx.notify();
                });
            });
        })
    }
}
