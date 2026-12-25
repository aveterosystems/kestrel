//! The tools over the drawings.

use gpui::{
    Context, Div, FontWeight, IntoElement, MouseButton, ParentElement, Role, Stateful, Styled, div, prelude::*, px,
};

use crate::{
    commands::{COMMANDS, index},
    drawings::shows::SELECTABLE,
    layout::{Rect, Side},
    overlays::{Page, Popover, customises},
    shell::title_bar::SIMS,
    widgets::{Seg, choice, follows, glide, icon, icon_button, icons, opens, place, plate, press, seg, tip, wash},
    workspace::{View, Workspace},
};

pub(crate) const BOARD_TOOLS: [&str; 8] = ["select", "route", "pair", "tune", "via", "zone", "part", "measure"];
pub(crate) const SHEET_TOOLS: [&str; 8] = ["select", "wire", "bus", "label", "symbol", "power", "nc", "sheet"];

/// The short name a tool goes by on the toolbar.
pub(crate) fn tool_name(id: &str) -> &'static str {
    match id {
        "route" => "Route",
        "pair" => "Route pair",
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
        "pair" => "Click a pad of the pair to start.",
        "tune" => "Click a straight track to add length.",
        "measure" => "Click two points.",
        "zone" => "Click the corners of the area.",
        "rulearea" => "Click the corners of the rule area.",
        "wire" | "bus" => "Click a pin or wire to start.",
        "label" => "Click a wire to name it.",
        "global" => "Click a wire, or where the label goes.",
        "port" => "Click a wire, or where the label goes. The sheet above gets a pin with that name.",
        "nc" => "Click an open pin.",
        "sheet" => "Click two corners, or the edge of a sheet to add a pin.",
        "note" => "Click where the text goes.",
        _ => "",
    }
}

impl Workspace {
    pub(crate) fn toolbar(&mut self, rect: Rect, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme.clone();
        let narrow = rect.w < 620.;
        let tools = if self.view == View::Simulate {
            self.result_kinds(cx)
        } else {
            self.drawing_tools(narrow, cx)
        };
        let note = match (&self.drafting.carried, &self.editing.carried) {
            (Some(carried), _) if !carried.held => carried.note(),
            (_, Some(carried)) if !carried.held => "Click to place it, or press Escape to give up.",
            _ if self.draws_line() => "Space turns the corner, Backspace takes it back, Esc ends the wire.",
            _ if self.drags_until_click() => "Click to place it, or press Escape to give up.",
            _ if self.is_held() => "",
            _ if self.routing.is_under_way() => "Click corners, then a pad. Esc to stop.",
            _ => tool_note(self.tool),
        };
        place(rect)
            .flex()
            .items_start()
            .gap(px(6.))
            .whitespace_nowrap()
            .child(self.side_button("sideleft", Side::Left, icons::LEFT, cx))
            .child(
                // In a narrow window the tools scroll, so what is right of them stays in reach.
                follows(
                    div()
                        .id("strip")
                        .flex()
                        .flex_shrink_1()
                        .min_w_0()
                        .overflow_x_scroll()
                        // The choice of simulation brings a frame of its own.
                        .when(self.view != View::Simulate, |s| s.bg(theme.panel).shadow(theme.edge()))
                        .rounded(px(8.)),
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
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(30.))
                    .when(!note.is_empty(), |s| s.px(px(8.)))
                    .flex()
                    .items_center()
                    .text_color(theme.ink2)
                    .child(div().min_w_0().truncate().child(note)),
            )
            .child(self.view_buttons(cx))
            .child(self.side_button("sidebottom", Side::Bottom, icons::BOTTOM, cx))
            .child(self.side_button("sideright", Side::Right, icons::RIGHT, cx))
    }

    fn side_button(
        &self,
        id: &'static str,
        side: Side,
        body: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let on = self.shows_side(side);
        let name = ["Left side", "Right side", "Bottom"][side as usize];
        icon_button(
            id,
            match side {
                Side::Bottom => "Show or hide the bottom",
                Side::Left => "Show or hide the left side",
                Side::Right => "Show or hide the right side",
            },
            body,
            false,
            theme,
        )
        .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
        .when(on, |s| s.bg(theme.raised))
        .text_color(theme.ink3)
        .tooltip(tip(theme, name, self.keys.text(id)))
        .on_click(cx.listener(move |this, _, window, cx| this.toggle_side(side, window, cx)))
    }

