//! The panels round the drawings: their headers, and the short lists inside them.

use ecad_model::StackKind;
use gpui::{
    AnyElement, Bounds, Context, Div, ElementId, FontWeight, Hsla, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, ParentElement, Role, ScrollHandle, ScrollStrategy, SharedString, Stateful, Styled, Window, canvas,
    div, fill, point, prelude::*, px, size, uniform_list,
};
use gpui_base::Scrollbar;

use crate::{
    dock::step,
    layout::{HEAD, Panel, Rect},
    overlays::Pop,
    theme::{Theme, hex},
    widgets::{
        EASE, Seg, choice, eased, field, glide, glide_row, icon, icon_button, icons, ms, opens, plate, press, quiet,
        ring, seg, tip, turned, underline, wash,
    },
    workspace::{Drag, List, Others, View, Workspace, panel_id, place},
};

/// A layer held down shows alone until it is let go.
pub struct Solo {
    was: Option<Vec<bool>>,
    _timer: gpui::Task<()>,
}

/// The caret that shows whether something is folded.
fn caret(id: ElementId, shut: bool, group: &'static str, t: &Theme, window: &mut Window, cx: &mut gpui::App) -> Div {
    let turn = eased(id, if shut { -90. } else { 0. }, 250, EASE, window, cx);
    div()
        .flex_none()
        .size(px(14.))
        .when(!shut, |s| s.opacity(0.).group_hover(group, |s| s.opacity(1.)))
        .text_color(t.ink3)
        .child(turned(icons::CARET, turn).size(px(14.)))
}

/// A row of a list: a name, and something small after it.
pub fn list_line(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    small: impl Into<SharedString>,
    on: bool,
    high: f32,
    t: &Theme,
) -> Stateful<Div> {
    let (name, small) = (name.into(), small.into());
    press(id, name.clone(), t)
        .aria_selected(on)
        .w_full()
        .h(px(high))
        .px(px(9.))
        .gap(px(8.))
        .rounded(px(8.))
        .hover(|s| s)
        .when(on, |s| s.text_color(t.pick_ink))
        .when(!on, |s| s.child(wash(t.raised, 8.)))
        .child(div().relative().flex_1().min_w_0().truncate().child(name))
        .when(!small.is_empty(), |s| {
            s.child(
                div()
                    .relative()
                    .flex_shrink_1()
                    .max_w(gpui::relative(0.6))
                    .truncate()
                    .text_size(px(11.5))
                    .text_color(if on { t.pick_ink } else { t.ink3 })
                    .child(small),
            )
        })
}

/// Something that scrolls down, filling what is left of its panel.
pub fn scroller(id: &'static str, scroll: &ScrollHandle, body: impl IntoElement) -> Div {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            div()
                .id(id)
                .size_full()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(body),
        )
        .child(div().absolute().inset_0().child(Scrollbar::vertical(scroll)))
}

