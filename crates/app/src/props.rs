//! The properties of whatever is selected, or of the whole board or sheet when nothing is.

use ecad_model::{Footprint, LayerKind, NetId, Nm, PadKind, PadShape, Point, Rect as Area, ShapeKind, Side, StackKind};
use gpui::{
    AnyElement, App, Context, Div, ElementId, FontWeight, IntoElement, ParentElement, PathBuilder, SharedString,
    Stateful, Styled, Window, canvas, div, fill, point, prelude::*, px, relative,
};

use crate::{
    design::{length, unbarred},
    layout::{Dock, Panel},
    panels::{list_line, scroller},
    tables::{areas, stack_name, widths},
    theme::Theme,
    widgets::{button, icon, icons, link, press, swatch, tip, wash},
    workspace::{Pick, Sim, View, Workspace},
};

/// How many of a long list the panel shows. The tables hold the rest.
const SOME: usize = 60;

type Rows = Vec<(SharedString, AnyElement)>;

fn text(s: impl Into<SharedString>) -> AnyElement {
    div().min_w_0().child(s.into()).into_any_element()
}

fn row(name: impl Into<SharedString>, value: impl Into<SharedString>) -> (SharedString, AnyElement) {
    (name.into(), text(value))
}

/// Names with their values, one to a line.
fn pairs(t: &Theme, rows: Rows) -> AnyElement {
    div()
        .line_height(px(21.))
        .children(rows.into_iter().map(|(name, value)| {
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_none().w(px(84.)).text_color(t.ink3).child(name))
                .child(div().flex_1().min_w_0().child(value))
        }))
        .into_any_element()
}

/// The same, two to a line, with each column of names only as wide as it needs to be.
fn pairs_two(t: &Theme, rows: Rows) -> AnyElement {
    let mut columns: [Vec<AnyElement>; 4] = Default::default();
    for (i, (name, value)) in rows.into_iter().enumerate() {
        let k = i % 2 * 2;
        columns[k].push(div().h(px(21.)).child(name).into_any_element());
        columns[k + 1].push(div().h(px(21.)).min_w_0().truncate().child(value).into_any_element());
    }
    div()
        .flex()
        .gap(px(10.))
        .line_height(px(21.))
        .children(columns.into_iter().enumerate().map(|(i, c)| {
            div()
                .when(i % 2 == 0, |s| s.flex_none().text_color(t.ink3))
                .when(i % 2 == 1, |s| s.flex_1().min_w_0())
                .children(c)
        }))
        .into_any_element()
}

/// A line of a small table. A width of 0 takes what is left, and a negative one is right-aligned.
fn cells(list: Vec<(f32, AnyElement)>) -> Div {
    let last = list.len().saturating_sub(1);
    div()
        .flex()
        .items_center()
        .h(px(23.))
        .children(list.into_iter().enumerate().map(|(i, (w, c))| {
            div()
                .min_w_0()
                .truncate()
                .when(i != last, |s| s.pr(px(12.)))
                .when(w == 0., |s| s.flex_1())
                .when(w != 0., |s| s.flex_none().w(px(w.abs())))
                .when(w < 0., |s| s.text_right())
                .child(c)
        }))
}

