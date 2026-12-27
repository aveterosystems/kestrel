//! The projects opened before the last one, four in a row.

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::{
    start::{
        listing::Listed,
        view::{GAP, REACH, Sizes},
    },
    widgets::{link, press},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn tiles(&self, sizes: Sizes, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let others: Vec<_> = self.start.listed.iter().enumerate().skip(1).collect();
        let tiles: Vec<_> = others
            .into_iter()
            .map(|(i, one)| self.tile(i, one, sizes, cx))
            .collect();
        div()
            .mx(px(-REACH))
            .mt(px(6.))
            .flex()
            .flex_wrap()
            .gap(px(GAP))
            .children(tiles)
    }

    fn tile(&self, i: usize, one: &Listed, sizes: Sizes, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let right = match one.is_there {
            true => one.opened.clone().map(|opened| div().child(opened).into_any_element()),
            false => Some(self.remove_link(i, one, cx)),
        };
        let folder = match one.is_there {
            true => one.folder.clone(),
            false => format!("Not found in {}", one.folder),
        };
        let name = div()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .when(!one.is_there, |s| s.text_color(theme.ink3))
            .child(one.name.clone());
        let inside = div()
            .w(px(sizes.tile[0]))
            .child(div().h(px(sizes.tile[1])).mb(px(6.)).child(self.board_picture(one)))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .gap(px(10.))
                    .text_color(theme.ink3)
                    .child(name.text_color(if one.is_there { theme.ink } else { theme.ink3 }))
                    .children(right.map(|right| div().flex_none().child(right))),
            )
            .child(div().truncate().text_color(theme.ink3).child(folder));
        if !one.is_there {
            return div().px(px(REACH)).py(px(8.)).child(inside).into_any_element();
        }
        let (path, edge) = (one.path.clone(), theme.edge());
        press(("recent", i), format!("Open {} in {}", one.name, one.folder), theme)
            .debug_selector(|| format!("recent {i}"))
            .px(px(REACH))
            .py(px(8.))
            .rounded(px(10.))
            .hover(move |s| s.shadow(edge))
            .child(inside)
            .on_click(cx.listener(move |this, _, window, cx| this.open_at(path.clone(), None, window, cx)))
            .into_any_element()
    }

    /// Takes a project off the list that is not where it was.
    pub(super) fn remove_link(&self, i: usize, one: &Listed, cx: &mut Context<Self>) -> AnyElement {
        let path = one.path.clone();
        link(("remove", i), "Remove", &self.theme)
            .debug_selector(|| format!("remove {i}"))
            .on_click(cx.listener(move |this, _, _, cx| this.forget_recent(&path, cx)))
            .into_any_element()
    }
}
