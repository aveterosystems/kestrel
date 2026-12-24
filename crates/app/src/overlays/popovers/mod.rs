//! The small windows that open under a button. This file opens them, frames them and holds the rows they share.
//!
//! - `board_view`: what the board shows; `selection_filter`: what a click can select
//! - `layouts`: layouts and panels; `toolbar_tools`: which tools the toolbar shows
//! - `appearance`: dark or light, schemes and colours; `colour_editor`: changing one colour

mod appearance;
mod board_view;
mod colour_editor;
mod layouts;
mod selection_filter;
mod toolbar_tools;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, IntoElement, Role, Styled, Window, div, prelude::*,
    px,
};
use gpui_base::input::InputState;

use crate::{
    layout::Rect,
    overlays::OverlayContent,
    widgets::{button, field, follows, press, quiet, wash},
    workspace::Workspace,
};

pub(crate) use colour_editor::ColourOf;

/// The small windows that open under a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Popover {
    View,
    Filter,
    Layout,
    Looks,
    Tools,
}

impl Workspace {
    pub(crate) fn open_popover(&mut self, pop: Popover, at: Option<Rect>, window: &mut Window, cx: &mut Context<Self>) {
        let mid = f32::from(window.viewport_size().width) / 2. - 126.;
        self.open_overlay(
            OverlayContent::Popover(pop),
            at.unwrap_or(Rect::new(mid, 62., 0., 0.)),
            window,
            cx,
        );
    }

    pub(super) fn popover_view(&mut self, pop: Popover, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = self.theme.clone();
        let list: Vec<AnyElement> = match pop {
            Popover::View => self.board_view_popover(window, cx),
            Popover::Filter => self.selection_filter_popover(cx),
            Popover::Layout => self.layouts_popover(window, cx),
            Popover::Looks => self.appearance_popover(cx),
            Popover::Tools => self.toolbar_tools_popover(cx),
        };
        let name = match pop {
            Popover::View => "What the board shows",
            Popover::Filter => "Selection filter",
            Popover::Layout => "Layout and panels",
            Popover::Looks => "Appearance",
            Popover::Tools => "Tools on the toolbar",
        };
        let high = f32::from(window.viewport_size().height) - 60.;
        div().child(follows(
            div()
                .id("pop")
                .role(Role::Dialog)
                .aria_label(name)
                .w(px(252.))
                .max_h(px(high))
                .overflow_y_scroll()
                .px(px(14.))
                .pt(px(4.))
                .pb(px(14.))
                .rounded(px(12.))
                .bg(theme.float)
                .shadow(theme.lift()),
            &self.scroll("pop"),
            div().children(list),
        ))
    }

    fn popover_heading(&self, name: &'static str) -> Div {
        div()
            .flex()
            .justify_between()
            .items_center()
            .pt(px(11.))
            .pb(px(5.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(name)
    }

    /// Something the user saved under a name, to use again or delete.
    fn saved_row(
        &self,
        i: usize,
        what: &str,
        name: String,
        again: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let theme = &self.theme;
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                press(("mine", i), format!("Use the {what} {name}"), theme)
                    .flex_1()
                    .min_w_0()
                    .h(px(25.))
                    .px(px(9.))
                    .rounded(px(8.))
                    .hover(|s| s)
                    .child(wash(theme.raised, 8.))
                    .child(div().relative().min_w_0().truncate().child(name.clone()))
                    .on_click(again),
            )
            .child(
                quiet(("forget", i), "Delete", false, theme)
                    .aria_label(format!("Delete the {what} {name}"))
                    .on_click(delete),
            )
            .into_any_element()
    }

    /// A box for a name, and a button to save under it.
    fn save_row(
        &self,
        name: &Entity<InputState>,
        save: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        div()
            .flex()
            .gap(px(4.))
            .mt(px(6.))
            .child(field(name, &self.theme, window, cx).flex_1().min_w_0())
            .child(button("save", "Save", &self.theme).on_click(save))
            .into_any_element()
    }
}

fn slide_row(name: &'static str, slider: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .min_h(px(26.))
        .child(div().w(px(74.)).flex_none().child(name))
        .child(slider)
}
