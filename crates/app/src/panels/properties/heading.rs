//! The top of the panel: a small picture of the thing, its name, a line about it, and what can be done with it.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::*, px, relative,
};

use crate::{
    overlays::OverlayContent,
    widgets::{icon, icon_button, icons, marked, opens, tip},
    workspace::{View, Workspace},
};

/// The most buttons beside a name. With more to do, the last one opens the rest.
const MOST: usize = 3;

/// A command with the name it has in this place.
pub(crate) type Named = (&'static str, &'static str);

impl Workspace {
    /// The name of the thing, a line about it, and what can be done with it.
    pub(crate) fn heading(
        &self,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
        buttons: Vec<Stateful<Div>>,
    ) -> AnyElement {
        let about = about.into();
        let about = (!about.is_empty()).then(|| div().child(marked(about)).into_any_element());
        self.heading_of(None, title, about, buttons)
    }

    /// The same with a picture, and with a line that may be more than words.
    pub(super) fn heading_of(
        &self,
        picture: Option<AnyElement>,
        title: impl Into<SharedString>,
        about: Option<AnyElement>,
        buttons: Vec<Stateful<Div>>,
    ) -> AnyElement {
        let name = div()
            .flex_1()
            .min_w_0()
            .text_size(px(17.))
            .line_height(relative(1.25))
            .font_weight(FontWeight::SEMIBOLD)
            .overflow_hidden()
            .child(marked(title));
        // The buttons stand beside the name alone, so that the line about it has the whole width.
        let buttons = (!buttons.is_empty()).then(|| div().flex().flex_none().my(px(-3.)).children(buttons));
        let words = div()
            .flex_1()
            .min_w_0()
            .child(div().flex().items_center().child(name).children(buttons))
            .children(about.map(|about| div().pr(px(4.)).text_color(self.theme.ink3).child(about)));
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(14.))
            .pr(px(10.))
            .pt(px(5.))
            .pb(px(11.))
            .children(picture.map(|picture| self.picture_box(picture)))
            .child(words)
            .into_any_element()
    }

    /// An icon as the picture of a thing that has none of its own.
    pub(super) fn icon_picture(body: &'static str) -> AnyElement {
        icon(body).size(px(22.)).into_any_element()
    }

    fn picture_box(&self, picture: AnyElement) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(38.))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(self.theme.field)
            .text_color(self.theme.ink2)
            .child(picture)
    }

    /// The commands of a heading as icons.
    pub(crate) fn head_commands(&self, commands: &[Named], cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let shown = if commands.len() > MOST {
            MOST - 1
        } else {
            commands.len()
        };
        let (shown, rest) = commands.split_at(shown);
        let mut buttons: Vec<_> = shown.iter().map(|(id, name)| self.head_command(id, name, cx)).collect();
        if !rest.is_empty() {
            let rest: Vec<_> = rest.iter().map(|command| command.0).collect();
            let more = self.head_button("more", "More", icons::DOTS);
            buttons.push(opens(more, cx, move |this, at, window, cx| {
                let lines = rest.iter().map(|id| this.command_item(id)).collect();
                this.open_overlay(OverlayContent::Menu(lines, None), at, window, cx);
            }));
        }
        buttons
    }

    /// The command that shows the same thing on the other drawing, if one drawing is on show and there is another.
    pub(super) fn other_drawing(&self) -> Option<Named> {
        match self.view {
            View::Schematic if self.design.has_board => Some(("vboard", "Show on the board")),
            View::Board if !self.design.schematic.instances.is_empty() => Some(("vsch", "Show on the schematic")),
            _ => None,
        }
    }

    fn head_command(&self, id: &'static str, name: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let ready = self.is_available(id);
        let is_locked = id == "lock" && self.all_locked();
        icon_button(id, name, icons::action(id, is_locked), false, &self.theme)
            .size(px(28.))
            .when(is_locked, |s| s.text_color(self.theme.gold_text))
            .when(!ready, |s| s.aria_description("Not available").opacity(0.4))
            .tooltip(tip(&self.theme, self.about_command(id, name), self.keys.text(id)))
            .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
    }

    /// One button of a heading, for what no command does.
    pub(crate) fn head_button(&self, id: &'static str, name: &'static str, body: &'static str) -> Stateful<Div> {
        let button = icon_button(id, name, body, false, &self.theme).size(px(28.));
        button.tooltip(tip(&self.theme, name, String::new()))
    }
}
