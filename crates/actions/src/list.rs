//! All actions, by the names the assistant uses.

use serde_json::Value;

use crate::{
    Action,
    given::Given,
    kinds::{
        areas, block_diagram, circuit, draw_tracks, fan_out, fields, layers, layout_needs, loads, making,
        match_lengths, moving, net_class, net_colours, outline, pad_vias, place_names, placing, removal, remove_area,
        repeating, round_corners, route_nets, rows, set_area, smooth, spokes, supply_areas, teardrops, tidy, unroute,
        update,
    },
};

/// A kind of action: what the assistant is told of it, and how what it gives becomes an action.
pub struct Kind {
    pub name: &'static str,
    /// What it does and when to use it, for the agent to read.
    pub about: &'static str,
    /// What it takes, by name, each as a JSON schema.
    pub takes: fn() -> Value,
    /// Which of those it can't do without.
    pub needs: &'static [&'static str],
    /// What it is called while it runs, once it is done, and when it failed: "Routing", "Routed", "Couldn't route".
    pub verbs: (&'static str, &'static str, &'static str),
    /// What it is about when nothing it was given says so.
    pub object: &'static str,
    /// It works on what is on the board already.
    pub needs_board: bool,
    pub(crate) read: fn(&Given) -> Result<Action, String>,
}

/// Every kind, in the order a design is made.
pub static ALL: [Kind; 36] = [
    making::FOOTPRINT,
    making::SYMBOL,
    making::MODEL,
    circuit::KIND,
    block_diagram::KIND,
    fields::KIND,
    removal::KIND,
    update::KIND,
    layers::KIND,
    outline::KIND,
    layout_needs::KIND,
    placing::KIND,
    moving::KIND,
    repeating::KIND,
    place_names::KIND,
    loads::KIND,
    net_class::KIND,
    net_colours::KIND,
    areas::KIND,
    supply_areas::KIND,
    set_area::KIND,
    remove_area::KIND,
    fan_out::KIND,
    draw_tracks::KIND,
    route_nets::KIND,
    unroute::KIND,
    rows::STITCH,
    rows::SHIELD,
    pad_vias::KIND,
    spokes::KIND,
    tidy::KIND,
    smooth::KIND,
    match_lengths::KIND,
    round_corners::KIND,
    teardrops::ADD,
    teardrops::REMOVE,
];

/// A kind by its name.
pub fn find(name: &str) -> Option<&'static Kind> {
    ALL.iter().find(|kind| kind.name == name)
}

impl Kind {
    /// The action that was asked for. An error says what can't be used and what can.
    pub(crate) fn read(&self, given: &Given) -> Result<Action, String> {
        given.check(self)?;
        (self.read)(given)
    }
}
