//! Where the panels go: the sides, their panels, and the room each gets. Nothing here but `change` knows of a window.
//!
//! - `saved`: the layouts that come with the app, and reading one from the settings file
//! - `moves`: moving, joining and hiding panels
//! - `strip`: the buttons at the edges that open and close the panels
//! - `room`: which panels are closed, and closing one so that another has room
//! - `arrange`: the place of everything in a window of a given size
//! - `resize`: dragging a gap; `dropping`: where a panel being dragged would land
//! - `change`: changing the layout of the window; `left_out`: what is left out of it, and one for each view
//! - `sections`: which titled parts of the panels are folded

pub(crate) mod arrange;
mod change;
mod dropping;
mod left_out;
mod moves;
mod resize;
mod room;
mod saved;
mod sections;
mod strip;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub(crate) use arrange::FOOT;
pub(crate) use left_out::Part;
pub(crate) use saved::{BUILT_IN, built_in};
pub(crate) use strip::StripButton;

/// The panels round the drawings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Panel {
    Browse,
    Props,
    Simulation,
    History,
    Versions,
    Assistant,
    Tables,
}

impl Panel {
    pub(crate) const ALL: [Self; 7] = [
        Self::Browse,
        Self::Props,
        Self::Simulation,
        Self::History,
        Self::Versions,
        Self::Assistant,
        Self::Tables,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Browse => "Design",
            Self::Props => "Properties",
            Self::Simulation => "Simulation",
            Self::History => "History",
            Self::Versions => "Versions",
            Self::Assistant => "Assistant",
            Self::Tables => "Tables",
        }
    }
}

pub(crate) fn panel_id(panel: Panel) -> &'static str {
    match panel {
        Panel::Browse => "browse",
        Panel::Props => "props",
        Panel::Simulation => "simulation",
        Panel::History => "history",
        Panel::Versions => "versions",
        Panel::Assistant => "assistant",
        Panel::Tables => "tables",
    }
}

/// Where panels can stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Side {
    Left,
    Right,
    Bottom,
}

impl Side {
    pub(crate) const ALL: [Self; 3] = [Self::Left, Self::Right, Self::Bottom];

    pub(crate) fn name(self) -> &'static str {
        ["left", "right", "bottom"][self as usize]
    }
}

/// The tables that can fill the Tables panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TableTab {
    Drc,
    Erc,
    Nets,
    Parts,
    Tracks,
    Vias,
    Areas,
    Holes,
    TestPoints,
    /// What differs from an earlier version.
    Changes,
    /// What the circuit needs of its layout.
    Needs,
    /// What looks unfinished on the board though no rule forbids it.
    Finish,
}

/// A box in the window, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub(crate) fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub(crate) fn right(&self) -> f32 {
        self.x + self.w
    }

    pub(crate) fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub(crate) fn contains(&self, x: f32, y: f32) -> bool {
        x > self.x && x < self.right() && y > self.y && y < self.bottom()
    }

    pub(crate) fn mix(&self, to: &Self, t: f32) -> Self {
        let f = |a: f32, b: f32| a + (b - a) * t;
        Self::new(f(self.x, to.x), f(self.y, to.y), f(self.w, to.w), f(self.h, to.h))
    }
}

/// Which panels stand where, and how much room each has.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Layout {
    pub zones: [Vec<Panel>; 3],
    /// Panels that share a spot with the one before them, as tabs.
    pub tabs: BTreeSet<Panel>,
    pub front: Vec<Panel>,
    /// Panels without even a button.
    pub hidden: BTreeSet<Panel>,
    /// Panels closed to their button while drawing, and those closed while simulating.
    pub fold: BTreeSet<Panel>,
    pub fold_simulating: BTreeSet<Panel>,
    /// The board is being simulated. The view says so, so it is not kept.
    #[serde(skip)]
    pub simulating: bool,
    /// The assistant is switched on. Without it its panel is nowhere. The settings say so, so it is not kept.
    #[serde(skip)]
    pub assistant: bool,
    /// Opening a panel closes no other, however little room each then has.
    pub crowded: bool,
    pub grow: BTreeMap<Panel, f32>,
    pub size: [f32; 3],
    pub off: [bool; 3],
    pub split: f32,
    pub stack: bool,
    pub swap: bool,
    pub compact: bool,
    /// The table on show. The Tables panel is there while one is.
    pub dock: Option<TableTab>,
    /// The left drawing is the board in 3D, not its schematic.
    pub twin: bool,
    pub hidden_tools: BTreeSet<String>,
    /// The tools used last of those that share a button, where that is not the first.
    pub last_tools: BTreeSet<String>,
    pub tool_names: bool,
    /// What else the user has left out, by its place and name.
    pub left_out: BTreeSet<String>,
    /// The titled parts of the panels that the user folded, or opened where they begin folded.
    pub sections: BTreeMap<String, bool>,
    /// Which standard layout this grew from, so that one never changed can follow a new standard.
    pub version: u64,
}

/// A gap between two things, dragged to resize them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Gap {
    Side(Side),
    /// Above this panel, or to its left in the bottom row.
    Panel(Panel),
    Split,
}

/// Where everything goes for one window size.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Frame {
    /// The front panel of each spot, with the tabs it shares the spot with.
    pub panels: Vec<(Panel, Vec<Panel>, Rect)>,
    pub gaps: Vec<(Gap, Rect)>,
    /// The buttons at the left and right edges. Empty for a side without panels.
    pub strips: [Rect; 2],
    pub bar: Rect,
    /// Everything between the left and right sides, below the toolbar.
    pub stage: Rect,
    /// The left or upper drawing, and the board.
    pub panes: [Rect; 2],
    /// The strip under each drawing: its layers or its sheets. Empty for a drawing without one.
    pub feet: [Rect; 2],
    pub window: (f32, f32),
}

impl Frame {
    /// Takes a strip off the bottom of each drawing that has one, so it never covers the drawing.
    pub(crate) fn make_feet(&mut self, has: [bool; 2]) {
        for (i, pane) in self.panes.iter_mut().enumerate() {
            if has[i] && pane.w > 1. && pane.h > FOOT {
                pane.h -= FOOT;
                self.feet[i] = Rect::new(pane.x, pane.bottom(), pane.w, FOOT);
            }
        }
    }

    pub(crate) fn panel(&self, p: Panel) -> Option<Rect> {
        self.panels.iter().find(|(q, ..)| *q == p).map(|(.., r)| *r)
    }
}

/// Which of the two drawings a view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Panes {
    First,
    Both,
    Second,
}

/// What letting go of a panel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropMove {
    To(Side, usize),
    Join(Panel),
    Stay,
}

/// Where a panel lands when it is let go here, and the box that shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DropSpot {
    pub rect: Rect,
    pub join: bool,
    pub go: DropMove,
}
