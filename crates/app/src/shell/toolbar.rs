//! The head of the middle panel: the tools of the drawing in front, each always in its place, then a row with what to
//! do next with the tool in hand and what can be chosen for it.

use gpui::{Context, Div, IntoElement, MouseButton, ParentElement, Role, Stateful, Styled, div, prelude::*, px};

use crate::{
    layout::{Rect, Side},
    overlays::{Page, customises},
    widgets::{follows, icon_button, icons, place, tip},
    workspace::Workspace,
};

/// How wide the toolbar has to be for the names of the tools with the choices of any tool beside them.
const ROOM_FOR_NAMES: f32 = 1160.;

/// What to do next with a tool.
fn tool_note(id: &str) -> &'static str {
    match id {
        "route" => "Click a pad, via or track to start.",
        "via" => "Click a track, pad or copper area.",
        "testpoint" => "Click a track, via or copper area.",
        "pair" => "Click a pad of the pair to start.",
        "multi" => "Drag a box over the pads, or click them. Then route.",
        "tune" => "Click a straight track to add length.",
        "measure" => "Click two points.",
        "zone" => "Click the corners of the area.",
        "rulearea" => "Click the corners of the rule area.",
        "keepout" => "Click the corners of the keep-out.",
        "outline" => "Click the corners of the board's outline.",
        "wire" | "bus" => "Click a pin or wire to start.",
        "breakwire" => "Click a wire to take a piece out. Space: next length.",
        "label" => "Click a wire to label it.",
        "global" => "Click a wire, or click to place the label.",
        "port" => "Click a wire, or click to place the label. A matching pin is added to the parent sheet.",
        "nc" => "Click an open pin.",
        "sheet" => "Click two corners, or click a sheet edge to add a pin.",
        "note" => "Click to place the text.",
        "textbox" => "Click two corners, then type.",
        _ => "",
    }
}

