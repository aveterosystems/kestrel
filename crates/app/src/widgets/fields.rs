//! Text boxes, and buttons that open a list of choices.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Context, Div, ElementId, Entity, InteractiveElement, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::*, px,
};
use gpui_base::input::{Input, InputState};

use crate::{
    layout::Rect,
    theme::Theme,
    widgets::{
        buttons::press,
        icons::{self, icon},
        place::rect,
    },
};

/// A box to type in.
pub(crate) fn field(state: &Entity<InputState>, theme: &Theme, window: &Window, cx: &App) -> Div {
    let focused = gpui::Focusable::focus_handle(state.read(cx), cx).is_focused(window);
    let over = theme.pick;
    div()
        .flex()
        .items_center()
        .h(px(27.))
        .px(px(9.))
        .rounded(px(7.))
        .border_1()
        .border_color(if focused { theme.act } else { theme.line })
        .bg(theme.field)
        .when(!focused, |s| s.hover(move |s| s.bg(over)))
        .child(Input::new(state))
}

/// Opens something from a button, which is told where the button is.
pub(crate) fn opens<V: 'static>(
    button: Stateful<Div>,
    cx: &mut Context<V>,
    open: impl Fn(&mut V, Rect, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let spot = Rc::new(Cell::new(Rect::default()));
    let seen = spot.clone();
    button
        .child(
            canvas(move |b, _, _| seen.set(rect(b)), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .on_click(cx.listener(move |this, _, window, cx| open(this, spot.get(), window, cx)))
}

/// A button that shows a value and opens the list to choose it from.
pub(crate) fn chooser(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let over = theme.ink;
    press(id, name, theme)
        .role(Role::ComboBox)
        .min_w_0()
        .flex_shrink_1()
        .gap(px(3.))
        .rounded(px(6.))
        .hover(move |s| s.text_color(over))
        .child(div().min_w_0().truncate().child(value.into()))
        .child(icon(icons::CARET).size(px(14.)))
}

/// A chooser in a panel, in a box as wide as it may be.
pub(crate) fn boxed_chooser(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    chooser(id, name, value, theme)
        .w_full()
        .h(px(27.))
        .px(px(9.))
        .rounded(px(7.))
        .border_1()
        .border_color(theme.line)
        .bg(theme.field)
}

/// A chooser on the row beside the tools, for how the tool in hand works, with its name and key as the tip.
pub(crate) fn tool_chooser(
    id: impl Into<ElementId>,
    name: &'static str,
    value: impl Into<SharedString>,
    keys: String,
    theme: &Theme,
) -> Stateful<Div> {
    chooser(id, name, value, theme)
        .h(px(24.))
        .px(px(7.))
        .text_color(theme.ink)
        .bg(theme.field)
        .tooltip(super::tip(theme, name, keys))
}

/// The name typed in a box, which is then emptied. With no name yet, the box is ready for one.
pub(crate) fn name_from(input: &Entity<InputState>, window: &mut Window, cx: &mut App) -> Option<String> {
    let name = input.read(cx).value().trim().to_owned();
    input.update(cx, |i, cx| {
        if name.is_empty() {
            i.focus(window, cx);
        } else {
            i.set_value("", window, cx);
        }
    });
    (!name.is_empty()).then_some(name)
}
