//! What the user asked the drawings to show: layers, extras, strengths, and what can be selected.

use std::collections::BTreeSet;

use ecad_model::{LayerId, LayerKind};
use gpui::{Context, Window};
use serde::{Deserialize, Serialize};

use crate::{
    design::Design,
    settings::{BoardView, Settings},
    widgets::name_from,
    workspace::Workspace,
};

/// What happens to the layers other than the one being worked on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum OtherLayers {
    Show,
    Dim,
    /// In shades of grey.
    Grey,
    /// All in one tone.
    Mono,
    Hide,
}

impl OtherLayers {
    /// With what they are called, and what they do.
    pub(crate) const ALL: [(Self, &str, &str); 5] = [
        (Self::Show, "All", "Draw every layer"),
        (Self::Dim, "Dim", "Dim the other layers"),
        (Self::Grey, "Grey", "Draw the other layers in grey"),
        (Self::Mono, "Mono", "Draw the other layers in one tone"),
        (Self::Hide, "Only", "Draw only this layer"),
    ];

    /// The commands for them, in the same order.
    pub(crate) const COMMANDS: [&str; 5] = ["lall", "ldim", "lgrey", "lmono", "lonly"];

    pub(crate) fn of_command(id: &str) -> Option<Self> {
        let place = Self::COMMANDS.iter().position(|command| *command == id)?;
        Some(Self::ALL[place].0)
    }

    /// The next one for the key that goes through them, which leaves out what is only another way to dim.
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Show => Self::Dim,
            Self::Dim | Self::Grey | Self::Mono => Self::Hide,
            Self::Hide => Self::Show,
        }
    }
}

/// Things the board can show besides copper, with whether each starts on.
pub(crate) const EXTRAS: [(&str, &str, bool); 11] = [
    ("silk", "Silkscreen", true),
    ("refs", "Part names", true),
    ("names", "Net names on copper", true),
    ("courtyard", "Courtyards", false),
    ("fab", "Part outlines", false),
    ("mask", "Mask openings", false),
    ("paste", "Paste stencil", false),
    ("notes", "Drawings and notes", false),
    ("rooms", "Rooms", true),
    ("marks", "Errors", true),
    ("ratsnest", "Connections to route", true),
];

/// The things shown that are layers of their own, so they have a tab in the strip under the board.
pub(crate) const PRINTED_LAYERS: [(&str, &str); 5] = [
    ("silk", "Silk"),
    ("courtyard", "Courtyard"),
    ("fab", "Outlines"),
    ("mask", "Mask"),
    ("paste", "Paste"),
];

pub(crate) const SELECTABLE: [&str; 5] = ["Parts", "Pads", "Tracks", "Vias", "Copper areas"];
pub(crate) const STRENGTHS: [&str; 5] = ["Tracks", "Pads", "Vias", "Areas", "Dimmed"];

/// What the drawings are asked to show. The canvas reads this and nothing else of ours.
#[derive(Clone, Debug)]
pub(crate) struct BoardShows {
    /// The copper layer being worked on, and which can be seen, counted from the top.
    pub layer: usize,
    pub seen: Vec<bool>,
    pub others: OtherLayers,
    pub extras: BTreeSet<&'static str>,
    /// How strongly tracks, pads, vias, areas and dimmed layers are drawn, from 0 to 1.
    pub strength: [f32; 5],
    pub filter: [bool; 5],
    pub flipped: bool,
}

impl BoardShows {
    /// Dimensions show from the start, whatever layer they are on.
    pub(crate) fn new(design: &Design) -> Self {
        let layers = &design.board.layers;
        let measured = design.board.dimensions.values().map(|d| d.layer.0 as usize);
        let measured = measured.filter_map(|layer| extra_of(layers.get(layer)?.kind));
        let extras = EXTRAS.iter().filter(|s| s.2).map(|s| s.0);
        Self {
            layer: 0,
            seen: vec![true; design.facts.copper.len()],
            others: OtherLayers::Dim,
            extras: extras.chain(measured).collect(),
            strength: [1., 1., 1., 1., 0.26],
            filter: [true; 5],
            flipped: false,
        }
    }

    /// The same, as the user has it from the start.
    pub(crate) fn opened(design: &Design, settings: &Settings) -> Self {
        let mut shows = Self::new(design);
        shows.others = settings.other_layers;
        shows.strength[4] = settings.dimmed;
        shows
    }

    /// Draws dimmed layers stronger or weaker, and never so weak that they are gone.
    pub(crate) fn dim_by(&mut self, more: f32) {
        self.strength[4] = (self.strength[4] + more).clamp(0.05, 1.);
    }

