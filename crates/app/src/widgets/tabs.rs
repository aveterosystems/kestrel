//! Tabs with a line under the one that is open.

use gpui::{
    Context, FontWeight, InteractiveElement, ParentElement, Role, Stateful, StatefulInteractiveElement, Styled, Window,
    prelude::*, px,
};

use crate::{
    theme::Theme,
    widgets::{
        buttons::press,
        sliding::{glide, underline},
    },
};

pub(crate) fn tabs<V: 'static>(
    id: &'static str,
    about: &'static str,
    names: impl IntoIterator<Item = &'static str>,
    on: Option<usize>,
    theme: &Theme,
    cx: &mut Context<V>,
    pick: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static + Clone,
) -> Stateful<gpui::Div> {
    glide(id, on, underline(theme))
        .role(Role::TabList)
        .aria_label(about)
        .flex()
        .h_full()
        .children(names.into_iter().enumerate().map(|(i, name)| {
            let (is_on, over, pick) = (on == Some(i), theme.ink, pick.clone());
            press(i, name, theme)
                .debug_selector(|| name.into())
                .role(Role::Tab)
                .aria_selected(is_on)
                .h_full()
                .px(px(10.))
                .text_color(if is_on { theme.ink } else { theme.ink3 })
                .when(is_on, |s| s.font_weight(FontWeight::MEDIUM))
                .hover(move |s| s.text_color(over))
                .child(name)
                .on_click(cx.listener(move |this, _, window, cx| pick(this, i, window, cx)))
        }))
}
