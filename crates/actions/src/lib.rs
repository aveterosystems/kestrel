//! Every job that can be done to a design as a whole, such as routing nets or changing values, in one list. The
//! window and the assistant both run them from here, so what one can do the other can too, and both say the same of it.
//!
//! In reading order:
//!
//! - `action`: an [`Action`] with all it needs to know, and what [comes of it](Done)
//! - `kinds`: one file for each kind of action: what it takes, how it runs and what it says
//! - `watch`: following an action while it runs, and stopping it
//! - `list`: [all of them](ALL), by the names the assistant uses
//! - [`names`]: parts, nets and layers by what people call them
//! - [`needs`]: what the circuit needs of its layout, in words
//! - [`loads`]: what feeds the nets, what parts take and the heat they give off
//! - `given`: reading what an action was given by name
//! - [`words`]: lengths, counts and lists in what is said
//! - `following`: copper areas that go along when the edge of the board moves
//! - [`finish`]: what makes the layout look unfinished
//! - [`kept_clear`]: rule areas, also those that footprints bring, and what is in them all the same
//! - `reached`: the pads that a copper area joins, and those it misses
//! - [`pairs`]: how alike the halves of a differential pair are, and their impedance
//! - [`standing`]: how far a part reaches, and which way a connector opens
//! - [`widths`]: the width and gap that give an impedance
//! - `own_faults`: what a new footprint breaks by itself
//! - `ground`: the board and its rules as the router needs them
//! - `draft`: a copy of the design that actions are tried on
//! - `layered`: the same board with other copper layers, which is another file

mod action;
mod draft;
pub mod finish;
mod following;
mod given;
mod ground;
pub mod kept_clear;
mod kinds;
mod layered;
mod list;
pub mod loads;
pub mod names;
pub mod needs;
mod own_faults;
pub mod pairs;
mod reached;
pub mod standing;
mod watch;
pub mod widths;
pub mod words;

pub use action::{Action, Done, Place, Run};
pub use draft::{Draft, Size, Start, Taken};
pub use ecad_place::Which;
pub use following::areas_follow;
pub use ground::{strokes_of, world_of};
pub use kinds::{
    arranging::Arranging,
    layout_needs::Saying,
    loads::{LoadFigure, LoadSaying},
    match_lengths::Matching,
    net_class::ClassChange,
    net_colours::{ColouredNets, Colouring},
    place_names::{Lettering, OnSide, References, TextKind, Wording, wordings},
    placing::Placing,
    route_nets::{ROUTE_MINUTES, RouteOptions, SUPPLY_WIDTH, USUAL_ROUTE_MINUTES, USUAL_SUPPLY_WIDTH},
    supply_areas::{SupplyOptions, has_power_layer},
};
pub use layered::{BoardFile, Layered};
pub use list::{ALL, Kind, find};
pub use watch::Watch;
