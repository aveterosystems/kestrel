//! The note at the pointer while copper is laid: how wide, where, how long, how much is left, and what is wrong.

use ecad_model::{LayerId, Nm, Via, ViaKind};
use ecad_route::Clash;
use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement, Styled, anchored, div, point, px};

use super::{UnderWay, drag::Dragging, way::Track};
use crate::{widgets::swatch, workspace::Workspace};

/// The most things in the way that are written down.
const MOST_CLASHES: usize = 3;

impl Workspace {
    /// The note for what is on its way, or for the via to come. `None` when there is nothing to say.
    pub(crate) fn routing_note(&self) -> Option<AnyElement> {
        let lines = match &self.routing.now {
            Some(UnderWay::Track(track)) => self.track_lines(track),
            Some(UnderWay::Search(_)) => vec![div().child("Looking for a way. Esc to stop.")],
            Some(UnderWay::Drag(dragging)) => self.drag_lines(dragging),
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
            lines.push(self.wrong("No room for a via here. Move on a little."));
        }
        if !preview.arrives {
            lines.push(self.wrong("No short way there. Change layer or go round."));
        }
        lines.extend(self.clash_lines(&track.in_the_way));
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

    fn drag_lines(&self, dragging: &Dragging) -> Vec<Div> {
        let laid = &dragging.now.laid;
        let mut lines = match (laid.vias.first(), laid.tracks.first()) {
            (Some(via), _) => vec![self.via_line(via)],
            (None, Some(track)) => vec![self.width_on(track.width, track.layer)],
            _ => vec![],
        };
        if !dragging.now.arrives {
            lines.push(self.wrong("It cannot go there."));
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

    fn via_lines(&self) -> Option<Vec<Div>> {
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
    fn clash_lines(&self, clashes: &[Clash]) -> impl Iterator<Item = Div> {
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
