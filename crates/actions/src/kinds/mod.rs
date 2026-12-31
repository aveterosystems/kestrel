//! One file for each kind of action: what the assistant is told of it, how what it gives is read, how it runs and what
//! it says of what came of it.

pub(crate) mod areas;
pub(crate) mod arranging;
pub(crate) mod block_diagram;
pub(crate) mod circuit;
pub(crate) mod draw_tracks;
pub(crate) mod fan_out;
pub(crate) mod fields;
pub(crate) mod layers;
pub(crate) mod layout_needs;
pub(crate) mod loads;
pub(crate) mod making;
pub(crate) mod match_lengths;
pub(crate) mod moving;
pub(crate) mod net_class;
pub(crate) mod net_colours;
pub(crate) mod outline;
pub(crate) mod pad_vias;
pub(crate) mod place_names;
pub(crate) mod placing;
pub(crate) mod removal;
pub(crate) mod remove_area;
pub(crate) mod repeating;
pub(crate) mod round_corners;
pub(crate) mod route_nets;
pub(crate) mod rows;
pub(crate) mod set_area;
pub(crate) mod smooth;
pub(crate) mod spokes;
pub(crate) mod supply_areas;
pub(crate) mod teardrops;
pub(crate) mod tidy;
pub(crate) mod unroute;
pub(crate) mod update;