impl Workspace {
    pub fn props_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.settled(window, cx);
        let list = match (&self.pick, self.view) {
            (_, View::Simulate) => self.sim_props(),
            (Pick::Parts(l), _) if l.len() == 1 => self.part_props(l[0], window, cx),
            (Pick::Parts(l) | Pick::Tracks(l) | Pick::Vias(l), _) if l.len() > 1 => self.many_props(window, cx),
            (Pick::Drawn(l), _) => self.drawn_props(l[0], window, cx),
            (Pick::Nothing, View::Schematic) => self.sheet_props(window, cx),
            (Pick::Nothing, _) => self.board_props(window, cx),
            _ => match self.picked_net() {
                Some(n) => self.net_props(n, window, cx),
                None => self.board_props(window, cx),
            },
        };
        let scroll = self.scroll("props");
        let body = div()
            .relative()
            .flex()
            .flex_col()
            .pb(px(10.))
            .top(px(4. * (1. - p)))
            .opacity(0.25 + 0.75 * p)
            .children(list);
        scroller("props", &scroll, body).into_any_element()
    }

    /// The name of the thing, a line about it, and what can be done with it.
    fn heading(
        &self,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
        buttons: Vec<Stateful<Div>>,
    ) -> AnyElement {
        let about = about.into();
        div()
            .px(px(14.))
            .pt(px(2.))
            .pb(px(10.))
            .child(
                div()
                    .text_size(px(18.))
                    .line_height(relative(1.25))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.into()),
            )
            .when(!about.is_empty(), |s| {
                s.child(div().mt(px(1.)).text_color(self.t.ink2).child(about))
            })
            .when(!buttons.is_empty(), |s| {
                s.child(div().mt(px(10.)).flex().flex_wrap().gap(px(5.)).children(buttons))
            })
            .into_any_element()
    }

    /// A button that runs a command, grey while there is nothing behind it.
    fn act(&self, id: &'static str, name: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let ready = self.available(id);
        let about = if ready {
            name.to_owned()
        } else {
            format!("{name}, not built yet")
        };
        button(id, name, &self.t)
            .when(!ready, |s| s.aria_description("Not available"))
            .when(!ready, |s| s.opacity(0.5))
            .tooltip(tip(&self.t, about, self.keys.text(id)))
            .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
    }

    fn net_link(&self, id: impl Into<ElementId>, n: NetId, cx: &mut Context<Self>) -> AnyElement {
        if n == NetId::NONE || !self.design.facts.net_list.contains(&n) {
            return div().text_color(self.t.ink3).child("Not connected").into_any_element();
        }
        link(id, self.design.net_name(n), &self.t)
            .on_click(cx.listener(move |this, _, _, cx| this.select(Pick::Net(n), false, cx)))
            .into_any_element()
    }

    fn layer_bars(&self, by: &[(f64, usize)]) -> AnyElement {
        let (d, u) = (&self.design, self.unit());
        let most = by.iter().map(|b| b.0).fold(1., f64::max);
        div()
            .children(by.iter().enumerate().filter(|(_, b)| b.1 > 0).map(|(i, (long, n))| {
                let colour = self.layer_colour(i);
                let name = div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(swatch(colour))
                    .child(d.layer_name(d.facts.copper[i]).to_owned());
                let bar = div()
                    .h(px(6.))
                    .min_w(px(4.))
                    .rounded(px(3.))
                    .w(relative((long / most) as f32))
                    .bg(colour);
                cells(vec![
                    (66., name.into_any_element()),
                    (0., bar.into_any_element()),
                    (-42., text(n.to_string())),
                    (-66., text(u.show(*long, 2))),
                ])
            }))
            .into_any_element()
    }

    /// Rows that reach the edges of the panel, as a list does.
    fn wide(rows: Vec<Stateful<Div>>) -> AnyElement {
        div().mx(px(-9.)).children(rows).into_any_element()
    }

    fn rules_link(&self, name: &'static str, cx: &mut Context<Self>) -> AnyElement {
        div()
            .mt(px(2.))
            .mb(px(6.))
            .flex()
            .child(
                link("rules", name, &self.t)
                    .on_click(cx.listener(|this, _, window, cx| this.show_dock(Dock::Rules, window, cx))),
            )
            .into_any_element()
    }

    fn sim_props(&self) -> Vec<AnyElement> {
        let title = match self.sim {
            Sim::Drop => "Voltage drop",
            Sim::Current => "Current",
            Sim::Heat => "Heat",
            Sim::Signals => "Signals",
        };
        vec![self.heading(
            title,
            "Not solved yet. The solver is not connected, so there are no figures to show.",
            vec![],
        )]
    }

    fn board_props(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (t, d, u) = (self.t.clone(), self.design.clone(), self.unit());
        let f = &d.facts;
        let layers = format!("{} layers", f.copper.len());
        let about = f.size.map_or(layers.clone(), |(w, h)| {
            format!("{} × {}, {layers}", u.show(w as f64, 1), u.full(h as f64, 1))
        });
        let mut by = vec![(0., 0); f.copper.len()];
        for n in &f.nets {
            for (sum, b) in by.iter_mut().zip(&n.by) {
                sum.0 += b.0;
                sum.1 += b.1;
            }
        }
        let mut out = vec![self.heading("Board", about, vec![])];
        let unknown = div().text_color(t.ink3).child("–").into_any_element();
        let routing = pairs_two(
            &t,
            vec![
                row("Nets", f.net_list.len().to_string()),
                ("To route".into(), unknown),
                row("Parts", f.part_list.len().to_string()),
                row("Vias", d.board.vias.len().to_string()),
            ],
        );
        out.push(self.section("Routing", "", vec![routing], window, cx));
        if !self.set.layout.is_seen(Panel::Health) {
            out.extend(self.health_sections(window, cx));
        }
        let grey = |s: &'static str| div().text_color(t.ink3).child(s).into_any_element();
        let show = |v: Option<Nm>| text(v.map_or("–".to_owned(), |v| u.show(v as f64, 3)));
        let mut classes = vec![
            self.rules_link("All rules", cx),
            cells(vec![
                (0., grey("Class")),
                (-74., grey("Width")),
                (-74., grey("Clearance")),
            ])
            .into_any_element(),
        ];
        classes.extend(d.board.classes.iter().map(|c| {
            cells(vec![
                (0., text(c.name.to_string())),
                (-74., show(c.track_width)),
                (-74., show(c.clearance)),
            ])
            .into_any_element()
        }));
        let unit = u.name();
        out.push(self.section("Net classes", unit, classes, window, cx));
        let bars = self.layer_bars(&by);
        out.push(self.section("Copper by layer", unit, vec![bars], window, cx));

        let mut stack = vec![
            cells(vec![
                (84., grey("Layer")),
                (0., grey("Material")),
                (-40., grey("µm")),
                (-36., grey("εr")),
            ])
            .into_any_element(),
        ];
        let mut sum = 0;
        for s in d.board.stackup.iter().filter(|s| s.thickness > 0) {
            sum += s.thickness;
            let colour = if let StackKind::Copper(l) = s.kind {
                Some(self.colour_of(l))
            } else {
                None
            };
            let name = div()
                .flex()
                .items_center()
                .gap(px(6.))
                .children(colour.map(swatch))
                .child(stack_name(s).to_owned());
            let plain = if colour.is_some() { "Copper" } else { "Mask" };
            stack.push(
                cells(vec![
                    (84., name.into_any_element()),
                    (0., text(s.material.as_deref().unwrap_or(plain).to_owned())),
                    (-40., text(format!("{:.0}", s.thickness as f64 / 1e3))),
                    (-36., text(s.permittivity.map_or(String::new(), |e| e.to_string()))),
                ])
                .into_any_element(),
            );
        }
        out.push(self.section("Stackup", u.full(sum as f64, 2), stack, window, cx));
        out
    }

    fn sheet_props(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (t, d) = (self.t.clone(), self.design.clone());
        let count = d.schematic.instances.len();
        if count == 0 {
            return vec![self.heading("No schematic", "This design has only a board.", vec![])];
        }
        let mut out = vec![self.heading(
            d.sheet_name(self.sheet).to_owned(),
            format!("Sheet {} of {count}", self.sheet + 1),
            vec![],
        )];
        let on = |i: &&usize| {
            let on = d.facts.symbols.get(d.board.footprints[**i].reference());
            on.is_some_and(|l| l.iter().any(|s| s.0 == self.sheet))
        };
        let parts: Vec<usize> = d.facts.part_list.iter().filter(on).copied().collect();
        let body = if parts.is_empty() {
            vec![div().text_color(t.ink2).child("Only sheets here.").into_any_element()]
        } else {
            self.part_rows(&parts, cx)
        };
        out.push(self.section("Parts", parts.len().to_string(), body, window, cx));
        let say = div()
            .text_color(t.ink2)
            .child("No checks have been run.")
            .into_any_element();
        out.push(self.section("Checks", "", vec![say], window, cx));
        out
    }

    fn part_rows(&self, parts: &[usize], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let d = &self.design;
        let rows = parts.iter().take(SOME).map(|&i| {
            let f = &d.board.footprints[i];
            let (name, value) = (f.reference().to_owned(), f.value().to_owned());
            list_line(("part", i), name, value, false, self.row(), &self.t)
                .on_click(cx.listener(move |this, _, _, cx| this.select(Pick::Parts(vec![i]), false, cx)))
        });
        let mut out = vec![Self::wide(rows.collect())];
        out.extend(self.more(parts.len()));
        out
    }

    /// Says so when a list has been cut short.
    fn more(&self, n: usize) -> Option<AnyElement> {
        (n > SOME).then(|| {
            div()
                .mt(px(6.))
                .text_color(self.t.ink3)
                .child(format!("And {} more, listed in the tables.", n - SOME))
                .into_any_element()
        })
    }

    fn part_props(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (t, d, u) = (self.t.clone(), self.design.clone(), self.unit());
        let Some(f) = d.board.footprints.get(i) else {
            return vec![];
        };
        let mut buttons = vec![self.act("rotate", "Rotate", cx)];
        if self.view == View::Schematic {
            buttons.push(self.act("mirror", "Mirror", cx));
            if d.has_board {
                buttons.push(self.act("vboard", "On board", cx));
            }
        } else {
            buttons.push(self.act("lock", if f.locked { "Unlock" } else { "Lock" }, cx));
            buttons.push(self.act("side", "Other side", cx));
            if self.view == View::Board {
                buttons.push(self.act("vsch", "In schematic", cx));
            }
        }
        let mut out = vec![self.heading(f.reference().to_owned(), f.value().to_owned(), buttons)];

        let at = f.place.at;
        let boxes = [
            ("X", u.show(at.x as f64, 3)),
            ("Y", u.show(at.y as f64, 3)),
            ("Angle", format!("{}", (f.place.angle * 100.).round() / 100.)),
        ];
        let boxes = div()
            .flex()
            .gap(px(6.))
            .children(boxes.map(|(name, v)| {
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(12.)).text_color(t.ink3).mb(px(1.)).child(name))
                    .child(
                        div()
                            .h(px(27.))
                            .px(px(9.))
                            .flex()
                            .items_center()
                            .rounded(px(7.))
                            .bg(t.field)
                            .child(v),
                    )
            }))
            .into_any_element();
        // Without a board a part has no copper and no place.
        if d.has_board {
            out.push(self.footprint_picture(i));
            let note = format!("{}, {}", self.part_side(i), u.name());
            out.push(self.section("Position", note, vec![boxes], window, cx));
        }

        let mut pads: Vec<_> = f.pads.iter().filter(|p| !p.number.is_empty()).collect();
        pads.sort_by(|a, b| crate::design::by_name(&a.number, &b.number));
        pads.dedup_by(|a, b| a.number == b.number);
        let shown = if self.all_pins || pads.len() <= 18 {
            pads.len()
        } else {
            18
        };
        let mut pins: Vec<AnyElement> = pads[..shown]
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let number = div().text_color(t.ink3).child(p.number.to_string()).into_any_element();
                let name = p.function.as_deref().filter(|n| **n != *p.number).unwrap_or_default();
                let name = unbarred(name);
                let net = div().flex().justify_end().child(self.net_link(("pin", k), p.net, cx));
                cells(vec![(36., number), (0., text(name)), (-110., net.into_any_element())]).into_any_element()
            })
            .collect();
        if shown < pads.len() {
            pins.push(
                div()
                    .mt(px(2.))
                    .mb(px(6.))
                    .flex()
                    .child(
                        link("allpins", format!("Show all {}", pads.len()), &t).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.all_pins = true;
                                cx.notify();
                            },
                        )),
                    )
                    .into_any_element(),
            );
        }
        out.push(self.section("Pins", pads.len().to_string(), pins, window, cx));

        let mut about: Rows = vec![];
        if let Some(a) = f.description.as_deref().filter(|a| !a.is_empty()) {
            about.push(row("About", a.to_owned()));
        }
        about.push(row("Footprint", self.part_footprint(i).to_owned()));
        if let Some(s) = d.sheet_of(f.reference()) {
            about.push(row("Sheet", d.sheet_name(s).to_owned()));
        }
        let about = pairs(&t, about);
        out.push(self.section("Library", "", vec![about], window, cx));
        out
    }

    /// Something that is only on the schematic: a child sheet, a bus, or a symbol that is no part of the board.
    fn drawn_props(
        &mut self,
        it: (u32, ecad_nets::Item),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (name, about, opens, nets) = self.drawn_about(it);
        let open = opens.map(|i| {
            button("enter", "Open sheet", &self.t).on_click(cx.listener(move |this, _, _, cx| this.show_sheet(i, cx)))
        });
        let mut out = vec![self.heading(name, about, open.into_iter().collect())];
        if !nets.is_empty() {
            let row = self.row();
            let rows = nets.iter().take(SOME).map(|&n| {
                list_line(
                    ("carries", n.0 as usize),
                    self.design.net_name(n),
                    "",
                    false,
                    row,
                    &self.t,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.select(Pick::Net(n), false, cx)))
            });
            let mut rows = vec![Self::wide(rows.collect())];
            rows.extend(self.more(nets.len()));
            out.push(self.section("Carries", nets.len().to_string(), rows, window, cx));
        }
        out
    }

    fn net_props(&mut self, n: NetId, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (t, d, u) = (self.t.clone(), self.design.clone(), self.unit());
        let net = d.net(n);
        let class = d.class_name(n);
        let mut buttons = vec![];
        if d.has_board {
            buttons.push(self.act("route", "Route", cx));
        }
        match self.view {
            View::Schematic if d.has_board => buttons.push(self.act("vboard", "On board", cx)),
            View::Board => buttons.push(self.act("vsch", "In schematic", cx)),
            _ => {}
        }
        if d.has_board && self.view != View::Schematic && !self.three_d {
            buttons.push(self.act("d3", "See in 3D", cx));
        }
        let mut out = vec![self.heading(d.net_name(n), format!("Net, {class} class"), buttons)];

        match &self.pick {
            Pick::Tracks(l) => {
                if let Some(track) = l.first().and_then(|i| d.board.tracks.get(*i)) {
                    let long = length(track);
                    let layer = div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(swatch(self.colour_of(track.layer)))
                        .child(d.layer_name(track.layer).to_owned());
                    let rows = vec![
                        row("Width", u.show(track.width as f64, 3)),
                        ("Layer".into(), layer.into_any_element()),
                        row("Length", u.show(long, 2)),
                        row("Carries", format!("{:.2} A", d.amps(track))),
                    ];
                    let note = div()
                        .mt(px(7.))
                        .text_color(t.ink3)
                        .child("Current for a 10 °C rise, by IPC-2221.")
                        .into_any_element();
                    let body = vec![pairs_two(&t, rows), note];
                    out.push(self.section("This track", u.name(), body, window, cx));
                }
            }
            Pick::Vias(l) => {
                if let Some(v) = l.first().and_then(|i| d.board.vias.get(*i)) {
                    let hole = if v.drill > 0 {
                        text(u.show(v.drill as f64, 3))
                    } else {
                        div().text_color(t.err).child("Not set").into_any_element()
                    };
                    let rows = vec![row("Diameter", u.show(v.size as f64, 3)), ("Hole".into(), hole)];
                    out.push(self.section("This via", u.name(), vec![pairs_two(&t, rows)], window, cx));
                }
            }
            _ => {}
        }

        let areas: Vec<_> = areas(&d, n).iter().map(|l| d.layer_name(l)).collect();
        let areas = if areas.is_empty() {
            "None".to_owned()
        } else {
            areas.join(", ")
        };
        let mut rows = vec![row("Length", u.full(net.length, 2)), row("Vias", net.vias.to_string())];
        if net.tracks > 0 {
            rows.push(row("Width", widths(net.width, u)));
        }
        rows.push(row("Areas", areas));
        let bars = div().mt(px(7.)).child(self.layer_bars(&net.by)).into_any_element();
        let body = vec![pairs_two(&t, rows), bars];
        if d.has_board {
            out.push(self.section("Routing", "", body, window, cx));
        }

        if let Some(sheets) = d.facts.sheets_of.get(&n).filter(|s| !s.is_empty()) {
            let rows = sheets.iter().map(|&s| {
                list_line(("sheet", s), d.sheet_name(s).to_owned(), "", false, self.row(), &t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.show_sheet(s, cx);
                    },
                ))
            });
            let rows = vec![Self::wide(rows.collect())];
            out.push(self.section("Sheets", sheets.len().to_string(), rows, window, cx));
        }

        let mut pins: Vec<AnyElement> = net
            .pins
            .iter()
            .take(SOME)
            .enumerate()
            .filter_map(|(k, &(part, pad))| {
                let f = d.board.footprints.get(part)?;
                let p = f.pads.get(pad)?;
                let name = link(("on", k), f.reference().to_owned(), &t)
                    .on_click(cx.listener(move |this, _, _, cx| this.select(Pick::Parts(vec![part]), false, cx)));
                let number = div().text_color(t.ink3).child(p.number.to_string());
                let what = p.function.as_deref().unwrap_or(f.value()).to_owned();
                Some(
                    cells(vec![
                        (52., div().flex().child(name).into_any_element()),
                        (40., number.into_any_element()),
                        (0., text(what)),
                    ])
                    .into_any_element(),
                )
            })
            .collect();
        pins.extend(self.more(net.pins.len()));
        out.push(self.section("Connects", net.pins.len().to_string(), pins, window, cx));

        let at = d.board.nets.get(n.0 as usize).map_or(0, |n| n.class) as usize;
        if let Some(c) = d.board.classes.get(at) {
            let show = |v: Option<Nm>, digits| v.map_or("–".to_owned(), |v| u.show(v as f64, digits));
            let rows = vec![
                row("Clearance", show(c.clearance, 3)),
                row("Track", show(c.track_width, 3)),
                row("Via", show(c.via_size, 2)),
                row("Hole", show(c.via_drill, 2)),
            ];
            let body = vec![pairs_two(&t, rows), self.rules_link("All rules", cx)];
            out.push(self.section("Rules", class, body, window, cx));
        }
        out
    }

    fn many_props(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (t, d, u) = (self.t.clone(), self.design.clone(), self.unit());
        let pick = self.pick.clone();
        let mut on_nets: Vec<(NetId, usize)> = vec![];
        let mut add = |n: NetId| match on_nets.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += 1,
            None => on_nets.push((n, 1)),
        };
        let mut sections = vec![];
        let (n, what, buttons) = match &pick {
            Pick::Parts(l) => {
                let arrange = div()
                    .flex()
                    .justify_between()
                    .mx(px(-6.))
                    .children(icons::ALIGN.iter().map(|(id, body)| {
                        let name = crate::commands::index(id).map_or("", |i| crate::commands::COMMANDS[i].title);
                        let ready = self.available(id);
                        let id = *id;
                        press(id, name, &t)
                            .when(!ready, |s| s.aria_description("Not available"))
                            .size(px(30.))
                            .justify_center()
                            .rounded(px(9.))
                            .text_color(t.ink2)
                            .hover(|s| s)
                            .when(!ready, |s| s.opacity(0.5))
                            .child(wash(t.raised, 9.))
                            .child(icon(body))
                            .tooltip(tip(&t, format!("{name}, not built yet"), self.keys.text(id)))
                            .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
                    }))
                    .into_any_element();
                sections.push(self.section("Arrange", "", vec![arrange], window, cx));
                let groups = d.facts.bom.iter().filter_map(|g| {
                    let parts: Vec<usize> = g.parts.iter().copied().filter(|p| l.contains(p)).collect();
                    (!parts.is_empty()).then_some((g, parts))
                });
                let rows = groups.enumerate().map(|(k, (g, parts))| {
                    let names: Vec<_> = parts.iter().map(|p| d.board.footprints[*p].reference()).collect();
                    list_line(("group", k), names.join(", "), g.value.clone(), false, self.row(), &t)
                        .on_click(cx.listener(move |this, _, _, cx| this.select(Pick::Parts(parts.clone()), false, cx)))
                });
                let rows = vec![Self::wide(rows.collect())];
                sections.push(self.section("Parts", l.len().to_string(), rows, window, cx));
                (
                    l.len(),
                    "parts",
                    vec![self.act("rotate", "Rotate", cx), self.act("lock", "Lock", cx)],
                )
            }
            Pick::Tracks(l) => {
                let tracks: Vec<_> = l.iter().filter_map(|i| d.board.tracks.get(*i)).collect();
                let one = |mut v: Vec<i64>| {
                    v.dedup();
                    (v.len() == 1).then(|| v[0])
                };
                let width = one(tracks.iter().map(|t| t.width).collect());
                let layer = one(tracks.iter().map(|t| i64::from(t.layer.0)).collect());
                let layer = layer
                    .and_then(|_| tracks.first())
                    .map(|t| d.layer_name(t.layer).to_owned());
                let rows = vec![
                    row("Width", width.map_or("Mixed".into(), |w| u.show(w as f64, 3))),
                    row("Layer", layer.unwrap_or("Mixed".into())),
                    row("Length", u.show(tracks.iter().map(|t| length(t)).sum(), 2)),
                ];
                tracks.iter().for_each(|t| add(t.net));
                sections.push(self.section("Tracks", u.name(), vec![pairs_two(&t, rows)], window, cx));
                (l.len(), "tracks", vec![self.act("delete", "Delete copper", cx)])
            }
            Pick::Vias(l) => {
                l.iter().filter_map(|i| d.board.vias.get(*i)).for_each(|v| add(v.net));
                (l.len(), "vias", vec![self.act("delete", "Delete copper", cx)])
            }
            _ => return vec![],
        };
        if !on_nets.is_empty() {
            let rows = on_nets.iter().take(SOME).map(|&(n, count)| {
                list_line(
                    ("net", n.0 as usize),
                    d.net_name(n),
                    count.to_string(),
                    false,
                    self.row(),
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.select(Pick::Net(n), false, cx)))
            });
            let mut rows = vec![Self::wide(rows.collect())];
            rows.extend(self.more(on_nets.len()));
            sections.push(self.section("On nets", on_nets.len().to_string(), rows, window, cx));
        }
        let mut out = vec![self.heading(format!("{n} selected"), format!("{n} {what}"), buttons)];
        out.append(&mut sections);
        out
    }

    fn footprint_picture(&self, i: usize) -> AnyElement {
        let d = self.design.clone();
        let t = self.t.clone();
        let copper = self.layer_colour(if d.board.footprints[i].side == Side::Bottom {
            d.facts.copper.len().saturating_sub(1)
        } else {
            0
        });
        div()
            .mx(px(10.))
            .mb(px(4.))
            .h(px(136.))
            .rounded(px(10.))
            .bg(t.ground)
            .child(
                canvas(
                    |_, _, _| {},
                    move |b, (), window, cx| {
                        picture(&d.board.footprints[i], &d.board, b, copper, &t, window, cx);
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }
}

/// The corners of a pad on the board.
///
/// shortcut: pads with cut, slanted or drawn shapes are shown as their plain box, until the real
/// board drawing can be used here.
fn pad_outline(f: &Footprint, p: &ecad_model::Pad) -> Vec<Point> {
    let (w, h) = (p.size.0 as f64 / 2., p.size.1 as f64 / 2.);
    let r = match p.shape {
        PadShape::Circle | PadShape::Oval => w.min(h),
        PadShape::RoundRect { ratio } => ratio * 2. * w.min(h),
        _ => 0.,
    };
    let at = f.place.apply(p.at);
    let mut out = vec![];
    for (k, (sx, sy)) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)].into_iter().enumerate() {
        let steps = if r > 0. { 6 } else { 0 };
        for s in 0..=steps {
            let a = (k as f64 + f64::from(s) / f64::from(steps.max(1))) * std::f64::consts::FRAC_PI_2;
            let (x, y) = if r > 0. { (r * a.cos(), r * a.sin()) } else { (0., 0.) };
            let local = Point::new(
                (sx * (w - r) + x) as Nm + p.offset.x,
                (sy * (h - r) + y) as Nm + p.offset.y,
            );
            let turned = local.rotated(p.angle);
            out.push(Point::new(at.x + turned.x, at.y + turned.y));
        }
    }
    out
}