    pub(crate) fn save(&self) -> BoardView {
        BoardView {
            layer: self.layer,
            seen: self.seen.clone(),
            others: self.others,
            extras: self.extras.iter().map(|e| (*e).to_owned()).collect(),
            strength: self.strength,
            flipped: self.flipped,
        }
    }

    /// Goes back to a saved view, which may be of a board with more or fewer layers.
    pub(crate) fn load(&mut self, view: &BoardView) {
        let count = self.seen.len();
        self.seen = (0..count).map(|i| view.seen.get(i).copied().unwrap_or(true)).collect();
        self.layer = view.layer.min(count.saturating_sub(1));
        if let Some(on) = self.seen.get_mut(self.layer) {
            *on = true;
        }
        self.others = view.others;
        self.extras = EXTRAS
            .iter()
            .map(|s| s.0)
            .filter(|id| view.extras.iter().any(|e| e == id))
            .collect();
        self.strength = view.strength.map(|s| if s.is_finite() { s.clamp(0., 1.) } else { 1. });
        self.flipped = view.flipped;
    }
}

/// The one of the extras that a layer belongs to. Copper and the board's edge show by themselves.
pub(super) fn extra_of(kind: LayerKind) -> Option<&'static str> {
    Some(match kind {
        LayerKind::Silk => "silk",
        LayerKind::Courtyard => "courtyard",
        LayerKind::Fab => "fab",
        LayerKind::Mask => "mask",
        LayerKind::Paste => "paste",
        LayerKind::User => "notes",
        LayerKind::Copper(_) | LayerKind::Edge | LayerKind::Adhesive | LayerKind::Margin => return None,
    })
}

impl Workspace {
    /// Has a layer show that something was just drawn on.
    pub(crate) fn show_drawings_on(&mut self, layer: LayerId, cx: &mut Context<Self>) {
        let kind = self.design.board.layers.get(layer.0 as usize).map(|l| l.kind);
        self.board_shows.extras.extend(kind.and_then(extra_of));
        cx.notify();
    }

    pub(crate) fn step_layer(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.step_routing_layer(by, cx) {
            return;
        }
        let n = self.board_shows.seen.len();
        if n == 0 {
            return;
        }
        let l = (self.board_shows.layer as isize + by).rem_euclid(n as isize) as usize;
        self.set_layer(l, cx);
        let design = &self.design;
        let note = format!(
            "{}, {}.",
            design.layer_name(design.facts.copper[l]),
            design.facts.role[l].to_lowercase()
        );
        self.flash(note, cx);
    }

    /// Works on another layer. A track that is on its way goes there with the next click.
    pub(crate) fn set_layer(&mut self, l: usize, cx: &mut Context<Self>) {
        if let Some(&layer) = self.design.facts.copper.get(l)
            && self.take_track_to(layer, cx)
        {
            return;
        }
        self.board_shows.layer = l;
        if let Some(seen) = self.board_shows.seen.get_mut(l) {
            *seen = true;
        }
        cx.notify();
    }

    pub(crate) fn show_extra(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if !self.board_shows.extras.remove(id) {
            self.board_shows.extras.insert(id);
        }
        cx.notify();
    }

    pub(crate) fn save_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = name_from(&self.inputs.view, window, cx) {
            self.settings.views.insert(name.clone(), self.board_shows.save());
            self.save_settings_soon(cx);
            self.flash(format!("Saved the view {name}."), cx);
        }
    }

    pub(crate) fn layer_colour(&self, i: usize) -> gpui::Hsla {
        crate::theme::hex(self.settings.looks.layer(i, self.design.facts.copper.len()))
    }

    pub(crate) fn colour_of(&self, layer: LayerId) -> gpui::Hsla {
        self.design
            .copper_at(layer)
            .map_or(self.theme.ink3, |i| self.layer_colour(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::{Board, Schematic};

    #[test]
    fn a_saved_view_fits_a_board_with_other_layers() {
        let mut shows = BoardShows::new(&crate::example::design());
        let mut saved = shows.save();
        saved.layer = 5;
        saved.seen = vec![false; 2];
        saved.strength[0] = f32::NAN;
        saved.extras = vec!["fab".into(), "gone".into()];
        shows.load(&saved);
        assert_eq!(shows.seen, [false, false, true, true, true, true, true, true]);
        assert_eq!((shows.layer, shows.strength[0]), (5, 1.));
        assert_eq!(shows.extras, BTreeSet::from(["fab"]));
        let mut none = BoardShows::new(&Design::new(Board::default(), Schematic::default()));
        none.load(&saved);
        assert_eq!((none.layer, none.seen.len()), (0, 0));
    }
}
