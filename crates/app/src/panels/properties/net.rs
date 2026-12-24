//! One net.

use ecad_model::{NetId, Nm};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    design::names::length,
    panels::{
        properties::{
            SOME,
            rows::{cells, pairs_two, row, text},
        },
        section::list_line,
        tables::cells::{areas, widths},
    },
    widgets::{link, swatch},
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    pub(super) fn net_properties(&mut self, n: NetId, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (t, d, u) = (self.theme.clone(), self.design.clone(), self.unit());
        let net = d.net(n);
        let class = d.class_name(n);
        let mut buttons = vec![];
        if d.has_board {
            buttons.push(self.command_button("route", "Route", cx));
        }
        match self.view {
            View::Schematic if d.has_board => buttons.push(self.command_button("vboard", "On board", cx)),
            View::Board => buttons.push(self.command_button("vsch", "In schematic", cx)),
            _ => {}
        }
        if d.has_board && self.view != View::Schematic && !self.board_3d.shown {
            buttons.push(self.command_button("d3", "See in 3D", cx));
        }
        let mut out = vec![self.heading(d.net_name(n), format!("Net, {class} class"), buttons)];

        match &self.selection {
            Selection::Tracks(l) => {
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
            Selection::Vias(l) => {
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
        let bars = div()
            .mt(px(7.))
            .child(self.layer_bars(&net.by_layer))
            .into_any_element();
        let body = vec![pairs_two(&t, rows), bars];
        if d.has_board {
            out.push(self.section("Routing", "", body, window, cx));
        }

        if let Some(sheets) = d.facts.sheets_of.get(&n).filter(|s| !s.is_empty()) {
            let rows = sheets.iter().map(|&s| {
                list_line(
                    ("sheet", s),
                    d.sheet_name(s).to_owned(),
                    "",
                    false,
                    self.row_height(),
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.show_sheet(s, cx);
                }))
            });
            let rows = vec![Self::wide_rows(rows.collect())];
            out.push(self.section("Sheets", sheets.len().to_string(), rows, window, cx));
        }

        let mut pins: Vec<AnyElement> = net
            .pins
            .iter()
            .take(SOME)
            .enumerate()
            .filter_map(|(k, &(part, pad))| {
                let footprint = d.board.footprints.get(part)?;
                let p = footprint.pads.get(pad)?;
                let name = link(("on", k), footprint.reference().to_owned(), &t)
                    .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Parts(vec![part]), false, cx)));
                let number = div().text_color(t.ink3).child(p.number.to_string());
                let what = p.function.as_deref().unwrap_or(footprint.value()).to_owned();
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
        pins.extend(self.cut_short_note(net.pins.len()));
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
}
