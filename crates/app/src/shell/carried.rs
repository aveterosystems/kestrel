//! A panel or a drawing being carried to another place.

use gpui::{Bounds, Context, Div, FontWeight, ParentElement, Styled, Window, div, point, px, size};
use gpui_base::motion::{Transition, transition};

use crate::{
    widgets::{ms, place},
    workspace::{Drag, Workspace},
};

impl Workspace {
    /// What is under the pointer while a panel or a drawing is carried, and where it would land.
    pub(crate) fn carried_view(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let (name, at, land, join) = match &self.drag {
            Some(Drag::Panel {
                panel,
                at: Some(at),
                drop,
                ..
            }) => (panel.title(), *at, drop.map(|d| d.rect), drop.is_some_and(|d| d.join)),
            Some(Drag::Pane {
                second, at: Some(at), ..
            }) => {
                let other = self.sliding.drawn.panes[usize::from(!second)];
                let over = other.contains(at.x.into(), at.y.into());
                let name = match (second, self.settings.layout.twin) {
                    (true, _) => "Board",
                    (false, true) => "3D",
                    (false, false) => "Schematic",
                };
                (name, *at, over.then_some(other), true)
            }
            _ => return vec![],
        };
        let theme = &self.theme;
        let mut out = vec![];
        if let Some(r) = land {
            let to = Bounds::new(point(px(r.x), px(r.y)), size(px(r.w), px(r.h)));
            let b = transition(
                "land",
                to,
                Transition::new(ms(160)).easing(crate::widgets::EASE),
                window,
                cx,
            );
            out.push(
                place(crate::widgets::rect(b))
                    .rounded(px(if join { self.corner_radius() } else { 12. }))
                    .bg(theme.act.opacity(0.26))
                    .border_2()
                    .border_color(theme.act),
            );
        }
        out.push(
            div()
                .absolute()
                .left(at.x + px(12.))
                .top(at.y + px(10.))
                .px(px(14.))
                .py(px(8.))
                .rounded(px(12.))
                .bg(theme.float)
                .shadow(theme.lift())
                .font_weight(FontWeight::SEMIBOLD)
                .child(name),
        );
        out
    }
}
