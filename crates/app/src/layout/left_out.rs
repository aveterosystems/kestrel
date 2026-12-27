//! What the user has left out of the window, and an arrangement for each view.

use gpui::Context;

use crate::{
    layout::Layout,
    workspace::{View, Workspace},
};

/// Where something can be left out. The tools of the toolbar have a list of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// A tab of the tables.
    Tables,
    /// A titled part of the properties.
    Properties,
    /// An item in the line at the foot of the window.
    Foot,
}

impl Part {
    fn key(self, name: &str) -> String {
        let place = match self {
            Self::Tables => "tables",
            Self::Properties => "properties",
            Self::Foot => "foot",
        };
        format!("{place} {name}")
    }
}

impl Layout {
    pub(crate) fn has(&self, part: Part, name: &str) -> bool {
        !self.left_out.contains(&part.key(name))
    }

    pub(crate) fn leave_out(&mut self, part: Part, name: &str, out: bool) {
        let key = part.key(name);
        if out {
            self.left_out.insert(key);
        } else {
            self.left_out.remove(&key);
        }
    }

    pub(crate) fn show_all(&mut self, part: Part) {
        let all = part.key("");
        self.left_out.retain(|key| !key.starts_with(&all));
    }

    /// Takes over what is taste and not place, which one layout has in common with the next.
    fn keep_taste_of(&mut self, old: &Self) {
        self.compact = old.compact;
        self.crowded = old.crowded;
        self.tool_names = old.tool_names;
        self.assistant = old.assistant;
        self.hidden_tools = old.hidden_tools.clone();
        self.last_tools = old.last_tools.clone();
        self.left_out = old.left_out.clone();
        self.sections = old.sections.clone();
        // What the left drawing shows is chosen with the view.
        self.twin = old.twin;
    }
}

impl View {
    fn key(self) -> &'static str {
        match self {
            Self::Schematic => "schematic",
            Self::Split => "split",
            Self::Board => "board",
            Self::Simulate => "simulate",
            Self::Footprint => "footprint",
            Self::Symbol => "symbol",
        }
    }
}

impl Workspace {
    /// Gives each view an arrangement of its own, beginning with the one on show, or goes back to one for all.
    pub(crate) fn arrange_views_apart(&mut self, apart: bool, cx: &mut Context<Self>) {
        self.settings.by_view = apart.then(Default::default);
        self.save_settings_soon(cx);
        cx.notify();
    }

    /// Remembers the arrangement for the view that is open, if each has its own.
    pub(crate) fn keep_arrangement(&mut self) {
        if let Some(all) = &mut self.settings.by_view {
            all.insert(self.view.key().to_owned(), self.settings.layout.clone());
        }
    }

    /// Brings the arrangement of the view that is open. One that was never open keeps the last one.
    pub(crate) fn bring_arrangement(&mut self) {
        let all = self.settings.by_view.as_ref();
        if let Some(mut own) = all.and_then(|all| all.get(self.view.key())).cloned() {
            own.keep_taste_of(&self.settings.layout);
            self.settings.layout = own;
        }
    }
}
