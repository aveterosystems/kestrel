//! What the window shows and where. Customise has the same with the window in sight.

use gpui::{Context, Window};

use super::{Group, Row, rows::Of};
use crate::{
    commands::groups::{BOARD_TOOLS, SHEET_TOOLS},
    figures::{self, SmallWindow},
    layout::{Part, Side},
    overlays::FOOT,
    panels::tables::TABS,
    workspace::{View, Workspace},
};

const STACKED: [(bool, &str); 2] = [(false, "Side by side"), (true, "Stacked")];
const ROWS: [(bool, &str); 2] = [(false, "Comfortable"), (true, "Compact")];

impl Workspace {
    pub(super) fn layout_settings(&self, window: &Window, cx: &mut Context<Self>) -> Vec<Group> {
        let named = |ticks: Vec<(&'static str, gpui::AnyElement)>| {
            let rows = ticks.into_iter().map(|(name, tick)| Row::whole(name, tick));
            rows.collect::<Vec<_>>()
        };
        let of_part = |part: Part, all: &[(&'static str, &'static str)], cx: &mut Context<Self>| {
            let names = all.iter().map(|(_, name)| *name);
            named(names.zip(self.part_ticks(part, all, cx)).collect())
        };
        let layouts = self.layouts_to_choose(window, cx).into_iter();
        let layouts = layouts.map(|row| Row::whole("Layouts Standard Two sides Routing Review Focus", row));
        let tabs = TABS.map(|(_, name)| (name, name));
        let draw = |lit: figures::Part| {
            let window = SmallWindow {
                lit,
                ..self.window_as_it_is()
            };
            figures::window(&self.inks(), window)
        };
        use figures::Part::{Foot, None, Panels, Table, Tools};
        vec![
            Group::new("Layout", layouts.collect()),
            Group::new("Arrangement", self.arrangement_settings(cx)).drawn(draw(None)),
            Group::new("Panels", named(self.panel_ticks(cx))).drawn(draw(Panels)),
            Group::new("Board tools", named(self.tool_ticks(BOARD_TOOLS, cx))).drawn(draw(Tools)),
            Group::new("Schematic tools", named(self.tool_ticks(SHEET_TOOLS, cx))).drawn(draw(Tools)),
            Group::new("Tables", of_part(Part::Tables, &tabs, cx)).drawn(draw(Table)),
            Group::new("Foot of the window", of_part(Part::Foot, &FOOT, cx)).drawn(draw(Foot)),
        ]
    }

    /// The window as it is arranged now, for the drawings of it.
    fn window_as_it_is(&self) -> SmallWindow {
        let layout = &self.settings.layout;
        let is_on = |side: Side| !layout.off[side as usize];
        SmallWindow {
            panels: if is_on(Side::Right) {
                layout.groups(Side::Right).len()
            } else {
                0
            },
            table: is_on(Side::Bottom) && !layout.groups(Side::Bottom).is_empty(),
            tool_names: layout.tool_names,
            compact: layout.compact,
            two: (self.view == View::Split).then_some(layout.stack),
            ..Default::default()
        }
    }

    fn arrangement_settings(&self, cx: &mut Context<Self>) -> Vec<Row> {
        let layout = &self.settings.layout;
        let rows = self.seg_row(
            ("rowHeight", "Row height"),
            &ROWS,
            Of {
                now: layout.compact,
                usual: false,
                set: |this, compact, cx| this.change_layout(cx, |layout| layout.compact = compact),
            },
            cx,
        );
        let stacked = self.seg_row(
            ("twoDrawings", "Two drawings"),
            &STACKED,
            Of {
                now: layout.stack,
                usual: false,
                set: |this, stack, cx| this.change_layout(cx, |layout| layout.stack = stack),
            },
            cx,
        );
        let names = self.switch_row(
            "Names in the toolbar",
            Of {
                now: layout.tool_names,
                usual: true,
                set: |this, names, cx| this.change_layout(cx, |layout| layout.tool_names = names),
            },
            cx,
        );
        let room = self.switch_row(
            "Close panels to make room",
            Of {
                now: !layout.crowded,
                usual: true,
                set: |this, makes_room, cx| this.change_layout(cx, |layout| layout.crowded = !makes_room),
            },
            cx,
        );
        let apart = self.switch_row(
            "Separate layout per view",
            Of {
                now: self.settings.by_view.is_some(),
                usual: false,
                set: Self::arrange_views_apart,
            },
            cx,
        );
        vec![rows.found_by("density"), stacked.found_by("split"), names, room, apart]
    }
}
