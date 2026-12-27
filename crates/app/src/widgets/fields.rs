//! Text boxes, and buttons that open a list of choices.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Context, Div, ElementId, Entity, InteractiveElement, MouseButton, MouseDownEvent, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::*, px,
};
use gpui_base::input::{Input, InputState, Textarea, TextareaState};

use crate::{
    layout::Rect,
    theme::Theme,
    widgets::{
        buttons::press,
        icons::{self, icon},
        place::rect,
        rows::{INSET, ROW},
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
        .when(!focused, |s| {
            s.hover(move |s| s.bg(over)).capture_any_mouse_down(gone_to(state))
        })
        .child(Input::new(state))
}

/// A box for text of many lines, as high as its state says.
pub(crate) fn text_area(state: &Entity<TextareaState>, theme: &Theme, window: &Window, cx: &App) -> Div {
    let focused = gpui::Focusable::focus_handle(state.read(cx), cx).is_focused(window);
    div()
        .px(px(9.))
        .py(px(6.))
        .rounded(px(7.))
        .border_1()
        .border_color(if focused { theme.act } else { theme.line })
        .bg(theme.field)
        // What floats over the window is painted without the line height of the window, which rows would then not have.
        .line_height(px(17.5))
        .child(Textarea::new(state))
}

/// The first press in a box selects all that is in it, so that what is typed takes its place. The next one puts the
/// caret where it is.
fn gone_to(state: &Entity<InputState>) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let state = state.clone();
    move |press, window, cx| {
        if press.button != MouseButton::Left {
            return;
        }
        // The input would put its caret there, and take the smallest movement for a selection.
        window.prevent_default();
        state.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
    }
}

/// The same in a row of the panel: plain words, and a box only when it is pointed at or typed in. It has words for when
/// it is empty, and a unit that stands after a figure.
pub(crate) fn row_field(
    state: &Entity<InputState>,
    (placeholder, unit): (SharedString, &'static str),
    theme: &Theme,
    window: &Window,
    cx: &App,
) -> Div {
    let input = state.read(cx);
    let focused = gpui::Focusable::focus_handle(input, cx).is_focused(window);
    let words = input.value();
    let grey = |words: &'static str| div().flex_none().text_color(theme.ink3).child(words);
    let at_end = (!unit.is_empty()).then(|| grey(unit));
    let unit = (!unit.is_empty() && !words.is_empty()).then(|| grey(unit));
    let shown = if words.is_empty() {
        div().text_color(theme.ink3).child(placeholder)
    } else {
        div().child(words)
    };
    let shown = shown.min_w_0().truncate();
    // The box itself cuts long words off without saying so, so what is read while nobody types is drawn over it.
    let shown = div()
        .absolute()
        .inset_0()
        .pl(px(INSET - 1.))
        // Words that are cut off end at the edge of the box, so that a narrow one shows as much as it can.
        .pr(px(2.))
        .flex()
        .items_center()
        .gap(px(4.))
        .child(shown)
        .children(unit);
    row_look(div(), focused, theme)
        .child(
            div()
                .flex_1()
                .min_w_0()
                // The input keeps 10 free after the caret, which a narrow box needs for its figure.
                .when(at_end.is_none(), |s| s.mr(px(-8.)))
                .when(!focused, |s| s.opacity(0.))
                .child(Input::new(state)),
        )
        .children(at_end.filter(|_| focused))
        .when(!focused, |s| s.child(shown).capture_any_mouse_down(gone_to(state)))
}

/// Why what was typed in a row cannot be done, for beneath its box.
pub(crate) fn refusal(why: Option<&str>, theme: &Theme) -> Option<Div> {
    let words = div().px(px(INSET - 1.)).my(px(4.)).text_color(theme.err);
    why.map(|why| words.child(why.to_owned()))
}

/// A button in a row of the panel, plain until it is pointed at.
pub(crate) fn row_button(id: impl Into<ElementId>, name: impl Into<SharedString>, theme: &Theme) -> Stateful<Div> {
    row_look(press(id, name, theme), false, theme).w_full().gap(px(6.))
}

/// The box round a value in a row, 27 high unless there is more in it.
fn row_look<E: Styled + InteractiveElement + FluentBuilder>(body: E, focused: bool, theme: &Theme) -> E {
    let (field, line) = (theme.field, theme.line);
    body.relative()
        .flex()
        .items_center()
        .min_h(px(27.))
        .px(px(INSET - 1.))
        .rounded(px(7.))
        .border_1()
        .border_color(if focused { theme.act } else { gpui::transparent_black() })
        .when(focused, |s| s.bg(field))
        .when(!focused, |s| {
            s.group_hover(ROW, move |s| s.bg(field).border_color(line))
        })
}

/// A button in a row that shows a value and opens the list to choose it from.
pub(crate) fn row_chooser(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    row_button(id, name, theme)
        .role(Role::ComboBox)
        .child(div().flex_1().min_w_0().truncate().child(value.into()))
        .child(row_caret(theme))
}

/// The caret of a button in a row, there while the row is pointed at.
pub(crate) fn row_caret(theme: &Theme) -> Div {
    div()
        .absolute()
        .right(px(5.))
        .rounded(px(4.))
        .bg(theme.field)
        .text_color(theme.ink3)
        .opacity(0.)
        .group_hover(ROW, |s| s.opacity(1.))
        .child(icon(icons::CARET).size(px(14.)))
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