impl Workspace {
    /// A panel, or the front one of several that share its place.
    #[allow(clippy::too_many_arguments)]
    pub fn panel(
        &mut self,
        p: Panel,
        tabs: &[Panel],
        r: Rect,
        opacity: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.t.clone();
        let folded = self.set.layout.fold.contains(&p);
        let carried = matches!(&self.drag, Some(Drag::Panel { panel, at: Some(_), .. }) if *panel == p);
        let tabbed = tabs.len() > 1;
        // These two have tabs of their own in place of a title.
        let own_head = matches!(p, Panel::Browse | Panel::Tables);

        let mut heads = vec![];
        if tabbed {
            heads.push(self.strip(p, tabs, folded, window, cx));
        }
        if own_head && !(tabbed && folded) || !tabbed {
            heads.push(self.head_of(p, tabbed, folded, window, cx));
        }
        let body = (!folded).then(|| match p {
            Panel::Layers => self.layers_body(window, cx),
            Panel::Browse => self.browse_body(window, cx),
            Panel::Props => self.props_body(window, cx),
            Panel::Health => self.health_body(window, cx),
            Panel::History => div()
                .px(px(14.))
                .py(px(2.))
                .text_color(t.ink2)
                .child("No changes yet. Each edit will be listed here, so you can step back to it.")
                .into_any_element(),
            Panel::Tables => self.tables_body(cx),
        });
        place(r)
            .id(("panel", p as usize))
            .role(Role::Region)
            .aria_label(p.title())
            .group("panel")
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(self.radius()))
            .bg(t.panel)
            .opacity(if carried { 0.35 } else { opacity })
            .children(heads)
            .when(!folded, |s| s.child(div().flex_none().h(px(8.))))
            .children(body)
            .child(div().absolute().inset_0().rounded(px(self.radius())).shadow(t.edge()))
            .into_any_element()
    }

    fn bar(&self, p: Panel, line: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("head")
            .group("head")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .h(px(HEAD))
            .pl(px(5.))
            .pr(px(6.))
            .when(line, |s| s.border_b_1().border_color(self.t.line))
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| this.grab(p, e, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    let at = Rect::new(e.position.x.into(), f32::from(e.position.y) - 4., 0., 0.);
                    this.panel_menu(p, at, window, cx);
                }),
            )
    }

    fn grab(&mut self, panel: Panel, e: &MouseDownEvent, cx: &mut Context<Self>) {
        self.drag = Some(Drag::Panel {
            panel,
            from: e.position,
            at: None,
            drop: None,
        });
        cx.stop_propagation();
        cx.notify();
    }

    fn dots(&self, p: Panel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = &self.t;
        let button = icon_button(
            ("dots", p as usize),
            format!("{} panel options", p.title()),
            icons::DOTS,
            true,
            t,
        );
        opens(button, cx, move |this, at, window, cx| {
            this.panel_menu(p, at, window, cx)
        })
        .opacity(0.55)
        .group_hover("panel", |s| s.opacity(1.))
        .tooltip(tip(t, "Panel options", String::new()))
    }

    /// The tabs of panels that share a place.
    fn strip(&mut self, p: Panel, tabs: &[Panel], folded: bool, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.t.clone();
        let on = tabs.iter().position(|x| *x == p);
        let list = glide(("strip", tabs[0] as usize), on, plate(&t, t.thumb, 6., true))
            .role(Role::TabList)
            .aria_label("Panels")
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .gap(px(2.))
            .p(px(1.))
            .children(tabs.iter().map(|&x| {
                let over = t.ink;
                press(panel_id(x), x.title(), &t)
                    .role(Role::Tab)
                    .aria_selected(x == p)
                    .h(px(23.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .cursor_grab()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if x == p { t.ink } else { t.ink3 })
                    .hover(move |s| s.text_color(over))
                    .child(x.title())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| this.grab(x, e, cx)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if x == p {
                            return;
                        }
                        this.set.layout.bring_up(x);
                        this.keep(cx);
                        cx.notify();
                    }))
            }));
        self.bar(p, !folded, cx)
            .child(list)
            .child(self.dots(p, cx))
            .into_any_element()
    }

    fn head_of(
        &mut self,
        p: Panel,
        tabbed: bool,
        folded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.t.clone();
        let mut bar = self.bar(p, !folded, cx);
        match p {
            Panel::Browse => bar = bar.child(self.list_tabs(cx)),
            Panel::Tables => {
                bar = bar.gap(px(5.)).children(self.tables_head(window, cx));
            }
            _ => {
                let schematic = p == Panel::Layers && self.view == View::Schematic;
                let title = if schematic { "Sheets" } else { p.title() };
                bar = bar.child(
                    press("title", title, &t)
                        .aria_expanded(!folded)
                        .h(px(26.))
                        .px(px(8.))
                        .gap(px(4.))
                        .rounded(px(6.))
                        .cursor_grab()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title)
                        .child(caret(("fold", p as usize).into(), folded, "head", &t, window, cx))
                        .on_click(cx.listener(move |this, _, _, cx| this.relay(cx, |l| l.toggle_fold(p)))),
                );
                bar = bar.child(div().flex_1());
            }
        }
        if !tabbed {
            bar = bar.child(self.dots(p, cx));
        }
        if p == Panel::Tables {
            bar = bar.child(self.tables_close(cx));
        }
        bar.into_any_element()
    }

    /// Tells the layout how tall a panel's contents are, so it can be just that tall.
    pub fn measured(&self, p: Panel, body: Div, cx: &mut Context<Self>) -> Div {
        let view = cx.entity().downgrade();
        let known = self.natural.get(&p).copied();
        body.on_children_prepainted(move |b, _, cx| {
            let (Some(first), Some(last)) = (b.first(), b.last()) else {
                return;
            };
            let high = HEAD + 8. + f32::from(last.bottom() - first.top()).ceil() + 8.;
            if known.is_some_and(|k| (k - high).abs() < 1.) {
                return;
            }
            let view = view.clone();
            cx.defer(move |cx| {
                let _ = view.update(cx, |this, cx| {
                    this.natural.insert(p, high);
                    cx.notify();
                });
            });
        })
    }

    // ---- layers ----

    fn layers_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.t.clone();
        let scroll = self.scroll("layers");
        let _ = window;
        if self.view == View::Schematic {
            let rows = self.sheet_rows(cx);
            let body = self.measured(Panel::Layers, div().flex().flex_col().px(px(6.)).children(rows), cx);
            return scroller("sheets", &scroll, body).into_any_element();
        }
        let others = [Others::Show, Others::Dim, Others::Hide];
        let on = others.iter().position(|o| *o == self.shows.others);
        let keys = self.keys.text("others");
        let list = [
            ("All", "Show every layer"),
            ("Dim", "Dim the other layers"),
            ("Only", "Show only the layer you are on"),
        ];
        let list = list.map(|(name, about)| {
            let mut c = choice(name);
            c.tip = Some((about.into(), keys.clone()));
            c
        });
        let view =
            quiet("view", "View", false, &t).tooltip(tip(&t, "What the board shows", self.keys.text("viewopts")));
        let mode = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .pb(px(8.))
            .child(
                seg("others", Seg::Wide, list.into(), on, &t, cx, move |this, i, _, cx| {
                    this.shows.others = others[i];
                    cx.notify();
                })
                .aria_label("Other layers")
                .flex_1(),
            )
            .child(opens(view, cx, |this, at, window, cx| {
                this.open_pop(Pop::View, Some(at), window, cx);
            }));

        let d = self.design.clone();
        let stack: Vec<_> = d
            .board
            .stackup
            .iter()
            .filter(|s| matches!(s.kind, StackKind::Copper(_) | StackKind::Core | StackKind::Prepreg))
            .collect();
        // A file with no stackup still lists its copper.
        let kinds: Vec<StackKind> = if stack.iter().any(|s| matches!(s.kind, StackKind::Copper(_))) {
            stack.iter().map(|s| s.kind).collect()
        } else {
            d.facts.copper.iter().map(|l| StackKind::Copper(*l)).collect()
        };
        let mine = d.facts.copper.get(self.shows.layer).copied();
        let on = kinds.iter().position(|k| Some(*k) == mine.map(StackKind::Copper));
        let last = kinds.len().saturating_sub(1);
        let pick = t.pick;
        let rows: Vec<_> = kinds
            .into_iter()
            .enumerate()
            .map(|(k, kind)| match kind {
                StackKind::Copper(l) => {
                    let i = d.copper_at(l).unwrap_or(0);
                    self.layer_row(i, k == 0, k == last, cx).into_any_element()
                }
                _ => {
                    let core = kind == StackKind::Core;
                    let mix = t.panel.blend(hex(0xb9a36c).opacity(if core { 0.2 } else { 0.34 }));
                    div()
                        .h(px(if core { 6. } else { 3. }))
                        .child(stripe(mix, t.panel, 1., [0., 0.]).h_full())
                        .into_any_element()
                }
            })
            .collect();
        let stack = glide("stack", on, move |b, window| {
            let r = Bounds::new(
                point(b.left() + px(32.), b.top()),
                size(b.size.width - px(58.), b.size.height),
            );
            window.paint_quad(fill(r, pick).corner_radii(px(7.)));
        })
        .role(Role::ListBox)
        .aria_label("Copper layers")
        .pl(px(10.))
        .pr(px(6.))
        .children(rows);

        let side = if self.shows.flipped { "Bottom" } else { "Top" };
        let also = [
            ("silk", "Silkscreen", t.silk, ""),
            ("courtyard", "Courtyards", t.ink3, ""),
            ("fab", "Part outlines", t.ink3, ""),
            ("mask", "Mask openings", hex(0xa066d3), side),
            ("paste", "Paste stencil", hex(0x9aa4ad), side),
        ];
        let also = div()
            .pt(px(6.))
            .pl(px(10.))
            .pr(px(6.))
            .children(also.map(|(id, name, colour, side)| {
                let on = self.shows.extras.contains(id);
                let bar = div().w(px(26.)).flex_none().px(px(3.)).child(
                    div()
                        .h(px(4.))
                        .rounded(px(3.))
                        .bg(colour)
                        .when(!on, |s| s.opacity(0.22)),
                );
                let show = cx.listener(move |this, _: &gpui::ClickEvent, _, cx| this.show_extra(id, cx));
                let eye = cx.listener(move |this, _: &gpui::ClickEvent, _, cx| this.show_extra(id, cx));
                div()
                    .flex()
                    .items_center()
                    .h(px(self.row() - 1.))
                    .child(bar)
                    .child(
                        layer_name(id, name, side, false, &t)
                            .text_color(if on { t.ink2 } else { t.ink3 })
                            .on_click(show),
                    )
                    .child(self.eye((id, 0usize).into(), name, on).on_click(eye))
            }));
        let body = self.measured(
            Panel::Layers,
            div().flex().flex_col().child(mode).child(stack).child(also),
            cx,
        );
        scroller("layers", &scroll, body).into_any_element()
    }

    fn eye(&self, id: ElementId, name: &str, on: bool) -> Stateful<Div> {
        let t = &self.t;
        let over = t.ink;
        press(id, format!("Show {}", name.to_lowercase()), t)
            .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
            .w(px(26.))
            .h_full()
            .justify_center()
            .rounded(px(6.))
            .text_color(t.ink3)
            .hover(move |s| s.text_color(over))
            .child(icon(if on { icons::EYE } else { icons::EYE_OFF }))
    }

    fn layer_row(&self, i: usize, first: bool, last: bool, cx: &mut Context<Self>) -> Div {
        let t = &self.t;
        let d = &self.design;
        let name = d.layer_name(d.facts.copper[i]).to_owned();
        let seen = self.shows.seen.get(i).copied().unwrap_or(true);
        let on = i == self.shows.layer;
        let round = [if first { 6. } else { 0. }, if last { 6. } else { 0. }];
        div()
            .flex()
            .h(px(self.row() - 1.))
            .child(stripe(self.layer_colour(i), t.panel, if seen { 1. } else { 0.22 }, round).h_full())
            .child(
                layer_name(("layer", i), name.clone(), d.facts.role[i].clone(), on, t)
                    .role(Role::ListBoxOption)
                    .aria_selected(on)
                    .text_color(match (on, seen) {
                        (true, _) => t.pick_ink,
                        (_, true) => t.ink,
                        _ => t.ink3,
                    })
                    .when(on, |s| s.font_weight(FontWeight::MEDIUM))
                    .tooltip(tip(t, "Click to work on it. Hold to see it alone.", String::new()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| this.hold_layer(i, cx)),
                    )
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.let_go(cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.let_go(cx)))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_layer(i, cx))),
            )
            .child(
                self.eye(("eye", i).into(), &name, seen)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.shows.seen.get_mut(i) {
                            *s = !*s;
                        }
                        cx.notify();
                    })),
            )
    }

    fn hold_layer(&mut self, i: usize, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ms(350)).await;
            let _ = this.update(cx, |this, cx| {
                let alone = (0..this.shows.seen.len()).map(|k| k == i).collect();
                let was = std::mem::replace(&mut this.shows.seen, alone);
                if let Some(s) = &mut this.solo {
                    s.was = Some(was);
                }
                cx.notify();
            });
        });
        self.solo = Some(Solo {
            was: None,
            _timer: timer,
        });
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        if let Some(was) = self.solo.take().and_then(|s| s.was) {
            self.shows.seen = was;
            cx.notify();
        }
    }

    fn sheet_rows(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let t = &self.t;
        let d = &self.design;
        (0..d.schematic.instances.len())
            .map(|i| {
                let mut deep = 0;
                let mut at = d.schematic.instances[i].parent;
                while let Some(p) = at.filter(|_| deep < 8) {
                    deep += 1;
                    at = d.schematic.instances.get(p).and_then(|s| s.parent);
                }
                let n = d.facts.sheet_of.values().filter(|s| **s == i).count();
                let n = if n > 0 { n.to_string() } else { String::new() };
                let on = i == self.sheet;
                list_line(("sheet", i), d.sheet_name(i).to_owned(), n, on, self.row(), t)
                    .pl(px(12. + 12. * deep as f32))
                    .when(on, |s| s.bg(t.pick))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sheet = i;
                        cx.notify();
                    }))
            })
            .collect()
    }

    // ---- nets, parts and sheets ----

    fn list_tabs(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.t.clone();
        let lists = [(List::Nets, "Nets"), (List::Parts, "Parts"), (List::Sheets, "Sheets")];
        let n = if self.view == View::Schematic { 2 } else { 3 };
        let on = lists.iter().position(|l| l.0 == self.list);
        glide("lists", on, underline(&t))
            .role(Role::TabList)
            .aria_label("Lists")
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .children(lists.into_iter().take(n).enumerate().map(|(i, (list, name))| {
                let over = t.ink;
                press(i, name, &t)
                    .role(Role::Tab)
                    .aria_selected(on == Some(i))
                    .h_full()
                    .px(px(10.))
                    .text_color(if on == Some(i) { t.ink } else { t.ink3 })
                    .when(on == Some(i), |s| s.font_weight(FontWeight::MEDIUM))
                    .hover(move |s| s.text_color(over))
                    .child(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.list = list;
                        let ask = if list == List::Parts {
                            "Filter parts"
                        } else {
                            "Filter nets"
                        };
                        this.inputs
                            .browse
                            .clone()
                            .update(cx, |i, cx| i.set_placeholder(ask, window, cx));
                        this.fill_list(cx);
                    }))
            }))
    }

    fn browse_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.t.clone();
        if self.list == List::Sheets {
            let rows = self.sheet_rows(cx);
            let scroll = self.scroll("browse");
            return scroller("sheets", &scroll, div().px(px(6.)).pb(px(6.)).children(rows)).into_any_element();
        }
        let n = self.rows.len();
        let (scroll, high, focus) = (self.list_scroll.clone(), self.row(), ring(&t));
        let list = uniform_list(
            "list",
            n,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                range.filter_map(|i| this.browse_row(i, cx)).collect()
            }),
        )
        .track_scroll(&scroll)
        .size_full()
        .pb(px(6.));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                field(&self.inputs.browse, &t, window, cx)
                    .flex_none()
                    .mx(px(8.))
                    .mb(px(6.)),
            )
            .when(n == 0, |s| {
                s.child(div().px(px(14.)).py(px(10.)).text_color(t.ink2).child("No match."))
            })
            .child(
                div()
                    .id("browse")
                    .role(Role::ListBox)
                    .aria_label(if self.list == List::Nets { "Nets" } else { "Parts" })
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(8.))
                    .track_focus(&self.list_focus)
                    .tab_index(0)
                    .focus_visible(move |s| s.shadow(focus))
                    .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                        let Some(to) = step(this.list_row(), this.rows.len(), e) else {
                            return;
                        };
                        cx.stop_propagation();
                        this.list_scroll.scroll_to_item(to, ScrollStrategy::Nearest);
                        this.list_pick(to, false, window, cx);
                    }))
                    .child(glide_row(
                        self.list_row(),
                        high,
                        6.,
                        scroll.clone(),
                        plate(&t, t.pick, 7., false),
                    ))
                    .child(list)
                    .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll))),
            )
            .into_any_element()
    }

    fn browse_row(&self, row: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let i = *self.rows.get(row)? as usize;
        let d = &self.design;
        let (name, small, on, id) = match self.list {
            List::Nets => {
                let n = *d.facts.net_list.get(i)?;
                let long = d.net(n).length;
                let small = if long > 0. {
                    self.unit().show(long, 1)
                } else {
                    String::new()
                };
                (d.net_name(n), small, self.picked_net() == Some(n), ("net", i))
            }
            _ => {
                let p = *d.facts.part_list.get(i)?;
                let f = &d.board.footprints[p];
                let on = self.picked_parts().contains(&p);
                (f.reference().to_owned(), f.value().to_owned(), on, ("part", i))
            }
        };
        // The sliding highlight marks the first of a selection; the rest mark themselves.
        let more = on && self.list_row() != Some(row);
        let t = &self.t;
        Some(
            div()
                .px(px(6.))
                .child(
                    list_line(id, name, small, on, self.row(), t)
                        .role(Role::ListBoxOption)
                        .tab_stop(false)
                        .when(more, |s| s.bg(t.pick))
                        .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                            let m = e.modifiers();
                            this.list_pick(row, m.shift || m.platform || m.control, window, cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                                this.list_pick(row, false, window, cx);
                                let list = match (this.picked_net(), this.picked_parts().first().copied()) {
                                    (Some(n), _) => this.net_menu(n),
                                    (_, Some(p)) => this.part_menu(p),
                                    _ => return,
                                };
                                this.open_at(list, e.position.x.into(), e.position.y.into(), window, cx);
                            }),
                        ),
                )
                .into_any_element(),
        )
    }

    // ---- health ----

    pub fn health_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = self.t.clone();
        let say = |s: &'static str| div().text_color(t.ink2).child(s).into_any_element();
        vec![
            self.section("Checks", "", vec![say("No checks have been run.")], window, cx),
            self.section("Simulation", "", vec![say("Nothing has been solved.")], window, cx),
        ]
    }

    fn health_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let list = self.health_sections(window, cx);
        let scroll = self.scroll("health");
        let body = self.measured(Panel::Health, div().flex().flex_col().children(list), cx);
        scroller("health", &scroll, body).into_any_element()
    }

    /// A titled part of a panel that folds away.
    pub fn section(
        &mut self,
        name: &'static str,
        note: impl Into<SharedString>,
        body: Vec<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.t.clone();
        let shut = self.shut.contains(name);
        let key = |k: &str| SharedString::from(format!("{k} {name}"));
        let open = eased(key("open"), f32::from(u8::from(!shut)), 260, EASE, window, cx);
        let note = note.into();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(
                div()
                    .id(key("section"))
                    .group("section")
                    .flex()
                    .items_center()
                    .child(
                        press(key("fold"), name, &t)
                            .aria_expanded(!shut)
                            .flex_1()
                            .h(px(32.))
                            .px(px(14.))
                            .gap(px(4.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name)
                            .child(caret(key("turn").into(), shut, "section", &t, window, cx))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.shut.remove(name) {
                                    this.shut.insert(name);
                                }
                                cx.notify();
                            })),
                    )
                    .when(!note.is_empty(), |s| {
                        s.child(div().pr(px(14.)).text_size(px(12.)).text_color(t.ink3).child(note))
                    }),
            )
            .child(gpui_base::motion::MotionReveal::new(
                key("reveal"),
                open,
                div()
                    .px(px(14.))
                    .pt(px(1.))
                    .pb(px(9.))
                    .opacity(open.clamp(0., 1.))
                    .children(body)
                    .into_any_element(),
            ))
            .into_any_element()
    }

    /// Whether the properties are still settling in after a new selection, from 0 to 1.
    pub fn settled(&self, window: &Window, cx: &gpui::App) -> f32 {
        crate::widgets::progress(self.picked_at, 170, window, cx)
    }
}

