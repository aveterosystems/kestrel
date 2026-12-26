//! The kinds of thing the browser lists (nets are in the List table below), which of them make sense in a view, and the chooser between them.

use gpui::{Context, Stateful, Styled, Window, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{chooser, opens},
    workspace::{View, Workspace},
};

/// A kind of thing the browser lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BrowseKind {
    Parts,
    Classes,
    Pairs,
    /// Nets joined by parts in series, as Altium's xSignals.
    Signals,
    Areas,
    Holes,
    Rules,
    /// What the footprint open in the footprint editor holds.
    Footprint,
    /// What the symbol open in the symbol editor holds.
    Symbol,
}

impl BrowseKind {
    pub(crate) const ALL: [Self; 9] = [
        Self::Parts,
        Self::Classes,
        Self::Pairs,
        Self::Signals,
        Self::Areas,
        Self::Holes,
        Self::Rules,
        Self::Footprint,
        Self::Symbol,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Parts => "Parts",
            Self::Classes => "Net classes",
            Self::Pairs => "Differential pairs",
            Self::Signals => "Signals",
            Self::Areas => "Copper areas",
            Self::Holes => "Holes",
            Self::Rules => "Rules",
            Self::Footprint => "Footprint",
            Self::Symbol => "Symbol",
        }
    }

    /// What the filter asks for.
    fn ask(self) -> &'static str {
        match self {
            Self::Parts => "Filter parts",
            Self::Classes => "Filter classes",
            Self::Pairs => "Filter pairs",
            Self::Areas => "Filter areas",
            Self::Signals => "Filter signals",
            Self::Holes => "Filter sizes",
            Self::Rules => "Filter rules",
            Self::Footprint => "Filter the footprint",
            Self::Symbol => "Filter the symbol",
        }
    }
}

impl Workspace {
    /// Why a kind cannot be listed now, if it cannot.
    pub(crate) fn browse_kind_why_not(&self, kind: BrowseKind) -> Option<&'static str> {
        match kind {
            BrowseKind::Footprint if !self.in_footprint() => Some("in the footprint editor only"),
            BrowseKind::Footprint => None,
            BrowseKind::Symbol if !self.in_symbol() => Some("in the symbol editor only"),
            BrowseKind::Symbol => None,
            _ if self.in_footprint() => Some("not in a footprint"),
            _ if self.in_symbol() => Some("not in a symbol"),
            BrowseKind::Parts => None,
            _ if !self.design.has_board => Some("needs a board"),
            BrowseKind::Areas | BrowseKind::Holes | BrowseKind::Rules if self.view == View::Schematic => {
                Some("on the board only")
            }
            _ => None,
        }
    }

    /// Lists another kind.
    pub(crate) fn set_browse_kind(&mut self, kind: BrowseKind, cx: &mut Context<Self>) {
        self.browser.kind = kind;
        self.browser.chosen = None;
        self.fill_browser(cx);
    }

    /// Goes back to parts, or to what the part in a library editor holds, when the kind listed makes no sense in the
    /// view.
    pub(crate) fn keep_browse_kind_sensible(&mut self, cx: &mut Context<Self>) {
        if self.browse_kind_why_not(self.browser.kind).is_some() {
            let kind = match () {
                _ if self.in_footprint() => BrowseKind::Footprint,
                _ if self.in_symbol() => BrowseKind::Symbol,
                _ => BrowseKind::Parts,
            };
            self.set_browse_kind(kind, cx);
        }
    }

    /// Asks in the filter for the kind listed, once it has changed.
    pub(super) fn ask_for_browse_kind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kind = self.browser.kind;
        if self.browser.asked != Some(kind) {
            self.browser.asked = Some(kind);
            self.inputs
                .browse
                .clone()
                .update(cx, |i, cx| i.set_placeholder(kind.ask(), window, cx));
        }
    }

    /// The button that chooses what the browser lists. A kind that makes no sense now is there, greyed, with why.
    pub(super) fn browse_kind_chooser(&self, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let button = chooser("browsekind", "What to list", self.browser.kind.name(), &self.theme)
            .flex_none()
            .h(px(28.))
            .px(px(8.));
        opens(button, cx, |this, at, window, cx| {
            let list = BrowseKind::ALL.map(|kind| {
                Some(match this.browse_kind_why_not(kind) {
                    Some(why) => MenuLine::cannot(format!("{}, {why}", kind.name())),
                    None => MenuLine::new(kind.name(), move |this, _, cx| this.set_browse_kind(kind, cx))
                        .on(kind == this.browser.kind),
                })
            });
            this.open_overlay(OverlayContent::Menu(list.into(), None), at, window, cx);
        })
    }
}
