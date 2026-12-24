//! The window: what differs, what each change means, and the buttons.

use gpui::{
    Context, Div, FontWeight, ParentElement, Role, Stateful, Styled, Window, div, prelude::*, px, uniform_list,
};
use gpui_base::{Scrollbar, motion::Easing};

use super::{lines::LINE, review::Review};
use crate::{
    widgets::{Seg, button, choice, eased, main_button, seg},
    workspace::Workspace,
};

const TITLE: &str = "Update board from schematic";
const WIDE: f32 = 440.;

impl Workspace {
    pub(crate) fn update_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let screen = window.viewport_size();
        let list = self.update_list(f32::from(screen.height) * 0.5, cx);
        let (about, foot, matching) = (self.about_change(), self.update_foot(cx), self.matching_line(cx));
        let theme = &self.theme;
        let heading = div()
            .px(px(24.))
            .text_size(px(18.))
            .line_height(px(25.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(TITLE);
        let whole = div()
            .id("update")
            .role(Role::Dialog)
            .aria_label(TITLE)
            .debug_selector(|| "update window".into())
            .w(px(wide(window)))
            .flex()
            .flex_col()
            .py(px(20.))
            .rounded(px(14.))
            .bg(theme.float)
            .shadow(theme.lift())
            .child(heading)
            .child(matching)
            .child(list)
            .child(about)
            .child(foot);
        div().child(whole)
    }

    /// How far the window is moved to the right, so that both drawings can be seen beside it, and how dark what is
    /// behind it is then. It goes there with the first change that is looked at.
    pub(crate) fn update_aside(&self, window: &mut Window, cx: &mut Context<Self>) -> (f32, f32) {
        let review = self.board_update.review.as_ref();
        let is_aside = review.is_some_and(|review| review.chosen.is_some());
        let part = eased("aside", f32::from(u8::from(is_aside)), 240, Easing::EaseOut, window, cx);
        let room = (f32::from(window.viewport_size().width) - wide(window)) / 2. - 16.;
        (part * room.max(0.), 1. - part)
    }

    fn matching_line(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let kinds = seg(
            "matchBy",
            Seg::Plain,
            vec![choice("Symbol"), choice("Reference")],
            Some(usize::from(self.board_update.by_reference)),
            theme,
            cx,
            |this, i, window, cx| this.match_parts(i == 1, window, cx),
        );
        div()
            .px(px(24.))
            .mt(px(10.))
            .flex()
            .items_center()
            .justify_between()
            .child(div().text_color(theme.ink2).child("Match parts by"))
            .child(kinds)
    }

    fn update_list(&self, most: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let count = self.board_update.review.as_ref().map_or(0, |review| review.lines.len());
        // As far out as the lines reach beyond the words in them.
        let frame = div()
            .id("changes")
            .role(Role::ListBox)
            .aria_label("Changes")
            .relative()
            .mt(px(6.))
            .mx(px(16.));
        if count == 0 {
            let words = "The board already matches the schematic.";
            return frame
                .h(px(LINE))
                .px(px(8.))
                .flex()
                .items_center()
                .text_color(theme.ink2)
                .child(words);
        }
        let scroll = self.overlay_scroll();
        let lines = cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
            range.filter_map(|at| this.update_line(at, cx)).collect()
        });
        frame
            .h(px((count as f32 * LINE).min(most)))
            .child(
                uniform_list("changeLines", count, lines)
                    .track_scroll(&scroll)
                    .size_full(),
            )
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll)))
    }

    /// What the chosen change means, and why it cannot be made if it cannot.
    fn about_change(&self) -> Div {
        let theme = &self.theme;
        let review = self.board_update.review.as_ref().filter(|review| !review.is_empty());
        let chosen = review.and_then(|review| review.proposal(review.chosen?));
        let (words, why) = match chosen {
            Some(proposal) => (proposal.meaning.clone(), proposal.obstacle.clone()),
            None if review.is_some() => ("Choose a change to see it on the board and on its sheet.".into(), None),
            None => (String::new(), None),
        };
        div()
            .debug_selector(|| "about change".into())
            .mx(px(24.))
            .mt(px(10.))
            // Room for most of what is said, so that the buttons keep their place.
            .min_h(px(54.))
            .text_color(if chosen.is_some() { theme.ink2 } else { theme.ink3 })
            .child(words)
            .children(why.map(|why| div().mt(px(2.)).text_color(theme.ink).child(why)))
    }

    fn update_foot(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let count = self
            .board_update
            .review
            .as_ref()
            .map_or(0, |review: &Review| review.accepted().count());
        let words = match count {
            0 => "Nothing chosen".to_owned(),
            1 => "Make 1 change".to_owned(),
            n => format!("Make {n} changes"),
        };
        let make = main_button("makeChanges", words, theme).debug_selector(|| "make changes".into());
        let make = if count == 0 {
            make.opacity(0.45)
        } else {
            make.on_click(cx.listener(|this, _, window, cx| this.make_changes(window, cx)))
        };
        let cancel = button("updateCancel", "Cancel", theme)
            .debug_selector(|| "Cancel".into())
            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx)));
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(6.))
            .mt(px(12.))
            .px(px(24.))
            .child(cancel)
            .child(make)
    }
}

fn wide(window: &Window) -> f32 {
    WIDE.min(f32::from(window.viewport_size().width) - 32.)
}
