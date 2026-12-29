//! The note at the pointer while copper is laid: how wide, where, how long, how much is left, and what is wrong.

use ecad_model::{LayerId, Nm, Via, ViaKind};
use ecad_route::{Clash, radius_of};
use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement, Styled, anchored, div, point, px};

use super::{UnderWay, bus::BusTrack, drag::Dragging, pair::PairTrack, tune::Tuning, way::Track};
use crate::{widgets::swatch, workspace::Workspace};

/// The most things in the way that are written down.
const MOST_CLASHES: usize = 3;

impl Workspace {
    /// The note for what is on its way, or for the via to come. `None` when there is nothing to say.
    pub(crate) fn routing_note(&self) -> Option<AnyElement> {
        let lines = match &self.routing.now {
            Some(UnderWay::Track(track)) => self.track_lines(track),
            Some(UnderWay::Search(_)) => vec![div().child("Finding a route… Esc to stop.")],
            Some(UnderWay::Drag(dragging)) => self.drag_lines(dragging),
            Some(UnderWay::Pair(pair)) => self.pair_lines(pair),
            Some(UnderWay::Bus(bus)) => self.bus_lines(bus),
            Some(UnderWay::Tune(tuning)) => self.tune_lines(tuning),
            None if !self.routing.picked.is_empty() => self.picked_lines(),
            None => self.via_lines()?,
        };
        let theme = &self.theme;
        let body = div()
            .px(px(9.))
            .py(px(5.))
            .rounded(px(8.))
            .bg(theme.float)
            .shadow(theme.lift())
            .whitespace_nowrap()
            .children(lines);
        let note = anchored()
            .position(self.pointer.position)
            .offset(point(px(18.), px(20.)))
            .snap_to_window_with_margin(px(6.))
            .child(body);
        Some(gpui::deferred(note).into_any_element())
    }

    fn track_lines(&self, track: &Track) -> Vec<Div> {
        let (route, preview) = (&track.route, &track.preview);
        let mut head = self.width_on(route.width(), route.layer());
        if let Some(next) = route.next_layer() {
            head = head
                .child(div().text_color(self.theme.ink3).child("to"))
                .child(self.layer_named(next));
        }
        let mut lines = vec![head, div().text_color(self.theme.ink2).child(self.track_so_far(track))];
        lines.extend(preview.head.vias.first().map(|via| self.via_line(via)));
        if route.next_layer().is_some() && preview.head.vias.is_empty() {
            lines.push(self.wrong("No room for a via here."));
        }
        if !preview.arrives {
            lines.push(self.wrong("No route found. Try another layer."));
        }
        lines.extend(self.clash_lines(&track.in_the_way));
        lines.extend(self.hold_lines());
        lines
    }

    /// How long the track is so far, how far it is to the nearest open end of its net, and what is left after it.
    fn track_so_far(&self, track: &Track) -> String {
        let unit = self.unit();
        let long = track.preview.fixed.length() + track.preview.head.length();
        let mut words = vec![unit.full(long, 2)];
        if track.preview.on.is_some() && track.preview.arrives {
            words.push("arrives".to_owned());
        } else {
            let ends = track.targets.iter().map(|at| track.preview.end.distance(*at));
            words.extend(
                ends.min_by(f64::total_cmp)
                    .map(|far| format!("{} to go", unit.full(far, 2))),
            );
        }
        let left = self.connections.as_ref().map(|c| c.missing_on(track.route.net()));
        words.extend(left.filter(|&left| left > 0).map(|left| format!("{left} to route")));
        words.join(", ")
    }

