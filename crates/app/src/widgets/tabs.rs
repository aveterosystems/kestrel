//! Tabs, with a raised plate under the one that is open that slides to the next. Every row of tabs is drawn from
//! these, whether it chooses a list inside a panel or one of several panels in one place, so they all look alike.
//! Only the views in the title bar are not: the open one is one shape with the drawing under it.

use gpui::{
    Context, ElementId, FontWeight, InteractiveElement, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, px,
};

use crate::{
    theme::Theme,
    widgets::{
        buttons::press,
        sliding::{glide, plate},
    },
};

/// A row of tabs, choosing one of a few things.
pub(crate) fn tabs<V: 'static>(
    id: &'static str,
    about: &'static str,
    names: impl IntoIterator<Item = &'static str>,
    on: Option<usize>,
    theme: &Theme,
    cx: &mut Context<V>,
    pick: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static + Clone,
) -> Stateful<gpui::Div> {
    tab_row(id, on, theme)
        .aria_label(about)
        .children(names.into_iter().enumerate().map(|(i, name)| {
            let pick = pick.clone();
            tab(i, name, on == Some(i), theme)
                .debug_selector(|| name.into())
                .on_click(cx.listener(move |this, _, window, cx| pick(this, i, window, cx)))
        }))
}

/// The ground of a row of tabs, with the plate under the open one.
pub(crate) fn tab_row(id: impl Into<ElementId>, on: Option<usize>, theme: &Theme) -> Stateful<gpui::Div> {
    glide(id, on, plate(theme, theme.thumb, 6., true))
        .role(Role::TabList)
        .flex()
        .items_center()
        .gap(px(2.))
        .p(px(1.))
}

/// One tab.
pub(crate) fn tab(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    on: bool,
    theme: &Theme,
) -> Stateful<gpui::Div> {
    let (name, over) = (name.into(), theme.ink);
    press(id, name.clone(), theme)
        .role(Role::Tab)
        .aria_selected(on)
        .h(px(23.))
        .px(px(10.))
        .rounded(px(6.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if on { theme.ink } else { theme.ink3 })
        .hover(move |s| s.text_color(over))
        .child(name)
}
