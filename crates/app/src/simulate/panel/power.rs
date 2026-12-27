//! Voltage drop and current density: what feeds the net, what loads it and how much each part loses.

use std::collections::HashMap;

use ecad_actions::loads::Subject;
use ecad_model::NetId;
use ecad_needs::Rail;
use ecad_nets::is_ground;
use ecad_sim::Power;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use crate::{
    design::names::net_short,
    overlays::{MenuLine, OverlayContent},
    panels::section::list_line,
    simulate::{
        Figure, ResultKind,
        fields::figure_of,
        figures::{show, written},
        losses,
        panel::remark,
    },
    widgets::rows::{cells, grey, pairs, row},
    widgets::{chooser, opens},
    workspace::Workspace,
};

/// The volts each part loses on the way there and back, and whether the setup has changed since.
#[derive(Default)]
struct Lost {
    by_part: HashMap<String, f64>,
    stale: bool,
}

impl Workspace {
    pub(super) fn power_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let power = self.simulation.power.as_ref().and_then(|a| a.results.power.clone());
        let mut out = vec![self.power_nets(power.as_deref(), window, cx)];
        let Some(rail) = self.simulation.rail().cloned() else {
            return out;
        };
        let (supply, lost) = self.supply(&rail, window, cx);
        out.push(supply);
        if self.result_kind == ResultKind::Current {
            out.extend(self.busiest_places(rail.net, power.as_deref(), window, cx));
        }
        out.push(self.loads(rail, &lost, window, cx));
        out.extend(self.copper_section(window, cx));
        out
    }

    fn power_nets(&mut self, power: Option<&Power>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let simulation = &self.simulation;
        let nets = simulation.rails.iter().map(|r| r.net).collect();
        let keep = |n| simulation.net == Some(n) || self.supply_of(n).is_some();
        let (mut nets, more) = self.first_few("rails", nets, keep, cx);
        let used = power.iter().flat_map(|p| &p.maps).filter_map(|m| m.net);
        let mut grounds: Vec<NetId> = used.filter(|n| is_ground(&self.full_net_name(*n))).collect();
        grounds.sort_unstable();
        grounds.dedup();
        nets.extend(grounds);
        let lines: Vec<_> = nets.iter().map(|n| self.verdict_line(*n, cx)).collect();
        let mut list = vec![];
        if lines.is_empty() {
            list.push(remark("No power nets found.", &theme));
        } else {
            list.push(Self::wide_rows(lines));
        }
        list.extend(more);
        list.push(remark(
            "Click a track or area on the board to pick another net.",
            &theme,
        ));
        self.section("Power nets", "", list, window, cx)
    }

    /// What feeds the net, and what comes of it.
    fn supply(&mut self, rail: &Rail, window: &mut Window, cx: &mut Context<Self>) -> (AnyElement, Lost) {
        let (net, volts) = (rail.net, rail.volts);
        let full = self.full_net_name(net);
        let value = move |this: &Self| {
            let v = this.supply_of(net).map(|s| s.volts).or(volts);
            v.map_or(String::new(), |v| v.to_string())
        };
        let volts = self.figure_field(Figure::Volts(net), format!("Voltage on {full}"), value, window, cx);
        let mut facts = vec![
            (
                "Source".into(),
                div().flex().child(self.source_chooser(rail, cx)).into_any_element(),
            ),
            ("Volts".into(), volts.w(px(76.)).into_any_element()),
        ];
        let from = self.where_from(Subject::Supply(full.clone()), cx);
        facts.extend(from.map(|from| ("From".into(), from)));
        let answer = self.simulation.power.as_ref();
        let answer = answer.and_then(|a| Some((a, a.results.power.as_ref()?)));
        let mut lost = Lost::default();
        if let Some((answer, power)) = answer {
            lost.stale = self.simulation.is_old(answer, &self.design);
            if let Some(i) = answer.setup.sources.iter().position(|s| s.from.net == full)
                && let Some(source) = power.sources.get(i)
            {
                if !answer.is_trial {
                    facts.push(row("Current", format!("{:.3} A", source.amps)));
                }
                lost.by_part = losses(answer, power, &full, source.volts).into_iter().collect();
            }
            if let Some(to) = self.supply_of(net).and_then(|s| s.to.as_ref()) {
                facts.push(row("Returns to", format!("{} at {}", net_short(&to.net), to.part)));
            }
            if !answer.is_trial {
                let heat: f64 = power.layers.iter().filter(|l| l.net == net).map(|l| l.watts).sum();
                facts.push(row("Power loss", format!("{} mW", figure_of(heat * 1e3))));
            }
        }
        let facts = vec![pairs(&self.theme, facts)];
        (self.section("Supply", net_short(&full), facts, window, cx), lost)
    }

    /// Chooses the part that feeds the net from those on it.
    fn source_chooser(&self, rail: &Rail, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (net, now) = (rail.net, rail.source);
        let mut parts: Vec<usize> = self.design.net(net).pins.iter().map(|p| p.0).collect();
        parts.sort_unstable();
        parts.dedup();
        let name = now.map_or("Choose a part".to_owned(), |p| self.part_reference(p));
        opens(
            chooser("source", "Source", name, &self.theme).h(px(21.)),
            cx,
            move |this, at, window, cx| {
                let list = parts.iter().map(|&part| {
                    let name = this.part_reference(part);
                    let line = MenuLine::new(name, move |this, _, cx| this.set_source(net, part, cx));
                    Some(line.on(now == Some(part)))
                });
                let list = list.collect();
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            },
        )
    }

    /// Where the current is densest.
    fn busiest_places(
        &mut self,
        net: NetId,
        power: Option<&Power>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let places = power.iter().flat_map(|p| &p.worst).filter(|w| w.net == net).enumerate();
        let rows: Vec<Stateful<Div>> = places
            .map(|(i, worst)| {
                let (at, layer) = (worst.at, worst.layer);
                let density = show(ResultKind::Current, worst.density);
                let on = layer.map_or("in a hole".to_owned(), |l| format!("on {}", self.design.layer_name(l)));
                let name = format!("{on}{}", self.near_part(at, layer));
                let name = name[..1].to_uppercase() + &name[1..];
                list_line(("busy", i), name, density, false, self.row_height(), &self.theme)
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to_place(at, layer, cx)))
            })
            .collect();
        (!rows.is_empty()).then(|| self.section("Highest current density", "", vec![Self::wide_rows(rows)], window, cx))
    }

    fn loads(&mut self, rail: Rail, lost: &Lost, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let net = rail.net;
        let full = self.full_net_name(net);
        let titles = [(0., "Part"), (-62., "mV drop"), (70., "Amps")];
        let titles = titles.map(|(wide, name)| (wide, grey(name, &theme)));
        let mut table = vec![cells(titles.into()).into_any_element()];
        let loads = self.simulation.setup.loads.iter();
        let given: Vec<&str> = loads.filter(|l| l.from.net == full).map(|l| &*l.from.part).collect();
        let keep = |p| given.contains(&&*self.part_reference(p));
        let (loads, more) = self.first_few("loads", rail.loads, keep, cx);
        for part in loads {
            let name = self.part_reference(part);
            let (load, from) = (name.clone(), full.clone());
            let value = move |this: &Self| {
                let mut loads = this.simulation.setup.loads.iter();
                let load = loads.find(|l| l.from.part == load && l.from.net == from);
                load.map_or(String::new(), |l| written(l.draws))
            };
            let label = format!("Current of {name}");
            let typed = self.figure_field(Figure::Takes(net, part), label, value, window, cx);
            let drop = lost.by_part.get(&name);
            let drop = drop.map_or("–".to_owned(), |v| figure_of(v * 1e3));
            let drop = div().when(lost.stale, |s| s.opacity(0.5)).child(drop);
            table.push(self.result_part_line(part, drop.into_any_element(), typed, cx));
            let subject = Subject::Load {
                part: name,
                net: full.clone(),
            };
            table.extend(self.where_from(subject, cx));
        }
        table.extend(more);
        table.push(remark("Click a part on the board to add it.", &theme));
        self.section("Loads", "", table, window, cx)
    }
}
