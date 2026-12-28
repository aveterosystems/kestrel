//! The tools at the left of the toolbar. Tools that do a like job share a button, which holds the one used last. The
//! small arrow beside it opens the rest, and so does holding the button down.

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{
    Context, Div, FontWeight, IntoElement, MouseButton, ParentElement, Stateful, Styled, Window, canvas, div,
    prelude::*, px,
};

use crate::{
    commands::{
        COMMANDS,
        groups::{BOARD_TOOLS, Ids, SHEET_TOOLS, Tools, short_name},
        index,
    },
    drawings::shows::SELECTABLE,
    footprint_editor::FOOTPRINT_TOOLS,
    layout::Rect,
    overlays::{OverlayContent, Popover},
    symbol_editor::SYMBOL_TOOLS,
    widgets::{glide, icon, icons, opens, plate, press, rect, tip, wash},
    workspace::Workspace,
};

/// How long a button is held before it opens.
const HOLD: Duration = Duration::from_millis(350);

/// A button as it is drawn now.
struct ToolButton {
    /// What tests and the settings know it by.
    key: &'static str,
    name: &'static str,
    /// The tool that a click takes.
    tool: &'static str,
    /// All tools behind it, if there are more.
    others: Option<Ids>,
}

impl ToolButton {
    fn alone(id: &'static str) -> Self {
        let title = || index(id).map_or("", |i| COMMANDS[i].title);
        Self {
            key: id,
            name: short_name(id).unwrap_or_else(title),
            tool: id,
            others: None,
        }
    }
}

impl Workspace {
    pub(super) fn drawing_tools(&self, narrow: bool, named: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let list = self.tool_buttons();
        let on = list.iter().position(|button| button.tool == self.tool);
        glide("tools", on, plate(theme, theme.thumb, 6., true))
            .children(
                list.into_iter()
                    .map(|button| self.tool_button(button, narrow, named, cx)),
            )
            .when(!self.sheet_active() && !self.in_library_editor(), |s| {
                s.child(self.filter_button(narrow, cx))
            })
    }

    fn tool_buttons(&self) -> Vec<ToolButton> {
        let hidden = &self.settings.layout.hidden_tools;
        let shows = |key: &str, ids: &[&str]| !hidden.contains(key) || ids.contains(&self.tool);
        let group = |tools: &Tools| ToolButton {
            key: tools.key(),
            name: tools.name,
            tool: self.tool_in(tools),
            others: (tools.ids.len() > 1).then_some(tools.ids),
        };
        let groups = if self.sheet_active() { SHEET_TOOLS } else { BOARD_TOOLS };
        let mut list: Vec<_> = match () {
            _ if self.in_footprint() => FOOTPRINT_TOOLS.map(ToolButton::alone).into(),
            _ if self.in_symbol() => SYMBOL_TOOLS.map(ToolButton::alone).into(),
            _ => groups.iter().map(group).collect(),
        };
        list.retain(|button| shows(button.key, button.others.unwrap_or(&[button.tool])));
        // One that has no button stands with the others for as long as it is in hand.
        if !list.iter().any(|button| button.tool == self.tool) {
            list.push(ToolButton::alone(self.tool));
        }
        list
    }

    /// The tool in hand if it is one of these, or else the one of them that was used last.
    fn tool_in(&self, tools: &Tools) -> &'static str {
        let last = &self.settings.layout.last_tools;
        let find = |is_it: &dyn Fn(&str) -> bool| tools.ids.iter().copied().find(|id| is_it(id));
        find(&|id| id == self.tool)
            .or_else(|| find(&|id| last.contains(id)))
            .unwrap_or(tools.key())
    }

    /// The button of a tool holds it from now on.
    pub(crate) fn remember_tool(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let Some(tools) = BOARD_TOOLS.iter().chain(SHEET_TOOLS).find(|tools| tools.has(id)) else {
            return;
        };
        // A room needs selected parts, so its button would be dead most of the time.
        if self.tool_in(tools) == id || id == "partroom" {
            return;
        }
        let last = &mut self.settings.layout.last_tools;
        last.retain(|other| !tools.has(other));
        if id != tools.key() {
            last.insert(id.to_owned());
        }
        self.save_settings_soon(cx);
    }

    fn open_tools(&mut self, ids: Ids, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        self.tool_hold = None;
        let line = |id: &&'static str| Some(self.short_item(id)?.picture(icons::tool(id)).on(self.tool == *id));
        let list = ids.iter().map(line).collect();
        self.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
    }

    fn hold_tool(&mut self, ids: Ids, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        self.tool_hold = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            // Fails only once the window has gone.
            let _ = this.update_in(cx, |this, window, cx| this.open_tools(ids, at, window, cx));
        }));
    }

    fn tool_button(&self, button: ToolButton, narrow: bool, named: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let ToolButton {
            key,
            name,
            tool: id,
            others,
        } = button;
        let on = self.tool == id;
        let ready = self.is_available(id);
        let over = theme.ink;
        let title = index(id).map_or("", |i| COMMANDS[i].title);
        let edge = if narrow { 6. } else { 8. };
        press(key, name, theme)
            .debug_selector(move || format!("tool {key}"))
            .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
            .when(!ready, |s| s.aria_description("Not available"))
            .h(px(26.))
            .px(px(edge))
            .gap(px(7.))
            .rounded(px(6.))
            .text_color(if on { theme.gold_text } else { theme.ink2 })
            .when(!ready, |s| s.opacity(0.45))
            .when(!on, |s| s.hover(move |s| s.text_color(over)))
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
            .tooltip(tip(theme, self.about_command(id, title), self.keys.text(id)))
            .map(|button| match others {
                _ if id == "power" => opens(button, cx, |this, at, window, cx| {
                    this.open_power_menu(Some(at), window, cx)
                }),
                Some(ids) => self.with_others(button.pr(px(0.)), (key, name), ids, cx),
                None => button,
            })
            .when(id != "power", |button| {
                button.on_click(cx.listener(move |this, _, window, cx| {
                    this.tool_hold = None;
                    this.run(id, window, cx);
                }))
            })
    }

    /// The arrow that opens the other tools of a button, and the same for holding the button.
    fn with_others(
        &self,
        button: Stateful<Div>,
        (key, name): (&'static str, &'static str),
        ids: Ids,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let place = Rc::new(Cell::new(Rect::default()));
        let (seen, held, opened, pressed) = (place.clone(), place.clone(), place.clone(), place);
        let over = theme.ink;
        let arrow = press((key, 1usize), format!("More: {name}"), theme)
            .debug_selector(move || format!("more {key}"))
            .h_full()
            .ml(px(-6.))
            .pr(px(3.))
            .rounded(px(6.))
            .text_color(theme.ink3)
            .hover(move |s| s.text_color(over))
            .child(icon(icons::CARET).size(px(14.)))
            // On press, so that one can slide down the menu and let go. The keyboard gives a click.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.open_tools(ids, pressed.get(), window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_tools(ids, opened.get(), window, cx);
                cx.stop_propagation();
            }));
        button
            .child(
                canvas(move |b, _, _| seen.set(rect(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(arrow)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| this.hold_tool(ids, held.get(), window, cx)),
            )
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.tool_hold = None))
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
}
