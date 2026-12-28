//! A panel or a drawing being carried to another place.

use gpui::{Bounds, Context, Div, FontWeight, ParentElement, Styled, Window, point, px, size};
use gpui_base::motion::{Easing, Transition, transition};

use crate::{
    bom::TitleDrag,
    widgets::{NOTE, eased, floating, ms, place},
    workspace::{Drag, Workspace},
};

impl Workspace {
    /// What is under the pointer while a panel or a drawing is carried, and where it would land.
    pub(crate) fn carried_view(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let is_panel = matches!(self.drag, Some(Drag::Panel { at: Some(_), .. }));
        // Asked for in every picture, so that it begins from nothing.
        let edges = eased("edges", f32::from(u8::from(is_panel)), 160, Easing::EaseOut, window, cx);
        let (name, at, land, join) = match &self.drag {
            // Where it would land is marked between the titles.
            Some(Drag::Title {
                what: TitleDrag::Move { title, .. },
                at: Some(at),
                ..
            }) => (title.clone(), *at, None, false),
            Some(Drag::Panel {
                name,
                at: Some(at),
                drop,
                ..
            }) => (
                (*name).to_owned(),
                *at,
                drop.map(|d| d.rect),
                drop.is_some_and(|d| d.join),
            ),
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
                (name.to_owned(), *at, over.then_some(other), true)
            }
            _ => return vec![],
        };
        let theme = &self.theme;
        let mut out = vec![];
        // Every side that takes a panel shows itself as soon as one is on its way.
        if is_panel {
            out.extend(self.settings.layout.edges(&self.frame).map(|edge| {
                place(edge)
                    .opacity(edges)
                    .rounded(px(self.corner_radius()))
                    .bg(theme.link.opacity(0.1))
                    .border_1()
                    .border_dashed()
                    .border_color(theme.link.opacity(0.6))
            }));
        }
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
            floating(theme, NOTE)
                .absolute()
                .left(at.x + px(12.))
                .top(at.y + px(10.))
                .px(px(14.))
                .py(px(8.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(name),
        );
        out
    }
}
