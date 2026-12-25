//! A row of choices with one marked.

use gpui::{
    Context, Div, FontWeight, InteractiveElement, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Toggled, Window, prelude::*, px,
};

use crate::{
    theme::Theme,
    widgets::{
        buttons::press,
        sliding::{glide, plate},
        tooltip::tip,
    },
};

/// One choice in a row of them.
pub(crate) struct Choice {
    pub name: SharedString,
    pub tip: Option<(SharedString, String)>,
}

pub(crate) fn choice(name: impl Into<SharedString>) -> Choice {
    Choice {
        name: name.into(),
        tip: None,
    }
}

/// How a row of choices looks.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Seg {
    /// In a panel, in the toolbar, or in the title bar.
    Plain,
    Big,
    /// Plain, with every button as wide as the next.
    Wide,
}

/// Buttons of which one is on.
pub(crate) fn seg<V: 'static>(
    id: &'static str,
    kind: Seg,
    list: Vec<Choice>,
    on: Option<usize>,
    theme: &Theme,
    cx: &mut Context<V>,
    pick: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static + Clone,
) -> Stateful<Div> {
    let (high, pad, inner) = match kind {
        Seg::Big => (31., 14., 25.),
        _ => (29., 10., 23.),
    };
    let wide = kind == Seg::Wide;
    glide(id, on, plate(theme, theme.thumb, 6., true))
        .role(Role::RadioGroup)
        .flex()
        .flex_none()
        .h(px(high))
        .p(px(3.))
        .rounded(px(if kind == Seg::Big { 9. } else { 8. }))
        .when(kind == Seg::Big, |s| s.bg(theme.panel).shadow(theme.edge()))
        .when(matches!(kind, Seg::Plain | Seg::Wide), |s| s.bg(theme.field))
        .children(list.into_iter().enumerate().map(|(i, c)| {
            let me = on == Some(i);
            let over = theme.ink;
            let pick = pick.clone();
            let selector = c.name.to_string();
            press(i, c.name.clone(), theme)
                .debug_selector(|| selector)
                .role(Role::RadioButton)
                .aria_toggled(if me { Toggled::True } else { Toggled::False })
                .h(px(inner))
                .rounded(px(6.))
                .justify_center()
                // A little room at the sides, so a long name never touches the plate under it.
                .when(wide, |s| s.flex_1().px(px(6.)))
                .when(!wide, |s| s.px(px(pad)))
                .text_color(if me { theme.ink } else { theme.ink3 })
                .when(me, |s| s.font_weight(FontWeight::MEDIUM))
                .hover(move |s| s.text_color(over))
                .when_some(c.tip, |s, (text, keys)| s.tooltip(tip(theme, text, keys)))
                .on_click(cx.listener(move |this, _, window, cx| pick(this, i, window, cx)))
                .child(c.name)
        }))
}
