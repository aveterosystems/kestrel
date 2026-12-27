//! The head of the middle panel: the tools of the drawing in front, each always in its place, then a row with what to
//! do next with the tool in hand and what can be chosen for it.

use gpui::{
    Context, Div, FontWeight, IntoElement, MouseButton, ParentElement, Role, Stateful, Styled, div, prelude::*, px,
};

use crate::{
    commands::{COMMANDS, index},
    drawings::shows::SELECTABLE,
    footprint_editor::FOOTPRINT_TOOLS,
    layout::{Rect, Side},
    overlays::{Page, Popover, customises},
    symbol_editor::SYMBOL_TOOLS,
    widgets::{follows, glide, icon, icon_button, icons, opens, place, plate, press, tip, wash},
    workspace::Workspace,
};

pub(crate) const BOARD_TOOLS: [&str; 8] = ["select", "route", "pair", "tune", "via", "zone", "part", "measure"];
pub(crate) const SHEET_TOOLS: [&str; 8] = ["select", "wire", "bus", "label", "symbol", "power", "nc", "sheet"];

/// How wide the toolbar has to be for the names of the tools with the choices of any tool beside them.
const ROOM_FOR_NAMES: f32 = 1180.;
/// How much more that is for several nets, which have a button of their own and as many choices as a track.
const MORE_FOR_SEVERAL_NETS: f32 = 140.;

/// The short name a tool goes by on the toolbar.
pub(crate) fn tool_name(id: &str) -> &'static str {
    match id {
        "route" => "Route",
        "pair" => "Route pair",
        "multi" => "Route together",
        "tune" => "Tune length",
        "via" => "Via",
        "part" | "symbol" => "Place part",
        "port" => "Hierarchical label",
        "note" => "Text",
        "power" => "Power",
        "nc" => "No-connect",
        _ => index(id).map_or("", |i| COMMANDS[i].title),
    }
}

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
        let more = if self.tool == "multi" {
            MORE_FOR_SEVERAL_NETS
        } else {
            0.
        };
        let named = self.settings.layout.tool_names && rect.w >= ROOM_FOR_NAMES + more;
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

    fn drawing_tools(&self, narrow: bool, named: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let set: &[&'static str] = match () {
            _ if self.in_footprint() => &FOOTPRINT_TOOLS,
            _ if self.in_symbol() => &SYMBOL_TOOLS,
            _ if self.sheet_active() => &SHEET_TOOLS,
            _ => &BOARD_TOOLS,
        };
        let hidden = &self.settings.layout.hidden_tools;
        let mut list: Vec<_> = set
            .iter()
            .copied()
            .filter(|id| *id == self.tool || !hidden.contains(*id))
            .collect();
        // One that is only in the menu stands with the others for as long as it is in hand.
        if !BOARD_TOOLS
            .iter()
            .chain(&SHEET_TOOLS)
            .chain(&FOOTPRINT_TOOLS)
            .chain(&SYMBOL_TOOLS)
            .any(|id| *id == self.tool)
        {
            list.push(self.tool);
        }
        let on = list.iter().position(|id| *id == self.tool);
        glide("tools", on, plate(theme, theme.thumb, 6., true))
            .children(list.into_iter().map(|id| self.tool_button(id, narrow, named, cx)))
            .when(!self.sheet_active() && !self.in_library_editor(), |s| {
                s.child(self.filter_button(narrow, cx))
            })
    }

    fn filter_button(&self, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let few = self.board_shows.filter.iter().any(|f| !f);
        let picked: Vec<_> = SELECTABLE
            .iter()
            .zip(self.board_shows.filter)
            .filter(|(_, on)| *on)
            .map(|(n, _)| *n)
            .collect();
        let over = theme.ink;
        let button = press("filter", "Selection filter", theme);
        opens(button, cx, |this, at, window, cx| {
            this.open_popover(Popover::Filter, Some(at), window, cx);
        })
        .h(px(26.))
        .px(px(if narrow { 6. } else { 8. }))
        .gap(px(7.))
        .rounded(px(6.))
        .text_color(if few { theme.gold_text } else { theme.ink2 })
        .when(!few, |s| s.hover(move |s| s.text_color(over)))
        .child(wash(theme.raised, 6.))
        .child(icon(icons::FILTER))
        .when(few && !narrow, |s| {
            s.child(div().relative().child(if picked.is_empty() {
                "Nothing".to_owned()
            } else {
                picked.join(", ")
            }))
        })
        .tooltip(tip(
            theme,
            "Choose which items can be selected",
            self.keys.text("filter"),
        ))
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

    fn tool_button(&self, id: &'static str, narrow: bool, named: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let on = self.tool == id;
        let name = tool_name(id);
        let ready = self.is_available(id);
        let over = theme.ink;
        press(id, name, theme)
            .debug_selector(move || format!("tool {id}"))
            .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
            .when(!ready, |s| s.aria_description("Not available"))
            .h(px(26.))
            .px(px(if narrow { 6. } else { 8. }))
            .gap(px(7.))
            .rounded(px(6.))
            .text_color(if on { theme.ink } else { theme.ink2 })
            .when(!ready, |s| s.opacity(0.45))
            .hover(move |s| s.text_color(over))
            .when(!on, |s| s.child(wash(theme.raised, 6.)))
            .child(icon(icons::tool(id)))
            // Names only for all tools at once, so no tool moves when another is taken up.
            .when(named, |s| {
                s.child(
                    div()
                        .relative()
                        .when(on, |s| s.font_weight(FontWeight::MEDIUM))
                        .child(name),
                )
            })
            .tooltip(tip(theme, self.about_command(id, name), self.keys.text(id)))
            .map(|button| match id {
                "power" => opens(button, cx, |this, at, window, cx| {
                    this.open_power_menu(Some(at), window, cx)
                }),
                _ => button.on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx))),
            })
    }
}