    fn pair_lines(&self, pair: &PairTrack) -> Vec<Div> {
        let (route, preview) = (&pair.route, &pair.preview);
        let (width, gap) = route.sizes();
        let unit = self.unit();
        let mut head = self.width_on(width, route.layer()).child(
            div()
                .text_color(self.theme.ink3)
                .child(format!("gap {}", unit.full(gap as f64, 3))),
        );
        if let Some(next) = route.next_layer() {
            head = head
                .child(div().text_color(self.theme.ink3).child("to"))
                .child(self.layer_named(next));
        }
        let net = route.nets()[0];
        let half = ecad_route::Laid {
            tracks: preview
                .fixed
                .tracks
                .iter()
                .chain(&preview.head.tracks)
                .filter(|t| t.net == net)
                .copied()
                .collect(),
            vias: Vec::new(),
        };
        let long = half.length();
        let mut so_far = unit.full(long, 2);
        if route.arrives_on_pads() {
            so_far.push_str(", arrives");
        }
        let mut lines = vec![head, div().text_color(self.theme.ink2).child(so_far)];
        lines.extend(preview.head.vias.first().map(|via| self.via_line(via)));
        if route.next_layer().is_some() && preview.head.vias.is_empty() {
            lines.push(self.wrong("No room for two vias here."));
        }
        if !preview.arrives {
            lines.push(self.wrong("No room for both tracks. Try another layer."));
        }
        lines.extend(self.clash_lines(&preview.clashes));
        lines.extend(self.hold_lines());
        lines
    }

    /// The pads that are picked so far.
    fn picked_lines(&self) -> Vec<Div> {
        let count = self.routing.picked.len();
        let what = if count == 1 {
            "1 pad. Click another."
        } else {
            "Click beside the pads to start."
        };
        let names = div().text_color(self.theme.ink2).child(self.names_together());
        vec![div().child(what.to_owned()), names]
    }

