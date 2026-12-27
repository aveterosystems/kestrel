//! One track or one via: its size against what the rules allow, and the current it can carry against what it has to.

use ecad_model::{NetId, Track, Via};
use ecad_route::{Widths, radius_of};
use gpui::{AnyElement, Context, Hsla, IntoElement, ParentElement, Styled, Window, div};

use crate::{
    design::{electrical::via_ampacity, names::length},
    editing::boxes::Figure,
    widgets::{icons, rows::text},
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// The panel for one track or via, if that is what is selected.
    pub(super) fn piece_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let board = self.design.board.clone();
        match &self.selection {
            Selection::Tracks(list) => {
                let track = board.tracks.get(*list.first()?)?;
                Some(self.track_properties(track, window, cx))
            }
            Selection::Vias(list) => {
                let via = board.vias.get(*list.first()?)?;
                Some(self.via_properties(via, window, cx))
            }
            _ => None,
        }
    }

    /// A track, and then what is said of its whole net.
    fn track_properties(&mut self, track: &Track, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let allowed = self
            .latest_world(cx)
            .map(|world| Widths::of_track(world.rules(), track));
        let mut body = self.limited_row(Figure::Width, allowed, window, cx);
        if radius_of(track).is_some() {
            body.push(self.figure_row(Figure::Radius, window, cx));
        }
        body.push(self.layer_row(true, cx));
        let long = format!("{} long", self.unit().full(length(track), 2));
        let colour = self.colour_of(track.layer);
        let mut out = vec![self.piece_heading("Track", (icons::TRACK, colour), track.net, cx)];
        out.push(self.section("This track", long, body, window, cx));
        // What it can carry follows the width while that is typed.
        let mut typed = *track;
        typed.width = self.length_typed(Figure::Width, cx).unwrap_or(track.width);
        let needs = self.simulation.track_needs(&self.design, track);
        out.push(self.current_section(self.design.amps(&typed), needs, "IPC-2221", window, cx));
        if track.net != NetId::NONE {
            out.extend(self.whole_net(track.net, window, cx));
        }
        out
    }

    /// The same for a via.
    fn via_properties(&mut self, via: &Via, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let allowed = self.latest_world(cx).map(|world| Widths::of_via(world.rules(), via));
        let [size, hole] = allowed.map_or([None; 2], |allowed| allowed.map(Some));
        let mut body = self.limited_row(Figure::ViaSize, size, window, cx);
        body.extend(self.limited_row(Figure::ViaHole, hole, window, cx));
        let ends = [via.span.0, via.span.1].map(|layer| self.design.layer_name(layer));
        let span = format!("{} to {}", ends[0], ends[1]);
        let mut out = vec![self.piece_heading("Via", (icons::VIA, self.theme.gold_text), via.net, cx)];
        out.push(self.section("This via", span, body, window, cx));
        out.extend(self.via_current(via, window, cx));
        let place = self.figure_boxes(&[Figure::X, Figure::Y], window, cx);
        out.push(self.section(
            "Position",
            self.unit().name(),
            vec![place.into_any_element()],
            window,
            cx,
        ));
        out.extend(self.via_cover(window, cx));
        out.extend(self.via_back_drills(window, cx));
        if via.net != NetId::NONE {
            out.extend(self.whole_net(via.net, window, cx));
        }
        out
    }

    /// `None` for a via whose hole has no size in the file, as nothing is known of its copper.
    fn via_current(&mut self, via: &Via, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut typed = via.clone();
        // A hole as wide as the via cannot be, so nothing is said of what it would carry.
        let hole = self.length_typed(Figure::ViaHole, cx).filter(|&hole| hole < via.size);
        typed.drill = hole.unwrap_or(via.drill);
        if typed.drill <= 0 {
            return None;
        }
        let plating = self.simulation.plating();
        let source = format!("IPC-2221 with {}\u{a0}µm of plating", plating / 1e3);
        let needs = self.simulation.via_needs(&self.design, via);
        Some(self.current_section(via_ampacity(&typed, plating), needs, &source, window, cx))
    }

    /// The top of the panel for a piece of a net: a picture in the colour of its layer, and the net it is on.
    fn piece_heading(
        &self,
        what: &str,
        (picture, colour): (&'static str, Hsla),
        net: NetId,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picture = div().text_color(colour).child(Self::icon_picture(picture));
        let (about, mut commands) = match net {
            NetId::NONE => (what.to_owned(), vec![]),
            _ => (
                format!("{what}, {} class", self.design.class_name(net)),
                vec![("wholenet", "Select the whole net")],
            ),
        };
        commands.extend(self.other_drawing());
        commands.extend(self.net_commands());
        let buttons = self.head_commands(&commands, cx);
        self.heading_of(
            Some(picture.into_any_element()),
            self.design.net_marked(net),
            Some(text(about)),
            buttons,
        )
    }
}
