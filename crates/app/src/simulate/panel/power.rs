//! Voltage drop and current density: what feeds the net, what loads it and how much each part loses.

use std::collections::HashMap;

use ecad_model::NetId;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use crate::{
    design::names::net_short,
    overlays::{MenuLine, OverlayContent},
    panels::{
        properties::rows::{cells, pairs, row},
        section::list_line,
    },
    simulate::{
        Figure, ResultKind,
        fields::figure_of,
        figures::{show, written},
        is_ground, losses,
    },
    widgets::{chooser, opens},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn power_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let grey = |s: &'static str| div().text_color(theme.ink3).child(s).into_any_element();
        let say = |s: String| div().mt(px(6.)).text_color(theme.ink3).child(s).into_any_element();
        let s = &self.simulation;
        let nets = s.rails.iter().map(|r| r.net).collect();
        let keep = |n| s.net == Some(n) || self.fed_net(n).is_some();
        let (mut nets, more) = self.first_few("rails", nets, keep, cx);
        let power = self.simulation.power.as_ref().and_then(|a| a.results.power.clone());
        let used = power.iter().flat_map(|p| &p.maps).filter_map(|m| m.net);
        let mut grounds: Vec<NetId> = used.filter(|n| is_ground(&self.full_net_name(*n))).collect();
        grounds.sort_unstable();
        grounds.dedup();
        nets.extend(grounds);
        let lines: Vec<_> = nets.iter().map(|n| self.verdict_line(*n, cx)).collect();
        let mut list = vec![];
        if lines.is_empty() {
            list.push(say("No net here looks like a power net.".into()));
        } else {
            list.push(Self::wide_rows(lines));
        }
        list.extend(more);
        list.push(say("Click a track or area on the board to look at another net.".into()));
        let mut out = vec![self.section("Power nets", "", list, window, cx)];

        let Some(rail) = self.simulation.rail().cloned() else {
            return out;
        };
        let full = self.full_net_name(rail.net);
        let of_net = self.design.net(rail.net).pins.iter().map(|p| p.0);
        let mut on: Vec<usize> = of_net.collect();
        on.sort_unstable();
        on.dedup();
        let source = rail
            .source
            .map_or("Choose a part".to_owned(), |p| self.part_reference(p));
        let (net, now) = (rail.net, rail.source);
        let choose = opens(
            chooser("source", "Source", source, &theme).h(px(21.)),
            cx,
            move |this, at, window, cx| {
                let list = on.iter().map(|&p| {
                    let name = this.part_reference(p);
                    let item = MenuLine::new(name, move |this, _, cx| this.source_menu(net, p, cx));
                    Some(item.on(now == Some(p)))
                });
                let list = list.collect();
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            },
        );
        let value = move |this: &Self| {
            let v = this.fed_net(net).map(|s| s.volts).or(rail.volts);
            v.map_or(String::new(), |v| v.to_string())
        };
        let volts = self.figure_field(Figure::Volts(net), format!("Volts on {full}"), value, window, cx);
        let mut facts = vec![
            ("Source".into(), div().flex().child(choose).into_any_element()),
            ("Volts".into(), volts.w(px(76.)).into_any_element()),
        ];
        let answer = self
            .simulation
            .power
            .as_ref()
            .and_then(|a| Some((a, a.results.power.as_ref()?)));
        let mut lost = HashMap::new();
        let mut stale = false;
        if let Some((a, p)) = answer {
            stale = a.setup != self.simulation.setup;
            if let Some(i) = a.setup.sources.iter().position(|s| s.from.net == full)
                && let Some(s) = p.sources.get(i)
            {
                facts.push(row("Current", format!("{:.3} A", s.amps)));
                lost = losses(a, p, &full, s.volts).into_iter().collect();
            }
            if let Some(to) = self.fed_net(net).and_then(|s| s.to.as_ref()) {
                facts.push(row("Goes back to", format!("{} at {}", net_short(&to.net), to.part)));
            }
            let heat: f64 = p.layers.iter().filter(|l| l.net == net).map(|l| l.watts).sum();
            facts.push(row("Lost as heat", format!("{} mW", figure_of(heat * 1e3))));
        }
        out.push(self.section("Supply", net_short(&full), vec![pairs(&theme, facts)], window, cx));

        if self.result_kind == ResultKind::Current {
            let places = power.iter().flat_map(|p| &p.worst).filter(|w| w.net == net).enumerate();
            let rows: Vec<Stateful<Div>> = places
                .map(|(i, w)| {
                    let (at, layer) = (w.at, w.layer);
                    let small = show(ResultKind::Current, w.density);
                    let on = layer.map_or("in a hole".to_owned(), |l| format!("on {}", self.design.layer_name(l)));
                    let name = format!("{on}{}", self.nearest_first(at));
                    let name = name[..1].to_uppercase() + &name[1..];
                    list_line(("busy", i), name, small, false, self.row_height(), &theme)
                        .on_click(cx.listener(move |this, _, _, cx| this.go_to_problem(at, layer, cx)))
                })
                .collect();
            if !rows.is_empty() {
                out.push(self.section("Busiest places", "", vec![Self::wide_rows(rows)], window, cx));
            }
        }

        let mut table =
            vec![cells(vec![(0., grey("Part")), (-62., grey("mV lost")), (70., grey("Amps"))]).into_any_element()];
        let loads = &self.simulation.setup.loads;
        let given: Vec<&str> = loads
            .iter()
            .filter(|l| l.from.net == full)
            .map(|l| &*l.from.part)
            .collect();
        let keep = |p| given.contains(&&*self.part_reference(p));
        let (loads, more) = self.first_few("loads", rail.loads, keep, cx);
        for p in loads {
            let name = self.part_reference(p);
            let load = name.clone();
            let from = full.clone();
            let value = move |this: &Self| {
                let l = &this.simulation.setup.loads;
                let l = l.iter().find(|l| l.from.part == load && l.from.net == from);
                l.map_or(String::new(), |l| written(l.draws))
            };
            let typed = self.figure_field(
                Figure::Takes(net, p),
                format!("Current {name} takes"),
                value,
                window,
                cx,
            );
            let drop = lost.get(&name).map_or("–".to_owned(), |v| figure_of(v * 1e3));
            let drop = div().when(stale, |s| s.opacity(0.5)).child(drop);
            table.push(self.result_part_line(p, drop.into_any_element(), typed, cx));
        }
        table.extend(more);
        table.push(say("Click a part on the board to add it.".into()));
        out.push(self.section("Loads", "", table, window, cx));
        out
    }
}