    /// What can be simulated, in place of the tools.
    fn result_kinds(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = SIMS.iter().position(|s| s.0 == self.result_kind);
        let names = SIMS.iter().map(|sim| choice(sim.1)).collect();
        seg("modes", Seg::Bar, names, on, &self.theme, cx, |this, i, _, cx| {
            this.simulate(SIMS[i].0, cx);
        })
    }

    fn drawing_tools(&self, narrow: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let set = if self.view == View::Schematic {
            SHEET_TOOLS
        } else {
            BOARD_TOOLS
        };
        let hidden = &self.settings.layout.hidden_tools;
        let mut list: Vec<_> = set
            .into_iter()
            .filter(|id| *id == self.tool || !hidden.contains(*id))
            .collect();
        // One that is only in the menu stands with the others for as long as it is in hand.
        if !BOARD_TOOLS.iter().chain(&SHEET_TOOLS).any(|id| *id == self.tool) {
            list.push(self.tool);
        }
        let on = list.iter().position(|id| *id == self.tool);
        glide("tools", on, plate(theme, theme.thumb, 8., true))
            .children(list.into_iter().map(|id| self.tool_button(id, narrow, cx)))
            .when(self.view != View::Schematic, |s| {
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
        .h(px(30.))
        .px(px(if narrow { 6. } else { 8. }))
        .gap(px(7.))
        .rounded(px(8.))
        .text_color(if few { theme.gold_text } else { theme.ink2 })
        .when(!few, |s| s.hover(move |s| s.text_color(over)))
        .child(wash(theme.raised, 8.))
        .child(icon(icons::FILTER))
        .when(few && !narrow, |s| {
            s.child(div().relative().child(if picked.is_empty() {
                "Nothing".to_owned()
            } else {
                picked.join(", ")
            }))
        })
        .tooltip(tip(theme, "What clicks and boxes can select", self.keys.text("filter")))
    }

    /// Turning the board, seeing it in 3D, and fitting it to the view.
    fn view_buttons(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let flat = self.view == View::Schematic;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .when(!flat, |s| {
                let keys = [self.keys.text("d2"), self.keys.text("d3")];
                let list = ["2D", "3D"].into_iter().zip(keys).map(|(n, k)| {
                    let mut c = choice(n);
                    c.tip = Some((format!("Show the board in {n}").into(), k));
                    c
                });
                s.child(
                    seg(
                        "dims",
                        Seg::Bar,
                        list.collect(),
                        Some(usize::from(self.split_in_3d)),
                        theme,
                        cx,
                        |this, i, window, cx| {
                            // The keyboard goes with the picture, not to the button.
                            this.focus.focus(window, cx);
                            this.run(["d2", "d3"][i], window, cx);
                        },
                    )
                    .aria_label("Board view"),
                )
                .child(
                    icon_button("flip", "Flip board", icons::FLIP, false, theme)
                        .text_color(theme.ink3)
                        .tooltip(tip(theme, "Flip board", self.keys.text("flip")))
                        .on_click(cx.listener(|this, _, window, cx| this.run("flip", window, cx))),
                )
            })
            .child(self.checks_button(cx))
            .child(
                icon_button("fit", "Fit to view", icons::FIT, false, theme)
                    .text_color(theme.ink3)
                    .tooltip(tip(theme, "Fit to view", self.keys.text("fit")))
                    .on_click(cx.listener(|this, _, window, cx| this.run("fit", window, cx))),
            )
    }

    /// Checks the drawing that is worked on.
    fn checks_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, name) = match self.sheet_active() {
            true => ("erc", "Check the schematic"),
            false => ("drc", "Check the board"),
        };
        icon_button("checks", name, icons::CHECK, false, &self.theme)
            .text_color(self.theme.ink3)
            .when(!self.is_available(id), |s| s.opacity(0.45))
            .tooltip(tip(&self.theme, name, self.keys.text(id)))
            .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
    }

    fn tool_button(&self, id: &'static str, narrow: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let on = self.tool == id;
        let name = tool_name(id);
        let ready = self.is_available(id);
        let over = theme.ink;
        press(id, name, theme)
            .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
            .when(!ready, |s| s.aria_description("Not available"))
            .h(px(30.))
            .px(px(if narrow { 6. } else { 8. }))
            .gap(px(7.))
            .rounded(px(8.))
            .text_color(if on { theme.ink } else { theme.ink2 })
            .when(!ready, |s| s.opacity(0.45))
            .hover(move |s| s.text_color(over))
            .when(!on, |s| s.child(wash(theme.raised, 8.)))
            .child(icon(icons::tool(id)))
            .when((on || self.settings.layout.tool_names) && !narrow, |s| {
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
