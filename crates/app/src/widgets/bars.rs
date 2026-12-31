//! Bars: how much of something is used, and where a figure stands among those allowed.

use gpui::{Div, FontWeight, Hsla, ParentElement, SharedString, Styled, div, px, relative};

use crate::theme::Theme;

/// How much is used, from 0 to 1. Anything more fills it too.
fn share_bar(share: f32, colour: Hsla, theme: &Theme) -> Div {
    let share = share.clamp(0., 1.);
    let used = div().h_full().rounded_full().w(relative(share)).bg(colour);
    div().h(px(6.)).rounded_full().bg(theme.line).child(used)
}

/// A figure with what it is held against at the other end, how much of that it is, and a sentence about it.
pub(crate) fn measured(
    figure: String,
    against: Option<String>,
    share: Option<(f32, Hsla)>,
    sentence: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    let figure = div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(figure);
    let figures = div()
        .flex()
        .items_baseline()
        .justify_between()
        .child(figure)
        .children(against.map(|against| div().text_color(theme.ink3).child(against)));
    let bar = share.map(|(share, colour)| div().mt(px(7.)).child(share_bar(share, colour, theme)));
    let words = div().mt(px(6.)).text_size(px(12.)).text_color(theme.ink3);
    div().child(figures).children(bar).child(words.child(sentence.into()))
}

/// Places along a bar, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Marks {
    pub least: f32,
    pub most: f32,
    pub usual: f32,
    pub now: f32,
    /// Where the figure may come to lie, such as over boards as made.
    pub spread: Option<[f32; 2]>,
}

/// What is allowed as a green stretch, with a line at the usual and a mark where the figure stands now. Where it may
/// come to lie is a darker stretch round the mark, in the colour of warnings where it leaves what is allowed.
pub(crate) fn range_bar(marks: Marks, theme: &Theme) -> Div {
    let at = |place: f32| div().absolute().left(relative(place.clamp(0., 1.)));
    let allowed = at(marks.least)
        .h_full()
        .w(relative((marks.most - marks.least).clamp(0., 1.)))
        .rounded_full()
        .bg(theme.ok.opacity(0.45));
    let usual = at(marks.usual).h_full().w(px(2.)).ml(px(-1.)).bg(theme.ok);
    let spread = marks.spread.map(|[low, high]| {
        let inside = low >= marks.least && high <= marks.most;
        at(low)
            .top(px(-2.))
            .h(px(8.))
            .w(relative((high.min(1.) - low.max(0.)).max(0.)))
            .rounded_full()
            .bg(if inside { theme.ink2 } else { theme.warn }.opacity(0.6))
    });
    // The ground round the mark keeps it apart from what it stands on.
    let now = at(marks.now)
        .top(px(-6.))
        .ml(px(-3.5))
        .p(px(2.))
        .rounded(px(3.))
        .bg(theme.panel)
        .child(div().w(px(3.)).h(px(12.)).rounded(px(2.)).bg(theme.ink));
    div()
        .relative()
        .h(px(4.))
        .rounded_full()
        .bg(theme.line)
        .child(allowed)
        .child(usual)
        .children(spread)
        .child(now)
}