    fn bus_lines(&self, bus: &BusTrack) -> Vec<Div> {
        let (route, preview) = (&bus.route, &bus.preview);
        let (unit, ink3) = (self.unit(), self.theme.ink3);
        let words = format!(
            "{} tracks, gap {}",
            route.nets().len(),
            unit.full(route.gap() as f64, 3)
        );
        let mut head = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(words))
            .child(self.layer_named(route.layer()));
        if let Some(next) = route.next_layer() {
            head = head
                .child(div().text_color(ink3).child("to"))
                .child(self.layer_named(next));
        }
        let longest = (preview.fixed.length() + preview.head.length()) / route.nets().len() as f64;
        let mut so_far = format!("Average length {}", unit.full(longest, 2));
        if route.arrives_on_pads() {
            so_far.push_str(", arrives");
        }
        let mut lines = vec![head, div().text_color(self.theme.ink2).child(so_far)];
        lines.extend(preview.head.vias.first().map(|via| self.via_line(via)));
        if route.next_layer().is_some() && preview.head.vias.is_empty() {
            lines.push(self.wrong("No room for the vias here."));
        }
        if !route.has_room() {
            lines.push(self.wrong("No room for all tracks. Try the other side, or a smaller gap."));
        } else if !preview.arrives {
            lines.push(self.wrong("No room to go on. Try another layer."));
        }
        lines.extend(self.clash_lines(&preview.clashes));
        lines.extend(self.hold_lines());
        lines
    }

    fn tune_lines(&self, tuning: &Tuning) -> Vec<Div> {
        let (now, gauge) = (&tuning.now, &tuning.now.gauge);
        let unit = self.unit();
        let show = |value: f64| match gauge.in_time {
            true => format!("{:.2} ps", value / 1e6),
            false => unit.full(value, 2),
        };
        let mut lines = vec![match gauge.target {
            Some(target) => {
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{} of {}", show(gauge.now), show(target.aim)))
            }
            None => div().font_weight(FontWeight::SEMIBOLD).child(show(gauge.now)),
        }];
        let left = gauge.left().unwrap_or(0.0);
        lines.push(match gauge.target {
            None => div().text_color(self.theme.ink2).child("No length rule for this net."),
            _ if gauge.is_met() => div().text_color(self.theme.ok).child("On target"),
            _ if left < 0.0 => self.wrong(format!("{} too long", show(-left))),
            _ => self.wrong(format!("{} left", show(left))),
        });
        let shape = format!(
            "{}, {} high, {} apart",
            bends(now.count),
            unit.full(now.amplitude as f64, 2),
            unit.full(now.spacing as f64, 2)
        );
        lines.push(div().text_color(self.theme.ink2).child(shape));
        lines.extend(self.clash_lines(&now.clashes));
        lines
    }

    fn drag_lines(&self, dragging: &Dragging) -> Vec<Div> {
        let laid = &dragging.now.laid;
        let mut lines = match (laid.vias.first(), laid.tracks.first()) {
            (Some(via), _) => vec![self.via_line(via)],
            (None, Some(track)) => vec![self.width_on(track.width, track.layer)],
            _ => vec![],
        };
        if dragging.drag.is_arc()
            && let Some(radius) = laid.tracks.iter().find_map(radius_of)
        {
            let words = format!("Radius {}", self.unit().full(radius as f64, 3));
            lines.push(div().text_color(self.theme.ink2).child(words));
        }
        if !dragging.now.arrives {
            lines.push(self.wrong("Can't route there."));
        }
        lines.extend(self.clash_lines(&dragging.in_the_way));
        if lines.is_empty() {
            lines.push(
                div()
                    .text_color(self.theme.ink2)
                    .child(self.design.net_name(dragging.drag.net())),
            );
        }
        lines
    }

    /// Those of a via or a test point to come.
    fn via_lines(&self) -> Option<Vec<Div>> {
        if self.tool == "testpoint" && self.lays_copper() {
            return self.test_point_note();
        }
        if self.tool != "via" || !self.lays_copper() {
            return None;
        }
        Some(match self.routing.via.as_ref()? {
            Ok(placed) => {
                let name = div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.design.net_name(placed.via.net));
                let mut lines = vec![name, self.via_line(&placed.via)];
                lines.extend(self.clash_lines(&placed.clashes));
                lines
            }
            Err(why) => vec![div().text_color(self.theme.ink2).child(why.to_string())],
        })
    }

    /// The first few things in the way. Several bits of the same copper are said once.
    pub(super) fn clash_lines(&self, clashes: &[Clash]) -> impl Iterator<Item = Div> {
        let mut lines: Vec<String> = vec![];
        for clash in clashes {
            let words = self.clash_in_words(clash);
            if lines.len() < MOST_CLASHES && !lines.contains(&words) {
                lines.push(words);
            }
        }
        lines.into_iter().map(|words| self.wrong(words))
    }

    fn width_on(&self, width: Nm, layer: LayerId) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(self.unit().full(width as f64, 3))
            .child(self.layer_named(layer))
    }

    pub(super) fn layer_named(&self, layer: LayerId) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(swatch(self.colour_of(layer)))
            .child(self.design.layer_name(layer).to_owned())
    }

    fn via_line(&self, via: &Via) -> Div {
        let unit = self.unit();
        let (across, hole) = (unit.show(via.size as f64, 2), unit.full(via.drill as f64, 2));
        let kind = match via.kind {
            ViaKind::Through => "Via",
            ViaKind::Blind => "Blind via",
            ViaKind::Buried => "Buried via",
            ViaKind::Micro => "Microvia",
        };
        // It may reach further than the track goes: the maker joins the layers of the spans in the stack only.
        let reach = match via.kind {
            ViaKind::Through => String::new(),
            _ => format!(
                ", {} to {}",
                self.design.layer_name(via.span.0),
                self.design.layer_name(via.span.1)
            ),
        };
        div()
            .text_color(self.theme.ink2)
            .child(format!("{kind} {across} with a hole of {hole}{reach}"))
    }

    fn wrong(&self, words: impl Into<gpui::SharedString>) -> Div {
        div().text_color(self.theme.err).child(words.into())
    }
}

/// How many bends there are, in words.
fn bends(count: usize) -> String {
    match count {
        1 => "1 bend".to_owned(),
        _ => format!("{count} bends"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_bend_is_said_in_the_singular() {
        assert_eq!(super::bends(0), "0 bends");
        assert_eq!(super::bends(1), "1 bend");
        assert_eq!(super::bends(2), "2 bends");
    }
}
