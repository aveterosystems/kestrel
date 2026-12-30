//! What a right click offers on the board, on a net and on a part.

use ecad_edit::Item;
use ecad_model::{NetId, Point};
use gpui::{App, SharedString};

use super::{Lines, leading, sections, sheet::only};
use crate::{
    commands::groups::{AREA, ASSEMBLY, MOVE, PLACE_ON_BOARD, ROUTE, SELECT, VIEW_OF_BOARD},
    overlays::MenuLine,
    workspace::{Selection, Workspace, editable},
};

impl Workspace {
    /// A net in a list.
    pub(crate) fn net_menu(&self, net: NetId) -> Lines {
        let on_board = if self.sheet_active() {
            vec![]
        } else {
            self.lines(&["route", "auto", "unroute"])
        };
        sections([
            on_board,
            self.lines(&["copper", "wholenet"]),
            self.lines_of_net(net),
            self.last_lines(),
        ])
    }

    /// A part on the board, or in a list.
    pub(crate) fn part_menu(&self, part: usize) -> Lines {
        let name = self.design.board.footprints[part].reference().to_owned();
        let about = vec![
            self.show_in_both_line(),
            Some(MenuLine::new("Copy part name", move |this, _, cx| {
                this.copy(name.clone(), cx)
            })),
            self.command_item("parts"),
        ];
        self.menu_of_things(self.usable_lines(MOVE), self.arrange_lines(), leading("Part", about))
    }

    pub(super) fn board_menu(&self, cx: &App) -> Lines {
        let at = self.pointer_on_board();
        let things = self.selection.things();
        let corner = at.and_then(|at| self.corner_menu_line(at, cx)).map(Some);
        let menu = match &self.selection {
            _ if things.is_empty() || self.one_area().is_some() => self.tools_menu(),
            Selection::Parts(parts) if parts.len() == 1 && !self.is_group() => self.part_menu(parts[0]),
            Selection::Tracks(_) | Selection::Vias(_) if self.selected_net().is_some() && !self.is_group() => {
                self.track_menu(at, cx)
            }
            _ => self.menu_of_things(self.usable_lines(MOVE), self.arrange_lines(), None),
        };
        sections([corner.into_iter().collect(), menu])
    }

    /// With nothing selected, or only a net or a copper area.
    fn tools_menu(&self) -> Lines {
        let area = self.one_area();
        let net = self.selected_net().filter(|_| area.is_none());
        sections([
            only([
                self.leading_to("Route", ROUTE),
                self.leading_to("Place", PLACE_ON_BOARD),
                self.leading_to("Select", SELECT),
                self.leading_to("View", VIEW_OF_BOARD),
            ]),
            self.lines(&["paste", "measure"]),
            only([
                net.and_then(|net| leading(self.net_title(net), self.lines_of_net(net))),
                area.and_then(|name| leading(name, self.lines(AREA))),
            ]),
            self.lines(&["setup", "rules", "titleblock"]),
        ])
    }

    /// Tracks or vias of one net.
    fn track_menu(&self, at: Option<Point>, cx: &App) -> Lines {
        let mut first: Lines = vec![];
        first.extend(self.route_line(at, cx).map(Some));
        first.push(self.command_item("drag").map(|line| line.named("Drag")));
        first.extend(self.break_line(at).map(Some));
        first.extend(self.usable_lines(&["smooth", "roundcorners"]));
        first.extend(self.whole_net_line().map(Some));
        let arrange = sections([self.usable_lines(MOVE), self.arrange_lines()]);
        self.menu_of_things(first, arrange, None)
    }

    /// Everything that is not about one kind of thing alone, after what is done most.
    fn menu_of_things(&self, first: Lines, arrange: Lines, about_part: Option<MenuLine>) -> Lines {
        let has_part = self
            .selection
            .things()
            .iter()
            .any(|item| matches!(item, Item::Footprint(_)));
        let net = self.selected_net().filter(|net| *net != NetId::NONE);
        sections([
            first,
            only([
                self.leading_to("Route", ROUTE).filter(|_| has_part),
                about_part,
                net.and_then(|net| leading("Net", self.lines_of_net(net))),
                self.leading_to("Select", SELECT),
                leading("Arrange", arrange),
                leading("Assembly", self.usable_lines(ASSEMBLY)),
                self.library_line(),
                self.datasheet_line(),
            ]),
            self.usable_lines(&["refillchosen", "partname"]),
            self.lines(&["copy", "delete"]),
            self.last_lines(),
        ])
    }

    /// What to call the copper area that is all there is selected.
    fn one_area(&self) -> Option<SharedString> {
        let [Item::Zone(n)] = self.selection.things()[..] else {
            return None;
        };
        let area = self.design.board.zones.get(n as usize)?;
        let net = self.design.net_name(area.net);
        area.keepout.is_none().then(|| format!("Copper area {net}").into())
    }

    pub(super) fn net_title(&self, net: NetId) -> SharedString {
        format!("Net {}", self.design.net_name(net)).into()
    }

    /// Laying a track from where the menu was asked for, on what is selected there.
    fn route_line(&self, at: Option<Point>, cx: &App) -> Option<MenuLine> {
        let at = at.filter(|_| self.is_available("route"))?;
        let under = editable(self.board_thing_at(at, cx)?);
        if !self.selection.things().contains(&under) {
            return None;
        }
        let line = MenuLine::new("Route from here", move |this, window, cx| {
            this.run("route", window, cx);
            this.click_to_lay(at, false, cx);
        });
        Some(line.keys(self.keys.text("route")))
    }

    /// Breaking the one selected track where the menu was asked for, as the pointer is on the menu by the time of the click.
    fn break_line(&self, at: Option<Point>) -> Option<MenuLine> {
        let (at, things) = (at?, self.selection.things());
        let [track] = things[..] else { return None };
        if !self.is_straight_track(track) || self.why_not("breaktrack").is_some() {
            return None;
        }
        let line = MenuLine::new("Break here", move |this, _, cx| this.break_track(track, at, cx));
        Some(line.keys(self.keys.text("breaktrack")))
    }
}
