//! The kinds of thing the browser lists, which of them make sense in a view, and the chooser between them.

use gpui::{Context, Stateful, Styled, Window, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{chooser, opens},
    workspace::{View, Workspace},
};

/// A kind of thing the browser lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BrowseKind {
    Nets,
    Parts,
    Classes,
    Pairs,
    Areas,
    Holes,
}

impl BrowseKind {
    pub(crate) const ALL: [Self; 6] = [
        Self::Nets,
        Self::Parts,
        Self::Classes,
        Self::Pairs,
        Self::Areas,
        Self::Holes,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Nets => "Nets",
            Self::Parts => "Parts",
            Self::Classes => "Net classes",
            Self::Pairs => "Differential pairs",
            Self::Areas => "Copper areas",
            Self::Holes => "Holes",
        }
    }

    /// What the filter asks for.
    fn ask(self) -> &'static str {
        match self {
            Self::Nets => "Filter nets",
            Self::Parts => "Filter parts",
            Self::Classes => "Filter classes",
            Self::Pairs => "Filter pairs",
            Self::Areas => "Filter areas",
            Self::Holes => "Filter sizes",
        }
    }
}

impl Workspace {
    /// Why a kind cannot be listed now, if it cannot.
    pub(crate) fn browse_kind_why_not(&self, kind: BrowseKind) -> Option<&'static str> {
        match kind {
            BrowseKind::Nets | BrowseKind::Parts => None,
            _ if !self.design.has_board => Some("needs a board"),
            BrowseKind::Areas | BrowseKind::Holes if self.view == View::Schematic => Some("on the board only"),
            _ => None,
        }
    }

    /// Lists another kind.
    pub(crate) fn set_browse_kind(&mut self, kind: BrowseKind, cx: &mut Context<Self>) {
        self.browser.kind = kind;
        self.browser.chosen = None;
        self.fill_browser(cx);
    }

    /// Goes back to nets when the kind listed makes no sense in the view.
    pub(crate) fn keep_browse_kind_sensible(&mut self, cx: &mut Context<Self>) {
        if self.browse_kind_why_not(self.browser.kind).is_some() {
            self.set_browse_kind(BrowseKind::Nets, cx);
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
