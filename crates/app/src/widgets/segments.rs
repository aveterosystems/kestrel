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

pub struct Choice {
    pub name: SharedString,
    pub tip: Option<(SharedString, String)>,
}

pub fn choice(name: impl Into<SharedString>) -> Choice {
    Choice {
        name: name.into(),
        tip: None,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Seg {
    /// In a panel, in the toolbar, or in the title bar.
    Plain,
    Bar,
    Big,
    /// Plain, with every button as wide as the next.
    Wide,
}

/// Buttons of which one is on.
pub fn seg<V: 'static>(
    id: &'static str,
    kind: Seg,
    list: Vec<Choice>,
    on: Option<usize>,
    t: &Theme,
    cx: &mut Context<V>,
    pick: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static + Clone,
) -> Stateful<Div> {
    let (high, pad, inner) = match kind {
        Seg::Big => (31., 14., 25.),
        Seg::Bar => (30., 10., 24.),
        _ => (29., 10., 23.),
    };
    let wide = kind == Seg::Wide;
    glide(id, on, plate(t, t.thumb, 6., true))
        .role(Role::RadioGroup)
        .flex()
        .flex_none()
        .h(px(high))
        .p(px(3.))
        .rounded(px(if kind == Seg::Big { 9. } else { 8. }))
        .when(matches!(kind, Seg::Big | Seg::Bar), |s| s.bg(t.panel).shadow(t.edge()))
        .when(matches!(kind, Seg::Plain | Seg::Wide), |s| s.bg(t.field))
        .children(list.into_iter().enumerate().map(|(i, c)| {
            let me = on == Some(i);
            let over = t.ink;
            let pick = pick.clone();
            press(i, c.name.clone(), t)
                .role(Role::RadioButton)
                .aria_toggled(if me { Toggled::True } else { Toggled::False })
                .h(px(inner))
                .rounded(px(6.))
                .justify_center()
                .when(wide, |s| s.flex_1())
                .when(!wide, |s| s.px(px(pad)))
                .text_color(if me { t.ink } else { t.ink3 })
                .when(me, |s| s.font_weight(FontWeight::MEDIUM))
                .hover(move |s| s.text_color(over))
                .when_some(c.tip, |s, (text, keys)| s.tooltip(tip(t, text, keys)))
                .on_click(cx.listener(move |this, _, window, cx| pick(this, i, window, cx)))
                .child(c.name)
        }))
}
