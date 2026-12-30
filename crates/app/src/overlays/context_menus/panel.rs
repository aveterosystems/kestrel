//! What a right click offers on a panel and on the sections of one.

use gpui::{Context, Window};

use crate::{
    layout::{Layout, Panel, Part, Rect},
    overlays::{MenuLine, OverlayContent, Page, Popover, can_be_hidden},
    workspace::Workspace,
};

impl Workspace {
    /// Folds or hides a section of a panel.
    pub(crate) fn section_menu(
        &mut self,
        name: &'static str,
        [x, y]: [f32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shut = self.settings.layout.is_section_shut(name);
        let mut list = vec![Some(MenuLine::new(
            if shut { "Unfold" } else { "Fold" },
            move |this: &mut Self, _, cx| this.fold_section(name, cx),
        ))];
        if can_be_hidden(name) {
            list.push(Some(MenuLine::new("Hide", move |this: &mut Self, _, cx| {
                this.settings.layout.leave_out(Part::Properties, name, true);
                this.save_settings_soon(cx);
                this.flash(format!("{name} hidden. Show it again in Customise."), cx);
            })));
            list.push(None);
            list.push(Some(MenuLine::new("Customise", move |this, window, cx| {
                let at = Rect::new(x, y, 0., 0.);
                this.open_popover(Popover::Customise(Page::Properties), Some(at), window, cx);
            })));
        }
        self.open_menu_at(list, x, y, window, cx);
    }

    pub(crate) fn panel_menu(&mut self, panel: Panel, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        let layout = &self.settings.layout;
        let side = layout.side_of(panel);
        let groups = layout.groups(side);
        let i = groups.iter().position(|g| g.contains(&panel)).unwrap_or(0);
        let low = side == crate::layout::Side::Bottom;
        let relay = |name: String, f: fn(&mut Layout, Panel)| {
            Some(MenuLine::new(name, move |this, _, cx| {
                this.change_layout(cx, |l| f(l, panel))
            }))
        };
        let mut list: Vec<Option<MenuLine>> = crate::layout::Side::ALL
            .into_iter()
            .filter(|s| *s != side)
            .map(|s| {
                Some(MenuLine::new(
                    format!("Move to the {}", s.name()),
                    move |this, _, cx| {
                        this.change_layout(cx, |l| l.move_to(panel, s, usize::MAX));
                    },
                ))
            })
            .collect();
        if i > 0 {
            let name = if low { "Move earlier" } else { "Move up" };
            list.push(relay(name.into(), |l, p| l.nudge(p, false)));
        }
        if i + 1 < groups.len() {
            let name = if low { "Move later" } else { "Move down" };
            list.push(relay(name.into(), |l, p| l.nudge(p, true)));
        }
        if groups.get(i).is_some_and(|g| g.len() > 1) {
            list.push(relay("Move out of tabs".into(), Layout::take_out));
        }
        for (k, to) in layout.fronts(side).into_iter().enumerate() {
            if k != i {
                list.push(Some(MenuLine::new(
                    format!("Make it a tab with {}", to.title()),
                    move |this, _, cx| this.change_layout(cx, |l| l.join(panel, to)),
                )));
            }
        }
        list.push(None);
        if panel == Panel::Tables && self.is_available("csv") {
            list.push(self.command_item("csv"));
        }
        let word = if layout.is_seen(panel) { "Close" } else { "Open" };
        list.push(Some(MenuLine::new(word, move |this, window, cx| {
            this.toggle_panel(panel, window, cx);
        })));
        if panel != Panel::Tables {
            list.push(Some(MenuLine::new("Hide button", move |this, _, cx| {
                this.change_layout(cx, |l| l.show(panel, false));
                this.flash(format!("{} hidden. Show it again in Customise.", panel.title()), cx);
            })));
        }
        let page = match panel {
            Panel::Tables => Page::Tables,
            Panel::Props | Panel::Simulation => Page::Properties,
            _ => Page::Layout,
        };
        list.push(None);
        list.push(Some(MenuLine::new("Customise", move |this, window, cx| {
            this.open_popover(Popover::Customise(page), Some(at), window, cx);
        })));
        self.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
    }
}
