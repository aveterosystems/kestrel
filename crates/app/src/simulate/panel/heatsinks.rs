//! The heatsinks on parts: how each is described, how warm it gets and what it takes off.

use ecad_model::{LayerId, LayerKind};
use ecad_sim::{FinRun, Heat, NoSink, PlateFins, SinkHeat, SinkKind, Standing, WindFrom};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    simulate::{
        Figure, SinkFigure,
        fields::figure_of,
        figures::give_or_take,
        panel::{names_of, remark, surroundings::in_a_row},
    },
    widgets::{
        chooser, link, opens,
        rows::{cells, pairs},
    },
    workspace::Workspace,
};

type Rows = Vec<(SharedString, AnyElement)>;

const TYPES: &[(&str, bool)] = &[("Plate fins", false), ("Data sheet value", true)];
const RUNS: &[(&str, FinRun)] = &[("Up and down", FinRun::UpDown), ("Across", FinRun::Across)];
const SURFACES: &[(&str, f64)] = &[("Bare", PlateFins::BARE), ("Black anodised", PlateFins::BLACK)];

const PLATES: [(SinkFigure, &str); 6] = [
    (SinkFigure::Length, "Length, mm"),
    (SinkFigure::Width, "Width, mm"),
    (SinkFigure::Height, "Height, mm"),
    (SinkFigure::Base, "Base, mm"),
    (SinkFigure::Fins, "Fins"),
    (SinkFigure::FinWidth, "Fin width, mm"),
];
const RATED: [(SinkFigure, &str); 2] = [
    (SinkFigure::ToAir, "To air, K/W"),
    (SinkFigure::AtRise, "At a rise of, K"),
];

impl Workspace {
    /// Nothing before a part has a power.
    pub(super) fn heatsinks_section(
        &mut self,
        heat: Option<&Heat>,
        stale: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let parts = self.parts_with_sink();
        let can_add = !self.can_have_sink().is_empty();
        if parts.is_empty() && !can_add {
            return None;
        }
        let mut body: Vec<AnyElement> = vec![];
        for &part in &parts {
            body.push(self.heatsink(part, heat, stale, window, cx));
        }
        if can_add {
            body.push(self.sink_adder(cx));
        }
        if parts.is_empty() {
            let about = "For parts with a power. The sink sits on top of the part.";
            body.push(remark(about, &self.theme));
        }
        let note = self.when_shut("Heatsinks", |this| {
            let names = names_of(&parts.iter().map(|p| this.part_reference(*p)).collect::<Vec<_>>());
            let mut sinks = this.simulation.setup.heatsinks.iter();
            if sinks.all(|s| s.is_complete()) {
                names
            } else {
                format!("{names}, unfinished")
            }
        });
        Some(self.section("Heatsinks", note, body, window, cx))
    }