/// The sentences of a hint, each with its full stop.
fn sentences(note: &'static str) -> impl Iterator<Item = &'static str> {
    note.split_inclusive(". ").map(str::trim_end)
}

impl Workspace {
    pub(crate) fn toolbar(&mut self, rect: Rect, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme.clone();
        let narrow = rect.w < 620.;
        let named = self.settings.layout.tool_names && rect.w >= ROOM_FOR_NAMES;
        let tools = self.drawing_tools(narrow, named, cx);
        let note = match (&self.drafting.carried, &self.editing.carried) {
            (Some(carried), _) if !carried.held => carried.note(),
            (_, Some(_)) if self.has_parts_to_place() => "Click to place. Tab: skip to the next. Esc: stop.",
            (_, Some(carried)) if !carried.held => "Click to place. Esc to cancel.",
            _ if self.draws_line() => "Space: flip corner. Backspace: undo. Esc: end wire.",
            _ if self.drags_until_click() => "Click to place. Esc to cancel.",
            _ if self.is_held() => "",
            _ if self.routing.is_under_way() && self.tool == "tune" => "Move to add length, then click. Esc to stop.",
            _ if self.routing.is_under_way() => "Click corners, then a pad. Esc to stop.",
            _ if self.in_footprint() => self.footprint_note(),
            _ if self.in_symbol() => self.symbol_note(),
            _ => self.outline_note().unwrap_or(tool_note(self.tool)),
        };
        place(rect)
            .flex()
            .items_center()
            .gap(px(4.))
            .pl(px(6.))
            .pr(px(6.))
            .border_b_1()
            .border_color(theme.line)
            .whitespace_nowrap()
            .children(self.side_button("sideleft", Side::Left, icons::LEFT, cx))
            .child(
                // In a narrow window the tools scroll, so what is right of them stays in reach.
                follows(
                    div()
                        .id("strip")
                        .flex()
                        .flex_shrink_1()
                        .min_w_0()
                        .overflow_x_scroll()
                        .rounded(px(6.)),
                    &self.scroll("tools"),
                    tools
                        .role(Role::Toolbar)
                        .aria_label("Tools")
                        .flex()
                        .flex_none()
                        .gap(px(1.)),
                )
                .on_mouse_down(MouseButton::Right, customises(Page::Toolbar, cx)),
            )
            .child(self.tool_row(note, cx))
            .child(self.checks_button(cx))
            .children(self.side_button("sidebottom", Side::Bottom, icons::BOTTOM, cx))
            .children(self.side_button("sideright", Side::Right, icons::RIGHT, cx))
    }

    /// What to do next with the tool in hand, and on the right what can be chosen for it.
    fn tool_row(&mut self, note: &'static str, cx: &mut Context<Self>) -> Div {
        let scroll = self.scroll("choices");
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .text_color(self.theme.ink3)
            .child(self.hint(note))
            .child(follows(
                // In a narrow window the choices scroll as the tools do, and never cover the buttons right of them.
                div()
                    .id("choices")
                    .debug_selector(|| "choices".into())
                    .min_w_0()
                    .overflow_x_scroll()
                    .rounded(px(6.)),
                &scroll,
                div()
                    .flex()
                    .flex_none()
                    .gap(px(8.))
                    .children(self.routing_choices_in_short(cx))
                    .children(self.outline_choices_in_short(cx))
                    .children(self.wire_corners_in_short(cx))
                    .children(self.wire_gap_in_short(cx))
                    .children(self.footprint_choices_in_short(cx).filter(|_| self.in_footprint()))
                    .children(self.symbol_choices_in_short(cx).filter(|_| self.in_symbol())),
            ))
    }

    /// The hint in whole sentences. One that does not fit goes, with those after it, to a line that is cut off, so no
    /// hint is ever cut mid-word; the whole of it is in the tooltip.
    fn hint(&self, note: &'static str) -> Stateful<Div> {
        let mut row = div()
            .id("hint")
            .debug_selector(|| "hint".into())
            .flex_1()
            .min_w_0()
            .h(px(18.))
            .overflow_hidden()
            .flex()
            .flex_wrap()
            // Without something before it, a first sentence too long for the line would stay on it and be cut.
            .child(div().w(px(0.)).h(px(18.)));
        for (i, sentence) in sentences(note).enumerate() {
            row = row.child(
                div()
                    .debug_selector(move || format!("hint {i}"))
                    .flex_none()
                    .when(i > 0, |s| s.pl(px(4.)))
                    .child(sentence),
            );
        }
        row.when(!note.is_empty(), |s| s.tooltip(tip(&self.theme, note, String::new())))
    }

    /// Shows or hides a side. There is none for a side with no panels.
    fn side_button(
        &self,
        id: &'static str,
        side: Side,
        body: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let theme = &self.theme;
        if side != Side::Bottom && self.settings.layout.groups(side).is_empty() {
            return None;
        }
        let on = self.shows_side(side);
        let name = ["Left side", "Right side", "Bottom"][side as usize];
        let button = icon_button(
            id,
            match side {
                Side::Bottom => "Show or hide bottom panels",
                Side::Left => "Show or hide left panels",
                Side::Right => "Show or hide right panels",
            },
            body,
            true,
            theme,
        )
        .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
        .when(on, |s| s.bg(theme.raised))
        .text_color(theme.ink3)
        .tooltip(tip(theme, name, self.keys.text(id)))
        .on_click(cx.listener(move |this, _, window, cx| this.toggle_side(side, window, cx)));
        Some(button)
    }

    /// Checks the drawing that is worked on.
    fn checks_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, name) = match self.sheet_active() {
            _ if self.in_footprint() => ("none", "Show footprint check results"),
            _ if self.in_symbol() => ("none", "Show symbol check results"),
            true => ("erc", "Check the schematic"),
            false => ("drc", "Check the board"),
        };
        icon_button("checks", name, icons::CHECK, true, &self.theme)
            .debug_selector(|| "checks".into())
            .when(!self.is_available(id), |s| s.opacity(0.45))
            .tooltip(tip(&self.theme, name, self.keys.text(id)))
            .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
    }
}
