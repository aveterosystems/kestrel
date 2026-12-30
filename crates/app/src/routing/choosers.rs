//! What is chosen for tracks and vias, where it can be seen and changed: on the row beside the tools.

use gpui::{Context, Div, ParentElement, SharedString, Styled, div, px};

use super::choices::{CORNERS, MODES, RoutingChoices, STYLES, THROUGH, TUNED, name};
use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{chooser, opens, tool_chooser},
    workspace::Workspace,
};

/// One thing to choose. The command steps to the next.
struct Choice {
    command: &'static str,
    title: &'static str,
    now: SharedString,
    lines: fn(&Workspace) -> Vec<MenuLine>,
}

impl Workspace {
    /// Everything there is to choose for the tool in hand.
    fn routing_choices(&self) -> Vec<Choice> {
        let now = self.settings.routing;
        let mut all = vec![Choice {
            command: "mode",
            title: "Obstacles",
            now: name(&MODES, now.mode).into(),
            lines: |this| lines(MODES, this.settings.routing.mode, |choices, mode| choices.mode = mode),
        }];
        if self.tool == "tune" {
            all.extend(self.tuning_choices());
            return all;
        }
        if self.tool == "testpoint" {
            all.push(Choice {
                command: "testpointtype",
                title: "Type",
                now: now.test_point.type_name().into(),
                lines: Self::test_point_types,
            });
            return all;
        }
        if self.tool != "via" {
            all.push(Choice {
                command: "corners",
                title: "Corners",
                now: name(&CORNERS, now.corners).into(),
                lines: |this| {
                    let now = this.settings.routing.corners;
                    lines(CORNERS, now, |choices, corners| choices.corners = corners)
                },
            });
        }
        if self.why_one_kind_of_via().is_some() {
            return all;
        }
        if self.tool == "via" {
            all.push(Choice {
                command: "viakind",
                title: "Joins",
                now: self.name_of_next_span().into(),
                lines: Self::span_lines,
            });
        } else {
            all.push(Choice {
                command: "viakind",
                title: "Vias",
                now: name(&THROUGH, now.through).into(),
                lines: |this| {
                    let now = this.settings.routing.through;
                    lines(THROUGH, now, |choices, through| choices.through = through)
                },
            });
        }
        all
    }

    /// What there is to choose for tuning: the style of the bends, and what is tuned on a pair. Their size is in the
    /// panel.
    fn tuning_choices(&self) -> Vec<Choice> {
        let now = self.settings.routing;
        vec![
            Choice {
                command: "corners",
                title: "Bends",
                now: name(&STYLES, now.style).into(),
                lines: |this| {
                    lines(STYLES, this.settings.routing.style, |choices, style| {
                        choices.style = style
                    })
                },
            },
            Choice {
                command: "tunewhat",
                title: "On a pair",
                now: name(&TUNED, now.skew).into(),
                lines: |this| lines(TUNED, this.settings.routing.skew, |choices, skew| choices.skew = skew),
            },
        ]
    }

    /// The choices on the toolbar's row, while a tool that lays copper is in hand.
    pub(crate) fn routing_choices_in_short(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.lays_copper() {
            return None;
        }
        let theme = &self.theme;
        let all = self.routing_choices().into_iter().map(|one| {
            let id = SharedString::from(format!("choose-{}", one.command));
            let button = tool_chooser(id, one.title, one.now, self.keys.text(one.command), theme);
            open_list(button, cx, one.lines)
        });
        Some(div().flex().flex_none().gap(px(4.)).children(all.collect::<Vec<_>>()))
    }

    /// What is chosen, under its name and the key for the next, with a list to choose another from.
    pub(crate) fn choice_box(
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
pub(super) fn lines<T: Copy + PartialEq + 'static, const N: usize>(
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

pub(crate) fn open_list(
    button: gpui::Stateful<Div>,
    cx: &mut Context<Workspace>,
    lines: impl Fn(&Workspace) -> Vec<MenuLine> + 'static,
) -> gpui::Stateful<Div> {
    opens(button, cx, move |this, at, window, cx| {
        let list = lines(this).into_iter().map(Some).collect();
        this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
    })
}
