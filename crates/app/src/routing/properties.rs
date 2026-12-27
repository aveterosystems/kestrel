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
    ("turn", "Flip corner"),
    ("vianext", "Add via to next layer"),
    ("layerlist", "Add via to a chosen layer"),
    ("topcopper", "Via to the top"),
    ("bottomcopper", "Via to the bottom"),
    ("width", "Next width"),
    ("takeback", "Undo last corner"),
    ("endhere", "End here"),
    ("finish", "Finish automatically"),
    ("routeoptions", "Custom size"),
];

/// Those that a pair takes too.
const FOR_PAIRS: [&str; 6] = [
    "vianext",
    "layerlist",
    "topcopper",
    "bottomcopper",
    "takeback",
    "endhere",
];

/// The keys for the gap between several nets.
const GAP_KEYS: [(&str, &str); 3] = [
    ("gapless", "Tracks closer together"),
    ("gapmore", "Tracks further apart"),
    ("gapleast", "Least gap the rules allow"),
];

/// The keys worth knowing while tuning.
const TUNING_KEYS: [(&str, &str); 5] = [
    ("spacingless", "Bends closer together"),
    ("spacingmore", "Bends further apart"),
    ("amplitudeless", "Lower bends"),
    ("amplitudemore", "Higher bends"),
    ("corners", "Next bend style"),
];

fn keys_for_pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    KEYS.into_iter().filter(|(id, _)| FOR_PAIRS.contains(id))
}

impl Workspace {
    /// What the panel shows while a track is on its way, or when the tool is in hand and nothing is selected.
    pub(crate) fn routing_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        if let Some(bus) = self.routing.bus() {
            let title = format!("Routing {} nets", bus.route.nets().len());
            let mut out = vec![self.heading(title, self.names_together(), vec![])];
            out.push(self.track_section(Some(div().into_any_element()), window, cx));
            out.push(self.via_section(window, cx));
            let keys = GAP_KEYS.into_iter().chain(keys_for_pairs()).collect();
            out.push(self.key_section("While routing", keys, window, cx));
            return Some(out);
        }
        if let Some(out) = self.pair_or_tuning_properties(window, cx) {
            return Some(out);
        }
        let net = match &self.routing.now {
            Some(UnderWay::Track(track)) => Some(track.route.net()),
            Some(UnderWay::Search(search)) => Some(search.net),
            // These two select what they have placed, and go on.
            None if self.lays_copper()
                && (self.selection == Selection::Nothing || matches!(self.tool, "via" | "testpoint" | "multi")) =>
            {
                None
            }
            _ => return None,
        };
        let title = match net {
            Some(NetId::NONE) => "No net".to_owned(),
            Some(net) => self.design.net_marked(net),
            None => match self.tool {
                "via" => "New via",
                "testpoint" => "New test point",
                "pair" => "New pair",
                "multi" => "Several nets",
                "tune" => "Tune length",
                _ => "New track",
            }
            .to_owned(),
        };
        let about = match net.filter(|net| *net != NetId::NONE) {
            Some(net) => format!("Routing, {} class", self.design.class_name(net)),
            None => self.about_tool(),
        };
        let mut buttons = vec![];
        if self.is_searching() {
            let stop = self.head_button("stopsearch", "Stop", icons::STOP);
            buttons.push(stop.on_click(cx.listener(|this, _, _, cx| {
                this.step_out(cx);
            })));
        } else if net.is_some() {
            buttons.extend(self.head_commands(&[("finish", "Finish automatically")], cx));
        }
        let mut out = vec![self.heading(title, about, buttons)];
        if !self.is_searching() {
            let figures = self.routing.track().map(|track| self.track_figures(track));
            match self.tool {
                "via" => out.push(self.via_section(window, cx)),
                "testpoint" => out.push(self.test_point_section(window, cx)),
                "tune" => out.push(self.bend_section(window, cx)),
                _ => {
                    out.push(self.track_section(figures, window, cx));
                    out.push(self.via_section(window, cx));
                }
            }
        }
        if self.tool == "route" {
            out.push(self.key_section("While routing", KEYS.to_vec(), window, cx));
        }
        Some(out)
    }

    /// What the tool in hand waits for, or the net that the next via would join.
    fn about_tool(&self) -> String {
        match (self.tool, &self.routing.via) {
            ("via", Some(Ok(placed))) if placed.via.net != NetId::NONE => {
                let (net, class) = (placed.via.net, self.design.class_name(placed.via.net));
                format!("{}, {class} class", self.design.net_name(net))
            }
            ("via", _) => "Click a track, pad or copper area.".to_owned(),
            ("testpoint", _) => self.about_test_point(),
            ("tune", _) => "Click a track or one half of a pair.".to_owned(),
            ("multi", _) if !self.routing.picked.is_empty() => self.names_together(),
            ("multi", _) => "Drag a box over the pads, or click them.".to_owned(),
            ("pair", _) => "Click a pad of a pair.".to_owned(),
            _ => "Click a pad, via or track.".to_owned(),
        }
    }

    /// The panel while a pair or bends are on their way.
    fn pair_or_tuning_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let (net, about, figures) = match &self.routing.now {
            Some(UnderWay::Pair(pair)) => (pair.route.nets()[0], "Routing a pair", self.pair_figures(pair)),
            Some(UnderWay::Tune(tuning)) => {
                let nets = tuning.tune.nets();
                // The heading names one net, so say when both halves of its pair bend together.
                let about = match (tuning.tune.options().what, nets.len()) {
                    (ecad_route::Tuned::Skew, _) => "Tuning pair skew",
                    (_, 2) => "Tuning pair length",
                    _ => "Tuning",
                };
                (nets.first().copied()?, about, self.tuning_figures(tuning))
            }
            _ => return None,
        };
        let title = self.design.net_marked(net);
        let mut out = vec![self.heading(title, about.to_owned(), vec![])];
        if self.tool == "pair" {
            out.push(self.track_section(Some(figures), window, cx));
            out.push(self.via_section(window, cx));
            out.push(self.key_section("While routing", keys_for_pairs().collect(), window, cx));
        } else {
            let unit = self.unit().name();
            out.push(self.section("Length", unit, vec![figures], window, cx));
            out.push(self.bend_section(window, cx));
            out.push(self.key_section("While tuning", TUNING_KEYS.to_vec(), window, cx));
        }
        Some(out)
    }

    /// Commands with the keys that are set for them. Those without a key are left out.
    fn key_section(
        &mut self,
        title: &'static str,
        keys: Vec<(&'static str, &'static str)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let keys = keys.into_iter().map(|(id, what)| row(self.keys.text(id), what));
        let list = pairs(&self.theme, keys.filter(|(keys, _)| !keys.is_empty()).collect());
        self.section(title, "", vec![list], window, cx)
    }

    fn pair_figures(&self, pair: &PairTrack) -> AnyElement {
        let rows = vec![row("Other half", self.design.net_marked(pair.route.nets()[1]))];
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
        let mut rows = vec![row("Length", unit.full(long, 2))];
        rows.extend(before.map(|before| row("Net total", unit.full(before + long, 2))));
        rows.push(row("Clearance", unit.full(route.clearance() as f64, 3)));
        let any = preview.head.tracks.first().or(preview.fixed.tracks.last());
        rows.extend(any.map(|track| row("Carries", format!("{:.2} A for 10 °C", self.design.amps(track)))));
        div().mt(px(7.)).child(pairs(&self.theme, rows)).into_any_element()
    }
}
