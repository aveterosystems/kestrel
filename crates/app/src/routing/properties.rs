//! The properties panel while a track is laid: its figures, and how it is to go on.

use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::{UnderWay, pair::PairTrack, tune::Tuning, way::Track};
use crate::{
    widgets::{
        icons,
        rows::{pairs, row},
    },
    workspace::{Selection, Workspace},
};

/// The keys worth knowing, with what each does. Those for the choices stand beside them.
const KEYS: [(&str, &str); 10] = [
    ("turn", "Turn the corner"),
    ("vianext", "Via to the next layer"),
    ("layerlist", "Via to a layer from a list"),
    ("topcopper", "Via to the top"),
    ("bottomcopper", "Via to the bottom"),
    ("width", "Next width"),
    ("takeback", "Take back a click"),
    ("endhere", "End it here"),
    ("finish", "Finish by itself"),
    ("routeoptions", "Type a width"),
];

/// The keys worth knowing while tuning.
const TUNING_KEYS: [(&str, &str); 5] = [
    ("spacingless", "Bends closer together"),
    ("spacingmore", "Bends further apart"),
    ("amplitudeless", "Lower bends"),
    ("amplitudemore", "Higher bends"),
    ("corners", "Next style of bends"),
];

impl Workspace {
    /// What the panel shows while a track is on its way, or when the tool is in hand and nothing is selected.
    pub(crate) fn routing_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        if let Some(out) = self.pair_or_tuning_properties(window, cx) {
            return Some(out);
        }
        let net = match &self.routing.now {
            Some(UnderWay::Track(track)) => Some(track.route.net()),
            Some(UnderWay::Search(search)) => Some(search.net),
            None if self.lays_copper() && self.selection == Selection::Nothing => None,
            _ => return None,
        };
        let title = match net {
            Some(NetId::NONE) => "No net".to_owned(),
            Some(net) => self.design.net_marked(net),
            None => match self.tool {
                "via" => "New via",
                "pair" => "New pair",
                "tune" => "Tune length",
                _ => "New track",
            }
            .to_owned(),
        };
        let about = net.filter(|net| *net != NetId::NONE);
        let about = match about {
            Some(net) => format!("Routing, {} class", self.design.class_name(net)),
            None if self.tool == "tune" => "Click a track or one half of a pair.".to_owned(),
            None => String::new(),
        };
        let mut buttons = vec![];
        if self.is_searching() {
            let stop = self.head_button("stopsearch", "Stop", icons::STOP);
            buttons.push(stop.on_click(cx.listener(|this, _, _, cx| {
                this.step_out(cx);
            })));
        } else if net.is_some() {
            buttons.extend(self.head_commands(&[("finish", "Finish by itself")], cx));
        }
        let mut out = vec![self.heading(title, about, buttons)];
        if let Some(track) = self.routing.track() {
            let figures = self.track_figures(track);
            let width = self.width_boxes(window, cx);
            let unit = self.unit().name();
            out.push(self.section("This track", unit, vec![width, figures], window, cx));
        }
        if self.tool == "route" {
            let keys = KEYS.map(|(id, what)| row(self.keys.text(id), what));
            let shown = keys.into_iter().filter(|(keys, _)| !keys.is_empty());
            let list = pairs(&self.theme, shown.collect());
            out.push(self.section("While routing", "", vec![list], window, cx));
        }
        Some(out)
    }

    /// The panel while a pair or bends are on their way.
    fn pair_or_tuning_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let (net, about, figures) = match &self.routing.now {
            Some(UnderWay::Pair(pair)) => (pair.route.nets()[0], "Routing a pair", self.pair_figures(pair)),
            Some(UnderWay::Tune(tuning)) => {
                let nets = tuning.tune.nets();
                // The heading names one net, so say when both halves of its pair bend together.
                let about = match (tuning.tune.options().what, nets.len()) {
                    (ecad_route::Tuned::Skew, _) => "Tuning the skew of the pair",
                    (_, 2) => "Tuning both halves of the pair",
                    _ => "Tuning",
                };
                (nets.first().copied()?, about, self.tuning_figures(tuning))
            }
            _ => return None,
        };
        let title = self.design.net_marked(net);
        let mut out = vec![self.heading(title, about.to_owned(), vec![])];
        let unit = self.unit().name();
        out.push(self.section("Now", unit, vec![figures], window, cx));
        if self.tool == "pair" {
            let for_pairs = [
                "vianext",
                "layerlist",
                "topcopper",
                "bottomcopper",
                "takeback",
                "endhere",
            ];
            let keys = KEYS.iter().filter(|(id, _)| for_pairs.contains(id));
            let keys = keys.map(|(id, what)| row(self.keys.text(id), *what));
            let list = pairs(&self.theme, keys.filter(|(keys, _)| !keys.is_empty()).collect());
            out.push(self.section("While routing", "", vec![list], window, cx));
        }
        if self.tool == "tune" {
            let keys = TUNING_KEYS.map(|(id, what)| row(self.keys.text(id), what));
            let list = pairs(
                &self.theme,
                keys.into_iter().filter(|(keys, _)| !keys.is_empty()).collect(),
            );
            out.push(self.section("While tuning", "", vec![list], window, cx));
        }
        Some(out)
    }

    fn pair_figures(&self, pair: &PairTrack) -> AnyElement {
        let unit = self.unit();
        let (width, gap) = pair.route.sizes();
        let rows = vec![
            (
                "Layer".into(),
                self.layer_named(pair.layer_to_come()).into_any_element(),
            ),
            row("Width", unit.full(width as f64, 3)),
            row("Gap", unit.full(gap as f64, 3)),
            row("Other half", self.design.net_marked(pair.route.nets()[1])),
        ];
        div().mt(px(7.)).child(pairs(&self.theme, rows)).into_any_element()
    }

    fn tuning_figures(&self, tuning: &Tuning) -> AnyElement {
        let (now, gauge) = (&tuning.now, &tuning.now.gauge);
        let unit = self.unit();
        let show = |value: f64| match gauge.in_time {
            true => format!("{:.2} ps", value / 1e6),
            false => unit.full(value, 2),
        };
        let mut rows = vec![row("Now", show(gauge.now))];
        if let Some(target) = gauge.target {
            rows.push(row("Target", show(target.aim)));
            rows.push(row("Left", show(target.aim - gauge.now)));
        }
        rows.push(row("Bends", now.count.to_string()));
        rows.push(row("Amplitude", unit.full(now.amplitude as f64, 3)));
        rows.push(row("Spacing", unit.full(now.spacing as f64, 3)));
        div().mt(px(7.)).child(pairs(&self.theme, rows)).into_any_element()
    }

    fn track_figures(&self, track: &Track) -> AnyElement {
        let unit = self.unit();
        let (route, preview) = (&track.route, &track.preview);
        let long = preview.fixed.length() + preview.head.length();
        let before = self
            .connections
            .as_ref()
            .map(|c| c.length_of(route.net()).total() as f64);
        let mut rows = vec![
            (
                "Layer".into(),
                self.layer_named(track.layer_to_come()).into_any_element(),
            ),
            row("Length", unit.full(long, 2)),
        ];
        rows.extend(before.map(|before| row("Net total", unit.full(before + long, 2))));
        rows.push(row("Clearance", unit.full(route.clearance() as f64, 3)));
        let any = preview.head.tracks.first().or(preview.fixed.tracks.last());
        rows.extend(any.map(|track| row("Carries", format!("{:.2} A for 10 °C", self.design.amps(track)))));
        div().mt(px(7.)).child(pairs(&self.theme, rows)).into_any_element()
    }
}
