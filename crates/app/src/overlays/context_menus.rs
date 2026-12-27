//! What a right click offers on a net, a part, a drawing or a panel.

use ecad_model::{NetId, Point};
use gpui::{App, Context, Window};

use crate::{
    commands::COMMANDS,
    drafting::{Mark, Marked},
    drawings::DrawingId,
    layout::{Layout, Panel, Part, Rect},
    overlays::{MenuLine, OverlayContent, Page, Popover, can_be_hidden},
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    pub(crate) fn net_menu(&self, net: NetId) -> Vec<Option<MenuLine>> {
        let name = self.design.net_name(net);
        // A sheet has no copper.
        let mut list = if self.sheet_active() {
            vec![]
        } else {
            vec![self.command_item("route"), self.command_item("copper"), None]
        };
        list.extend([
            Some(MenuLine::new("Show in both views", move |this, _, cx| {
                this.set_view(View::Split, cx);
                this.select(Selection::Net(net), false, cx);
            })),
            Some(MenuLine::new("Copy net name", move |this, _, cx| {
                this.copy(name.clone(), cx)
            })),
        ]);
        list.extend(self.ask_line());
        list
    }

    pub(crate) fn part_menu(&self, part: usize) -> Vec<Option<MenuLine>> {
        let name = self.design.board.footprints[part].reference().to_owned();
        let mut list = vec![
            self.command_item("rotate"),
            self.command_item("lock"),
            self.command_item("side"),
            self.command_item("names"),
            self.command_item("similar"),
            None,
            self.command_item("dnp"),
            self.command_item("nobom"),
            self.command_item("nopos"),
            None,
            self.command_item("cut"),
            self.command_item("copy"),
            self.command_item("delete"),
            None,
            self.command_item("editfp"),
            self.command_item("editsym"),
            Some(MenuLine::new("Show in both views", move |this, _, cx| {
                this.set_view(View::Split, cx);
            })),
            Some(MenuLine::new("Copy part name", move |this, _, cx| {
                this.copy(name.clone(), cx)
            })),
        ];
        list.extend(self.ask_line());
        list
    }

    /// Asking the assistant about what is selected, if there is one.
    fn ask_line(&self) -> Option<Option<MenuLine>> {
        let line = || MenuLine::new("Ask about this", |this, window, cx| this.open_assistant(window, cx));
        self.settings.assistant.then(|| Some(line()))
    }

    /// Placing what is selected on the board, if there are parts among it.
    fn placing_lines(&self) -> Vec<Option<MenuLine>> {
        let can = |id: &&str| self.why_not(id).is_none();
        let lines: Vec<_> = ["placeparts", "gather", "replicate"].into_iter().filter(can).collect();
        let lines = lines.into_iter().map(|id| self.command_item(id));
        if lines.len() == 0 {
            return vec![];
        }
        std::iter::once(None).chain(lines).collect()
    }

    /// What can be done with copper, drawings, or several kinds of thing together.
    fn things_menu(&self) -> Vec<Option<MenuLine>> {
        let group = if self.is_group() { "ungroup" } else { "group" };
        let ids = [
            "move", "rotate", "lock", "side", group, "similar", "", "cut", "copy", "delete",
        ];
        let line = |id: &&'static str| self.command_item(id);
        let mut list: Vec<_> = ids.iter().map(line).collect();
        list.extend(self.placing_lines());
        if self.has_mark(Mark::DoNotPlace) != Marked::Nothing {
            list.extend([
                None,
                self.command_item("names"),
                self.command_item("dnp"),
                self.command_item("nobom"),
                self.command_item("nopos"),
            ]);
        }
        if self.chosen_areas().is_some() {
            list.extend([None, self.command_item("refillchosen"), self.command_item("refill")]);
        }
        list
    }

    /// What can be done with the corner of what is selected at a place, before everything else.
    fn with_corner(&self, mut list: Vec<Option<MenuLine>>, at: Option<Point>, cx: &App) -> Vec<Option<MenuLine>> {
        if let Some(line) = at.and_then(|at| self.corner_menu_line(at, cx)) {
            list.splice(0..0, [Some(line), None]);
        }
        list
    }

    /// Breaking the one selected track where the menu was asked for, as the pointer is on the menu by the time of the click.
    fn break_line(&self, at: Option<Point>) -> Option<MenuLine> {
        let (at, things) = (at?, self.selection.things());
        let [track] = things[..] else { return None };
        if !self.is_straight_track(track) || self.why_not("breaktrack").is_some() {
            return None;
        }
        let line = MenuLine::new("Break this track", move |this, _, cx| this.break_track(track, at, cx));
        Some(line.keys(self.keys.text("breaktrack")))
    }

    /// What can be done with things on the sheet.
    fn drawn_menu(&self) -> Vec<Option<MenuLine>> {
        let ids = [
            "move",
            "rotate",
            "mirror",
            "mirrorup",
            "",
            "cut",
            "copy",
            "duplicate",
            "delete",
        ];
        let mut list: Vec<_> = ids.iter().map(|id| self.command_item(id)).collect();
        if self.has_symbols_to_arrange() {
            list.insert(4, self.command_item("arrange"));
        }
        if self.selected_wire().is_some() {
            list.push(self.command_item("breakwire"));
        }
        list.extend(self.placing_lines());
        if self.has_mark(Mark::DoNotPlace) != Marked::Nothing {
            list.push(None);
            list.extend(Mark::ALL.map(|mark| self.command_item(mark.command())));
        }
        if let Some(net) = self.selected_net() {
            list.push(None);
            list.extend(self.net_menu(net));
        }
        list
    }

    pub(crate) fn canvas_menu(&mut self, x: f32, y: f32, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_footprint() {
            let any = self.footprint.open.as_deref().is_some_and(|e| !e.selection.is_empty());
            let ids: &[&str] = match any {
                true => &["rotate", "duplicate", "delete", "", "fit"],
                false => &["fp-pad", "fp-line", "fp-text", "measure", "", "fit", "all"],
            };
            let list = ids.iter().map(|id| self.command_item(id)).collect();
            return self.open_menu_at(list, x, y, window, cx);
        }
        if self.in_symbol() {
            let any = self.symbol.open.as_deref().is_some_and(|e| !e.selection.is_empty());
            let ids: &[&str] = match any {
                true => &["rotate", "duplicate", "delete", "", "fit"],
                false => &["sym-pin", "sym-rect", "sym-text", "measure", "", "fit", "all"],
            };
            let list = ids.iter().map(|id| self.command_item(id)).collect();
            return self.open_menu_at(list, x, y, window, cx);
        }
        let ids: &[&str] = match self.active_drawing() {
            DrawingId::Sheet => &["symbol", "wire", "label", "power", "paste", "", "fit", "upsheet"],
            DrawingId::Board => &[
                "route", "via", "part", "measure", "paste", "", "fit", "flip", "d3", "", "viewopts", "filter", "all",
            ],
            DrawingId::Solid => &[
                "see-top",
                "see-bottom",
                "see-iso",
                "",
                "fit",
                "flip",
                "",
                "bodies",
                "ortho",
                "image",
            ],
        };
        let list = match (&self.selection, self.selected_net()) {
            (Selection::Drawn(_), _) => self.drawn_menu(),
            (Selection::Parts(p), _) if p.len() == 1 && !self.is_group() => self.part_menu(p[0]),
            (Selection::Tracks(_) | Selection::Vias(_), Some(n)) if !self.is_group() => {
                let mut list = vec![self.command_item("drag")];
                list.extend(self.break_line(self.pointer_on_board()).map(Some));
                if self.why_not("roundcorners").is_none() {
                    list.push(self.command_item("roundcorners"));
                }
                list.extend(self.things_menu());
                list.push(None);
                list.extend(self.net_menu(n));
                list
            }
            _ if !self.selection.things().is_empty() => {
                self.with_corner(self.things_menu(), self.pointer_on_board(), cx)
            }
            (_, Some(n)) => self.net_menu(n),
            _ => ids
                .iter()
                .map(|id| {
                    COMMANDS
                        .iter()
                        .find(|c| c.id == *id)
                        .and_then(|c| self.command_item(c.id))
                })
                .collect(),
        };
        self.open_menu_at(list, x, y, window, cx);
    }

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
        let fold = if layout.folded().contains(&panel) {
            "Unfold"
        } else {
            "Fold"
        };
        list.push(relay(fold.into(), Layout::toggle_fold));
        list.push(relay("Hide".into(), |l, p| l.show(p, false)));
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
