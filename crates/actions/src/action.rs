//! One job to do to a board, and what comes of it.

use std::sync::Arc;

use ecad_edit::{Command, Item};
use ecad_model::{Board, NetId, Nm, TeardropSetup};
use ecad_route::{FanoutOptions, ManyOptions, Tidying, ViaRows, Watch, World};

use crate::{
    Kind,
    kinds::{areas, fan_out, moving, place_names, round_corners, route_nets, rows, teardrops, tidy, unroute},
};

/// A job with all it needs to know. The numbers in it are those of the board it was made for.
#[derive(Clone, Debug)]
pub enum Action {
    /// Lays tracks and vias for whole nets.
    RouteNets(ManyOptions),
    /// Gives each pad of a part a track and a via.
    FanOut {
        part: usize,
        options: FanoutOptions,
    },
    /// Puts vias on a grid over areas or closed shapes.
    Stitch {
        areas: Vec<Item>,
        rows: ViaRows,
    },
    /// Puts vias in a row either side of tracks.
    Shield {
        tracks: Vec<Item>,
        rows: ViaRows,
    },
    /// Adds teardrops to the chosen items, or everywhere.
    AddTeardrops {
        on: Option<Vec<Item>>,
        setup: TeardropSetup,
    },
    RemoveTeardrops {
        on: Option<Vec<Item>>,
    },
    /// Takes away what is spare of tracks and vias.
    Tidy(Tidying),
    /// Turns corners between tracks into arcs. With a radius, the arcs among them get it too.
    RoundCorners {
        tracks: Vec<u32>,
        radius: Option<Nm>,
    },
    /// Puts parts at places, turned and on a side as asked.
    MoveParts(Vec<moving::Spot>),
    /// Puts the names of some parts, or of all that aren't locked, where they can be read.
    PlaceNames(Option<Vec<u32>>),
    /// Takes away the tracks and vias of nets.
    Unroute {
        nets: Vec<NetId>,
    },
    /// Adds a copper area over the whole board.
    AddArea(areas::AreaOptions),
}

/// What an action runs on, and how it is followed.
pub struct Run<'a> {
    pub world: &'a Arc<World>,
    pub watch: Watch<'a>,
    /// Writes a length in the unit of whoever reads it.
    pub length: &'a dyn Fn(Nm) -> String,
}

/// What came of an action. Nothing of it is on the board yet.
#[derive(Clone, Debug, Default)]
pub struct Done {
    /// The changes in their order, each for the board after the one before.
    pub commands: Vec<Command>,
    /// What came of it, in a sentence or two.
    pub said: String,
    /// What it couldn't do, one line for each.
    pub left: Vec<String>,
}

impl Done {
    pub(crate) fn new(command: impl IntoIterator<Item = Command>, said: String) -> Self {
        Self {
            commands: command.into_iter().collect(),
            said,
            left: Vec::new(),
        }
    }
}

impl Action {
    fn kind(&self) -> &'static Kind {
        match self {
            Self::RouteNets(_) => &route_nets::KIND,
            Self::FanOut { .. } => &fan_out::KIND,
            Self::Stitch { .. } => &rows::STITCH,
            Self::Shield { .. } => &rows::SHIELD,
            Self::AddTeardrops { .. } => &teardrops::ADD,
            Self::RemoveTeardrops { .. } => &teardrops::REMOVE,
            Self::Tidy(_) => &tidy::KIND,
            Self::RoundCorners { .. } => &round_corners::KIND,
            Self::MoveParts(_) => &moving::KIND,
            Self::PlaceNames(_) => &place_names::KIND,
            Self::Unroute { .. } => &unroute::KIND,
            Self::AddArea(_) => &areas::KIND,
        }
    }

    /// What it is called while it runs, such as "Routing nets" or "Fanning out U3".
    pub fn doing(&self, board: &Board) -> String {
        let kind = self.kind();
        let object = match self {
            Self::FanOut { part, .. } => board.footprints.get(*part).map(|part| part.reference()),
            _ => None,
        };
        format!("{} {}", kind.verbs.0, object.unwrap_or(kind.object))
    }

    /// Works it out for the board of `run`, which stays as it is. An error says why nothing can be done.
    pub fn run(&self, run: &Run) -> Result<Done, String> {
        match self {
            Self::RouteNets(options) => route_nets::run(options, run),
            Self::FanOut { part, options } => fan_out::run(*part, options, run),
            Self::Stitch { areas, rows } => rows::stitch(areas, rows, run),
            Self::Shield { tracks, rows } => rows::shield(tracks, rows, run),
            Self::AddTeardrops { on, setup } => teardrops::add(on.as_deref(), setup, run),
            Self::RemoveTeardrops { on } => teardrops::remove(on.as_deref(), run),
            Self::Tidy(what) => tidy::run(*what, run),
            Self::RoundCorners { tracks, radius } => round_corners::run(tracks, *radius, run),
            Self::MoveParts(spots) => moving::run(spots, run),
            Self::PlaceNames(parts) => place_names::run(parts.as_deref(), run),
            Self::Unroute { nets } => unroute::run(nets, run),
            Self::AddArea(options) => areas::run(options, run),
        }
    }
}
