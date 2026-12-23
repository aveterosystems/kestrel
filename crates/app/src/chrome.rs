//! The frame round the drawings: title bar, toolbar, status bar, and the gaps that resize.

use gpui::{
    Bounds, Context, CursorStyle, Div, FontWeight, HitboxBehavior, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, ParentElement, Role, Stateful, Styled, Window, canvas, div, fill, point, prelude::*, px, size,
};
use gpui_base::motion::{Easing, Transition, transition};

use crate::{
    NAME,
    commands::{COMMANDS, MENUS, index},
    drawing::On,
    layout::{Dock, Gap, Rect, Side, TITLE},
    overlays::{Item, Pop, What},
    settings::Unit,
    sheet,
    widgets::{
        POP, Seg, choice, chooser, eased, follows, glide, icon, icon_button, icons, ms, opens, plate, press, seg, tip,
        wash,
    },
    workspace::{Drag, FILTERS, GRIDS, Sim, View, Workspace, place},
};

pub const BOARD_TOOLS: [&str; 8] = ["select", "route", "pair", "tune", "via", "zone", "part", "measure"];
pub const SHEET_TOOLS: [&str; 8] = ["select", "wire", "bus", "label", "symbol", "power", "nc", "sheet"];
const VIEWS: [(View, &str); 4] = [
    (View::Schematic, "Schematic"),
    (View::Split, "Split"),
    (View::Board, "Board"),
    (View::Simulate, "Simulate"),
];
const SIMS: [(Sim, &str); 4] = [
    (Sim::Drop, "Voltage drop"),
    (Sim::Current, "Current"),
    (Sim::Heat, "Heat"),
    (Sim::Signals, "Signals"),
];

/// The short name a tool goes by on the toolbar.
pub fn tool_name(id: &str) -> &'static str {
    match id {
        "route" => "Route",
        "pair" => "Route pair",
        "tune" => "Tune length",
        "via" => "Via",
        "part" | "symbol" => "Place part",
        "power" => "Power",
        "nc" => "No-connect",
        _ => index(id).map_or("", |i| COMMANDS[i].title),
    }
}

impl Workspace {
    pub fn title_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.t.clone();
        let wide = f32::from(window.viewport_size().width);
        let mac = cfg!(target_os = "macos");
        let start = if mac && !window.is_fullscreen() { 86. } else { 24. };
        let short_find = wide <= 1160.;
        let state = if self.file.is_some() { "Saved" } else { "Example" };
        let over = t.ink2;

        let on = VIEWS.iter().position(|v| v.0 == self.view);
        let views = seg(
            "views",
            Seg::Big,
            VIEWS.iter().map(|v| choice(v.1)).collect(),
            on,
            &t,
            cx,
            |this, i, _, cx| this.set_view(VIEWS[i].0, cx),
        )
        .aria_label("Views")
        // Or the press would start moving the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

