//! One net.

use ecad_model::{NetId, Nm, Track, Via};
use ecad_text::unescape;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    design::{facts::NetFacts, names::length},
    editing::boxes::Figure,
    panels::{
        properties::SOME,
        section::list_line,
        tables::cells::{areas, widths},
    },
    widgets::link,
    widgets::rows::{cells, pairs_two, row, text},
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    pub(super) fn net_properties(&mut self, id: NetId, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let design = self.design.clone();
        let net = design.net(id);
        let mut out = vec![self.net_heading(id, cx)];
        match &self.selection {
            Selection::Tracks(list) => {
                if let Some(track) = list.first().and_then(|i| design.board.tracks.get(*i)) {
                    out.push(self.this_track(track, window, cx));
                }
            }
            Selection::Vias(list) => {
                if let Some(via) = list.first().and_then(|i| design.board.vias.get(*i)) {
                    out.push(self.this_via(via, window, cx));
                }
                out.extend(self.via_cover(window, cx));
                out.extend(self.via_back_drills(window, cx));
            }
            _ => {}
        }
        if design.has_board {
            out.push(self.net_routing(id, net, window, cx));
        }
        out.extend(self.net_sheets(id, window, cx));
        out.push(self.net_pins(net, window, cx));
        out.extend(self.net_rules(id, window, cx));
        out
    }

    fn net_heading(&self, id: NetId, cx: &mut Context<Self>) -> AnyElement {
        let design = &self.design;
        let class = design.class_name(id);
        let mut buttons = vec![];
        if design.has_board {
            buttons.push(self.command_button("route", "Route", cx));
        }
        match self.view {
            View::Schematic if design.has_board => buttons.push(self.command_button("vboard", "On board", cx)),
            View::Board => buttons.push(self.command_button("vsch", "In schematic", cx)),
            _ => {}
        }
        if design.has_board && self.view != View::Schematic && !self.board_3d.shown {
            buttons.push(self.command_button("d3", "See in 3D", cx));
        }
        let missing = self.connections.as_ref().map_or(0, |c| c.missing_on(id));
        if missing == 0 {
            return self.heading(design.net_marked(id), format!("Net, {class} class"), buttons);
        }
        let connections = if missing == 1 { "connection" } else { "connections" };
        let about = div()
            .mt(px(1.))
            .text_color(self.theme.err)
            .child(format!("{missing} {connections} to route"));
        self.heading_about(design.net_marked(id), about, buttons)
    }

    fn this_track(&mut self, track: &Track, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let unit = self.unit();
        let rows = vec![
            row("Length", unit.show(length(track), 2)),
            row("Carries", format!("{:.2} A", design.amps(track))),
        ];
        let note = div()
            .mt(px(7.))
            .text_color(theme.ink3)
            .child("Current for a 10 °C rise, by IPC-2221.")
            .into_any_element();
        let body = vec![self.width_and_layer(true, window, cx), pairs_two(&theme, rows), note];
        self.section("This track", unit.name(), body, window, cx)
    }

    fn this_via(&mut self, via: &Via, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let unit = self.unit();
        let boxes = self.figure_boxes(&[Figure::ViaSize, Figure::ViaHole], window, cx);
        let place = self.figure_boxes(&[Figure::X, Figure::Y], window, cx).mt(px(7.));
        let mut body = vec![boxes.into_any_element(), place.into_any_element()];
        if via.drill == 0 {
            let note = "The file gives this hole no size.";
            body.push(div().mt(px(7.)).text_color(theme.err).child(note).into_any_element());
        }
        self.section("This via", unit.name(), body, window, cx)
    }

    fn net_routing(&mut self, id: NetId, net: &NetFacts, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let unit = self.unit();
        let areas: Vec<_> = areas(&design, id).iter().map(|l| design.layer_name(l)).collect();
        let areas = if areas.is_empty() {
            "None".to_owned()
        } else {
            areas.join(", ")
        };
        let long = self.connections.as_ref().map(|c| c.length_of(id));
        let mut rows = vec![
            row("Length", long.map_or("–".into(), |l| unit.full(l.total() as f64, 2))),
            row("Vias", net.vias.to_string()),
        ];
        if let Some(long) = long.filter(|l| l.vias > 0) {
            rows.push(row("In vias", unit.show(long.vias as f64, 2)));
        }
        if net.tracks > 0 {
            rows.push(row("Width", widths(net.width, unit)));
        }
        rows.push(row("Areas", areas));
        let bars = div()
            .mt(px(7.))
            .child(self.layer_bars(&net.by_layer))
            .into_any_element();
        let body = vec![pairs_two(&theme, rows), bars];
        self.section("Routing", "", body, window, cx)
    }

    /// The sheets the net is on.
    fn net_sheets(&mut self, id: NetId, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let sheets = design.facts.sheets_of.get(&id).filter(|s| !s.is_empty())?;
        let rows = sheets.iter().map(|&sheet| {
            list_line(
                ("sheet", sheet),
                design.sheet_name(sheet).to_owned(),
                "",
                false,
                self.row_height(),
                &theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.show_sheet(sheet, cx);
            }))
        });
        let rows = vec![Self::wide_rows(rows.collect())];
        Some(self.section("Sheets", sheets.len().to_string(), rows, window, cx))
    }

    fn net_pins(&mut self, net: &NetFacts, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let mut pins: Vec<AnyElement> = net
            .pins
            .iter()
            .take(SOME)
            .enumerate()
            .filter_map(|(k, &(part, pad))| {
                let footprint = design.board.footprints.get(part)?;
                let p = footprint.pads.get(pad)?;
                let name = link(("on", k), footprint.reference().to_owned(), &theme)
                    .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Parts(vec![part]), false, cx)));
                let number = div().text_color(theme.ink3).child(p.number.to_string());
                let what = unescape(p.function.as_deref().unwrap_or(footprint.value()));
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
        self.section("Connects", net.pins.len().to_string(), pins, window, cx)
    }

    /// What the class of the net asks for.
    fn net_rules(&mut self, id: NetId, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let unit = self.unit();
        let class = design.class_name(id);
        let at = design.board.nets.get(id.0 as usize).map_or(0, |n| n.class) as usize;
        let rules = design.board.classes.get(at)?;
        let show = |v: Option<Nm>, digits| v.map_or("–".to_owned(), |v| unit.show(v as f64, digits));
        let rows = vec![
            row("Clearance", show(rules.clearance, 3)),
            row("Track", show(rules.track_width, 3)),
            row("Via", show(rules.via_size, 2)),
            row("Hole", show(rules.via_drill, 2)),
        ];
        let body = vec![pairs_two(&theme, rows), self.command_link("rules", "All rules", cx)];
        Some(self.section("Rules", class, body, window, cx))
    }
}
