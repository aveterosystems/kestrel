//! Rows of names with their figures, and rows in columns.

use gpui::{
    AnyElement, Div, ElementId, FontWeight, IntoElement, MouseButton, ParentElement, SharedString, Stateful, Styled,
    div, prelude::*, px,
};

use crate::{
    theme::Theme,
    widgets::{marked, press, tip},
};

pub(crate) type Rows = Vec<(SharedString, AnyElement)>;

/// How wide the column of names is, and how far the words in a box stand from its edge. All values begin below each
/// other, in a box or not.
pub(crate) const NAME: f32 = 82.;
pub(crate) const INSET: f32 = 8.;

/// What a box in a row belongs to, so that it shows itself when the pointer is anywhere on the row.
pub(crate) const ROW: &str = "row";

/// A name with a box beside it, as wide as the panel lets it be.
pub(crate) fn named(theme: &Theme, name: impl Into<SharedString>, body: Div) -> Div {
    let name = div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(NAME))
        .h(px(27.))
        .pr(px(6.))
        .text_color(theme.ink3)
        .child(div().min_w_0().truncate().child(name.into()));
    div()
        .group(ROW)
        .flex()
        .min_h(px(29.))
        // The words keep to the edge of the panel's text, and only the box round them reaches past it.
        .mr(px(-INSET + 2.))
        .child(name)
        .child(body.flex_1().min_w_0())
}

/// What stands at the end of a row while it is pointed at, or while the keyboard goes from one thing to the next.
pub(crate) fn row_end(always: bool, theme: &Theme) -> Div {
    div()
        .absolute()
        .top(px(1.))
        .right(px(1.))
        .h(px(25.))
        .pl(px(4.))
        .pr(px(3.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .bg(theme.field)
        // It must not hide the row from the pointer, which would take it away again, but a press is not for the box.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(!always, |s| s.opacity(0.).group_hover(ROW, |s| s.opacity(1.)))
}

/// A word to press at the end of a row.
pub(crate) fn row_word(
    id: impl Into<ElementId>,
    word: &'static str,
    about: &'static str,
    theme: &Theme,
) -> Stateful<Div> {
    let over = theme.ink;
    press(id, about, theme)
        .px(px(5.))
        .rounded(px(5.))
        .text_size(px(12.))
        .text_color(theme.ink3)
        .hover(move |s| s.text_color(over))
        .tooltip(tip(theme, about, String::new()))
        .child(word)
}

pub(crate) fn text(s: impl Into<SharedString>) -> AnyElement {
    div().min_w_0().child(marked(s)).into_any_element()
}

pub(crate) fn row(name: impl Into<SharedString>, value: impl Into<SharedString>) -> (SharedString, AnyElement) {
    (name.into(), text(value))
}

/// Names with their values, one to a line.
pub(crate) fn pairs(theme: &Theme, rows: Rows) -> AnyElement {
    div()
        .line_height(px(21.))
        .children(rows.into_iter().map(|(name, value)| {
            div()
                .flex()
                .child(div().flex_none().w(px(NAME)).text_color(theme.ink3).child(name))
                .child(div().flex_1().min_w_0().pl(px(INSET)).child(value))
        }))
        .into_any_element()
}

/// The same, two to a line, with each column of names only as wide as it needs to be.
pub(crate) fn pairs_two(theme: &Theme, rows: Rows) -> AnyElement {
    let mut columns: [Vec<AnyElement>; 4] = Default::default();
    for (i, (name, value)) in rows.into_iter().enumerate() {
        let k = i % 2 * 2;
        columns[k].push(div().h(px(21.)).child(name).into_any_element());
        columns[k + 1].push(div().h(px(21.)).min_w_0().truncate().child(value).into_any_element());
    }
    div()
        .flex()
        .gap(px(10.))
        .line_height(px(21.))
        .children(columns.into_iter().enumerate().map(|(i, c)| {
            div()
                .when(i % 2 == 0, |s| s.flex_none().text_color(theme.ink3))
                .when(i % 2 == 1, |s| s.flex_1().min_w_0())
                .children(c)
        }))
        .into_any_element()
}

/// Figures side by side, each under its name.
pub(crate) fn totals(theme: &Theme, figures: Vec<(&'static str, String)>) -> AnyElement {
    let figures = figures.into_iter().map(|(name, figure)| {
        div()
            // A long figure takes room from the short ones beside it.
            .flex_auto()
            .child(div().text_size(px(12.)).text_color(theme.ink3).child(name))
            .child(div().font_weight(FontWeight::MEDIUM).child(figure))
    });
    div().flex().gap(px(12.)).children(figures).into_any_element()
}

/// A line of a small table. A width of 0 takes what is left, and a negative one is right-aligned.
pub(crate) fn cells(list: Vec<(f32, AnyElement)>) -> Div {
    let last = list.len().saturating_sub(1);
    div()
        .flex()
        .items_center()
        .h(px(23.))
        .children(list.into_iter().enumerate().map(|(i, (w, c))| {
            div()
                .min_w_0()
                .truncate()
                .when(i != last, |s| s.pr(px(12.)))
                .when(w == 0., |s| s.flex_1())
                .when(w != 0., |s| s.flex_none().w(px(w.abs())))
                .when(w < 0., |s| s.text_right())
                .child(c)
        }))
}

/// The title of a column.
pub(crate) fn grey(text: &'static str, theme: &Theme) -> AnyElement {
    div().text_color(theme.ink3).child(text).into_any_element()
}
