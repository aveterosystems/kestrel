//! A part of a panel that opens and shuts, and the rows and lists inside panels.

use ecad_text::plain;
use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    ScrollHandle, SharedString, Stateful, Styled, Window, div, prelude::*, px,
};
use gpui_base::Scrollbar;

use crate::{
    layout::Part,
    theme::Theme,
    widgets::{EASE, eased, follows, icons, marked, press, turned, wash},
    workspace::Workspace,
};

impl Workspace {
    /// A titled part of a panel that folds away.
    pub(crate) fn section(
        &mut self,
        name: &'static str,
        note: impl Into<SharedString>,
        body: Vec<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.settings.layout.has(Part::Properties, name) {
            return div().into_any_element();
        }
        let theme = self.theme.clone();
        let shut = self.settings.layout.is_section_shut(name);
        let key = |k: &str| SharedString::from(format!("{k} {name}"));
        let open = eased(key("open"), f32::from(u8::from(!shut)), 260, EASE, window, cx);
        let note = note.into();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .border_t_1()
            .border_color(theme.line)
            .child(
                div()
                    .id(key("section"))
                    .group("section")
                    .flex()
                    .items_center()
                    .child(
                        press(key("fold"), name, &theme)
                            .debug_selector(|| name.into())
                            .aria_expanded(!shut)
                            .flex_1()
                            .h(px(32.))
                            .px(px(14.))
                            .gap(px(4.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name)
                            .child(caret(key("turn").into(), shut, "section", &theme, window, cx))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.fold_section(name, cx);
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                                    let at = [e.position.x, e.position.y].map(f32::from);
                                    this.section_menu(name, at, window, cx);
                                }),
                            ),
                    )
                    .when(!note.is_empty(), |s| {
                        s.child(div().pr(px(14.)).text_size(px(12.)).text_color(theme.ink3).child(note))
                    }),
            )
            .child(gpui_base::motion::MotionReveal::new(
                key("reveal"),
                open,
                div()
                    .px(px(14.))
                    .pt(px(1.))
                    .pb(px(9.))
                    .opacity(open.clamp(0., 1.))
                    .children(body)
                    .into_any_element(),
            ))
            .into_any_element()
    }

    pub(crate) fn fold_section(&mut self, name: &'static str, cx: &mut Context<Self>) {
        self.settings.layout.toggle_section(name);
        self.save_settings_soon(cx);
        cx.notify();
    }

    /// What a folded section holds, for the end of its title. An open one shows it already.
    pub(crate) fn when_shut(&self, name: &str, holds: impl FnOnce(&Self) -> String) -> String {
        if self.settings.layout.is_section_shut(name) {
            holds(self)
        } else {
            String::new()
        }
    }

    /// Whether the properties are still settling in after a new selection, from 0 to 1.
    pub(super) fn settled(&self, window: &Window, cx: &gpui::App) -> f32 {
        crate::widgets::progress(self.selected_at, 170, window, cx)
    }
}

/// The caret that shows whether something is folded.
pub(crate) fn caret(
    id: ElementId,
    shut: bool,
    group: &'static str,
    theme: &Theme,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let turn = eased(id, if shut { -90. } else { 0. }, 250, EASE, window, cx);
    div()
        .flex_none()
        .size(px(14.))
        .when(!shut, |s| s.opacity(0.55).group_hover(group, |s| s.opacity(1.)))
        .text_color(theme.ink3)
        .child(turned(icons::CARET, turn).size(px(14.)))
}

/// A row of a list: a name, and something small after it.
pub(crate) fn list_line(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    small: impl Into<SharedString>,
    on: bool,
    high: f32,
    theme: &Theme,
) -> Stateful<Div> {
    let (name, small) = (name.into(), small.into());
    list_row(id, &name, on, high, theme)
        .child(div().relative().flex_1().min_w_0().truncate().child(marked(name)))
        .when(!small.is_empty(), |s| {
            s.child(
                div()
                    .relative()
                    .flex_shrink_1()
                    .max_w(gpui::relative(0.6))
                    .truncate()
                    .text_size(px(11.5))
                    .text_color(if on { theme.pick_ink } else { theme.ink3 })
                    .child(marked(small)),
            )
        })
}

/// The ground of a row of a list, with what it is called for those who cannot see it.
pub(crate) fn list_row(id: impl Into<ElementId>, name: &str, on: bool, high: f32, theme: &Theme) -> Stateful<Div> {
    press(id, plain(name), theme)
        .aria_selected(on)
        .w_full()
        .h(px(high))
        .px(px(9.))
        .gap(px(8.))
        .rounded(px(8.))
        .hover(|s| s)
        .when(on, |s| s.text_color(theme.pick_ink))
        .when(!on, |s| s.child(wash(theme.raised, 8.)))
}

/// A line of a list whose words may take a second line, for a finding that says more than one row holds.
pub(crate) fn wrapped_line(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    high: f32,
    theme: &Theme,
) -> Stateful<Div> {
    let name = name.into();
    press(id, plain(&name), theme)
        .w_full()
        .min_h(px(high))
        .py(px(3.))
        .px(px(9.))
        .rounded(px(8.))
        .hover(|s| s)
        .child(wash(theme.raised, 8.))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .line_clamp(2)
                .child(marked(name)),
        )
}

/// Something that scrolls down, filling what is left of its panel.
pub(crate) fn scroller(id: &'static str, scroll: &ScrollHandle, body: impl IntoElement) -> Div {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        // In a row it would otherwise grow to its longest line instead of cutting it short.
        .min_w_0()
        .child(follows(div().id(id).size_full().overflow_y_scroll(), scroll, body))
        .child(div().absolute().inset_0().child(Scrollbar::vertical(scroll)))
}