    fn heatsink(
        &mut self,
        part: usize,
        heat: Option<&Heat>,
        stale: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = self.part_reference(part);
        let title = link(("heatsink", part), name.clone(), &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.show_part(part, cx)));
        let remove = link(("remove heatsink", part), "Remove", &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.remove_sink(part, cx)));
        let title = cells(vec![(0., title.into_any_element()), (-52., remove.into_any_element())]);

        let mut rows = self.sink_description(part, &name, window, cx);
        let found = heat.and_then(|h| h.sinks.iter().find(|s| s.part == name));
        // An answer from before the last change says nothing of a sink that no longer counts.
        let counts = self.sink_on(part).is_some_and(|s| s.is_complete());
        let does = found.and_then(|s| s.found.ok()).filter(|_| counts);
        if let Some(does) = does {
            let within = does.within * (does.celsius - self.simulation.setup.air.ambient_c);
            let mut say = |what: &'static str, words: String| {
                let words = div().when(stale, |s| s.opacity(0.5)).child(words);
                rows.push((what.into(), words.into_any_element()));
            };
            say("Sink", format!("{} °C", give_or_take(does.celsius, within)));
            say("Takes off", format!("{} W", figure_of(does.watts)));
        }
        let why_not = found.and_then(|s| s.found.err()).filter(|_| !stale);
        let hint = self.what_is_missing(part, &name, why_not);
        let warning = does.filter(|_| !stale).and_then(|d| self.sink_warning(part, d));
        let warn = self.theme.warn;
        div()
            .mb(px(10.))
            .child(title)
            .child(pairs(&self.theme, rows))
            .children(hint.map(|h| remark(h, &self.theme)))
            .children(warning.map(|w| div().mt(px(6.)).text_color(warn).child(w)))
            .into_any_element()
    }

    /// The rows that say what a heatsink is.
    fn sink_description(&mut self, part: usize, name: &str, window: &mut Window, cx: &mut Context<Self>) -> Rows {
        let Some(kind) = self.sink_on(part).map(|s| s.kind) else {
            return vec![];
        };
        let by_rating = matches!(kind, SinkKind::Rated(_));
        let label = format!("Type of heatsink on {name}");
        let types = self.one_of(("sink type", part), label, TYPES, by_rating, cx, move |this, v, cx| {
            this.describe_sink(part, v, cx)
        });
        let mut rows: Rows = vec![("Type".into(), types)];
        let figures: &[_] = if by_rating { &RATED } else { &PLATES };
        for &(which, short) in figures {
            rows.push(self.sink_box(part, name, which, short, window, cx));
        }
        if let SinkKind::Plates(plates) = kind {
            let label = format!("Direction of the fins on {name}");
            let run = self.one_of(("fin run", part), label, RUNS, plates.run, cx, move |this, v, cx| {
                this.change_plates(part, cx, |p| p.run = v)
            });
            let label = format!("Surface of the heatsink on {name}");
            let now = plates.emissivity;
            let surface = self.one_of(("sink surface", part), label, SURFACES, now, cx, move |this, v, cx| {
                this.change_plates(part, cx, |p| p.emissivity = v)
            });
            rows.extend([("Fins run".into(), run), ("Surface".into(), surface)]);
        }
        rows.push(self.sink_box(part, name, SinkFigure::Pad, "Pad, K·cm²/W", window, cx));
        rows
    }

    fn sink_box(
        &mut self,
        part: usize,
        name: &str,
        which: SinkFigure,
        short: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (SharedString, AnyElement) {
        let value = move |this: &Self| this.sink_figure(part, which).map_or(String::new(), |v| v.to_string());
        let label = format!("{short}, heatsink on {name}");
        let field = self.figure_field(Figure::Sink(part, which), label, value, window, cx);
        (short.into(), in_a_row(field))
    }

    fn change_plates(&mut self, part: usize, cx: &mut Context<Self>, change: impl FnOnce(&mut PlateFins)) {
        self.change_sink(part, cx, |sink| {
            if let SinkKind::Plates(plates) = &mut sink.kind {
                change(plates);
            }
        });
    }

    /// What to enter before a heatsink counts.
    fn what_is_missing(&self, part: usize, name: &str, why_not: Option<NoSink>) -> Option<String> {
        let sink = self.sink_on(part)?;
        if !sink.is_complete() {
            return Some(match sink.kind {
                SinkKind::Plates(_) => "Not used yet. Enter all sizes and the pad. Length is along the fins.".into(),
                SinkKind::Rated(_) => "Not used yet. Enter K/W to air and the pad.".into(),
            });
        }
        let has_power = self
            .simulation
            .setup
            .parts
            .iter()
            .any(|p| p.part == name && p.watts > 0.);
        match why_not {
            _ if !has_power => Some(format!("Not used. {name} has no power.")),
            Some(NoSink::NoBody) if self.has_outline(part) => {
                Some(format!("Not used. Enter the height of {name} under Chips."))
            }
            Some(NoSink::NoBody) => Some(format!(
                "Not used. The footprint of {name} has no body outline. Draw one on its Fab layer."
            )),
            _ => None,
        }
    }

    /// Whether a footprint draws the body that a heatsink would stand on.
    fn has_outline(&self, part: usize) -> bool {
        let board = &self.design.board;
        let kind = |layer: LayerId| board.layers.get(layer.0 as usize).map(|l| l.kind);
        let mut shapes = board.footprints[part].shapes.iter();
        shapes.any(|s| matches!(kind(s.layer), Some(LayerKind::Fab | LayerKind::Courtyard)))
    }

    /// What makes the real heatsink better or worse than the answer.
    fn sink_warning(&self, part: usize, does: SinkHeat) -> Option<String> {
        let air = &self.simulation.setup.air;
        let rise = does.celsius - air.ambient_c;
        let still = air.speed <= 0.;
        match self.sink_on(part)?.kind {
            _ if air.film.is_some() => None,
            SinkKind::Rated(rated) => rated.at_rise.filter(|at| still && rise < *at).map(|at| {
                format!(
                    "The sink is {rise:.0} K above the air. The data sheet value is for {at} K, so the real sink is worse."
                )
            }),
            SinkKind::Plates(p) if still => (air.board == Standing::Upright && p.run == FinRun::Across).then(|| {
                "Level fins trap the air on an upright board. Only the outside is counted, so the real sink is \
                    cooler."
                    .into()
            }),
            SinkKind::Plates(p) => {
                let along = match air.wind_from? {
                    WindFrom::Top | WindFrom::Bottom => FinRun::UpDown,
                    WindFrom::Left | WindFrom::Right => FinRun::Across,
                };
                (p.run != along).then(|| "Wind across the fins isn't counted. Turn the fins to line up with it.".into())
            }
        }
    }

    /// Chooses a part to give a heatsink.
    fn sink_adder(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = chooser("add heatsink", "Add a heatsink", "Add a heatsink", &self.theme).h(px(21.));
        let button = opens(button, cx, |this, at, window, cx| {
            let line = |part: usize| {
                let about = this.design.board.footprints[part].value();
                let name = format!("{}  {about}", this.part_reference(part));
                Some(MenuLine::new(name, move |this: &mut Self, _, cx| {
                    this.add_sink(part, cx)
                }))
            };
            let list = this.can_have_sink().into_iter().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        div().flex().child(button).into_any_element()
    }
}