/// Pads and silkscreen of one part, as it sits on the board.
fn picture(
    f: &Footprint,
    board: &ecad_model::Board,
    b: gpui::Bounds<gpui::Pixels>,
    copper: gpui::Hsla,
    t: &Theme,
    window: &mut Window,
    cx: &mut App,
) {
    let pads: Vec<_> = f
        .pads
        .iter()
        .filter(|p| p.kind != PadKind::Unplated)
        .map(|p| (p, pad_outline(f, p)))
        .collect();
    let mut lines = vec![];
    for s in &f.shapes {
        let kind = board.layers.get(s.layer.0 as usize).map(|l| l.kind);
        let ink = match kind {
            Some(LayerKind::Silk) => t.silk,
            Some(LayerKind::Courtyard) => t.ink3.opacity(0.5),
            _ => continue,
        };
        let points = match &s.kind {
            ShapeKind::Line { start, end } => vec![*start, *end],
            ShapeKind::Arc(a) => a.flatten(20_000),
            ShapeKind::Rect { a, b, .. } => vec![*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y), *a],
            ShapeKind::Circle { centre, radius } => (0..=32)
                .map(|i| {
                    let (y, x) = (f64::from(i) * std::f64::consts::PI / 16.).sin_cos();
                    let r = *radius as f64;
                    Point::new(centre.x + (r * x) as Nm, centre.y + (r * y) as Nm)
                })
                .collect(),
            ShapeKind::Polygon(p) => p.iter().flatten().copied().collect(),
            ShapeKind::Bezier(p) => p.to_vec(),
        };
        let points: Vec<_> = points.into_iter().map(|p| f.place.apply(p)).collect();
        lines.push((points, ink, if kind == Some(LayerKind::Silk) { s.width } else { 0 }));
    }
    let all = pads.iter().flat_map(|p| &p.1).chain(lines.iter().flat_map(|l| &l.0));
    let area = Area::around(all.copied());
    let (w, h) = ((area.max.x - area.min.x) as f32, (area.max.y - area.min.y) as f32);
    if area.is_empty() || w <= 0. || h <= 0. {
        return;
    }
    let scale = ((f32::from(b.size.width) - 20.) / w).min((f32::from(b.size.height) - 16.) / h);
    let (mx, my) = ((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2);
    let flip = if f.side == Side::Bottom { -1. } else { 1. };
    let to = |p: &Point| b.center() + point(px((p.x - mx) as f32 * scale * flip), px((p.y - my) as f32 * scale));
    let mut draw = |mut path: PathBuilder, points: &[Point], close: bool, ink: gpui::Hsla| {
        let points: Vec<_> = points.iter().map(to).collect();
        path.add_polygon(&points, close);
        // A shape with no area has no path, and nothing to show.
        if let Ok(path) = path.build() {
            window.paint_path(path, ink);
        }
    };
    for (p, outline) in &pads {
        let ink = if p.kind == PadKind::Through { t.gold } else { copper };
        draw(PathBuilder::fill(), outline, true, ink);
    }
    for (points, ink, wide) in &lines {
        let wide = (*wide as f32 * scale).max(0.8);
        draw(PathBuilder::stroke(px(wide)), points, false, ink.opacity(0.85 * ink.a));
    }
    for (p, _) in &pads {
        if let Some((dw, dh)) = p.drill {
            let r = px(dw.min(dh) as f32 * scale / 2.);
            let hole = gpui::Bounds::centered_at(to(&f.place.apply(p.at)), gpui::size(r * 2., r * 2.));
            window.paint_quad(fill(hole, t.ground).corner_radii(r));
        }
    }
    for (p, outline) in &pads {
        let area = Area::around(outline.iter().copied());
        let (w, h) = (
            (area.max.x - area.min.x) as f32 * scale,
            (area.max.y - area.min.y) as f32 * scale,
        );
        let long = p.number.chars().count() as f32;
        let size = (h * 0.7).min(w * 1.4 / long).min(14.);
        if long == 0. || size < 7. || p.drill.is_some() {
            continue;
        }
        let run = gpui::TextRun {
            len: p.number.len(),
            font: gpui::Font {
                weight: gpui::FontWeight::SEMIBOLD,
                ..gpui::font("IBM Plex Sans Condensed")
            },
            color: t.ground,
            ..Default::default()
        };
        let line = window
            .text_system()
            .shape_line(p.number.to_string().into(), px(size), &[run], None);
        let at = to(&f.place.apply(p.at)) - point(line.width / 2., px(size / 2.));
        // A number that cannot be drawn is only left out.
        let _ = line.paint(at, px(size), gpui::TextAlign::Left, None, window, cx);
    }
}
