//! One net: what can be chosen for it, how much copper it has and where, and what it joins.

use ecad_model::NetId;
use ecad_text::unescape;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    design::facts::NetFacts,
    drawings::seeing::RESTS,
    panels::{
        properties::{SOME, heading::Named},
        section::list_line,
        tables::cells::{areas, widths},
    },
    widgets::rows::{cells, pairs, row, text, totals},
    widgets::{Seg, choice, icons, link, seg, slide_row, slider},
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    pub(super) fn net_heading(&self, id: NetId, cx: &mut Context<Self>) -> AnyElement {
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
        let mut out = self.net_choices(&[id], window, cx);
        out.extend(self.net_facts(id, window, cx));
        out
    }

    /// What can be chosen for one net or several.
    pub(super) fn net_choices(
        &mut self,
        nets: &[NetId],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out: Vec<_> = match nets {
            [net] => self.net_name_section(*net, window, cx).into_iter().collect(),
            _ => vec![],
        };
        out.extend(self.class_and_colour(nets, window, cx));
        out.extend(self.net_rule_sections(nets, window, cx));
        if let [net] = nets {
            out.extend(self.net_signal_section(*net, window, cx));
        }
        out
    }

    /// The copper a net has, and where it leads.
    pub(super) fn net_facts(&mut self, id: NetId, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let design = self.design.clone();
        let net = design.net(id);
        let mut out = vec![];
        if design.has_board {
            out.push(self.net_totals(id, net, window, cx));
            out.extend(self.net_layers(id, net, window, cx));
        }
        out.extend(self.net_sheets(id, window, cx));
        out.push(self.net_pins(net, window, cx));
        if design.has_board {
            out.push(self.beside_net(window, cx));
        }
        out
    }

    /// What the rest of the board does while the net is lit.
    fn beside_net(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let seeing = self.settings.seeing;
        let names = RESTS.map(|(_, name)| choice(name)).into();
        let on = RESTS.iter().position(|(grey, _)| *grey == seeing.grey_rest);
        let way = seg("rest-way", Seg::Wide, names, on, &theme, cx, |this, i, _, cx| {
            this.see(cx, |seeing| seeing.grey_rest = RESTS[i].0);
        });
        let strength = slider(
            "rest-by",
            "Dimming of the rest",
            seeing.rest,
            true,
            &theme,
            cx,
            |this, v, _, cx| {
                this.see(cx, |seeing| seeing.rest = v);
            },
        );
        let strength = slide_row("Dimming", strength).child(self.per_cent(seeing.rest));
        let body = vec![way.into_any_element(), strength.mt(px(5.)).into_any_element()];
        self.section("Rest of the board", "", body, window, cx)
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
}
