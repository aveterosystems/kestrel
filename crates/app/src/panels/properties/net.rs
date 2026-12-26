//! One net: how much copper it has and where, what it joins and what its class asks for.

use ecad_model::{NetId, Nm};
use ecad_text::unescape;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*};

use crate::{
    design::facts::NetFacts,
    panels::{
        properties::{SOME, heading::Named},
        section::list_line,
        tables::cells::{areas, widths},
    },
    widgets::rows::{cells, pairs, pairs_two, row, text, totals},
    widgets::{icons, link},
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    pub(super) fn net_properties(&mut self, id: NetId, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![self.net_heading(id, cx)];
        out.extend(self.whole_net(id, window, cx));
        out
    }

    fn net_heading(&self, id: NetId, cx: &mut Context<Self>) -> AnyElement {
        let design = &self.design;
        let class = design.class_name(id);
        let mut commands = self.net_commands();
        commands.extend(self.other_drawing());
        let buttons = self.head_commands(&commands, cx);
        let picture = Some(Self::icon_picture(icons::tool("route")));
        let missing = self.connections.as_ref().map_or(0, |c| c.missing_on(id));
        if missing == 0 {
            let about = text(format!("Net, {class} class"));
            return self.heading_of(picture, design.net_marked(id), Some(about), buttons);
        }
        let connections = if missing == 1 { "connection" } else { "connections" };
        let about = div()
            .text_color(self.theme.err)
            .child(format!("{missing} {connections} to route"));
        self.heading_of(picture, design.net_marked(id), Some(about.into_any_element()), buttons)
    }

    /// What can be done with a net on the board.
    pub(super) fn net_commands(&self) -> Vec<Named> {
        let mut commands = vec![];
        if self.design.has_board {
            commands.push(("route", "Route"));
            if self.view != View::Schematic && !self.board_3d.shown {
                commands.push(("d3", "See in 3D"));
            }
        }
        commands
    }

    /// What is said of a net as a whole, below what is said of a piece of it.
    pub(super) fn whole_net(&mut self, id: NetId, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let design = self.design.clone();
        let net = design.net(id);
        let mut out: Vec<_> = self.class_and_colour(&[id], window, cx).into_iter().collect();
        if design.has_board {
            out.push(self.net_totals(id, net, window, cx));
            out.extend(self.net_layers(id, net, window, cx));
        }
        out.extend(self.net_sheets(id, window, cx));
        out.push(self.net_pins(net, window, cx));
        out.extend(self.net_rules(id, window, cx));
        out
    }

    fn net_totals(&mut self, id: NetId, net: &NetFacts, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let known = self.connections.as_ref();
        let long = known.map_or("–".into(), |c| self.unit().full(c.length_of(id).total() as f64, 2));
        let note = known.map_or(String::new(), |c| match c.missing_on(id) {
            0 => "All routed".to_owned(),
            missing => format!("{missing} to route"),
        });
        let figures = vec![
            ("Length", long),
            ("Vias", net.vias.to_string()),
            ("Pins", net.pins.len().to_string()),
        ];
        let body = vec![totals(&self.theme, figures)];
        self.section("Whole net", note, body, window, cx)
    }

    /// How its copper is spread over the layers. `None` while it has none.
    fn net_layers(
        &mut self,
        id: NetId,
        net: &NetFacts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let design = self.design.clone();
        let unit = self.unit();
        let areas: Vec<_> = areas(&design, id).iter().map(|l| design.layer_name(l)).collect();
        let mut rows = vec![];
        if net.tracks > 0 {
            rows.push(row("Widths", format!("{} {}", widths(net.width, unit), unit.name())));
        }
        let long = self.connections.as_ref().map(|c| c.length_of(id));
        if let Some(long) = long.filter(|l| l.vias > 0) {
            rows.push(row("In vias", unit.full(long.vias as f64, 2)));
        }
        if !areas.is_empty() {
            rows.push(row("Areas", areas.join(", ")));
        }
        if rows.is_empty() {
            return None;
        }
        let body = vec![self.layer_bars(&net.by_layer), pairs(&self.theme, rows)];
        Some(self.section("Copper by layer", unit.name(), body, window, cx))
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
