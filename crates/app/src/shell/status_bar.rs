//! The line at the foot of the window: how the design stands, where the pointer is, the grid and the zoom.

use ecad_model::Nm;
use gpui::{
    App, Context, Div, Hsla, IntoElement, MouseButton, ParentElement, Stateful, Styled, Window, div, prelude::*, px,
};

use crate::{
    checks::Set,
    drawings::{DrawingId, schematic, shows::GRIDS},
    layout::{Panel, Part},
    overlays::{MenuLine, OverlayContent, Page, customises},
    refilling::Wanted,
    settings::Unit,
    symbol_editor::SYMBOL_GRIDS,
    theme::Theme,
    widgets::{chooser, opens, press, tip, wash},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn status_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme.clone();
        let gap = self.settings.layout.gap();
        let wide = f32::from(window.viewport_size().width);
        let unit = self.unit();
        let on = self.status_drawing();
        let layout = self.settings.layout.clone();
        let has = |name: &str| layout.has(Part::Foot, name);
        let grid = wide > 760. && has("grid") && (!self.has_nothing_open() || self.in_library_editor());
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
            .on_mouse_down(MouseButton::Right, customises(Page::Foot, cx))
            .children(
                self.footprint_checks_status()
                    .or_else(|| self.symbol_checks_status())
                    .filter(|_| has("checks"))
                    .map(|(colour, words)| {
                        status_item("checks", "Show check results", false, &theme)
                            .child(state_ring(colour).bg(colour))
                            .child(div().relative().child(words))
                            .on_click(cx.listener(|this, _, window, cx| this.run("none", window, cx)))
                    }),
            )
            .children((has("checks") && !self.in_library_editor()).then(|| {
                status_item("checks", "Show check results", self.lists_findings(), &theme)
                    .gap(px(10.))
                    .children(self.checks_status().into_iter().map(|(colour, filled, words)| {
                        let mark = state_ring(colour).when(filled, |s| s.bg(colour));
                        div().relative().flex().items_center().child(mark).child(words)
                    }))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_checks(window, cx);
                    }))
            }))
            .when(
                self.design.has_board && has("toroute") && !self.in_library_editor(),
                |s| {
                    let (colour, words) = self.routing_status();
                    s.child(
                        status_item("toroute", "Show unrouted nets", false, &theme)
                            .child(state_ring(colour))
                            .child(div().relative().child(words))
                            .on_click(cx.listener(|this, _, window, cx| this.run("toroute", window, cx))),
                    )
                },
            )
            .children(self.update_offer(cx))
            .children(self.autoroute_status().map(|words| {
                status_item("autorouting", "Stop routing", false, &theme)
                    .child(state_ring(theme.ink3))
                    .child(div().relative().child(words))
                    .tooltip(tip(&theme, "Stop routing", String::new()))
                    .on_click(cx.listener(|this, _, _, cx| this.stop_autoroute(cx)))
            }))
            .children(self.areas_status().map(|words| {
                let is_filling = self.will_refill();
                let name = if is_filling {
                    "Stop filling areas"
                } else {
                    "Refill them"
                };
                let why = self.refilling.failed.as_ref().filter(|_| !is_filling);
                let about = why.map_or(name.to_owned(), |why| format!("Couldn't fill them. {why}"));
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
                status_item("outside", "Leave group", true, &theme)
                    .mr(px(10.))
                    .child(div().relative().child(words))
                    .tooltip(tip(&theme, "Leave group", "Esc".to_owned()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go_outside(cx);
                    }))
            }))
            .when(wide > 900. && has("pointer"), |s| s.children(self.pointer_place(on)))
            .when(
                has("variant") && !self.has_nothing_open() && !self.in_footprint(),
                |s| {
                    s.child(div().mr(px(6.)).child("Variant"))
                        .child(self.variant_chooser(cx).mr(px(10.)))
                },
            )
            .when(grid && on == DrawingId::Sheet, |s| {
                let step = unit.show(schematic::GRID as f64, 3);
                s.child(div().mr(px(10.)).child(format!("Grid {step}")))
            })
            .when(grid && on == DrawingId::Board, |s| {
                s.child(div().mr(px(6.)).child("Grid")).child(self.grid_chooser(cx))
            })
            // Dimmed rather than gone in 3D, so what is right of it stays in its place.
            .when(grid && on == DrawingId::Solid, |s| {
                s.child(div().mr(px(10.)).text_color(theme.ink3).child("Grid –"))
            })
            .children(has("units").then(|| {
                status_item("unit", "Switch units", false, &theme)
                    .ml(px(2.))
                    .child(div().relative().child(if unit == Unit::Mm { "mm" } else { "mil" }))
                    .tooltip(tip(&theme, "Switch units", self.keys.text("units")))
                    .on_click(cx.listener(|this, _, window, cx| this.run("units", window, cx)))
            }))
            .when(has("zoom"), |s| {
                let zoom = self.zoom_of(on, cx);
                s.child(
                    div()
                        .min_w(px(44.))
                        .text_right()
                        .when(zoom.is_none(), |s| s.text_color(theme.ink3))
                        .child(zoom.map_or("–".to_owned(), |z| format!("{:.0}%", z * 100.))),
                )
            })
    }

    /// The drawing the figures are about: the one under the pointer, or else the one last clicked in.
    fn status_drawing(&self) -> DrawingId {
        self.pointer.spot.map_or(self.active_drawing(), |spot| spot.0)
    }

    /// Whether there is anything on a drawing to give figures about.
    fn has_figures(&self, drawing: DrawingId) -> bool {
        match drawing {
            DrawingId::Sheet => !self.design.sheets.is_empty(),
            DrawingId::Board | DrawingId::Solid => self.design.has_board || self.in_library_editor(),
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
                    .filter(|_| !self.in_library_editor())
                    .filter(|m| (m.0 == DrawingId::Sheet) == (drawing == DrawingId::Sheet))
                    .map(|(_, m)| div().text_color(theme.ink3).child(format!("Δ {}", pair(p - m)))),
            )
        })
    }

    fn grid_chooser(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let unit = self.unit();
        let shown = match self.symbol_grid() {
            Some(grid) => unit.show(grid as f64, 3),
            None => unit.show(f64::from(self.board_shows.grid) * 1e6, 3),
        };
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
        if let Some(now) = self.symbol_grid() {
            let line = |&grid: &Nm| {
                let line = MenuLine::new(unit.show(grid as f64, 3), move |this, _, cx| {
                    this.set_symbol_grid(grid, cx)
                });
                Some(line.on(grid == now))
            };
            return SYMBOL_GRIDS.iter().map(line).collect();
        }
        let line = |&grid: &f32| {
            let shown = unit.show(f64::from(grid) * 1e6, 3);
            let line = MenuLine::new(shown, move |this, _, _| this.board_shows.grid = grid);
            Some(line.on(grid == self.board_shows.grid))
        };
        GRIDS.iter().map(line).collect()
    }

    /// Shows the table of findings, or puts it away.
    fn toggle_checks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lists_findings() {
            self.change_layout(cx, |l| l.dock = None);
        } else {
            self.show_table(self.checks_tab(), window, cx);
        }
    }

    fn lists_findings(&self) -> bool {
        let layout = &self.settings.layout;
        layout.dock.and_then(Set::of).is_some() && layout.is_seen(Panel::Tables)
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
