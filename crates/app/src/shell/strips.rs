//! The buttons at the edges of the window that open and close the panels. Those of the left and right side run along the
//! edge, and those of the bottom stand in the status bar.

use gpui::{
    AnyElement, Axis, Context, Div, IntoElement, MouseButton, MouseDownEvent, ParentElement, Role, Stateful, Styled,
    canvas, div, prelude::*, px,
};

use crate::{
    layout::{Panel, Rect, Side, StripButton, TableTab, arrange::STRIP},
    widgets::{icon, icons, lit, place, press, rect, settling, sideways, tip, wash},
    workspace::{Drag, Workspace},
};

impl Workspace {
    /// The buttons along the left or right edge.
    pub(crate) fn panel_strip(&self, side: Side, area: Rect, cx: &mut Context<Self>) -> AnyElement {
        let up = side == Side::Left;
        let buttons = self.settings.layout.buttons(side).into_iter().map(|button| {
            let words = sideways(button.name(), up);
            let picture = icon(icons::panel(button)).size(px(14.));
            let look = self
                .strip_button(button, cx)
                .w(px(STRIP))
                .flex_col()
                .py(px(12.))
                .gap(px(7.));
            // The picture comes first in the direction the words are read.
            let look = match up {
                true => look.child(words).child(picture),
                false => look.child(picture).child(words),
            };
            settling(("place", self.strip_place(button)), Axis::Vertical, look)
        });
        place(area)
            .id(("strip", side as usize))
            .role(Role::Toolbar)
            .aria_label(format!("Panels on the {}", side.name()))
            .flex()
            .flex_col()
            .gap(px(4.))
            .overflow_y_scroll()
            .children(buttons)
            .into_any_element()
    }

    /// The buttons of the panels at the bottom, with how the checks stand beside the word Checks.
    pub(super) fn bottom_buttons(&self, named: bool, cx: &mut Context<Self>) -> Div {
        let buttons = self.settings.layout.buttons(Side::Bottom).into_iter();
        // The tables are of a design, and a library editor has none open.
        let buttons = buttons.filter(|b| b.panel() != Panel::Tables || !self.in_library_editor());
        div().flex().flex_none().gap(px(4.)).children(buttons.map(|button| {
            let counts = button == StripButton::Table(TableTab::Drc) && self.shows_check_counts();
            let look = self
                .strip_button(button, cx)
                .h(px(23.))
                .px(px(9.))
                .gap(px(6.))
                .child(icon(icons::panel(button)).size(px(14.)))
                .when(named, |s| s.child(div().relative().child(button.name())))
                .when(counts, |s| s.children(self.check_marks(named)));
            settling(("place", self.strip_place(button)), Axis::Horizontal, look)
        }))
    }

    /// What its place is remembered by, for gliding to another. A new one after each drop, which begins anew.
    fn strip_place(&self, button: StripButton) -> usize {
        self.sliding.drops[button.panel() as usize] * 16 + id_of(button)
    }

    /// What all buttons have in common. A click opens or closes the panel, and a drag takes it elsewhere.
    fn strip_button(&self, button: StripButton, cx: &mut Context<Self>) -> Stateful<Div> {
        let (theme, name, panel) = (&self.theme, button.name(), button.panel());
        let is_lit = self.settings.layout.is_lit(button);
        let is_carried = matches!(&self.drag, Some(Drag::Panel { panel: p, at: Some(_), .. }) if *p == panel);
        let (over, places) = (theme.ink, self.strip_places.clone());
        let about = match self.panel_in_short(panel) {
            short if short.is_empty() || is_lit => name.to_owned(),
            short => format!("{name}: {short}"),
        };
        let keys = match button {
            StripButton::Panel(_) => self.keys.text(command_of(panel)),
            StripButton::Table(_) => String::new(),
        };
        press(("strip button", id_of(button)), name, theme)
            .debug_selector(|| format!("strip {name}"))
            .aria_expanded(is_lit)
            .justify_center()
            .rounded(px(6.))
            .border_1()
            .border_color(theme.line)
            .bg(theme.panel)
            .text_color(if is_lit { theme.ink } else { theme.ink2 })
            .hover(move |s| s.text_color(over))
            .when(is_carried, |s| s.opacity(0.35))
            .child(lit(theme.thumb, is_lit, 5.))
            .when(!is_lit, |s| s.child(wash(theme.raised, 5.)))
            .child(
                canvas(
                    move |b, _, _| places.borrow_mut().push((panel, rect(b))),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .tooltip(tip(theme, about, keys))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| this.grab_panel(panel, name, e, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let at = Rect::new(e.position.x.into(), f32::from(e.position.y) - 4., 0., 0.);
                    this.panel_menu(panel, at, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| match button {
                StripButton::Panel(panel) => this.toggle_panel(panel, window, cx),
                StripButton::Table(table) => this.toggle_table(table, window, cx),
            }))
    }
}

fn id_of(button: StripButton) -> usize {
    match button {
        StripButton::Panel(panel) => panel as usize,
        StripButton::Table(table) => Panel::ALL.len() + table as usize,
    }
}

/// The command that opens and closes a panel, for its shortcut.
fn command_of(panel: Panel) -> &'static str {
    match panel {
        Panel::Browse => "panel-browse",
        Panel::Props => "panel-props",
        Panel::Simulation => "panel-simulation",
        Panel::History => "panel-history",
        Panel::Versions => "panel-versions",
        Panel::Assistant => "panel-assistant",
        Panel::Tables => "panel-tables",
    }
}