/// A layer's name with what it is for, as the button that picks it.
fn layer_name(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    about: impl Into<SharedString>,
    on: bool,
    t: &Theme,
) -> Stateful<Div> {
    let (name, about) = (name.into(), about.into());
    press(id, name.clone(), t)
        .flex_1()
        .min_w_0()
        .h_full()
        .ml(px(6.))
        .px(px(9.))
        .gap(px(8.))
        .justify_between()
        .rounded(px(7.))
        .hover(|s| s)
        .when(!on, |s| s.child(wash(t.raised, 7.)))
        .child(div().relative().child(name))
        .child(
            div()
                .relative()
                .min_w_0()
                .truncate()
                .text_size(px(12.))
                .font_weight(FontWeight::NORMAL)
                .text_color(if on { t.pick_ink } else { t.ink3 })
                .child(about),
        )
}

/// A slice of the board seen from the side, with a plated hole running down through it.
fn stripe(colour: Hsla, back: Hsla, opacity: f32, round: [f32; 2]) -> gpui::Canvas<()> {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let corners = gpui::Corners {
                top_left: px(round[0]),
                top_right: px(round[0]),
                bottom_left: px(round[1]),
                bottom_right: px(round[1]),
            };
            window.paint_quad(fill(b, colour.opacity(opacity)).corner_radii(corners));
            let mut wall = |x: f32, w: f32, c: Hsla| {
                let r = Bounds::new(b.origin + point(px(x), px(0.)), size(px(w), b.size.height));
                window.paint_quad(fill(r, c));
            };
            wall(9., 8., back);
            wall(9., 1.5, hex(0xd9a640).opacity(opacity));
            wall(15.5, 1.5, hex(0xd9a640).opacity(opacity));
        },
    )
    .w(px(26.))
    .flex_none()
}
