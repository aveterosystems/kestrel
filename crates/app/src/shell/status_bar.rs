//! The line at the foot of the window: what is selected, where the pointer is, and the tables.

use gpui::{App, Context, Div, Hsla, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use crate::{
    drawings::{DrawingId, schematic, shows::GRIDS},
    layout::{Panel, TableTab},
    overlays::{MenuLine, OverlayContent},
    refilling::Wanted,
    settings::Unit,
    theme::Theme,
    widgets::{chooser, opens, press, tip, wash},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn status_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme.clone();
        let gap = self.settings.layout.gap();
        let wide = f32::from(window.viewport_size().width);
        let open = self.settings.layout.dock;
        let tabs = [
            (TableTab::Nets, "Nets"),
            (TableTab::Rules, "Rules"),
            (TableTab::Parts, "Parts"),
            (TableTab::Tracks, "Tracks"),
            (TableTab::Vias, "Vias"),
        ];
        let unit = self.unit();
        let on = self.status_drawing();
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
                status_item(
                    "checks",
                    "List what the checks found",
                    matches!(open, Some(TableTab::Drc | TableTab::Erc)),
                    &theme,
                )
                .gap(px(10.))
                .children(self.checks_status().into_iter().map(|(colour, filled, words)| {
                    let mark = state_ring(colour).when(filled, |s| s.bg(colour));
                    div().relative().flex().items_center().child(mark).child(words)
                }))
                .on_click(cx.listener(|this, _, window, cx| {
                    let tab = if this.sheet_active() {
                        TableTab::Erc
                    } else {
                        TableTab::Drc
                    };
                    this.toggle_table(tab, window, cx);
                })),
            )
            .when(self.design.has_board, |s| {
                let (colour, words) = self.routing_status();
                s.child(
                    status_item("toroute", "List the nets left to route", false, &theme)
                        .child(state_ring(colour))
                        .child(div().relative().child(words))
                        .on_click(cx.listener(|this, _, window, cx| this.run("toroute", window, cx))),
                )
            })
            .children(self.update_offer(cx))
            .child(div().w(px(4.)))
            .children(tabs.map(|(tab, name)| {
                status_item(name, name, open == Some(tab), &theme)
                    .child(div().relative().child(name))
                    .on_click(cx.listener(move |this, _, window, cx| this.toggle_table(tab, window, cx)))
            }))
            .children(self.areas_status().map(|words| {
                let is_filling = self.will_refill();
                let name = if is_filling {
                    "Stop filling areas"
                } else {
                    "Refill them"
                };
                let why = self.refilling.failed.as_ref().filter(|_| !is_filling);
                let about = why.map_or(name.to_owned(), |why| format!("They could not be filled. {why}"));
                let colour = if is_filling { theme.ink3 } else { theme.warn };
                status_item("areas", name, false, &theme)
                    .child(state_ring(colour))
                    .child(div().relative().child(words))
                    .tooltip(tip(&theme, about, String::new()))
                    .on_click(cx.listener(move |this, _, _, cx| match is_filling {
                        true => this.stop_refilling(cx),
                        false => this.refill(Wanted::Old, cx),
                    }))
            }))
            .child(div().flex_1())
            .children(self.inside_in_words().map(|words| {
                status_item("outside", "Go out of this group", true, &theme)
                    .mr(px(10.))
                    .child(div().relative().child(words))
                    .tooltip(tip(&theme, "Go out of this group", "Esc".to_owned()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go_outside(cx);
                    }))
            }))
            .when(wide > 900., |s| s.children(self.pointer_place(on)))
            .when(wide > 760. && on == DrawingId::Sheet, |s| {
                let step = unit.show(schematic::GRID as f64, 3);
                s.child(div().mr(px(10.)).child(format!("Grid {step}")))
            })
            .when(wide > 760. && on == DrawingId::Board, |s| {
                s.child(div().mr(px(6.)).child("Grid")).child(self.grid_chooser(cx))
            })
            .child(
                status_item("unit", "Switch units", false, &theme)
                    .ml(px(2.))
                    .child(div().relative().child(if unit == Unit::Mm { "mm" } else { "mil" }))
                    .tooltip(tip(&theme, "Switch units", self.keys.text("units")))
                    .on_click(cx.listener(|this, _, window, cx| this.run("units", window, cx))),
            )
            .children(
                self.zoom_of(on, cx)
                    .map(|z| div().min_w(px(44.)).text_right().child(format!("{:.0}%", z * 100.))),
            )
    }

    /// The drawing the figures are about: the one under the pointer, or else the one last clicked in.
    fn status_drawing(&self) -> DrawingId {
        self.pointer.spot.map_or(self.active_drawing(), |spot| spot.0)
    }

    /// Whether there is anything on a drawing to give figures about.
    fn has_figures(&self, drawing: DrawingId) -> bool {
        match drawing {
            DrawingId::Sheet => !self.design.sheets.is_empty(),
            DrawingId::Board | DrawingId::Solid => self.design.has_board,
        }
    }

    fn zoom_of(&self, drawing: DrawingId, cx: &App) -> Option<f64> {
        self.eye_of(drawing, cx)
            .filter(|_| self.has_figures(drawing))
            .and_then(|e| e.zoom())
    }

    /// Where the pointer is, and how far that is from the last click.
    fn pointer_place(&self, drawing: DrawingId) -> Option<Div> {
        let (theme, unit) = (&self.theme, self.unit());
        let pair = |p: ecad_model::Point| format!("{}, {}", unit.show(p.x as f64, 2), unit.show(p.y as f64, 2));
        self.pointer.spot.filter(|_| self.has_figures(drawing)).map(|(_, p)| {
            div().flex().gap(px(10.)).mr(px(14.)).child(pair(p)).children(
                self.pointer
                    .last_click
                    .filter(|m| (m.0 == DrawingId::Sheet) == (drawing == DrawingId::Sheet))
                    .map(|(_, m)| div().text_color(theme.ink3).child(format!("Δ {}", pair(p - m)))),
            )
        })
    }

    fn grid_chooser(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let unit = self.unit();
        let shown = unit.show(f64::from(self.board_shows.grid) * 1e6, 3);
        opens(
            chooser("grid", "Grid", shown, &self.theme).h(px(24.)),
            cx,
            move |this, at, window, cx| {
                this.open_overlay(OverlayContent::Menu(this.grid_lines(), None), at, window, cx);
            },
        )
    }

    /// A line of a menu for each grid.
    pub(crate) fn grid_lines(&self) -> Vec<Option<MenuLine>> {
        let unit = self.unit();
        let line = |&grid: &f32| {
            let shown = unit.show(f64::from(grid) * 1e6, 3);
            let line = MenuLine::new(shown, move |this, _, _| this.board_shows.grid = grid);
            Some(line.on(grid == self.board_shows.grid))
        };
        GRIDS.iter().map(line).collect()
    }

    fn toggle_table(&mut self, tab: TableTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.layout.dock == Some(tab) && self.settings.layout.is_seen(Panel::Tables) {
            self.change_layout(cx, |l| l.dock = None);
        } else {
            self.show_table(tab, window, cx);
        }
    }
}

fn status_item(id: &'static str, name: &'static str, on: bool, theme: &Theme) -> Stateful<Div> {
    let over = theme.ink;
    press(id, name, theme)
        .h(px(23.))
        .px(px(9.))
        .rounded(px(6.))
        .when(on, |s| s.bg(theme.thumb).text_color(theme.ink))
        .hover(move |s| s.text_color(over))
        .when(!on, |s| s.child(wash(theme.raised, 6.)))
}

/// How something stands, by its colour.
fn state_ring(colour: Hsla) -> Div {
    div()
        .relative()
        .size(px(8.))
        .mr(px(7.))
        .rounded(px(4.))
        .border_2()
        .border_color(colour)
}
