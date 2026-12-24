//! The line at the foot of the window: what is selected, where the pointer is, and the tables.

use gpui::{Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    drawings::{DrawingId, schematic, shows::GRIDS},
    layout::TableTab,
    overlays::{MenuLine, OverlayContent},
    settings::Unit,
    widgets::{chooser, opens, press, tip, wash},
    workspace::Workspace,
};

impl Workspace {
    pub fn status_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme.clone();
        let gap = self.settings.layout.gap();
        let wide = f32::from(window.viewport_size().width);
        let open = self.settings.layout.dock;
        let item = |id: &'static str, name: &'static str, on: bool| {
            let over = theme.ink;
            press(id, name, &theme)
                .h(px(23.))
                .px(px(9.))
                .rounded(px(6.))
                .when(on, |s| s.bg(theme.thumb).text_color(theme.ink))
                .hover(move |s| s.text_color(over))
                .when(!on, |s| s.child(wash(theme.raised, 6.)))
        };
        let docks = [
            (TableTab::Nets, "Nets"),
            (TableTab::Rules, "Rules"),
            (TableTab::Parts, "Parts"),
            (TableTab::Tracks, "Tracks"),
            (TableTab::Vias, "Vias"),
        ];
        let grid = self.board_shows.grid;
        let unit = self.unit();
        let shown = move |g: f32| unit.show(f64::from(g) * 1e6, 3);
        // The figures are about the drawing under the pointer, or else the one last clicked in.
        let on = match self.pointer.spot {
            Some((on, _)) => on,
            None => self.active_drawing(),
        };
        let flat = match on {
            DrawingId::Sheet => !self.design.sheets.is_empty(),
            DrawingId::Board | DrawingId::Solid => !self.showing_signals() && self.design.has_board,
        };
        let zoom = self.eye_of(on, cx).filter(|_| flat).and_then(|e| e.zoom());
        // Where the pointer is, and how far that is from the last click.
        let pair = |p: ecad_model::Point| format!("{}, {}", unit.show(p.x as f64, 2), unit.show(p.y as f64, 2));
        let place = self.pointer.spot.filter(|_| flat).map(|(_, p)| {
            div().flex().gap(px(10.)).mr(px(14.)).child(pair(p)).children(
                self.pointer
                    .last_click
                    .filter(|m| (m.0 == DrawingId::Sheet) == (on == DrawingId::Sheet))
                    .map(|(_, m)| div().text_color(theme.ink3).child(format!("Δ {}", pair(p - m)))),
            )
        });
        div()
            .id("status")
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(30.))
            .flex()
            .items_center()
            .gap(px(2.))
            .pl(px(gap))
            .pr(px(gap + 6.))
            .text_color(theme.ink2)
            .whitespace_nowrap()
            .child(
                item(
                    "checks",
                    "Checks: none run yet",
                    matches!(open, Some(TableTab::Drc | TableTab::Erc)),
                )
                .child(
                    div()
                        .relative()
                        .size(px(8.))
                        .mr(px(7.))
                        .rounded(px(4.))
                        .border_2()
                        .border_color(theme.ink3),
                )
                .child(div().relative().child("No checks run"))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_table(TableTab::Drc, window, cx))),
            )
            .child(div().w(px(4.)))
            .children(docks.map(|(d, name)| {
                item(name, name, open == Some(d))
                    .child(div().relative().child(name))
                    .on_click(cx.listener(move |this, _, window, cx| this.toggle_table(d, window, cx)))
            }))
            .child(div().flex_1())
            .when(wide > 900., |s| s.children(place))
            .when(wide > 760. && on == DrawingId::Sheet, |s| {
                let step = unit.show(schematic::GRID as f64, 3);
                s.child(div().mr(px(10.)).child(format!("Grid {step}")))
            })
            .when(wide > 760. && on == DrawingId::Board, |s| {
                s.child(div().mr(px(6.)).child("Grid")).child(opens(
                    chooser("grid", "Grid", shown(grid), &theme).h(px(24.)),
                    cx,
                    move |this, at, window, cx| {
                        let list = GRIDS
                            .iter()
                            .map(|g| {
                                let v = *g;
                                Some(
                                    MenuLine::new(shown(v), move |this, _, _| this.board_shows.grid = v)
                                        .on(v == this.board_shows.grid),
                                )
                            })
                            .collect();
                        this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
                    },
                ))
            })
            .child(
                item("unit", "Switch units", false)
                    .ml(px(2.))
                    .child(div().relative().child(if unit == Unit::Mm { "mm" } else { "mil" }))
                    .tooltip(tip(&theme, "Switch units", self.keys.text("units")))
                    .on_click(cx.listener(|this, _, window, cx| this.run("units", window, cx))),
            )
            .children(zoom.map(|z| div().min_w(px(44.)).text_right().child(format!("{:.0}%", z * 100.))))
    }

    fn toggle_table(&mut self, d: TableTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.layout.dock == Some(d) && self.settings.layout.is_seen(crate::layout::Panel::Tables) {
            self.change_layout(cx, |l| l.dock = None);
        } else {
            self.show_table(d, window, cx);
        }
    }
}
