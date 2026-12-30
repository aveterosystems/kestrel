//! Choices that are drawn, each with its name below, of which one is on.

use gpui::{
    AnyElement, Context, Div, InteractiveElement, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Toggled, Window, div, prelude::*, px,
};

use crate::{theme::Theme, widgets::buttons::press};

/// How wide the drawing of a choice is.
pub(crate) const TILE: f32 = 128.;

/// Drawings of which one is on, with their names. They go on in another line where there is no room.
pub(crate) fn tiles<V: 'static>(
    id: &'static str,
    list: Vec<(AnyElement, SharedString)>,
    on: Option<usize>,
    theme: &Theme,
    cx: &mut Context<V>,
    pick: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static + Clone,
) -> Stateful<Div> {
    let tile = |(i, (drawing, name)): (usize, (AnyElement, SharedString))| {
        let is_on = on == Some(i);
        let pick = pick.clone();
        let over = theme.ink3;
        press((id, i), name.clone(), theme)
            .role(Role::RadioButton)
            .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
            .debug_selector(move || format!("{id} {i}"))
            .flex_col()
            .items_start()
            .p(px(3.))
            .gap(px(4.))
            .rounded(px(8.))
            .border_1()
            .border_color(if is_on { theme.act } else { theme.line })
            .when(!is_on, |s| s.hover(move |s| s.border_color(over)))
            .text_color(if is_on { theme.ink } else { theme.ink2 })
            .child(drawing)
            .child(div().px(px(5.)).pb(px(3.)).max_w(px(TILE)).truncate().child(name))
            .on_click(cx.listener(move |this, _, window, cx| pick(this, i, window, cx)))
    };
    let tiles: Vec<_> = list.into_iter().enumerate().map(tile).collect();
    div()
        .id(id)
        .role(Role::RadioGroup)
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .children(tiles)
}
