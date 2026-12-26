//! The properties panel while a track is laid: its figures, and how it is to go on.

use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::{UnderWay, way::Track};
use crate::{
    widgets::{
        button,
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

impl Workspace {
    /// What the panel shows while a track is on its way, or when the tool is in hand and nothing is selected.
    pub(crate) fn routing_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        let net = match &self.routing.now {
            Some(UnderWay::Track(track)) => Some(track.route.net()),
            Some(UnderWay::Search(search)) => Some(search.net),
            None if self.lays_copper() && self.selection == Selection::Nothing => None,
            _ => return None,
        };
        let title = match net {
            Some(NetId::NONE) => "No net".to_owned(),
            Some(net) => self.design.net_marked(net),
            None if self.tool == "via" => "New via".to_owned(),
            None => "New track".to_owned(),
        };
        let about = net.filter(|net| *net != NetId::NONE);
        let about = about.map_or(String::new(), |net| {
            format!("Routing, {} class", self.design.class_name(net))
        });
        let mut buttons = vec![];
        if self.is_searching() {
            let stop = button("stopsearch", "Stop", &self.theme);
            buttons.push(stop.on_click(cx.listener(|this, _, _, cx| {
                this.step_out(cx);
            })));
        } else if net.is_some() {
            buttons.push(self.command_button("finish", "Finish by itself", cx));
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
