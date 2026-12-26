//! A menu: its lines, opening it and drawing it.

use std::rc::Rc;

use gpui::{AnyElement, Context, Div, MouseButton, Role, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    commands::{index, menus::menu_items},
    layout::Rect,
    overlays::{Overlay, OverlayContent},
    widgets::{MENU, floating, icon, icons},
    workspace::Workspace,
};

type MenuAction = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// A line in a menu. `None` in a list of them is a line between groups.
#[derive(Clone)]
pub(crate) struct MenuLine {
    pub(super) name: SharedString,
    pub(super) keys: String,
    on: bool,
    /// `None` for one that cannot be used now.
    pub(super) act: Option<MenuAction>,
    head: bool,
}

impl MenuLine {
    pub(crate) fn new(
        name: impl Into<SharedString>,
        act: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            keys: String::new(),
            on: false,
            act: Some(Rc::new(act)),
            head: false,
        }
    }

    pub(crate) fn on(self, on: bool) -> Self {
        Self { on, ..self }
    }

    pub(crate) fn keys(self, keys: String) -> Self {
        Self { keys, ..self }
    }

    /// Says why something cannot be done now.
    pub(crate) fn cannot(why: impl Into<SharedString>) -> Self {
        Self {
            act: None,
            ..Self::new(why, |_, _, _| {})
        }
    }

    pub(crate) fn head(name: impl Into<SharedString>) -> Self {
        Self {
            act: None,
            head: true,
            ..Self::new(name, |_, _, _| {})
        }
    }
}

impl Workspace {
    /// Which menu of the bar is open.
    pub(crate) fn open_bar_menu(&self) -> Option<usize> {
        match &self.overlay {
            Some(Overlay {
                what: OverlayContent::Menu(_, bar),
                closing: None,
                ..
            }) => *bar,
            _ => None,
        }
    }

    pub(crate) fn open_menu_bar(&mut self, menu: usize, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        let list = menu_items(menu, self.menu_place())
            .iter()
            .filter(|id| self.has_command(id))
            .map(|id| self.command_item(id));
        let list = list.collect();
        self.open_overlay(OverlayContent::Menu(list, Some(menu)), at, window, cx);
    }

    pub(crate) fn open_recent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.settings.recent.iter().map(|p| {
            let path = p.clone();
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Some(MenuLine::new(name, move |this, window, cx| {
                this.open_file(path.clone(), window, cx)
            }))
        });
        let mut list: Vec<_> = list.collect();
        if list.is_empty() {
            list.push(Some(MenuLine::head("No recent projects")));
        }
        self.open_overlay(
            OverlayContent::Menu(list, None),
            Rect::new(16., 36., 0., 0.),
            window,
            cx,
        );
    }

    pub(crate) fn open_menu_at(
        &mut self,
        list: Vec<Option<MenuLine>>,
        x: f32,
        y: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_overlay(
            OverlayContent::Menu(list, None),
            Rect::new(x, y - 4., 0., 0.),
            window,
            cx,
        );
    }

    pub(crate) fn command_item(&self, id: &'static str) -> Option<MenuLine> {
        index(id)?;
        let mut item = MenuLine::new(self.command_title(id), move |this, window, cx| this.run(id, window, cx))
            .keys(self.keys.text(id))
            .on(self.is_ticked(id));
        if !self.is_available(id) {
            item.act = None;
        }
        Some(item)
    }

    pub(super) fn run_menu_line(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        // A menu that is fading out has been answered already: a click on it is meant for what is under it.
        let Some(Overlay {
            what: OverlayContent::Menu(list, _),
            closing: None,
            ..
        }) = &self.overlay
        else {
            return;
        };
        let act = list.get(row).cloned().flatten().and_then(|i| i.act);
        if let Some(act) = act {
            self.close_overlay(window, cx);
            act(self, window, cx);
            cx.notify();
        }
    }

    pub(super) fn menu_view(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let Some(Overlay {
            what: OverlayContent::Menu(list, bar),
            at_row,
            at,
            ..
        }) = &self.overlay
        else {
            return div();
        };
        let commands = bar.is_some() || at.w == 0. || list.len() > 6;
        let mut body = floating(theme, MENU)
            .id("menu")
            .role(Role::Menu)
            .aria_label("Actions")
            .min_w(px(if commands { 224. } else { at.w.max(116.) }))
            .max_h(px(f32::from(window.viewport_size().height) - 60.))
            .overflow_y_scroll()
            .p(px(6.));
        for (i, item) in list.iter().enumerate() {
            let Some(item) = item else {
                body = body.child(div().h(px(1.)).my(px(6.)).mx(px(10.)).bg(theme.line));
                continue;
            };
            body = body.child(self.menu_line(i, item, *at_row == Some(i), cx));
        }
        div().child(body)
    }

    fn menu_line(&self, i: usize, item: &MenuLine, chosen: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        if item.head {
            return div()
                .px(px(10.))
                .py(px(4.))
                .text_color(theme.ink3)
                .child(item.name.clone())
                .into_any_element();
        }
        let can = item.act.is_some();
        let on = can && chosen;
        let selector = item.name.clone();
        div()
            .id(i)
            .debug_selector(move || format!("line {selector}"))
            .role(Role::MenuItem)
            .aria_label(item.name.clone())
            .when(!can, |s| s.aria_description("Not available"))
            .aria_keyshortcuts(item.keys.clone())
            .flex()
            .flex_none()
            .items_center()
            .h(px(28.))
            .pl(px(12.))
            .pr(px(10.))
            .rounded(px(7.))
            .whitespace_nowrap()
            .when(!can, |s| s.text_color(theme.ink3))
            .when(can, |s| s.cursor_pointer())
            .when(on, |s| s.bg(theme.pick).text_color(theme.pick_ink))
            .child(
                div()
                    .w(px(18.))
                    .flex_none()
                    .text_color(theme.act)
                    .when(item.on, |s| s.child(icon(icons::TICK).size(px(14.)))),
            )
            .child(div().flex_1().child(item.name.clone()))
            .child(div().pl(px(24.)).text_color(theme.ink3).child(item.keys.clone()))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if let Some(o) = &mut this.overlay
                    && o.at_row != Some(i)
                {
                    o.at_row = Some(i);
                    cx.notify();
                }
            }))
            // On release, so one press can open the menu, slide down it and let go.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| this.run_menu_line(i, window, cx)),
            )
            .into_any_element()
    }
}
