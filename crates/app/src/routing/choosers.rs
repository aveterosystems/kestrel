//! What is chosen for tracks and vias, where it can be seen and changed: in the panel, and at the foot of the window
//! for when the panel is hidden.

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::choices::{CORNERS, MODES, RoutingChoices, THROUGH, name};
use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{chooser, opens, tip},
    workspace::Workspace,
};

/// One thing to choose. The command steps to the next.
struct Choice {
    command: &'static str,
    title: &'static str,
    now: &'static str,
    lines: fn(&Workspace) -> Vec<MenuLine>,
}

impl Workspace {
    /// Everything there is to choose for the tool in hand.
    fn routing_choices(&self) -> Vec<Choice> {
        let now = self.settings.routing;
        let mut all = vec![Choice {
            command: "mode",
            title: "Obstacles",
            now: name(&MODES, now.mode),
            lines: |this| lines(MODES, this.settings.routing.mode, |choices, mode| choices.mode = mode),
        }];
        if self.tool != "via" {
            all.push(Choice {
                command: "corners",
                title: "Corners",
                now: name(&CORNERS, now.corners),
                lines: |this| {
                    let now = this.settings.routing.corners;
                    lines(CORNERS, now, |choices, corners| choices.corners = corners)
                },
            });
        }
        if self.why_one_kind_of_via().is_none() {
            all.push(Choice {
                command: "viakind",
                title: "Vias",
                now: name(&THROUGH, now.through),
                lines: |this| {
                    let now = this.settings.routing.through;
                    lines(THROUGH, now, |choices, through| choices.through = through)
                },
            });
        }
        all
    }

    /// The choices in the panel, two beside each other.
    pub(super) fn choice_boxes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let all = self.routing_choices();
        let rows = all.chunks(2).enumerate().map(|(n, pair)| {
            let boxes = pair
                .iter()
                .map(|one| self.choice_box(one.command, one.title, one.now, cx, one.lines));
            let boxes: Vec<_> = boxes.collect();
            div()
                .when(n > 0, |s| s.mt(px(6.)))
                .flex()
                .gap(px(14.))
                .children(boxes)
                .into_any_element()
        });
        rows.collect()
    }

    /// The choices at the foot of the window, while a tool that lays copper is in hand.
    pub(crate) fn routing_choices_in_short(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.lays_copper() {
            return None;
        }
        let theme = &self.theme;
        let all = self.routing_choices().into_iter().map(|one| {
            let id = SharedString::from(format!("foot-{}", one.command));
            let button = chooser(id, one.title, one.now, theme)
                .h(px(23.))
                .px(px(6.))
                .text_color(theme.ink)
                .tooltip(tip(theme, one.title, self.keys.text(one.command)));
            open_list(button, cx, one.lines)
        });
        Some(div().flex().gap(px(4.)).mr(px(14.)).children(all.collect::<Vec<_>>()))
    }

    /// What is chosen, under its name and the key for the next, with a list to choose another from.
    pub(super) fn choice_box(
        &self,
        id: &'static str,
        title: &'static str,
        now: impl Into<SharedString>,
        cx: &mut Context<Self>,
        lines: impl Fn(&Self) -> Vec<MenuLine> + 'static,
    ) -> Div {
        let theme = &self.theme;
        let button = chooser(id, title, now, theme)
            .w_full()
            .h(px(27.))
            .px(px(9.))
            .rounded(px(7.))
            .border_1()
            .border_color(theme.line)
            .bg(theme.field);
        let title = div()
            .flex()
            .justify_between()
            .text_size(px(12.))
            .text_color(theme.ink3)
            .mb(px(1.))
            .child(title)
            .child(self.keys.text(id));
        div()
            .flex_1()
            .min_w_0()
            .child(title)
            .child(open_list(button, cx, lines))
    }
}

/// The list to choose from, with what is chosen ticked.
fn lines<T: Copy + PartialEq + 'static, const N: usize>(
    all: [(T, &'static str); N],
    now: T,
    set: fn(&mut RoutingChoices, T),
) -> Vec<MenuLine> {
    let line = |(one, name)| {
        MenuLine::new(name, move |this: &mut Workspace, _, cx| {
            this.choose_routing(cx, |choices| set(choices, one))
        })
        .on(one == now)
    };
    all.map(line).into()
}

fn open_list(
    button: gpui::Stateful<Div>,
    cx: &mut Context<Workspace>,
    lines: impl Fn(&Workspace) -> Vec<MenuLine> + 'static,
) -> gpui::Stateful<Div> {
    opens(button, cx, move |this, at, window, cx| {
        let list = lines(this).into_iter().map(Some).collect();
        this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
    })
}