        div()
            .id("title")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TITLE))
            .flex()
            .items_center()
            .gap(px(16.))
            .pl(px(16.))
            .pr(px(self.set.layout.gap()))
            .on_mouse_down(MouseButton::Left, |e, window, _| {
                if e.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            .child(
                div()
                    .flex_grow_1()
                    .flex_basis(px(0.))
                    .min_w_0()
                    // Inside a child, so the pad does not push the views off the middle.
                    .child(div().flex_none().w(px(start - 24.)))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(self.own_menus, |s| s.child(self.menu_bar(cx)))
                    .when(!self.own_menus || wide > 1600., |s| {
                        s.min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(13.5))
                                    .child(self.design.name.clone()),
                            )
                            .child(div().text_color(t.ink3).pt(px(1.)).child(state))
                    }),
            )
            .child(views)
            .child(
                div()
                    .flex_grow_1()
                    .flex_basis(px(0.))
                    .min_w(px(40.))
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        press("find", "Search or run a command", &t)
                            .h(px(30.))
                            .px(px(10.))
                            .gap(px(8.))
                            .mr(px(4.))
                            .rounded(px(8.))
                            .bg(t.panel)
                            .shadow(t.edge())
                            .text_color(t.ink3)
                            .hover(move |s| s.text_color(over))
                            .child(wash(t.raised, 8.))
                            .child(icon(icons::SEARCH))
                            .when(!short_find, |s| {
                                s.flex_shrink_1()
                                    .w(px(270.))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .relative()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child("Search or run a command"),
                                    )
                                    .child(div().relative().child(self.keys.text("find")))
                            })
                            .when(short_find, |s| {
                                s.tooltip(tip(&t, "Search or run a command", self.keys.text("find")))
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, window, cx| this.run("find", window, cx))),
                    )
                    .when(cfg!(not(target_os = "macos")), |s| s.child(window_buttons(&t))),
            )
    }

    /// The menus, where the system has no bar of its own for them.
    fn menu_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = &self.t;
        let open = self.open_bar();
        let (ml, view) = (if cfg!(target_os = "macos") { 0. } else { -8. }, cx.entity());
        div()
            .id("menus")
            .role(Role::MenuBar)
            .flex()
            .flex_none()
            .ml(px(ml))
            .children(MENUS.iter().enumerate().map(|(i, (name, _))| {
                let me = open == Some(i);
                let (button, view) = (press(("menu", i), *name, t), view.clone());
                opens(button, cx, move |this, at, window, cx| {
                    if this.open_bar() == Some(i) {
                        this.close(window, cx);
                    } else {
                        this.open_menu_bar(i, at, window, cx);
                    }
                })
                .role(Role::MenuItem)
                .aria_expanded(me)
                .h(px(24.))
                .px(px(7.))
                .rounded(px(6.))
                .when(i == 0, |s| s.font_weight(FontWeight::SEMIBOLD))
                .when(me, |s| s.bg(t.pick))
                .hover(|s| s)
                .child(wash(t.raised, 6.))
                .child(div().relative().child(if i == 0 { NAME } else { name }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                // With one menu open, passing over another opens that one.
                .child(
                    canvas(
                        |b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal),
                        move |b, hit, window, _| {
                            if open.is_some_and(|o| o != i) {
                                window.on_mouse_event(move |_: &gpui::MouseMoveEvent, phase, window, cx| {
                                    if phase.bubble() && hit.is_hovered(window) {
                                        view.update(cx, |this, cx| {
                                            this.open_menu_bar(i, crate::widgets::rect(b), window, cx);
                                        });
                                    }
                                });
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            }))
    }

    fn tool_button(&self, id: &'static str, narrow: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = &self.t;
        let on = self.tool == id;
        let name = tool_name(id);
        let ready = self.available(id);
        let over = t.ink;
        press(id, name, t)
            .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
            .when(!ready, |s| s.aria_description("Not available"))
            .h(px(30.))
            .px(px(if narrow { 6. } else { 8. }))
            .gap(px(7.))
            .rounded(px(8.))
            .text_color(if on { t.ink } else { t.ink2 })
            .when(!ready, |s| s.opacity(0.45))
            .hover(move |s| s.text_color(over))
            .when(!on, |s| s.child(wash(t.raised, 8.)))
            .child(icon(icons::tool(id)))
            .when((on || self.set.layout.tool_names) && !narrow, |s| {
                s.child(
                    div()
                        .relative()
                        .when(on, |s| s.font_weight(FontWeight::MEDIUM))
                        .child(name),
                )
            })
            .tooltip(tip(
                t,
                if ready {
                    name.to_owned()
                } else {
                    format!("{name}, not built yet")
                },
                self.keys.text(id),
            ))
            .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
    }

    pub fn toolbar(&mut self, r: Rect, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.t.clone();
        let narrow = r.w < 620.;
        let side = |id: &'static str, side: Side, body: &'static str, this: &Self, cx: &mut Context<Self>| {
            let on = !this.set.layout.off[side as usize];
            let name = if side == Side::Left { "Left side" } else { "Right side" };
            icon_button(id, format!("Show or hide the {} side", side.name()), body, false, &t)
                .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
                .when(on, |s| s.bg(t.raised))
                .text_color(t.ink3)
                .tooltip(tip(&t, name, this.keys.text(id)))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_side(side, cx)))
        };
        let flat = self.view == View::Schematic || self.signals();

        let tools = if self.view == View::Simulate {
            let on = SIMS.iter().position(|s| s.0 == self.sim);
            glide("modes", on, plate(&t, t.thumb, 8., true)).children(SIMS.iter().enumerate().map(
                |(i, (mode, name))| {
                    let (me, mode, over) = (on == Some(i), *mode, t.ink);
                    press(i, *name, &t)
                        .h(px(30.))
                        .px(px(if narrow { 8. } else { 13. }))
                        .rounded(px(8.))
                        .text_color(if me { t.ink } else { t.ink2 })
                        .when(me, |s| s.font_weight(FontWeight::MEDIUM))
                        .hover(move |s| s.text_color(over))
                        .when(!me, |s| s.child(wash(t.raised, 8.)))
                        .child(div().relative().child(*name))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.sim = mode;
                            cx.notify();
                        }))
                },
            ))
        } else {
            let set = if self.view == View::Schematic {
                SHEET_TOOLS
            } else {
                BOARD_TOOLS
            };
            let list: Vec<_> = set
                .into_iter()
                .filter(|id| *id == self.tool || !self.set.layout.hidden_tools.contains(*id))
                .collect();
            let on = list.iter().position(|id| *id == self.tool);
            let few = self.shows.filter.iter().any(|f| !f);
            let picked: Vec<_> = FILTERS
                .iter()
                .zip(self.shows.filter)
                .filter(|(_, on)| *on)
                .map(|(n, _)| *n)
                .collect();
            let over = t.ink;
            let button = press("filter", "Selection filter", &t);
            glide("tools", on, plate(&t, t.thumb, 8., true))
                .children(list.into_iter().map(|id| self.tool_button(id, narrow, cx)))
                .when(self.view != View::Schematic, |s| {
                    s.child(
                        opens(button, cx, |this, at, window, cx| {
                            this.open_pop(Pop::Filter, Some(at), window, cx);
                        })
                        .h(px(30.))
                        .px(px(if narrow { 6. } else { 8. }))
                        .gap(px(7.))
                        .rounded(px(8.))
                        .text_color(if few { t.gold_text } else { t.ink2 })
                        .when(!few, |s| s.hover(move |s| s.text_color(over)))
                        .child(wash(t.raised, 8.))
                        .child(icon(icons::FILTER))
                        .when(few && !narrow, |s| {
                            s.child(div().relative().child(if picked.is_empty() {
                                "Nothing".to_owned()
                            } else {
                                picked.join(", ")
                            }))
                        })
                        .tooltip(tip(
                            &t,
                            "What clicks and boxes can select",
                            self.keys.text("filter"),
                        )),
                    )
                })
        };
        let note = match self.tool {
            "route" => "Click a pad, via or track to start.",
            "via" => "Click a track, pad or copper area.",
            "pair" => "Click a pad of the pair to start.",
            "tune" => "Click a straight track to add length.",
            "measure" => "Click two points.",
            "zone" => "Click the corners of the area.",
            "rulearea" => "Click the corners of the rule area.",
            "wire" | "bus" => "Click a pin or wire to start.",
            "label" => "Click a wire to name it.",
            "nc" => "Click an open pin.",
            _ => "",
        };

        place(r)
            .flex()
            .items_start()
            .gap(px(6.))
            .whitespace_nowrap()
            .child(side("sideleft", Side::Left, icons::LEFT, self, cx))
            .child(
                // In a narrow window the tools scroll, so what is right of them stays in reach.
                follows(
                    div()
                        .id("strip")
                        .flex()
                        .flex_shrink_1()
                        .min_w_0()
                        .overflow_x_scroll()
                        .bg(t.panel)
                        .shadow(t.edge())
                        .rounded(px(8.)),
                    &self.scroll("tools"),
                    tools
                        .role(Role::Toolbar)
                        .aria_label("Tools")
                        .flex()
                        .flex_none()
                        .gap(px(1.)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, e: &MouseDownEvent, window, cx| {
                        let at = Rect::new(e.position.x.into(), e.position.y.into(), 0., 0.);
                        this.open_pop(Pop::Tools, Some(at), window, cx);
                    }),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(30.))
                    .when(!note.is_empty(), |s| s.px(px(8.)))
                    .flex()
                    .items_center()
                    .text_color(t.ink2)
                    .child(div().min_w_0().truncate().child(note)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.))
                    .when(!flat, |s| {
                        let keys = [self.keys.text("d2"), self.keys.text("d3")];
                        let list = ["2D", "3D"].into_iter().zip(keys).map(|(n, k)| {
                            let mut c = choice(n);
                            c.tip = Some((format!("Show the board in {n}").into(), k));
                            c
                        });
                        s.child(
                            seg(
                                "dims",
                                Seg::Bar,
                                list.collect(),
                                Some(usize::from(self.three_d)),
                                &t,
                                cx,
                                |this, i, window, cx| this.run(["d2", "d3"][i], window, cx),
                            )
                            .aria_label("Board view"),
                        )
                        .child(
                            icon_button("flip", "Flip board", icons::FLIP, false, &t)
                                .text_color(t.ink3)
                                .tooltip(tip(&t, "Flip board", self.keys.text("flip")))
                                .on_click(cx.listener(|this, _, window, cx| this.run("flip", window, cx))),
                        )
                    })
                    .child(
                        icon_button("fit", "Fit to view", icons::FIT, false, &t)
                            .text_color(t.ink3)
                            .tooltip(tip(&t, "Fit to view", self.keys.text("fit")))
                            .on_click(cx.listener(|this, _, window, cx| this.run("fit", window, cx))),
                    ),
            )
            .child(side("sideright", Side::Right, icons::RIGHT, self, cx))
    }

    pub fn status(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.t.clone();
        let g = self.set.layout.gap();
        let wide = f32::from(window.viewport_size().width);
        let open = self.set.layout.dock;
        let item = |id: &'static str, name: &'static str, on: bool| {
            let over = t.ink;
            press(id, name, &t)
                .h(px(23.))
                .px(px(9.))
                .rounded(px(6.))
                .when(on, |s| s.bg(t.thumb).text_color(t.ink))
                .hover(move |s| s.text_color(over))
                .when(!on, |s| s.child(wash(t.raised, 6.)))
        };
        let docks = [
            (Dock::Nets, "Nets"),
            (Dock::Rules, "Rules"),
            (Dock::Parts, "Parts"),
            (Dock::Tracks, "Tracks"),
            (Dock::Vias, "Vias"),
        ];
        let grid = self.shows.grid;
        let unit = self.unit();
        let shown = move |g: f32| unit.show(f64::from(g) * 1e6, 3);
        // The figures are about the drawing under the pointer, or else the one last clicked in.
        let on = match self.pointer {
            Some((on, _)) => on,
            None if self.sheet_active() => On::Sheet,
            None => On::Board,
        };
        let flat = match on {
            On::Sheet => !self.design.sheets.is_empty(),
            On::Board => !self.three_d && !self.signals() && self.design.has_board,
        };
        let zoom = self.eye_of(on, cx).zoom().filter(|_| flat);
        // Where the pointer is, and how far that is from the last click.
        let pair = |p: ecad_model::Point| format!("{}, {}", unit.show(p.x as f64, 2), unit.show(p.y as f64, 2));
        let place = self.pointer.filter(|_| flat).map(|(_, p)| {
            div().flex().gap(px(10.)).mr(px(14.)).child(pair(p)).children(
                self.mark
                    .filter(|m| m.0 == on)
                    .map(|(_, m)| div().text_color(t.ink3).child(format!("Δ {}", pair(p - m)))),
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
            .pl(px(g))
            .pr(px(g + 6.))
            .text_color(t.ink2)
            .whitespace_nowrap()
            .child(
                item(
                    "checks",
                    "Checks: none run yet",
                    matches!(open, Some(Dock::Drc | Dock::Erc)),
                )
                .child(
                    div()
                        .relative()
                        .size(px(8.))
                        .mr(px(7.))
                        .rounded(px(4.))
                        .border_2()
                        .border_color(t.ink3),
                )
                .child(div().relative().child("No checks run"))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_dock(Dock::Drc, window, cx))),
            )
            .child(div().w(px(4.)))
            .children(docks.map(|(d, name)| {
                item(name, name, open == Some(d))
                    .child(div().relative().child(name))
                    .on_click(cx.listener(move |this, _, window, cx| this.toggle_dock(d, window, cx)))
            }))
            .child(div().flex_1())
            .when(wide > 900., |s| s.children(place))
            .when(wide > 760. && on == On::Sheet, |s| {
                let step = unit.show(sheet::GRID as f64, 3);
                s.child(div().mr(px(10.)).child(format!("Grid {step}")))
            })
            .when(wide > 760. && on == On::Board, |s| {
                s.child(div().mr(px(6.)).child("Grid")).child(opens(
                    chooser("grid", "Grid", shown(grid), &t).h(px(24.)),
                    cx,
                    move |this, at, window, cx| {
                        let list = GRIDS
                            .iter()
                            .map(|g| {
                                let v = *g;
                                Some(
                                    Item::new(shown(v), move |this, _, _| this.shows.grid = v).on(v == this.shows.grid),
                                )
                            })
                            .collect();
                        this.open_over(What::Menu(list, None), at, window, cx);
                    },
                ))
            })
            .child(
                item("unit", "Switch units", false)
                    .ml(px(2.))
                    .child(div().relative().child(if unit == Unit::Mm { "mm" } else { "mil" }))
                    .tooltip(tip(&t, "Switch units", self.keys.text("units")))
                    .on_click(cx.listener(|this, _, window, cx| this.run("units", window, cx))),
            )
            .children(zoom.map(|z| div().min_w(px(44.)).text_right().child(format!("{:.0}%", z * 100.))))
    }

    fn toggle_dock(&mut self, d: Dock, window: &mut Window, cx: &mut Context<Self>) {
        if self.set.layout.dock == Some(d) && self.set.layout.is_seen(crate::layout::Panel::Tables) {
            self.relay(cx, |l| l.dock = None);
        } else {
            self.show_dock(d, window, cx);
        }
    }

    /// A gap between panels. It resizes by drag and by the arrow keys, and a double-click puts it
    /// back.
    pub fn gap_handle(&self, gap: Gap, r: Rect, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = &self.t;
        let tall = r.h > r.w;
        let held = matches!(self.drag, Some(Drag::Gap { gap: g, .. }) if g == gap);
        let (grip, act) = (t.ink3, t.act);
        let name = match gap {
            Gap::Side(s) => format!("Resize the {} side", s.name()),
            Gap::Panel(p) => format!("Resize {}", p.title()),
            Gap::Split => "Resize the two drawings".to_owned(),
        };
        let id = match gap {
            Gap::Side(s) => s as usize,
            Gap::Panel(p) => 10 + p as usize,
            Gap::Split => 20,
        };
        let wider = if tall {
            Rect::new(r.x - 2., r.y, r.w + 4., r.h)
        } else {
            Rect::new(r.x, r.y - 2., r.w, r.h + 4.)
        };
        place(wider)
            .id(("gap", id))
            .role(Role::Splitter)
            .aria_label(name)
            .tab_index(0)
            .rounded(px(4.))
            .cursor(if tall {
                CursorStyle::ResizeLeftRight
            } else {
                CursorStyle::ResizeUpDown
            })
            .hover(|s| s)
            .focus_visible(move |s| s.bg(act))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if e.click_count == 2 {
                        this.drag = None;
                        this.relay(cx, |l| l.reset(gap));
                        return;
                    }
                    this.drag = Some(Drag::Gap {
                        gap,
                        from: e.position,
                        layout: Box::new(this.set.layout.clone()),
                        frame: Box::new(this.frame.clone()),
                    });
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let (x, y) = match e.keystroke.key.as_str() {
                    "left" => (-16., 0.),
                    "right" => (16., 0.),
                    "up" => (0., -16.),
                    "down" => (0., 16.),
                    _ => return,
                };
                cx.stop_propagation();
                this.set.layout = this.set.layout.resized(gap, &this.frame, x, y);
                this.keep(cx);
                cx.notify();
            }))
            .child(
                canvas(
                    |b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal),
                    move |b, hit, window, cx| {
                        let on = f32::from(u8::from(held || hit.is_hovered(window)));
                        let a = eased("shade", on, 160, Easing::EaseOut, window, cx);
                        let long = 32. * (0.4 + 0.6 * eased("size", on, 280, POP, window, cx));
                        if a <= 0. {
                            return;
                        }
                        let s = if tall {
                            size(px(3.), px(long))
                        } else {
                            size(px(long), px(3.))
                        };
                        let bar = Bounds::new(b.center() - point(s.width / 2., s.height / 2.), s);
                        let ink = if held { act } else { grip };
                        window.paint_quad(fill(bar, ink.opacity(a)).corner_radii(px(3.)));
                    },
                )
                .size_full(),
            )
    }

    /// What is under the pointer while a panel or a drawing is carried, and where it would land.
    pub fn carried(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let (name, at, land, join) = match &self.drag {
            Some(Drag::Panel {
                panel,
                at: Some(at),
                drop,
                ..
            }) => (panel.title(), *at, drop.map(|d| d.rect), drop.is_some_and(|d| d.join)),
            Some(Drag::Pane {
                second, at: Some(at), ..
            }) => {
                let other = self.shown.panes[usize::from(!second)];
                let over = other.contains(at.x.into(), at.y.into());
                let name = match (second, self.set.layout.twin) {
                    (true, _) => "Board",
                    (false, true) => "3D",
                    (false, false) => "Schematic",
                };
                (name, *at, over.then_some(other), true)
            }
            _ => return vec![],
        };
        let t = &self.t;
        let mut out = vec![];
        if let Some(r) = land {
            let to = Bounds::new(point(px(r.x), px(r.y)), size(px(r.w), px(r.h)));
            let b = transition(
                "land",
                to,
                Transition::new(ms(160)).easing(crate::widgets::EASE),
                window,
                cx,
            );
            out.push(
                place(crate::widgets::rect(b))
                    .rounded(px(if join { self.radius() } else { 12. }))
                    .bg(t.act.opacity(0.26))
                    .border_2()
                    .border_color(t.act),
            );
        }
        out.push(
            div()
                .absolute()
                .left(at.x + px(12.))
                .top(at.y + px(10.))
                .px(px(14.))
                .py(px(8.))
                .rounded(px(12.))
                .bg(t.float)
                .shadow(t.lift())
                .font_weight(FontWeight::SEMIBOLD)
                .child(name),
        );
        out
    }
}

/// Minimise, maximise and close, where the system leaves them to us.
#[cfg(not(target_os = "macos"))]
fn window_buttons(t: &crate::theme::Theme) -> impl IntoElement + use<> {
    use gpui::WindowControlArea;
    let one = |id: &'static str, name: &'static str, body: &'static str, area| {
        icon_button(id, name, body, false, t)
            .window_control_area(area)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    };
    div()
        .flex()
        .child(
            one("minimise", "Minimise", icons::MINIMISE, WindowControlArea::Min)
                .on_click(|_, window, _| window.minimize_window()),
        )
        .child(
            one("maximise", "Maximise", icons::MAXIMISE, WindowControlArea::Max)
                .on_click(|_, window, _| window.zoom_window()),
        )
        .child(
            one("close", "Close", icons::CLOSE, WindowControlArea::Close)
                .on_click(|_, window, _| window.remove_window()),
        )
}

#[cfg(target_os = "macos")]
fn window_buttons(_: &crate::theme::Theme) -> impl IntoElement + use<> {
    div()
}
