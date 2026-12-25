//! What the checks say of the part on show.

use ecad_parts::{Check, Weight};
use gpui::{Context, Div, ParentElement, Stateful, Styled, div, prelude::*, px};

use crate::{
    checks::marks::severity_mark,
    parts::view::Room,
    theme::Theme,
    widgets::{button, icon, icons},
    workspace::Workspace,
};

impl Workspace {
    /// A line for each check. The panel only has room for those that are not all right.
    pub(super) fn part_checks(&self, room: Room, cx: &mut Context<Self>) -> Option<Div> {
        let part = self.parts.part.as_ref()?;
        let shown = part
            .checks
            .iter()
            .filter(|check| !room.is_panel() || check.weight != Weight::Good);
        let lines = shown.map(|check| check_line(check, &self.theme).children(self.turn_button(check, cx)));
        let lines: Vec<_> = lines.collect();
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(2.))
                .map(|s| match room {
                    // Room for two lines, so that nothing jumps when the second comes.
                    Room::Window { .. } => s.mt(px(10.)).min_h(px(50.)),
                    Room::Panel { .. } => s.mt(px(4.)).text_size(px(12.)),
                })
                .children(lines),
        )
    }

    /// Mends the model of a part out of a zip, when it is certain which way round it should be.
    fn turn_button(&self, check: &Check, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let turn = check.turn.filter(|_| self.parts.import.is_some())?;
        let turned = cx.listener(move |this: &mut Self, _, _, cx| this.turn_import(turn, cx));
        let shown = button("turn", "Turn it to fit", &self.theme).debug_selector(|| "turn model".into());
        Some(shown.on_click(turned))
    }
}

fn check_line(check: &Check, theme: &Theme) -> Div {
    let mark = match check.weight {
        Weight::Good => div()
            .flex_none()
            .text_color(theme.ok)
            .child(icon(icons::TICK).size(px(14.))),
        Weight::Note => severity_mark(ecad_model::Severity::Warning, theme).mx(px(3.)),
        Weight::Bad => severity_mark(ecad_model::Severity::Error, theme).mx(px(3.)),
    };
    let ink = if check.weight == Weight::Bad {
        theme.ink
    } else {
        theme.ink2
    };
    div()
        .flex()
        .items_center()
        .gap(px(9.))
        .min_h(px(24.))
        .text_color(ink)
        .child(mark)
        .child(div().flex_1().min_w_0().child(check.text.clone()))
}
